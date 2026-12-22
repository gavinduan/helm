//! 走开与回来（ARCHITECTURE §24）。
//!
//! 回来块要的三组数字（做完 / 要你 / 挡下）全部从已有的两张表里数出来，
//! 不新建表、不调工具、不占打扰预算——它是用户自己拉下来的账本。
//!
//! 两个游标存在 settings 里（这张表本来就只有 key/value 两列）：
//! - `away.last_active`：最后一次键鼠交互，前端节流上报（30 秒内的变化不落库）；
//! - `away.seen_at`：回来块的游标，只在「好，继续」「全部标已读」两处写。
//!
//! 用墙钟时间戳而不是 `Instant`：休眠八小时后 `Instant` 差值是 8 小时，
//! 但中间那段时间用户确实不在——两者在这里恰好一致，而墙钟还能跨进程重启。

use serde::Serialize;

use crate::db::{self, Db};

/// 离开不足这个时长不弹回来块：切一下窗口、去接杯水回来，不该被交代一遍。
pub const MIN_AWAY_MS: i64 = 5 * 60_000;

/// 「1 天以上」的截断点（§24.2：since 取 max(last_active, now-24h)）。
const MAX_AWAY_MS: i64 = 86_400_000;

const K_ACTIVE: &str = "away.last_active";
const K_SEEN: &str = "away.seen_at";

/// 回来块里的一条。三组共用同一个形状——它们在界面上是同一种行，
/// 只是「要你」那组多一个按钮。
#[derive(Debug, Serialize, Clone)]
pub struct AwayItem {
    /// 这是什么东西被碰了（工具名；挡下的是 notify）。界面左侧那个 mono 小字。
    pub tool: String,
    /// 一句话说清发生了什么。默认就是任务标题。
    pub text: String,
    /// 「要你」那组的按钮文案（「处理」「回答」），其余为空。
    pub label: String,
    /// 右侧的元信息：时间、任务的一句补充。
    pub meta: String,
    /// 为什么被挡下（只有第三组有）。
    pub why: Option<String>,
    /// 来源：任务 id 或通知 id。点开时用它定位。
    pub id: i64,
}

#[derive(Debug, Serialize, Clone)]
pub struct AwayReport {
    /// 走开的起点（毫秒）。时长由前端用 now - since 算，后端不替它取整。
    pub since: i64,
    pub now: i64,
    pub done: Vec<AwayItem>,
    pub need: Vec<AwayItem>,
    pub held: Vec<AwayItem>,
}

// ---------------------------------------------------------------- 游标

fn read_ms(db: &Db, key: &str) -> i64 {
    db::setting_get(db, key)
        .ok()
        .flatten()
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(0)
}

/// 最后一次键鼠交互。
pub fn last_active(db: &Db) -> i64 {
    read_ms(db, K_ACTIVE)
}

pub fn seen_at(db: &Db) -> i64 {
    read_ms(db, K_SEEN)
}

/// 上报一次「人还在」。节流在 SQL 之前：30 秒内的抖动不落库，
/// 否则鼠标一动就是一次写（§24.1 的验收：10 分钟连续操作 < 40 次写）。
pub fn touch(db: &Db, at: i64) -> Result<i64, String> {
    if at <= 0 {
        return Ok(last_active(db));
    }
    let prev = last_active(db);
    if at > prev && at - prev < 30_000 {
        return Ok(prev);
    }
    db::setting_set(db, K_ACTIVE, &at.to_string())?;
    Ok(at)
}

/// 走开的起点与时长。返回 None 表示「不算走开过」。
///
/// `window_visible` 是「应用在后台但窗口可见」时用的：那种情况人可能在看别的
/// 窗口、也可能只是走神，所以仍然按 5 分钟阈值；最小化/隐藏才是「明显不在」，
/// 不看阈值——用户把窗口收起来，就是在说他不用了。
pub fn away_span(last_active: i64, now: i64, window_visible: bool) -> Option<(i64, i64)> {
    if last_active <= 0 {
        return None;
    }
    // 系统时间被回拨：差值取不到正数，宁可不弹也不要显示负几小时。
    let gap = now - last_active;
    if gap <= 0 {
        return None;
    }
    if window_visible && gap < MIN_AWAY_MS {
        return None;
    }
    let since = last_active.max(now - MAX_AWAY_MS);
    Some((since, since.max(0)))
}

