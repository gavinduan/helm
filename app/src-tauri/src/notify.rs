//! 通知：它主动开口的那几次。
//!
//! 三个克制：
//! ①**打扰预算只有 3 次**（DESIGN §21.3）。用掉一次就是真用掉一次，面板上的格子亮了就不会退回。
//! ②**固定日程不占预算**。晨间简报、日终复盘是「每天就是要有」的，占预算的话早上一次就用掉一半，
//!   规则形同虚设。它们带 ritual 标记，面板上有一枚绿章说明。
//! ③**被挡下的不丢**。被静音 / 专注 / 重复 / 预算挡下的消息照样落表，只是 held=true 加一个 why；
//!   用户想找的时候找得到。不打扰不等于不告诉。
//!
//! 什么时候开口：这里是唯一入口 `push`，由 agent 在收尾、卡住、等你点头时调用。
//! 人自己敲进去的任务不通知——他正看着，再告诉他一遍是噪声。

use rusqlite::params;
use serde::Serialize;

use crate::db::{self, now_ms, Db};
use crate::events::{local_day_start, local_offset_ms};

/// 一天能主动开口几次。格子数就是它，界面不写分数。
pub const BUDGET: i64 = 3;

#[derive(Debug, Serialize, Clone)]
pub struct Nt {
    pub id: i64,
    /// 触发它的技能 id（与技能面板同名）。空表示不是技能触发的。
    pub skill: Option<String>,
    /// 一句话结论。不是分类名——人看一眼就要知道要不要管。
    pub title: String,
    /// 一到两句细节。
    pub body: Option<String>,
    /// 固定日程：带绿章，不占预算。
    pub ritual: bool,
    /// 被挡下的：折叠区里，带 why，没有动作按钮。
    pub held: bool,
    pub why: Option<String>,
    pub read: bool,
    pub created_at: i64,
    /// 对应的 agent 任务，点「打开」时可以直接接上那一轮。
    pub task_id: Option<i64>,
    /// 对应的待办（v0.45）。点「打开」不去 agent，而是跳回待办列表里那一条。
    pub todo_id: Option<i64>,
    /// 对应的日程（v0.64）。点「打开」跳回日历视图里那一条并闪一下。
    pub event_id: Option<i64>,
}

#[derive(Debug, Serialize, Clone)]
pub struct State {
    pub used: i64,
    pub budget: i64,
    pub unread: i64,
    /// 静音到什么时刻（毫秒）。None = 没静音。
    pub muted_until: Option<i64>,
    /// 下一次固定日程，空态里要说「下次 08:30 晨间简报」。
    pub next_at: Option<i64>,
    pub next_name: Option<String>,
    pub today: String,
    /// 静默时段（v0.73）：HH:MM–HH:MM。这段时间里非固定日程都进「被挡下」。
    pub quiet_from: String,
    pub quiet_to: String,
    /// 现在是不是正处在静默时段里（前端据此把预算条改成「已静默」）。
    pub quiet: bool,
}

/// 默认静默时段：22:00–08:00（DESIGN §21.6 / PRODUCT §20.6）。
pub const QUIET_FROM: &str = "22:00";
pub const QUIET_TO: &str = "08:00";

/// 被挡下的历史保留几天（DESIGN §21.7）。
pub const HELD_DAYS: i64 = 7;

const COLS: &str = "id, skill, title, body, ritual, held, why, read, created_at, task_id, todo_id, event_id";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Nt> {
    Ok(Nt {
        id: r.get(0)?,
        skill: r.get(1)?,
        title: r.get(2)?,
        body: r.get(3)?,
        ritual: r.get::<_, i64>(4)? != 0,
        held: r.get::<_, i64>(5)? != 0,
        why: r.get(6)?,
        read: r.get::<_, i64>(7)? != 0,
        created_at: r.get(8)?,
        task_id: r.get(9)?,
        todo_id: r.get(10)?,
        event_id: r.get(11)?,
    })
}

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

