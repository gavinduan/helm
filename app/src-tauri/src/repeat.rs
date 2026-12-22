//! 待办重复规则（v0.52）。
//!
//! 规则只认五种写法，存进 todos.repeat_rule（那一列从 v0.1 起就在表里，一直没人用）：
//!   daily    每天
//!   weekdays 每个工作日（周一至周五）
//!   weekly   每周（与截止日同一个星期几）
//!   monthly  每月（与锚定日同一个日号；小月没有那一天就取当月最后一天，锚定的日号不丢）
//!   yearly   每年（与锚定日同一个「月-日」；2 月 29 日的锚在平年落到 2 月 28 日，闰年回到 2 月 29 日，锚不丢）
//!
//! 设计约束：
//! 1. 纯函数、不碰库、不读系统时钟——本地时区偏移由调用方传进来（events::local_offset_ms），
//!    单测用固定偏移把跨月、闰年、周几边界钉死。
//! 2. 重复是「完成后生成下一次」，不是「到点自己刷新」：没做完的这一条一直留在逾期里，
//!    不会在半夜悄悄把截止日挪走；做完那一刻才把下一次放到一个严格晚于此刻的截止日上。
//!
//! v0.61：提醒随下一次继承（`next_remind`）。下一次的提醒与下一次的截止保持原来的「提前量」
//! （父条 due_at - remind_at）；若算出的提醒时刻已经不晚于完成时刻（只会在逾期完成、下一次截止就在眼前时出现），
//! 这一期不再带提醒，免得子条一生成就补响一条过时的提醒。

/// 认得的规则（前后空白忽略，大小写不敏感）。
pub const RULES: [&str; 5] = ["daily", "weekdays", "weekly", "monthly", "yearly"];

/// 把用户/模型给的规则归一化成存储写法。空串或只有空白 → None（= 一次性）。
/// 认不出来 → Err，让调用方明确报错而不是静默当成一次性。
pub fn normalize_repeat(raw: &str) -> Result<Option<String>, String> {
    let r = raw.trim().to_ascii_lowercase();
    if r.is_empty() {
        return Ok(None);
    }
    if RULES.contains(&r.as_str()) {
        return Ok(Some(r));
    }
    Err(format!(
        "认不出重复规则「{}」，只支持 daily 每天 / weekdays 工作日 / weekly 每周 / monthly 每月 / yearly 每年",
        raw.trim()
    ))
}

/// 规则的中文短标签，给提示语用；一次性或认不出返回 None。
pub fn label(rule: Option<&str>) -> Option<&'static str> {
    match rule? {
        "daily" => Some("每天"),
        "weekdays" => Some("工作日"),
        "weekly" => Some("每周"),
        "monthly" => Some("每月"),
        "yearly" => Some("每年"),
        _ => None,
    }
}

const DAY_MS: i64 = 86_400_000;

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

/// 某年某月的天数（m 取 1..=12）。越界返回 0。
pub fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(y) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// 本地时间戳 → (本地日序号 since 1970-01-01, 当日毫秒)。
fn local_parts(ms: i64, offset: i64) -> (i64, i64) {
    let local = ms + offset;
    (local.div_euclid(DAY_MS), local.rem_euclid(DAY_MS))
}

/// 本地日序号 → (年, 月, 日)。Howard Hinnant 的逆算法。
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 周一 = 0 … 周日 = 6。1970-01-01 是周四，所以 (days + 3) mod 7。
fn weekday_mon0(days: i64) -> i64 {
    (days + 3).rem_euclid(7)
}