/// 时长文案：「8 小时」「2 小时 15 分」「40 分钟」「1 天以上」。
///
/// 后端只给一句给界面直接显示的话：三处（卡片头、抽屉头、时间线）要是各写一遍
/// 取整规则，最后一定三处不一致。
pub fn span_text(since: i64, now: i64) -> String {
    let ms = now - since;
    if ms < 0 {
        return "未知时长".into();
    }
    if ms >= MAX_AWAY_MS {
        return "1 天以上".into();
    }
    // v0.74：走开时长是给人看的整数，不是秒表（AGENT §20.8 / §20.10）。
    // 不足 1 小时：精确到分钟（至少 1 分钟，不出现「0 分钟」）；
    // 满 1 小时：每 5 分钟一档向下取，零头抹掉——休眠 8 小时被系统晚叫醒几分钟（8 小时 3 分），
    // 显示的是「8 小时」；2 小时 15 分仍是「2 小时 15 分」。与 DESIGN §26 / 原型一致的文法。
    let raw = ms / 60_000;
    let mins = if raw < 60 {
        raw.max(1)
    } else {
        // 每 5 分钟一档：整小时与 5 的倍数不受影响（60 与 15 都是 5 的倍数）。
        raw / 5 * 5
    };
    let h = mins / 60;
    let m = mins % 60;
    if h == 0 {
        return format!("{} 分钟", mins);
    }
    if m == 0 {
        return format!("{h} 小时");
    }
    format!("{h} 小时 {m} 分")
}

// ---------------------------------------------------------------- 收集

/// 三组数字一次查出来（§24.2）。
///
/// `since` 由调用方算好（`max(last_active, now-24h)`）：把「区间」这件事交给
/// 一个地方决定，界面上那句时长和这里的区间就永远对得上。
pub fn collect(db: &Db, since: i64, now: i64) -> Result<AwayReport, String> {
    let conn = db.lock()?;

    // 1) 做完：区间内落到终态、且不是失败。失败有自己的牌（§20.2），
    //    混进「做完了」会把这本账的信用一次性花光。
    let mut done: Vec<AwayItem> = Vec::new();
    {
        let mut st = conn
            .prepare(
                "SELECT id, goal, updated_at, COALESCE(
                    (SELECT tool FROM agent_events WHERE task_id = agent_tasks.id
                      AND kind = 'tool' AND tool IS NOT NULL ORDER BY id DESC LIMIT 1),
                    'agent')
                 FROM agent_tasks
                 WHERE status IN ('done','handoff') AND updated_at > ?1 AND updated_at <= ?2
                   AND parent_id IS NULL
                 ORDER BY updated_at DESC LIMIT 40",
            )
            .map_err(|e| format!("查做完的任务失败：{e}"))?;
        let rows = st
            .query_map(rusqlite::params![since, now], |r| {
                let id: i64 = r.get(0)?;
                let goal: String = r.get(1)?;
                let at: i64 = r.get(2)?;
                let tool: String = r.get(3)?;
                Ok(AwayItem {
                    tool,
                    text: clip(&goal, 40),
                    label: String::new(),
                    meta: clock(at),
                    why: None,
                    id,
                })
            })
            .map_err(|e| format!("查做完的任务失败：{e}"))?;
        for row in rows {
            done.push(row.map_err(|e| format!("读做完的任务失败：{e}"))?);
        }
    }

    // 2) 要你：此刻仍停在等待里的。**刻意不带时间条件**——昨天挂着的审批
    //    今天回来也该在第一行，那正是最该被看见的一条。
    let mut need: Vec<AwayItem> = Vec::new();
    {
        let mut st = conn
            .prepare(
                "SELECT id, goal, waiting_kind, updated_at,
                        COALESCE((SELECT tool FROM agent_events WHERE task_id = agent_tasks.id
                                   AND kind = 'approval' ORDER BY id DESC LIMIT 1), 'agent'),
                        COALESCE((SELECT summary FROM agent_events WHERE task_id = agent_tasks.id
                                   AND kind = 'approval' ORDER BY id DESC LIMIT 1), '')
                 FROM agent_tasks WHERE status = 'waiting' AND parent_id IS NULL
                 ORDER BY updated_at ASC LIMIT 40",
            )
            .map_err(|e| format!("查等你的任务失败：{e}"))?;
        let rows = st
            .query_map([], |r| {
                let id: i64 = r.get(0)?;
                let goal: String = r.get(1)?;
                let kind: Option<String> = r.get(2)?;
                let at: i64 = r.get(3)?;
                let tool: String = r.get(4)?;
                let summary: String = r.get(5)?;
                let ask = kind.as_deref() == Some("ask");
                Ok(AwayItem {
                    tool,
                    text: if summary.is_empty() { clip(&goal, 40) } else { clip(&summary, 40) },
                    label: if ask { "答一句".into() } else { "看一眼".into() },
                    meta: clock(at),
                    why: None,
                    id,
                })
            })
            .map_err(|e| format!("查等你的任务失败：{e}"))?;
        for row in rows {
            need.push(row.map_err(|e| format!("读等你的任务失败：{e}"))?);
        }
    }

    // 3) 挡下：被静音/专注/重复/预算挡在折叠区里的那几条，只算还没读的——
    //    读过就是看过了，再看一遍不叫交代。
    let mut held: Vec<AwayItem> = Vec::new();
    {
        let mut st = conn
            .prepare(
                "SELECT id, title, why, created_at, COALESCE(skill, 'notify')
                 FROM notifications
                 WHERE held = 1 AND read = 0 AND created_at > ?1 AND created_at <= ?2
                 ORDER BY created_at ASC LIMIT 40",
            )
            .map_err(|e| format!("查挡下的通知失败：{e}"))?;
        let rows = st
            .query_map(rusqlite::params![since, now], |r| {
                let id: i64 = r.get(0)?;
                let title: String = r.get(1)?;
                let why: Option<String> = r.get(2)?;
                let at: i64 = r.get(3)?;
                let tool: String = r.get(4)?;
                Ok(AwayItem {
                    tool,
                    text: clip(&title, 40),
                    label: String::new(),
                    meta: clock(at),
                    why,
                    id,
                })
            })
            .map_err(|e| format!("查挡下的通知失败：{e}"))?;
        for row in rows {
            held.push(row.map_err(|e| format!("读挡下的通知失败：{e}"))?);
        }
    }

    Ok(AwayReport {
        since,
        now,
        done,
        need,
        held,
    })
}