/// 本地日期串 YYYY-MM-DD。预算按天重置靠它，不用时间戳比大小——
/// 那样跨零点会算错一天（同 sched.rs 里那条）。
pub(crate) fn day_of(ms: i64) -> String {
    let start = local_day_start(ms);
    let days = (start + local_offset_ms()).div_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// 今天的预算用量。存 settings 而不是内存：重启一次不该把用掉的次数还给你。
fn used_today(db: &Db, now: i64) -> i64 {
    let day = day_of(now);
    let Some(raw) = db::setting_get(db, "notify.day").ok().flatten() else {
        return 0;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return 0;
    };
    if v.get("day").and_then(|d| d.as_str()) != Some(day.as_str()) {
        return 0;
    }
    v.get("used").and_then(|u| u.as_i64()).unwrap_or(0)
}

fn bump_used(db: &Db, now: i64) -> i64 {
    let n = used_today(db, now) + 1;
    let json = serde_json::json!({ "day": day_of(now), "used": n }).to_string();
    db::setting_set(db, "notify.day", &json).ok();
    n
}

/// 静音到什么时候。存毫秒时间戳，到点自动失效——不做「永久静音」，
/// 永久静音最后等于用户忘了它存在（DESIGN §21.6）。
fn muted_until(db: &Db, now: i64) -> Option<i64> {
    let raw = db::setting_get(db, "notify.muted").ok().flatten()?;
    let at: i64 = raw.trim().parse().ok()?;
    if at > now { Some(at) } else { None }
}

/// 专注状态。前端 lib/focus.ts 开专注时写 settings('focus.state')，这里只读。
/// 专注中一切非固定日程都进「被挡下」，why 写「专注中 · HH:MM 后再问」（DESIGN §21.7）。
fn focusing(db: &Db, now: i64) -> Option<i64> {
    let raw = db::setting_get(db, "focus.state").ok().flatten()?;
    let v: serde_json::Value = serde_json::from_str(&raw).ok()?;
    if v.get("running").and_then(|b| b.as_bool()) != Some(true) {
        return None;
    }
    let until = v.get("until").and_then(|x| x.as_i64()).unwrap_or(0);
    if until > now { Some(until) } else { None }
}

/// 静默时段（v0.73）。存 settings 键 notify.quiet，形如 "22:00-08:00"；
/// 没设过就用默认 22:00–08:00。解析失败也退回默认——闹钟不该因为一个手滑的字符串停摆。
fn quiet_window(db: &Db) -> (i64, i64, String, String) {
    let raw = db::setting_get(db, "notify.quiet").ok().flatten().unwrap_or_default();
    let (a, b) = raw.split_once('-').unwrap_or((QUIET_FROM, QUIET_TO));
    let pa = hhmm(a.trim());
    let pb = hhmm(b.trim());
    let (from, to) = match (pa, pb) {
        (Some(f), Some(t)) => (f, t),
        _ => (hhmm(QUIET_FROM).unwrap(), hhmm(QUIET_TO).unwrap()),
    };
    (from, to, fmt_hhmm(from), fmt_hhmm(to))
}

fn hhmm(s: &str) -> Option<i64> {
    let (h, m) = s.split_once(':')?;
    let h: i64 = h.trim().parse().ok()?;
    let m: i64 = m.trim().parse().ok()?;
    if (0..24).contains(&h) && (0..60).contains(&m) { Some(h * 60 + m) } else { None }
}

fn fmt_hhmm(mins: i64) -> String {
    format!("{:02}:{:02}", mins / 60, mins % 60)
}

/// 现在是否在静默时段里。支持跨零点（22:00–08:00：now>=from || now<to）；
/// from == to 当作「不静默」（测试与「关掉静默」都用它）。
fn in_quiet(now: i64, from: i64, to: i64) -> bool {
    if from == to { return false; }
    let day = crate::agent::fmt_local(now);
    let hm = day.split(' ').nth(1).unwrap_or("00:00");
    let cur = hhmm(hm).unwrap_or(0);
    if from < to { cur >= from && cur < to } else { cur >= from || cur < to }
}

/// 当前时刻是否被静默时段挡下；是的话返回「到点」的毫秒时间，用于 why 文案。
fn quiet_until(db: &Db, now: i64) -> Option<i64> {
    let (from, to, _, _) = quiet_window(db);
    if !in_quiet(now, from, to) { return None; }
    let day0 = local_day_start(now);
    let mut at = day0 + to * 60_000;
    if at <= now { at += 86_400_000; }
    Some(at)
}

fn clock(ms: i64) -> String {
    // 与抽屉时间线同一个格式（HH:MM）。通知里出现的时刻必须是本地时间，不是时间戳。
    let t = crate::agent::fmt_local(ms);
    t.split(' ').nth(1).unwrap_or("--:--").to_string()
}

/// 同一件事今天已经提过、还没读 → 别重复。
fn dup_today(db: &Db, day: &str, title: &str) -> bool {
    let Ok(conn) = db.lock() else { return false };
    conn.query_row(
        "SELECT COUNT(*) FROM notifications WHERE day = ?1 AND title = ?2 AND held = 0",
        params![day, title],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n > 0)
    .unwrap_or(false)
}

/// 开口一次。返回落表的那条（可能进折叠区）。
///
/// 顺序是按「人会不会因此漏掉东西」排的：静音和专注是一段时间的状态，先判；
/// 重复是内容层面的，次判；预算最后判——它最容易被误解成丢消息。
#[allow(clippy::too_many_arguments)]
pub fn push(
    db: &Db,
    task_id: Option<i64>,
    skill: Option<&str>,
    title: &str,
    body: Option<&str>,
    ritual: bool,
) -> Result<Nt, String> {
    push_full(db, task_id, None, None, skill, title, body, ritual)
}

/// 待办到点（v0.45）：与 push 走同一道闸、同一个预算，只是落表时多记一个 todo_id，
/// 通知面板据此把「打开」变成「跳回那条待办」。
#[allow(clippy::too_many_arguments)]
pub fn push_todo(
    db: &Db,
    task_id: Option<i64>,
    todo_id: i64,
    skill: Option<&str>,
    title: &str,
    body: Option<&str>,
    ritual: bool,
) -> Result<Nt, String> {
    push_full(db, task_id, Some(todo_id), None, skill, title, body, ritual)
}

/// 日程到点（v0.64）：与待办提醒同一套口径（同一道闸、同一个预算），落表时多记一个 event_id，
/// 通知面板据此把「打开」变成「跳回日历里那条日程」。todo_id 与 event_id 不会同时有值。
#[allow(clippy::too_many_arguments)]
pub fn push_event(
    db: &Db,
    task_id: Option<i64>,
    event_id: i64,
    skill: Option<&str>,
    title: &str,
    body: Option<&str>,
    ritual: bool,
) -> Result<Nt, String> {
    push_full(db, task_id, None, Some(event_id), skill, title, body, ritual)
}

#[allow(clippy::too_many_arguments)]
fn push_full(
    db: &Db,
    task_id: Option<i64>,
    todo_id: Option<i64>,
    event_id: Option<i64>,
    skill: Option<&str>,
    title: &str,
    body: Option<&str>,
    ritual: bool,
) -> Result<Nt, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("通知得有个标题".into());
    }
    let now = now_ms();
    let day = day_of(now);
    let mut held = false;
    let mut why: Option<String> = None;

    if let Some(until) = muted_until(db, now) {
        held = true;
        why = Some(format!("静音中 · {} 后再问", clock(until)));
    } else if !ritual && quiet_until(db, now).is_some() {
        // 静默时段（v0.73）：夜里不吵，但话说出来。只在非固定日程上生效——
        // 晨间简报（08:30）与日终复盘（18:30）不占预算也不该被静默时段挡下。
        // 先判它，再判专注/重复/预算——静默挡下时 why 只说是静默。
        let until = quiet_until(db, now).unwrap();
        held = true;
        why = Some(format!("静默中 · {} 后再说", clock(until)));
    } else if let Some(until) = focusing(db, now) {
        // v0.89：专注中挡下一切通知——连晨间/日终固定日程也进折叠区（「收起非核心」），
        // 计时暂停、放弃或跑完就恢复；被挡下的不耗预算，折叠区里随时能翻到。
        held = true;
        why = Some(format!("专注中 · {} 后再问", clock(until)));
    } else if !ritual {
        if dup_today(db, &day, title) {
            held = true;
            why = Some("同一件事今天已经提过一次 · 别重复".into());
        } else if used_today(db, now) >= BUDGET {
            held = true;
            why = Some("今天的 3 次用完了 · 明天 08:30 再问".into());
        }
    }

    if !held && !ritual {
        bump_used(db, now);
    }

    let conn = db.lock()?;
    conn.execute(
        "INSERT INTO notifications (skill, title, body, ritual, held, why, read, created_at, day, task_id, todo_id, event_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?8, ?9, ?10, ?11)",
        params![skill, title, body, ritual as i64, held as i64, why, now, day, task_id, todo_id, event_id],
    )
    .map_err(|e| format!("记通知失败：{e}"))?;
    let id = conn.last_insert_rowid();
    drop(conn);
    get(db, id)?.ok_or_else(|| "刚写的通知读不回来".to_string())
}