/// 序列里的某个候选日期（本地日序号）的当天时刻已经由调用方保留。
/// 从 from_day 之后的第一个合法日期开始找，直到找到严格晚于 from_day 的候选。
fn next_day_for(rule: &str, from_day: i64, anchor_day: i64, anchor_dom: i64) -> Option<i64> {
    match rule {
        "daily" => Some(from_day + 1),
        "weekdays" => {
            let wd = weekday_mon0(from_day);
            // 周五 → 下周一（+3），周六 → 下周一（+2），其余 +1。
            let add = match wd {
                4 => 3,
                5 => 2,
                _ => 1,
            };
            Some(from_day + add)
        }
        "weekly" => {
            let want = weekday_mon0(anchor_day);
            let cur = weekday_mon0(from_day);
            let add = (want - cur).rem_euclid(7);
            Some(from_day + if add == 0 { 7 } else { add })
        }
        "monthly" => {
            let anchor = anchor_dom.clamp(1, 31);
            let (mut y, mut m, _) = civil_from_days(from_day);
            for _ in 0..4 {
                let cand_day = anchor.min(days_in_month(y, m));
                let cand = crate::events::days_from_civil(y, m, cand_day);
                if cand > from_day {
                    return Some(cand);
                }
                m += 1;
                if m > 12 {
                    m = 1;
                    y += 1;
                }
            }
            None
        }
        "yearly" => {
            let anchor = anchor_dom.clamp(1, 31);
            let (y, m, _) = civil_from_days(from_day);
            for add in 0..3 {
                let cy = y + add;
                let cand_day = anchor.min(days_in_month(cy, m));
                let cand = crate::events::days_from_civil(cy, m, cand_day);
                if cand > from_day {
                    return Some(cand);
                }
            }
            None
        }
        _ => None,
    }
}

/// 下一次截止时间戳：从 due_at 的原钟点出发，日期取序列里严格晚于 max(due_at 当天?, now) 的下一格。
///
/// 语义：
/// - 按时或提前完成（now <= due_at）：下一次 = due_at 这一格之后的下一个序列日期。提前做完周五的周任务 → 下周五。
/// - 逾期完成（now > due_at）：一直沿着序列往后走，直到下一次严格晚于 now。每天的任务逾期三天才做完 → 生成的是今天（若今天这个时刻已过则是明天）的那一份，而不是一条「刚生成就已经逾期」的旧日期。
///
/// anchor_due 是序列锚（第一次的截止时间戳）：weekly 的星期几取自它；monthly 的日号、yearly 的「月-日」
/// 取 anchor_dom（由数据库里保存的 repeat_due_origin 算出），这样 1 月 31 日 → 2 月 28 日 → 3 月 31 日不会在二月之后丢锚；
/// yearly 的 2 月 29 日锚在平年落到 2 月 28 日、下一个闰年回到 2 月 29 日。
pub fn next_todo_due(due_at: i64, rule: &str, now: i64, offset: i64, anchor_due: i64, anchor_dom: Option<i64>) -> Option<i64> {
    let r = rule.trim().to_ascii_lowercase();
    if !RULES.contains(&r.as_str()) {
        return None;
    }
    let (_, tod) = local_parts(due_at, offset);
    let (due_day, _) = local_parts(due_at, offset);
    let (now_day, now_tod) = local_parts(now, offset);
    let (anchor_day, _) = local_parts(anchor_due, offset);
    let (_, _, adom) = civil_from_days(anchor_day);
    let anchor_dom = anchor_dom.unwrap_or(adom);

    // 候选时间戳 = 候选日 * DAY_MS + tod - offset。
    let stamp = |day: i64| day * DAY_MS + tod - offset;

    // 至少往后走一格：这次完成的就是 due_at 这一份。
    let mut cur = next_day_for(&r, due_day, anchor_day, anchor_dom)?;
    // 逾期完成：继续沿序列往后，直到严格晚于 now。
    // 正常情况最多再走几十步；上限只是防御异常数据（比如 due 在 1900 年、规则每天 → 4 万多步也能算完）。
    let mut guard = 0u32;
    while stamp(cur) <= now && guard < 4_000_000 {
        cur = next_day_for(&r, cur, anchor_day, anchor_dom)?;
        guard += 1;
    }
    let _ = (now_day, now_tod);
    Some(stamp(cur))
}