/// 回来块的游标：写 seen_at，并把这一段里被挡下的那几条标成已读。
///
/// 只动这两样。`mark_held` 之所以在这里而不是在 `notify::read_all` 里：
/// 那个函数只管「今天的、露过面的」，而被挡下的本来就该由回来块一起清掉。
pub fn dismiss(db: &Db, now: i64, mark_held: bool) -> Result<(), String> {
    db::setting_set(db, K_SEEN, &now.to_string())?;
    if mark_held {
        let since = last_active(db).max(now - MAX_AWAY_MS);
        db.lock()?
            .execute(
                "UPDATE notifications SET read = 1 WHERE held = 1 AND read = 0 AND created_at > ?1",
                rusqlite::params![since],
            )
            .map_err(|e| format!("标已读失败：{e}"))?;
    }
    Ok(())
}

/// 回来这件事本身记一笔（§24.4）。kind 是 Continue / MarkAllRead。
///
/// task_id 写 0：这一笔不属于任何一次任务，它是「一段时间」的脚印。
/// 将来有了全局时间线，它自然就出现在那里。
pub fn note_dismissed(db: &Db, kind: &str, seen: usize) -> Result<(), String> {
    let what = match kind {
        "MarkAllRead" => "全部标已读",
        "AutoHide" => "自己收起了",
        _ => "好，继续",
    };
    crate::agent::add_event(
        db,
        0,
        "away.dismissed",
        None,
        &format!("回来这一趟 · 看了 {seen} 件 · {what}"),
        None,
    )
}