pub fn get(db: &Db, id: i64) -> Result<Option<Nt>, String> {
    let conn = db.lock()?;
    match conn.query_row(
        &format!("SELECT {COLS} FROM notifications WHERE id = ?1"),
        params![id],
        row,
    ) {
        Ok(n) => Ok(Some(n)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(format!("读通知失败：{e}")),
    }
}

/// 今天的：先未读在前，再按时间倒序都行——列表本来就只有两三条，
/// 顺序按时间正序最像「今天发生过的顺序」。
pub fn list(db: &Db) -> Result<Vec<Nt>, String> {
    list_at(db, now_ms())
}

/// 列表（v0.73）：今天正常的 + 最近 7 天内被挡下的。
///
/// 为什么分两段而不是一个 WHERE：正常消息过了一天就不必再占地方（它们已经「响过了」），
/// 被挡下的那些恰好相反——用户当时没被通知，过一天才想起来找，所以留 7 天。
/// 顺序：先今天正常的（id 正序，像「今天发生过的顺序」），再被挡下的（新→旧）。
pub fn list_at(db: &Db, now: i64) -> Result<Vec<Nt>, String> {
    let day = day_of(now);
    let cutoff = now - HELD_DAYS * 86_400_000;
    let conn = db.lock()?;
    let mut st = conn
        .prepare(&format!(
            "SELECT {COLS} FROM notifications
             WHERE (day = ?1 AND held = 0) OR (held = 1 AND created_at >= ?2)
             ORDER BY CASE WHEN held = 0 AND day = ?1 THEN 0 ELSE 1 END, id DESC LIMIT 120"
        ))
        .map_err(|e| format!("查通知失败：{e}"))?;
    let mut rows = st
        .query_map(params![day, cutoff], row)
        .map_err(|e| format!("查通知失败：{e}"))?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| format!("读通知失败：{e}"))?;
    // 今天正常的按 id 正序（今天发生过的顺序）；被挡下的保持新→旧。
    let (mut t, h): (Vec<Nt>, Vec<Nt>) = rows.drain(..).partition(|n| !n.held);
    t.sort_by_key(|n| n.id);
    t.extend(h);
    Ok(t)
}