/// 下一次提醒（v0.61）：父条带提醒时，子条的提醒与下一次截止保持同一份「提前量」。
///
/// - 提前量 = 父条 due_at - 父条 remind_at：同一天的「提前 30 分钟」、提前一天、甚至设在截止之后的提醒都照原样平移；
///   按偏移量而不是按提醒自己的日期号走，是为了 monthly（1/31 的截止 → 2/28 截止）时「前一天晚上提醒」仍落在新的截止之前。
/// - 算出的时刻必须严格晚于 now：否则这一期不设提醒（返回 None），与「提醒只接受将来时间、过去的不落库」一致。
/// - 父条没有提醒 → None；不认识的规则不在这里判断（由 next_todo_due 负责）。
pub fn next_remind(parent_due: i64, parent_remind: Option<i64>, next_due: i64, now: i64) -> Option<i64> {
    let remind = parent_remind?;
    let lead = parent_due - remind;
    let next = next_due - lead;
    if next > now {
        Some(next)
    } else {
        None
    }
}

/// 锚定日号（monthly / yearly 用）：从 repeat_due_origin 算出它在本地时区的日号 1..=31。
pub fn anchor_dom(origin: i64, offset: i64) -> i64 {
    let (days, _) = local_parts(origin, offset);
    let (_, _, d) = civil_from_days(days);
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    // 固定东八区，避免测试依赖运行机器的时区。
    const OFF: i64 = 8 * 3_600_000;

    fn local(y: i64, m: i64, d: i64, hh: i64, mm: i64) -> i64 {
        crate::events::days_from_civil(y, m, d) * DAY_MS + hh * 3_600_000 + mm * 60_000 - OFF
    }

    fn fmt(ms: i64) -> String {
        let (days, tod) = local_parts(ms, OFF);
        let (y, m, d) = civil_from_days(days);
        format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", tod / 3_600_000, (tod % 3_600_000) / 60_000)
    }

    /// 按时完成（now == due）。
    fn next_on_time(due: i64, rule: &str) -> Option<i64> {
        next_todo_due(due, rule, due, OFF, due, None)
    }

    #[test]
    fn normalize_accepts_five_rules_and_rejects_junk() {
        assert_eq!(normalize_repeat(" daily ").unwrap().as_deref(), Some("daily"));
        assert_eq!(normalize_repeat("WeekDays").unwrap().as_deref(), Some("weekdays"));
        assert_eq!(normalize_repeat("WEEKLY").unwrap().as_deref(), Some("weekly"));
        assert_eq!(normalize_repeat("monthly").unwrap().as_deref(), Some("monthly"));
        assert_eq!(normalize_repeat("yearly").unwrap().as_deref(), Some("yearly"));
        assert_eq!(normalize_repeat(" Yearly ").unwrap().as_deref(), Some("yearly"));
        assert_eq!(normalize_repeat("").unwrap(), None);
        assert_eq!(normalize_repeat("   ").unwrap(), None);
        for bad in ["annually", "每年", "每小时", "weekly,monthly", "FREQ=DAILY", "daily;drop"] {
            let e = normalize_repeat(bad).unwrap_err();
            assert!(e.contains("认不出重复规则"), "{bad} → {e}");
            assert!(e.contains("yearly 每年"), "错误串要列出 yearly：{e}");
        }
        assert_eq!(label(Some("daily")), Some("每天"));
        assert_eq!(label(Some("weekdays")), Some("工作日"));
        assert_eq!(label(Some("weekly")), Some("每周"));
        assert_eq!(label(Some("monthly")), Some("每月"));
        assert_eq!(label(Some("yearly")), Some("每年"));
        assert_eq!(label(None), None);
        assert_eq!(label(Some("junk")), None);
    }

    #[test]
    fn days_in_month_handles_leap_years() {
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2028, 2), 29);
        assert_eq!(days_in_month(2100, 2), 28);
        assert_eq!(days_in_month(2000, 2), 29);
        assert_eq!(days_in_month(2026, 4), 30);
        assert_eq!(days_in_month(2026, 12), 31);
        assert_eq!(days_in_month(2026, 13), 0);
        assert_eq!(days_in_month(2026, 0), 0);
    }

    #[test]
    fn daily_keeps_clock_and_crosses_month_and_year() {
        let a = local(2026, 12, 31, 23, 59);
        assert_eq!(fmt(next_on_time(a, "daily").unwrap()), "2027-01-01 23:59");
        // 钟点保留到秒以下（毫秒也是当日的毫秒数）
        let b = local(2026, 12, 18, 9, 15) + 12_345;
        let n = next_on_time(b, "daily").unwrap();
        assert_eq!(n - b, DAY_MS);
        assert_eq!(fmt(n), "2026-12-19 09:15");
        let c = local(2026, 2, 28, 8, 0);
        assert_eq!(fmt(next_on_time(c, "daily").unwrap()), "2026-03-01 08:00");
        let d = local(2028, 2, 28, 8, 0);
        assert_eq!(fmt(next_on_time(d, "daily").unwrap()), "2028-02-29 08:00");
    }

    #[test]
    fn weekdays_skip_saturday_and_sunday() {
        // 2026-12-18 是周五 → 下周一 12-21
        let fri = local(2026, 12, 18, 10, 0);
        assert_eq!(fmt(next_on_time(fri, "weekdays").unwrap()), "2026-12-21 10:00");
        let sat = local(2026, 12, 19, 10, 0);
        assert_eq!(fmt(next_on_time(sat, "weekdays").unwrap()), "2026-12-21 10:00");
        let sun = local(2026, 12, 20, 10, 0);
        assert_eq!(fmt(next_on_time(sun, "weekdays").unwrap()), "2026-12-21 10:00");
        for (day, want) in [(14, "2026-12-15"), (15, "2026-12-16"), (16, "2026-12-17"), (17, "2026-12-18")] {
            let d = local(2026, 12, day, 10, 0);
            assert_eq!(fmt(next_on_time(d, "weekdays").unwrap()), format!("{want} 10:00"));
        }
        let e = local(2026, 12, 31, 9, 0);
        assert_eq!(fmt(next_on_time(e, "weekdays").unwrap()), "2027-01-01 09:00");
        let f = local(2027, 1, 1, 9, 0);
        assert_eq!(fmt(next_on_time(f, "weekdays").unwrap()), "2027-01-04 09:00");
        let g = local(2028, 2, 29, 9, 0);
        assert_eq!(fmt(next_on_time(g, "weekdays").unwrap()), "2028-03-01 09:00");
    }

    #[test]
    fn weekly_jumps_seven_days_from_any_weekday() {
        let a = local(2026, 12, 16, 14, 0);
        assert_eq!(fmt(next_on_time(a, "weekly").unwrap()), "2026-12-23 14:00");
        let b = local(2026, 12, 20, 7, 30);
        assert_eq!(fmt(next_on_time(b, "weekly").unwrap()), "2026-12-27 07:30");
        let c = local(2026, 12, 28, 0, 0);
        assert_eq!(fmt(next_on_time(c, "weekly").unwrap()), "2027-01-04 00:00");
    }

    #[test]
    fn monthly_clamps_short_months_and_keeps_anchor_day() {
        // 1 月 31 日 → 2 月 28 日（非闰年）
        let a = local(2026, 1, 31, 10, 0);
        assert_eq!(fmt(next_on_time(a, "monthly").unwrap()), "2026-02-28 10:00");
        // 2 月 28 日 → 3 月 31 日（锚日 31 保持）
        let b = local(2026, 2, 28, 10, 0);
        assert_eq!(fmt(next_todo_due(b, "monthly", b, OFF, a, None).unwrap()), "2026-03-31 10:00");
        // 3 月 31 日 → 4 月 30 日
        let c = local(2026, 3, 31, 10, 0);
        assert_eq!(fmt(next_on_time(c, "monthly").unwrap()), "2026-04-30 10:00");
        // 闰年 1 月 31 日 → 2 月 29 日
        let d = local(2028, 1, 31, 10, 0);
        assert_eq!(fmt(next_on_time(d, "monthly").unwrap()), "2028-02-29 10:00");
        // 12 月 31 日 → 次年 1 月 31 日
        let e = local(2026, 12, 31, 23, 0);
        assert_eq!(fmt(next_on_time(e, "monthly").unwrap()), "2027-01-31 23:00");
        // 锚日 30：1 月 30 → 2 月 28 → 3 月 30
        let f = local(2026, 1, 30, 9, 0);
        assert_eq!(fmt(next_todo_due(local(2026, 2, 28, 9, 0), "monthly", local(2026, 2, 28, 9, 0), OFF, f, None).unwrap()), "2026-03-30 09:00");
        // 锚日 29 在非闰年 2 月落到 28：2 月 28 → 3 月 29；闰年 1 月 29 → 2 月 29
        let g = local(2026, 1, 29, 9, 0);
        assert_eq!(fmt(next_todo_due(local(2026, 2, 28, 9, 0), "monthly", local(2026, 2, 28, 9, 0), OFF, g, None).unwrap()), "2026-03-29 09:00");
        let h = local(2028, 1, 29, 9, 0);
        assert_eq!(fmt(next_on_time(h, "monthly").unwrap()), "2028-02-29 09:00");
        // anchor_dom 优先于 anchor_due 的日号
        assert_eq!(anchor_dom(local(2026, 1, 31, 10, 0), OFF), 31);
        assert_eq!(fmt(next_todo_due(local(2026, 2, 28, 10, 0), "monthly", local(2026, 2, 28, 10, 0), OFF, b, Some(31)).unwrap()), "2026-03-31 10:00");
    }

    #[test]
    fn unknown_rule_and_other_timezones_do_not_panic() {
        let a = local(2026, 12, 16, 10, 0);
        assert_eq!(next_todo_due(a, "annually", a, OFF, a, None), None);
        assert_eq!(next_todo_due(a, "", a, OFF, a, None), None);
        // 西五区：本地 2026-12-16 20:30 → 次日 20:30（按本地日期算，而不是 UTC 的 12-17 01:30 → 12-18）。
        let west: i64 = -5 * 3_600_000;
        let ms = crate::events::days_from_civil(2026, 12, 16) * DAY_MS + 20 * 3_600_000 + 30 * 60_000 - west;
        let n = next_todo_due(ms, "daily", ms, west, ms, None).unwrap();
        assert_eq!(n - ms, DAY_MS);
        let (days, tod) = local_parts(n, west);
        assert_eq!(civil_from_days(days), (2026, 12, 17));
        assert_eq!(tod, (20 * 60 + 30) * 60_000);
    }

    #[test]
    fn overdue_completion_advances_until_strictly_after_now() {
        // 每天 09:00 的任务，due 12-14 09:00，拖到 12-18 10:00 才做完 → 下一次是 12-19 09:00。
        let due = local(2026, 12, 14, 9, 0);
        let now = local(2026, 12, 18, 10, 0);
        assert_eq!(fmt(next_todo_due(due, "daily", now, OFF, due, None).unwrap()), "2026-12-19 09:00");
        // 若在 12-18 08:00 完成（当天的 09:00 还没到）→ 下一次就是今天 09:00。
        let early = local(2026, 12, 18, 8, 0);
        assert_eq!(fmt(next_todo_due(due, "daily", early, OFF, due, None).unwrap()), "2026-12-18 09:00");
        // 工作日：due 周五 12-11，周一 12-21 完成 → 下一次周二 12-22。
        let fd = local(2026, 12, 11, 10, 0);
        let mon = local(2026, 12, 21, 11, 0);
        assert_eq!(fmt(next_todo_due(fd, "weekdays", mon, OFF, fd, None).unwrap()), "2026-12-22 10:00");
        // 每周：due 周三 12-02，拖到 12-18 完成 → 下一次 12-23 周三。
        let wd = local(2026, 12, 2, 14, 0);
        let now2 = local(2026, 12, 18, 10, 0);
        assert_eq!(fmt(next_todo_due(wd, "weekly", now2, OFF, wd, None).unwrap()), "2026-12-23 14:00");
        // 每月 31 号：due 2026-01-31，拖到 2026-04-15 完成 → 下一次 2026-04-30。
        let m = local(2026, 1, 31, 10, 0);
        let now3 = local(2026, 4, 15, 10, 0);
        assert_eq!(fmt(next_todo_due(m, "monthly", now3, OFF, m, None).unwrap()), "2026-04-30 10:00");
        // 提前完成：due 在十天后，下一次仍严格晚于 due。
        let fut = local(2026, 12, 28, 9, 0);
        let now4 = local(2026, 12, 18, 9, 0);
        let n = next_todo_due(fut, "weekly", now4, OFF, fut, None).unwrap();
        assert_eq!(fmt(n), "2027-01-04 09:00");
        assert!(n > now4 && n > fut);
    }

    #[test]
    fn yearly_keeps_month_day_clamps_feb29_and_rolls_over() {
        // 生日 / 纪念日：与锚定日同一个「月-日」，钟点保留。
        let a = local(2026, 12, 19, 9, 30);
        assert_eq!(fmt(next_on_time(a, "yearly").unwrap()), "2027-12-19 09:30");
        let b = local(2024, 2, 29, 8, 0);
        assert_eq!(fmt(next_on_time(b, "yearly").unwrap()), "2025-02-28 08:00");
        assert_eq!(fmt(next_on_time(local(2026, 1, 1, 0, 0), "yearly").unwrap()), "2027-01-01 00:00");
        // 闰年锚：2/29 平年落 28 日，下一个闰年回到 29 日（锚存在 repeat_due_origin 里，不随夹取退化）。
        let origin = b;
        let f25 = next_todo_due(b, "yearly", b, OFF, origin, None).unwrap();
        assert_eq!(fmt(f25), "2025-02-28 08:00");
        let f26 = next_todo_due(f25, "yearly", f25, OFF, origin, None).unwrap();
        assert_eq!(fmt(f26), "2026-02-28 08:00");
        let f27 = next_todo_due(f26, "yearly", f26, OFF, origin, None).unwrap();
        assert_eq!(fmt(f27), "2027-02-28 08:00");
        let f28 = next_todo_due(f27, "yearly", f27, OFF, origin, None).unwrap();
        assert_eq!(fmt(f28), "2028-02-29 08:00");
        // 显式传 anchor_dom（数据库从 repeat_due_origin 算出的日号）也走同一规则。
        assert_eq!(fmt(next_todo_due(local(2025, 2, 28, 8, 0), "yearly", local(2025, 2, 28, 8, 0), OFF, local(2024, 2, 29, 8, 0), Some(29)).unwrap()), "2026-02-28 08:00");
        // 提前完成：仍取锚定日期的下一格，不会因为今年还没到就重复今年。
        let fut = local(2026, 12, 28, 9, 0);
        assert_eq!(fmt(next_todo_due(fut, "yearly", local(2026, 12, 18, 9, 0), OFF, fut, None).unwrap()), "2027-12-28 09:00");
        // 逾期多年：沿序列一路推到严格晚于现在。
        let old = local(2023, 12, 19, 10, 0);
        assert_eq!(fmt(next_todo_due(old, "yearly", local(2026, 12, 19, 9, 0), OFF, old, None).unwrap()), "2026-12-19 10:00");
        assert_eq!(fmt(next_todo_due(old, "yearly", local(2026, 12, 19, 10, 0), OFF, old, None).unwrap()), "2027-12-19 10:00");
        // 逾期且锚在 2/29：2024/2/29 → 2026 年中完成 → 2027-02-28（2028 才会回到 29）。
        assert_eq!(fmt(next_todo_due(origin, "yearly", local(2026, 12, 19, 9, 0), OFF, origin, None).unwrap()), "2027-02-28 08:00");
        // 时间差：平年年份之间是 365 天，跨闰日是 366 天。
        // 2026-03-01 → 2027-03-01 之间没有 2 月 29 日（365 天）；2027-03-01 → 2028-03-01 跨过 2028-02-29（366 天）。
        let y1 = next_on_time(local(2026, 3, 1, 10, 0), "yearly").unwrap();
        assert_eq!(y1 - local(2026, 3, 1, 10, 0), 365 * DAY_MS);
        let y2 = next_on_time(local(2027, 3, 1, 10, 0), "yearly").unwrap();
        assert_eq!(y2 - local(2027, 3, 1, 10, 0), 366 * DAY_MS);
        // 西部时区也按本地日历走（跨日边界不 panic、不丢锚）。
        let west = -5 * 3_600_000;
        // 同一个时间戳（东八区 2026-12-31 23:30）按西五区本地日历是 2026-12-31 10:30，下一次应是 2027-12-31 10:30。
        let w = local(2026, 12, 31, 23, 30);
        let (wd0, wt0) = local_parts(w, west);
        assert_eq!(civil_from_days(wd0), (2026, 12, 31));
        let wn = next_todo_due(w, "yearly", w, west, w, None).unwrap();
        let (wd, wt) = local_parts(wn, west);
        let (wy, wm, wd2) = civil_from_days(wd);
        assert_eq!((wy, wm, wd2, wt / 3_600_000, (wt % 3_600_000) / 60_000), (2027, 12, 31, 10, 30));
        assert_eq!(wt, wt0);
    }

    #[test]
    fn next_remind_keeps_the_lead_and_drops_points_already_past() {
        // 每天：due 12-18 09:00、提醒 08:30（提前 30 分）；按时完成 → 下一次截止 12-19 09:00，提醒 12-19 08:30。
        let due = local(2026, 12, 18, 9, 0);
        let remind = local(2026, 12, 18, 8, 30);
        let completion = local(2026, 12, 18, 8, 50);
        let next_due = next_todo_due(due, "daily", completion, OFF, due, None).unwrap();
        let next = next_remind(due, Some(remind), next_due, completion).unwrap();
        assert_eq!(fmt(next), "2026-12-19 08:30");

        // 提前一天晚上提醒：due 周三 12-23 14:00、 reminder 周二 12-22 20:00；下一次 due 12-30 14:00 → 提醒 12-29 20:00。
        let w_due = local(2026, 12, 23, 14, 0);
        let w_rem = local(2026, 12, 22, 20, 0);
        let w_next = next_todo_due(w_due, "weekly", local(2026, 12, 21, 10, 0), OFF, w_due, None).unwrap();
        assert_eq!(fmt(w_next), "2026-12-30 14:00");
        assert_eq!(fmt(next_remind(w_due, Some(w_rem), w_next, local(2026, 12, 21, 10, 0)).unwrap()), "2026-12-29 20:00");

        // 工作日：周五 09:00 的提醒 08:45 → 下一次周一 09:00 的提醒是周一 08:45（不落到周末）。
        let f_due = local(2026, 12, 18, 9, 0);
        let f_rem = local(2026, 12, 18, 8, 45);
        let f_next = next_todo_due(f_due, "weekdays", local(2026, 12, 18, 8, 50), OFF, f_due, None).unwrap();
        assert_eq!(fmt(f_next), "2026-12-21 09:00");
        assert_eq!(fmt(next_remind(f_due, Some(f_rem), f_next, local(2026, 12, 18, 8, 50)).unwrap()), "2026-12-21 08:45");

        // 每月：1/31 10:00 截止、提前 14 小时（1/30 20:00 提醒）→ 下一次 2/28 10:00，提醒 2/27 20:00（仍在新截止之前）。
        let m_due = local(2026, 1, 31, 10, 0);
        let m_rem = local(2026, 1, 30, 20, 0);
        let m_next = next_todo_due(m_due, "monthly", local(2026, 1, 31, 9, 0), OFF, m_due, None).unwrap();
        assert_eq!(fmt(m_next), "2026-02-28 10:00");
        assert_eq!(fmt(next_remind(m_due, Some(m_rem), m_next, local(2026, 1, 31, 9, 0)).unwrap()), "2026-02-27 20:00");
        // 同一天提前 1 小时：1/31 10:00 → 2/28 10:00，提醒 09:00。
        assert_eq!(
            fmt(next_remind(m_due, Some(local(2026, 1, 31, 9, 0)), m_next, local(2026, 1, 31, 9, 0)).unwrap()),
            "2026-02-28 09:00"
        );

        // 设在截止之后的提醒（负提前量）也照原样平移：due 09:00、提醒 10:00 → 下一次 09:00 的提醒 10:00。
        let a_due = local(2026, 12, 18, 9, 0);
        let a_rem = local(2026, 12, 18, 10, 0);
        let a_next = local(2026, 12, 19, 9, 0);
        assert_eq!(fmt(next_remind(a_due, Some(a_rem), a_next, local(2026, 12, 18, 8, 0)).unwrap()), "2026-12-19 10:00");
        // 提醒与截止同一时刻 → 下一次也同一时刻。
        assert_eq!(next_remind(a_due, Some(a_due), a_next, local(2026, 12, 18, 8, 0)), Some(a_next));

        // 没有提醒 → None。
        assert_eq!(next_remind(a_due, None, a_next, local(2026, 12, 18, 8, 0)), None);
        // 逾期完成：下一次截止今天 09:00，若提醒的提前量比「离现在的时间」还长，算出的提醒已经过去 → 这一期不带提醒。
        let yesterday = local(2026, 12, 17, 9, 0);
        let early_remind = local(2026, 12, 17, 6, 0); // 提前 27 小时 → 下一次提醒 12-18 06:00，早于完成时刻 08:40
        let n_due = next_todo_due(yesterday, "daily", local(2026, 12, 18, 8, 40), OFF, yesterday, None).unwrap();
        assert_eq!(fmt(n_due), "2026-12-18 09:00");
        assert_eq!(next_remind(yesterday, Some(early_remind), n_due, local(2026, 12, 18, 8, 40)), None);
        // 同样的逾期，但提前量只有 30 分钟 → 下一次提醒 08:30 也已过去 → 不带提醒。
        assert_eq!(next_remind(yesterday, Some(local(2026, 12, 17, 8, 30)), n_due, local(2026, 12, 18, 8, 40)), None);
        // 若在当天 08:00 完成（提醒 08:30 还没到）→ 保留 08:30。
        assert_eq!(
            fmt(next_remind(yesterday, Some(local(2026, 12, 17, 8, 30)), n_due, local(2026, 12, 18, 8, 0)).unwrap()),
            "2026-12-18 08:30"
        );
        // 恰好等于完成时刻不算将来 → None；晚 1 毫秒 → Some。
        assert_eq!(next_remind(a_due, Some(local(2026, 12, 18, 9, 0)), a_next, a_next), None);
        assert_eq!(next_remind(a_due, Some(local(2026, 12, 18, 9, 0)), a_next, a_next - 1), Some(a_next));
    }
}