fn clip(s: &str, max: usize) -> String {
    let t = s.trim().replace('\n', " ");
    let mut out = String::new();
    for (i, ch) in t.chars().enumerate() {
        if i >= max {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

/// 在抽屉里点开一条「挡下」的通知（TOOLS §22.3）：看 ≠ 处理，只投一条记忆候选。
///
/// 一条被挡下的通知说明「这个时点它想说话但时点不对」，这本身就是关于用户
/// 作息的证据。置信度 0.55（推断级），source 记 notify.held；同一句话第二次
/// 命中会自动转正（memory::remember 的 hits 规则）。不标记通知已读、不动任务。
pub fn held_seen(db: &Db, id: i64) -> Result<crate::memory::Memory, String> {
    let (title, why): (String, Option<String>) = {
        let conn = db.lock()?;
        conn.query_row(
            "SELECT title, why FROM notifications WHERE id = ?1 AND held = 1",
            rusqlite::params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| format!("没有 id={id} 的被挡下通知"))?
    };
    let text = match why.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(w) => format!("「{}」被挡下：{}", title.trim(), w),
        None => format!("「{}」被挡下过 · 这个时点它不该开口", title.trim()),
    };
    crate::memory::remember(db, &text, "routine", "notify.held", 0.55)
}

fn clock(ms: i64) -> String {
    let t = crate::agent::fmt_local(ms);
    t.split(' ').nth(1).unwrap_or("--:--").to_string()
}

/// 「回来」这一件事的全貌：给前端一次取全。
///
/// `report` 为 None 表示这次不算走开过（不足 5 分钟、或者从没有过 last_active）。
/// 界面拿到 None 就什么都不显示——把「要不要弹」这个判断留在后端，
/// 前端只负责画，两边就不会出现「界面决定弹、后端没有数据」的错位。
#[derive(Debug, Serialize)]
pub struct AwayState {
    pub report: Option<AwayReport>,
    pub span: String,
    pub since_at: String,
    pub last_active: i64,
    pub seen_at: i64,
}

pub fn state(db: &Db, window_visible: bool, now: i64) -> Result<AwayState, String> {
    let last = last_active(db);
    let seen = seen_at(db);
    let report = match away_span(last, now, window_visible) {
        Some((since, _)) => {
            // 已经交代过的这一段不再弹：seen_at 落在 since 之后，说明用户
            // 已经看过这一趟的账了（点过「好，继续」或「全部标已读」）。
            if seen >= since && seen > 0 {
                None
            } else {
                Some(collect(db, since, now)?)
            }
        }
        None => None,
    };
    Ok(AwayState {
        span: report.as_ref().map(|r| span_text(r.since, now)).unwrap_or_default(),
        since_at: report
            .as_ref()
            .map(|r| crate::agent::fmt_local(r.since))
            .unwrap_or_default(),
        report,
        last_active: last,
        seen_at: seen,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> Db {
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        let db = crate::db::open_at(&dir, true).unwrap();
        // v0.73 起默认 22:00–08:00 静默；回来块用例不测静默，关掉以免受跑测试时刻影响。
        crate::db::setting_set(&db, "notify.quiet", "00:00-00:00").unwrap();
        db
    }

    #[test]
    fn span_needs_five_minutes_when_visible() {
        let now = 1_700_000_000_000;
        // 4 分钟：不弹。
        assert!(away_span(now - 4 * 60_000, now, true).is_none());
        // 6 分钟：弹，since 就是 last_active。
        let (since, _) = away_span(now - 6 * 60_000, now, true).unwrap();
        assert_eq!(since, now - 6 * 60_000);
        // 最小化回来：1 分钟也算走开过。
        assert!(away_span(now - 60_000, now, false).is_some());
    }

    #[test]
    fn span_is_clamped_to_one_day_and_survives_clock_backwards() {
        let now = 1_700_000_000_000;
        let (since, _) = away_span(now - 48 * 3_600_000, now, false).unwrap();
        assert_eq!(since, now - 86_400_000, "超过一天要截断");
        // 系统时间被回拨：宁可不弹，也不要显示负数。
        assert!(away_span(now + 3_600_000, now, false).is_none());
        assert_eq!(span_text(now + 3_600_000, now), "未知时长");
    }

    #[test]
    fn span_text_reads_like_a_person() {
        let now = 1_700_000_000_000;
        assert_eq!(span_text(now - 40 * 60_000, now), "40 分钟");
        assert_eq!(span_text(now - 8 * 3_600_000, now), "8 小时");
        assert_eq!(span_text(now - (2 * 3_600_000 + 15 * 60_000), now), "2 小时 15 分");
        assert_eq!(span_text(now - 30 * 3_600_000, now), "1 天以上");
        // v0.74：满 1 小时每 5 分钟一档向下取，零头抹掉（AGENT §20.8 / §20.10）。
        // 休眠 8 小时被系统晚叫醒 3 分钟 → 仍是「8 小时」，不是「8 小时 3 分」。
        assert_eq!(span_text(now - (8 * 3_600_000 + 3 * 60_000), now), "8 小时");
        assert_eq!(span_text(now - (8 * 3_600_000 + 4 * 60_000 + 59_000), now), "8 小时");
        assert_eq!(span_text(now - (8 * 3_600_000 + 7 * 60_000), now), "8 小时 5 分");
        assert_eq!(span_text(now - (2 * 3_600_000 + 15 * 60_000 + 45_000), now), "2 小时 15 分");
        assert_eq!(span_text(now - (2 * 3_600_000 + 19 * 60_000), now), "2 小时 15 分");
        assert_eq!(span_text(now - (1 * 3_600_000 + 59 * 60_000), now), "1 小时 55 分");
        // 不足 1 小时精确到分钟，零头不进文案；再短也至少「1 分钟」，不出现「0 分钟」。
        assert_eq!(span_text(now - 40 * 60_000 - 20_000, now), "40 分钟");
        assert_eq!(span_text(now - 59 * 60_000 - 59_000, now), "59 分钟");
        assert_eq!(span_text(now - 5_000, now), "1 分钟");
        assert_eq!(span_text(now - 5 * 60_000, now), "5 分钟");
    }

    #[test]
    fn touch_is_throttled() {
        let db = tmp("helm_away_touch");
        let t0 = 1_700_000_000_000;
        assert_eq!(touch(&db, t0).unwrap(), t0);
        // 10 秒后再报：不落库，返回上一次。
        assert_eq!(touch(&db, t0 + 10_000).unwrap(), t0);
        assert_eq!(last_active(&db), t0);
        // 40 秒后再报：落库。
        assert_eq!(touch(&db, t0 + 40_000).unwrap(), t0 + 40_000);
        assert_eq!(last_active(&db), t0 + 40_000);
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_away_touch"));
    }

    #[test]
    fn collect_counts_three_groups() {
        let db = tmp("helm_away_collect");
        // 留 5 秒余量：后面 create/set_status 落库的真实时间比 here 的 now 晚几毫秒，
        // 区间是 (since, now]，不留余量会把刚做完的那条挡在外面（跑快了反而挂）。
        let now = crate::db::now_ms() + 5_000;
        let since = now - 3_600_000;

        let done = crate::agent::create(&db, "把这周的项目进度整理成一份周报", "manual", None).unwrap();
        crate::agent::set_status(&db, done.id, "done", None).unwrap();
        let failed = crate::agent::create(&db, "注定失败的一条", "manual", None).unwrap();
        crate::agent::set_status(&db, failed.id, "failed", None).unwrap();
        // 把两条的时间都挪到区间内：create 用的是真实 now，这里只验计数逻辑。
        crate::agent::set_status(&db, done.id, "done", None).unwrap();
        let wait = crate::agent::create(&db, "等你点头的一条", "manual", None).unwrap();
        crate::agent::set_status(&db, wait.id, "waiting", Some(("approval", "c1"))).unwrap();

        crate::notify::push(&db, None, None, "站会提醒", None, true).unwrap();
        // 手工造一条被挡下的：push 只有在预算用完/静音时才会 held。
        {
            let conn = db.lock().unwrap();
            conn.execute(
                "INSERT INTO notifications (title, body, ritual, held, why, read, created_at, day)
                 VALUES ('站会提醒', NULL, 0, 1, '专注中 · 12:25 后再问', 0, ?1, ?2)",
                rusqlite::params![now - 60_000, crate::notify::day_of(now)],
            )
            .unwrap();
        }

        let r = collect(&db, since, now).unwrap();
        // 「要你」不带时间条件：create 的时间可能落在 since 之前也照样要算。
        assert_eq!(r.need.len(), 1, "等着的这条必须出现");
        assert!(r.done.iter().any(|i| i.text.contains("周报")), "做完的要在列表里");
        assert!(
            !r.done.iter().any(|i| i.text.contains("注定失败")),
            "失败的进自己的牌，不进做完"
        );
        assert_eq!(r.held.len(), 1, "被挡下的要算进来");
        assert!(r.held[0].why.as_deref().unwrap_or("").contains("专注"));
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_away_collect"));
    }
}