/// 清掉 7 天前被挡下的旧记录（每分钟 housekeeping 顺手调，返回清了几条）。
pub fn purge_old(db: &Db, now: i64) -> usize {
    let cutoff = now - HELD_DAYS * 86_400_000;
    let Ok(conn) = db.lock() else { return 0 };
    conn.execute(
        "DELETE FROM notifications WHERE held = 1 AND created_at < ?1",
        params![cutoff],
    )
    .unwrap_or(0)
}

pub fn state(db: &Db) -> Result<State, String> {
    let now = now_ms();
    let day = day_of(now);
    let (unread, next_at, next_name) = {
        let conn = db.lock()?;
        let unread: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM notifications WHERE day = ?1 AND held = 0 AND read = 0",
                params![day],
                |r| r.get(0),
            )
            .unwrap_or(0);
        (unread, 0_i64, String::new())
    };
    // 下一次固定日程：空态里必须有「下次 08:30 晨间简报」，否则空就只是空。
    let (na, nn) = crate::sched::info(db)
        .ok()
        .and_then(|v| {
            v.into_iter()
                .filter(|i| i.enabled)
                .min_by_key(|i| i.next_at)
                .map(|i| (i.next_at, ritual_name(&i.key).to_string()))
        })
        .unwrap_or((next_at, next_name));
    let (_, _, qf, qt) = quiet_window(db);
    Ok(State {
        used: used_today(db, now),
        budget: BUDGET,
        unread,
        muted_until: muted_until(db, now),
        next_at: if na > now { Some(na) } else { None },
        next_name: if nn.is_empty() { None } else { Some(nn) },
        today: day,
        quiet_from: qf,
        quiet_to: qt,
        quiet: quiet_until(db, now).is_some(),
    })
}

fn ritual_name(key: &str) -> &'static str {
    match key {
        "morning" => "晨间简报",
        "evening" => "日终复盘",
        _ => "下一件事",
    }
}

pub fn read(db: &Db, id: i64) -> Result<(), String> {
    let conn = db.lock()?;
    conn.execute("UPDATE notifications SET read = 1 WHERE id = ?1", params![id])
        .map_err(|e| format!("标记已读失败：{e}"))?;
    Ok(())
}

/// 全部已读。被挡下的不算：它们本来就没打扰过你，标成已读只是让数字对得上。
pub fn read_all(db: &Db) -> Result<(), String> {
    let day = day_of(now_ms());
    let conn = db.lock()?;
    conn.execute(
        "UPDATE notifications SET read = 1 WHERE day = ?1 AND held = 0",
        params![day],
    )
    .map_err(|e| format!("全部已读失败：{e}"))?;
    Ok(())
}

/// 静音到某个时刻。end 传 "18:00" 这种 HH:MM（今天的；已过就顺延到明天）。
pub fn mute(db: &Db, end: Option<&str>) -> Result<i64, String> {
    let now = now_ms();
    let at = match end.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        None => {
            // 默认静音到 18:00（DESIGN §21.6 的页脚文案）。
            today_at(now, 18, 0)
        }
        Some(s) => {
            let (h, m) = s
                .split_once(':')
                .ok_or_else(|| "时间写成 HH:MM".to_string())?;
            let h: i64 = h.trim().parse().map_err(|_| "时间写成 HH:MM".to_string())?;
            let m: i64 = m.trim().parse().map_err(|_| "时间写成 HH:MM".to_string())?;
            if !(0..24).contains(&h) || !(0..60).contains(&m) {
                return Err("时间写成 HH:MM".into());
            }
            let mut at = today_at(now, h, m);
            if at <= now {
                at += 86_400_000;
            }
            at
        }
    };
    db::setting_set(db, "notify.muted", &at.to_string())?;
    Ok(at)
}

pub fn unmute(db: &Db) -> Result<(), String> {
    db::setting_set(db, "notify.muted", "0")
}

/// 改静默时段（v0.73）。from == to 等于关掉静默；非法 HH:MM 拒绝，不写坏设置。
pub fn set_quiet(db: &Db, from: &str, to: &str) -> Result<State, String> {
    let f = hhmm(from.trim()).ok_or_else(|| "时间写成 HH:MM，比如 22:00".to_string())?;
    let t = hhmm(to.trim()).ok_or_else(|| "时间写成 HH:MM，比如 08:00".to_string())?;
    db::setting_set(db, "notify.quiet", &format!("{}-{}", fmt_hhmm(f), fmt_hhmm(t)))?;
    state(db)
}

fn today_at(now: i64, h: i64, m: i64) -> i64 {
    local_day_start(now) + h * 3_600_000 + m * 60_000
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> Db {
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        let db = crate::db::open_at(&dir, true).unwrap();
        // 既有用例不关心静默时段；关掉它，结果才不受跑测试的时刻影响。
        crate::db::setting_set(&db, "notify.quiet", "00:00-00:00").unwrap();
        db
    }

    /// 一个覆盖「此刻」的静默窗口（前后各一小时，跨零点也成立），返回 (from, to)。
    fn window_around_now(now: i64) -> (String, String) {
        let day = crate::agent::fmt_local(now);
        let hm = day.split(' ').nth(1).unwrap_or("00:00");
        let cur = hhmm(hm).unwrap();
        (fmt_hhmm((cur + 23 * 60) % (24 * 60)), fmt_hhmm((cur + 60) % (24 * 60)))
    }

    #[test]
    fn budget_is_three_then_held() {
        let db = tmp("helm_nt_budget");
        for i in 0..3 {
            let n = push(&db, None, None, &format!("第 {i} 次"), None, false).unwrap();
            assert!(!n.held, "前三次应该真的开口");
        }
        let n = push(&db, None, None, "第四次", None, false).unwrap();
        assert!(n.held, "第四次该进折叠区");
        assert!(n.why.unwrap().contains("3 次用完"));
        assert_eq!(state(&db).unwrap().used, 3);
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_nt_budget"));
    }

    #[test]
    fn rituals_do_not_spend_budget() {
        let db = tmp("helm_nt_ritual");
        for _ in 0..5 {
            let n = push(&db, None, Some("morning-brief"), "今天三件事", None, true).unwrap();
            assert!(!n.held, "固定日程不该被预算挡");
        }
        assert_eq!(state(&db).unwrap().used, 0, "固定日程不花预算");
        // 但它也不该无限刷屏：同一句话第二次来要进折叠区。
        let again = push(&db, None, None, "今天三件事", None, false).unwrap();
        assert!(again.held);
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_nt_ritual"));
    }

    #[test]
    fn focus_holds_everything_including_rituals_and_releases_after() {
        let db = tmp("helm_nt_focus");
        let until = now_ms() + 20 * 60_000;
        db::setting_set(
            &db,
            "focus.state",
            &serde_json::json!({ "running": true, "until": until }).to_string(),
        )
        .unwrap();
        let n = push(&db, None, None, "剪贴板堆了 23 条", None, false).unwrap();
        assert!(n.held);
        assert!(n.why.as_deref().unwrap().contains("专注中"), "{:?}", n.why);
        // v0.89：固定日程在专注里也按下——专注模式是减法，连晨间简报也不在 25 分钟里打断。
        let r = push(&db, None, Some("morning-brief"), "今天三件事", None, true).unwrap();
        assert!(r.held, "固定日程在专注里也要进折叠区");
        assert!(r.why.as_deref().unwrap().contains("专注中"), "{:?}", r.why);
        assert_eq!(state(&db).unwrap().used, 0, "被挡下的不花预算");
        // 暂停 / 放弃 / 跑完都会写回 running:false；之后固定日程照常开口、正常通知也能进来。
        db::setting_set(&db, "focus.state", &serde_json::json!({ "running": false, "until": 0 }).to_string()).unwrap();
        let r2 = push(&db, None, Some("morning-brief"), "今天三件事", None, true).unwrap();
        assert!(!r2.held && r2.why.is_none(), "专注结束固定日程要恢复开口");
        let n2 = push(&db, None, None, "剪贴板堆了 23 条", None, false).unwrap();
        assert!(!n2.held, "专注结束普通通知要能进来");
        assert_eq!(state(&db).unwrap().used, 1, "解除后普通通知才耗一次预算");
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_nt_focus"));
    }

    #[test]
    fn mute_holds_with_a_time_and_expires() {
        let db = tmp("helm_nt_mute");
        let at = mute(&db, Some("23:59")).unwrap();
        let n = push(&db, None, None, "开个会", None, false).unwrap();
        assert!(n.held);
        assert!(n.why.unwrap().contains("静音中"));
        assert!(state(&db).unwrap().muted_until.unwrap() >= at);
        unmute(&db).unwrap();
        assert!(state(&db).unwrap().muted_until.is_none());
        let ok = push(&db, None, None, "开个会", None, false).unwrap();
        assert!(!ok.held, "取消静音之后要能开口");
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_nt_mute"));
    }

    #[test]
    fn read_all_clears_the_badge() {
        let db = tmp("helm_nt_read");
        push(&db, None, None, "一", None, false).unwrap();
        push(&db, None, None, "二", None, false).unwrap();
        assert_eq!(state(&db).unwrap().unread, 2);
        read_all(&db).unwrap();
        assert_eq!(state(&db).unwrap().unread, 0, "全部已读之后徽标要归零");
        let all = list(&db).unwrap();
        assert!(all.iter().all(|n| n.read));
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_nt_read"));
    }

    #[test]
    fn push_event_records_event_id_and_keeps_gates() {
        let name = "helm_nt_event";
        let db = tmp(name);
        let a = push_event(&db, None, 41, Some("event-reminder"), "设计评审", Some("10:30 开始"), false).unwrap();
        assert_eq!(a.event_id, Some(41));
        assert_eq!(a.todo_id, None);
        assert_eq!(a.skill.as_deref(), Some("event-reminder"));
        assert!(!a.held, "第一条照常开口");
        assert_eq!(a.title, "设计评审");
        assert_eq!(a.body.as_deref(), Some("10:30 开始"));
        // 同标题再来一条 → 进折叠区但仍记着 event_id（不同日程同名也去重，这是既有的 dup_today 口径）。
        let b = push_event(&db, None, 42, Some("event-reminder"), "设计评审", None, false).unwrap();
        assert!(b.held);
        assert_eq!(b.event_id, Some(42));
        assert!(b.why.unwrap().contains("同一件事今天已经提过"));
        // 预算 3 次：再两条新标题，第三条起进折叠区。
        let b2 = push_event(&db, None, 43, Some("event-reminder"), "周会", None, false).unwrap();
        assert!(!b2.held, "第二条不同标题照常开口");
        let b3 = push_event(&db, None, 44, Some("event-reminder"), "复盘", None, false).unwrap();
        assert!(!b3.held, "第三条用掉最后一次预算");
        let c = push_event(&db, None, 45, Some("event-reminder"), "第四条", None, false).unwrap();
        assert!(c.held && c.why.unwrap().contains("3 次用完"));
        assert_eq!(c.event_id, Some(45), "被挡下的仍记着日程 id");
        // 待办提醒与普通通知的 event_id 仍为空。
        let t = push_todo(&db, None, 7, Some("todo-reminder"), "交设计稿", None, false).unwrap();
        assert_eq!((t.event_id, t.todo_id), (None, Some(7)));
        let n = push(&db, None, None, "普通一句", None, false).unwrap();
        assert_eq!((n.event_id, n.todo_id), (None, None));
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(name));
    }

    #[test]
    fn day_rolls_over() {
        // 跨零点预算归零：按日期串判断，不用时间戳比大小（那样会错一天）。
        let a = day_of(now_ms());
        let b = day_of(now_ms() + 86_400_000);
        assert_ne!(a, b);
        assert_eq!(a.len(), 10);
    }

    #[test]
    fn quiet_window_math_handles_overnight_and_equal_means_off() {
        // 纯函数：不依赖现在几点。
        let f = hhmm("22:00").unwrap();
        let t = hhmm("08:00").unwrap();
        let at = |h: i64, m: i64| -> i64 {
            // 用今天的本地零点 + 时分，避免依赖时区换算的细节。
            local_day_start(now_ms()) + h * 3_600_000 + m * 60_000
        };
        assert!(in_quiet(at(22, 0), f, t));
        assert!(in_quiet(at(23, 30), f, t));
        assert!(in_quiet(at(0, 0), f, t));
        assert!(in_quiet(at(7, 59), f, t));
        assert!(!in_quiet(at(8, 0), f, t));
        assert!(!in_quiet(at(12, 0), f, t));
        assert!(!in_quiet(at(21, 59), f, t));
        // 同日窗口（比如午休 12:00–13:30）也成立。
        let (a, b) = (hhmm("12:00").unwrap(), hhmm("13:30").unwrap());
        assert!(in_quiet(at(12, 30), a, b));
        assert!(!in_quiet(at(13, 30), a, b));
        assert!(!in_quiet(at(11, 59), a, b));
        // from == to 当作关掉。
        assert!(!in_quiet(at(22, 0), f, f));
        // 默认与非法输入的解析口径。
        assert_eq!(hhmm("24:00"), None);
        assert_eq!(hhmm("8:60"), None);
        assert_eq!(hhmm("08:05"), Some(485));
        assert_eq!(fmt_hhmm(485), "08:05");
    }

    #[test]
    fn quiet_holds_non_rituals_with_human_why_and_defaults_to_22_08() {
        let name = "helm_nt_quiet";
        // 另开一个库验「没设过 notify.quiet → 默认 22:00–08:00」；
        // tmp() 会为了其它用例把它关掉，所以这里用原始打开的库。
        let fresh_dir = std::env::temp_dir().join("helm_nt_quiet_default");
        let _ = std::fs::remove_dir_all(&fresh_dir);
        let fresh = crate::db::open_at(&fresh_dir, true).unwrap();
        let st = state_with_default_window(&fresh);
        assert_eq!((st.0.as_str(), st.1.as_str()), ("22:00", "08:00"));
        // 默认口径下此刻（深夜）应在静默中，或（白天）不在——只断言 state 与纯函数同口径，不依赖时刻。
        let s_now = state(&fresh).unwrap();
        assert_eq!(s_now.quiet, quiet_until(&fresh, now_ms()).is_some());
        drop(fresh);
        let _ = std::fs::remove_dir_all(&fresh_dir);
        let db = tmp(name);
        let st = state_with_default_window(&db);
        assert_eq!((st.0.as_str(), st.1.as_str()), ("00:00", "00:00"));
        // 设一个覆盖此刻的窗口 → 非固定日程被挡下，why 是「静默中 · HH:MM 后再说」，不耗预算。
        let now = now_ms();
        let (from, to) = window_around_now(now);
        set_quiet(&db, &from, &to).unwrap();
        let n = push(&db, None, None, "夜里想到的事", None, false).unwrap();
        assert!(n.held, "静默时段里的普通通知该进折叠区");
        let why = n.why.clone().unwrap_or_default();
        assert!(why.starts_with("静默中 · ") && why.ends_with(" 后再说"), "why={why}");
        assert_eq!(state(&db).unwrap().used, 0, "被静默挡下不耗预算");
        assert!(state(&db).unwrap().quiet, "state.quiet 应告诉前端现在静默中");
        // 固定日程在静默时段也照常开口，不耗预算。
        let r = push(&db, None, Some("morning-brief"), "今天三件事", None, true).unwrap();
        assert!(!r.held, "固定日程不受静默时段影响");
        assert_eq!(state(&db).unwrap().used, 0);
        // 静默时用户手动静音：静音（notify.muted）优先于静默时段，why 说静音。
        mute(&db, Some("23:59")).unwrap();
        let m = push(&db, None, None, "再一条", None, false).unwrap();
        assert!(m.held && m.why.unwrap().contains("静音中"));
        unmute(&db).unwrap();
        // 关掉静默（from == to）→ 回到正常。
        set_quiet(&db, "00:00", "00:00").unwrap();
        let ok = push(&db, None, None, "白天开口", None, false).unwrap();
        assert!(!ok.held, "关掉静默后普通通知该正常开口");
        assert!(!state(&db).unwrap().quiet);
        // 非法时间拒写。
        assert!(set_quiet(&db, "25:00", "08:00").unwrap_err().contains("HH:MM"));
        assert_eq!((state(&db).unwrap().quiet_from.as_str(), state(&db).unwrap().quiet_to.as_str()), ("00:00", "00:00"));
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(name));
    }

    /// 读「没设过 notify.quiet」的默认窗口名字（不写设置）。
    fn state_with_default_window(db: &Db) -> (String, String) {
        let (_, _, f, t) = quiet_window(db);
        (f, t)
    }

    #[test]
    fn held_history_keeps_seven_days_and_purges_older() {
        let name = "helm_nt_history";
        let db = tmp(name);
        let now = now_ms();
        let day = day_of(now);
        let day_ms = 86_400_000_i64;
        // 昨天的正常通知（应被今天列表排除）、8 天前与 6 天前的被挡下各一条、今天一条被挡下的。
        {
            let conn = db.lock().unwrap();
            let ins = |title: &str, held: i64, read: i64, created: i64, day: &str| {
                conn.execute(
                    "INSERT INTO notifications (skill, title, body, ritual, held, why, read, created_at, day) VALUES (NULL, ?1, NULL, 0, ?2, ?3, ?4, ?5, ?6)",
                    params![title, held, if held == 1 { Some("静默中 · 08:00 后再说") } else { None }, read, created, day],
                )
                .unwrap();
            };
            ins("昨天的正常", 0, 1, now - day_ms, &day_of(now - day_ms));
            ins("八天前被挡", 1, 0, now - 8 * day_ms, &day_of(now - 8 * day_ms));
            ins("六天前被挡", 1, 0, now - 6 * day_ms, &day_of(now - 6 * day_ms));
            ins("今天的被挡", 1, 0, now - 1000, &day);
        }
        push(&db, None, None, "今天的正常一", None, false).unwrap();
        push(&db, None, None, "今天的正常二", None, false).unwrap();
        let got = list(&db).unwrap();
        let titles: Vec<&str> = got.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, vec!["今天的正常一", "今天的正常二", "今天的被挡", "六天前被挡"], "今天的正常按发生顺序 + 7 天内被挡的新→旧：{titles:?}");
        assert!(!titles.contains(&"昨天的正常"), "昨天响过的正常通知不再占位");
        assert!(!titles.contains(&"八天前被挡"), "超过 7 天的被挡要清掉");
        // 每条被挡的都有 why（历史记录也一样）。
        for n in got.iter().filter(|n| n.held) {
            assert!(n.why.as_deref().unwrap_or("").contains("静默中"), "{:?}", n.why);
        }
        // 未读只数今天正常的。
        assert_eq!(state(&db).unwrap().unread, 2);
        // 清理：只清 8 天前那条被挡；今天的被挡与正常的都留着。
        assert_eq!(purge_old(&db, now), 1, "只应清掉 8 天前那 1 条被挡");
        let after = list(&db).unwrap();
        assert_eq!(after.len(), 4);
        assert_eq!(purge_old(&db, now), 0, "再清一次没有可清的");
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(name));
    }
}
