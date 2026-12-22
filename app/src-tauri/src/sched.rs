//! 到点了就开口：晨间简报与日终复盘（AGENT §8 / §15，ARCHITECTURE §19）。
//!
//! 这里**只做两件固定日程**，不做完整的技能引擎：
//! 08:30 与 18:30 各起一轮真的 Agent 任务，目标是那两句写死的话。
//! 为什么复用 agent::start 而不另写一条「生成简报」的路径——
//! 因为简报本来就是一次 Agent 执行（读待办、读日历、说一句话），
//! 走同一条链，抽屉里看到的东西与用户手打目标时一模一样。
//!
//! 刻意收窄的三处：
//! 1. **只按本地时间到点触发，不补跑**。关机一整天再开机不做「昨晚的复盘」——
//!    迟到的日终没有意义，反而在早上多一次打扰。
//! 2. **同一天同一日程只跑一次**，用 settings 里 `sched.last.<key>` 记日期。
//!    进程重启、手动改时间都不会重复。
//! 3. **没有 Key 就不起跑**，只留一条提示。模型没配好时起跑只会得到一条失败的任务，
//!    而失败的任务会占着「今天做过」的位置，比不跑更吵。

use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::db::{self, now_ms, Db};
use crate::{agent, model};

/// 每隔多久看一眼表。60 秒足够——用户不会在意 08:30:00 还是 08:30:40。
const TICK: Duration = Duration::from_secs(60);

/// 一条固定日程。到点、且今天没跑过，就起跑。
struct Ritual {
    key: &'static str,
    /// 分钟数（自 00:00 起算），比 "08:30" 少一层解析。
    at: i64,
    goal: &'static str,
    trigger: &'static str,
    /// 按哪个技能跑。日程是触发源，技能是被触发的东西（ARCHITECTURE §16.7 末条）。
    /// None = 自由任务，只给目标那句话。
    skill: Option<&'static str>,
}

const RITUALS: &[Ritual] = &[
    Ritual {
        key: "morning",
        at: 8 * 60 + 30,
        goal: "做今天的晨间简报：今天几件事、下一件是哪个、有没有冲突或要提前准备的东西",
        trigger: "schedule.morning",
        skill: Some("morning-brief"),
    },
    Ritual {
        key: "evening",
        at: 18 * 60 + 30,
        goal: "做今天的日终复盘：完成了多少、还有什么没做、明天该先做哪件",
        trigger: "schedule.evening",
        skill: Some("day-review"),
    },
];

/// 到点时间可改（DESIGN §21「08:30 可改」）。存的是「自 00:00 起的分钟数」，
/// 与 RITUALS 里的写法同一口径，改一次只影响下一次判定。
/// 没设过就用默认值——默认值写在这里而不是前端，否则两边各有一份迟早对不上。
fn at_of(db: &Db, r: &Ritual) -> i64 {
    db::setting_get(db, &format!("sched.at.{}", r.key))
        .ok()
        .flatten()
        .and_then(|v| v.trim().parse::<i64>().ok())
        .map(|m| m.clamp(0, 1439))
        .unwrap_or(r.at)
}

/// settings 表里的开关，键名与前端 lib/prefs.ts 的 TRIGGERS 一致（pref.v1.triggers.morning）。
fn enabled(db: &Db, key: &str) -> bool {
    let raw = db::setting_get(db, "pref.v1").ok().flatten();
    let v: serde_json::Value = raw
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(serde_json::Value::Null);
    v.get("triggers")
        .and_then(|t| t.get(key))
        .and_then(|b| b.as_bool())
        .unwrap_or(true)
}

/// 今天（本地）的日期串。用它做「今天跑过没有」的键——跨天自然失效，不用清理。
fn today_key(ms: i64) -> String {
    let local = ms + crate::events::local_offset_ms();
    let days = local.div_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// 本地时间的「今天第几分钟」。
fn minute_of_day(ms: i64) -> i64 {
    let local = ms + crate::events::local_offset_ms();
    local.rem_euclid(86_400_000) / 60_000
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

/// 起一轮。已经在跑别的任务时**不打断**，只把这次的日期记上——
/// 用户的活优先，日程明天还有。
fn fire(app: &AppHandle, db: &Db, r: &Ritual) {
    let ag = app.state::<crate::agent::Agent>();
    let goal = r.goal;
    let trigger = r.trigger;
    match agent::start_in(app, db, &ag, goal, trigger, r.skill) {
        Ok(out) => {
            // 起了就是起了，排上了也算排上了——日程是「到点必须发生」的那种东西，
            // 所以不要求它一定是立刻跑起来的那一个。
            match out.task {
                Some(t) => eprintln!("[helm] 日程 {} 起跑 → 任务 {}", r.key, t.id),
                None => eprintln!("[helm] 日程 {} 排到第 {} 位", r.key, out.position),
            }
            mark(db, r.key, now_ms());
        }
        Err(e) => {
            // 「上一个任务还在跑」不是错误，是这个时刻本来就轮不到日程。
            // 别的错误（数据库）才值得留痕，但也不该让监听线程退出。
            eprintln!("[helm] 日程 {} 没起跑：{e}", r.key);
            if !e.contains("还在跑") {
                mark(db, r.key, now_ms());
            }
        }
    }
}

/// 记「今天跑过了」。存的是日期串，跨天自然失效。
fn mark(db: &Db, key: &str, now: i64) {
    let _ = db::setting_set(db, &format!("sched.last.{key}"), &today_key(now));
}

fn fired_today(db: &Db, key: &str, now: i64) -> bool {
    let last = db::setting_get(db, &format!("sched.last.{key}"))
        .ok()
        .flatten();
    last.as_deref() == Some(today_key(now).as_str())
}

/// 看一眼表，该跑就跑。抽出来单测用（不依赖 app，只依赖 db + 一个 fire 回调）。
fn due(db: &Db, now: i64) -> Option<&'static Ritual> {
    let m = minute_of_day(now);
    for r in RITUALS {
        if !enabled(db, r.key) || fired_today(db, r.key, now) {
            continue;
        }
        // 迟到 3 小时以内仍算「这个时段」。早上十点半开机，晨间简报还有意义；
        // 下午三点才补一句「今天 3 件事」，不如等日终。
        let at = at_of(db, r);
        if m >= at && m < at + 180 {
            return Some(r);
        }
    }
    None
}

// ---------------------------------------------------------------- 事件触发（AGENT §8 / §15）
//
// 固定日程（晨间/日终）之外还有三条被动触发，它们不按钟点，而是看「世界变了没有」：
// 日历里快到点了 / 剪贴板堆起来了 / 人离开很久了。起跑都走同一条 agent::start_in，
// 和手敲一句话进来的任务长得一样——抽屉里看到的东西没有任何区别。

/// 会前多久开始准备（分钟）。与内置技能 pre-meeting 的 when 同口径。
const MEETING_LEAD_MIN: i64 = 15;
/// 剪贴板未固定的堆到多少条就该问一句。
const CLIP_PILE: i64 = 20;
/// 多久没输入算「长时间空闲」（分钟）。与前端 TRIGGERS.idle 的文案同口径。
const IDLE_MIN: i64 = 40;
/// 空闲触发只在这个时段开口（自 00:00 起算的分钟）。半夜没人想被问「要不要收尾」。
const IDLE_FROM_MIN: i64 = 8 * 60;
const IDLE_TO_MIN: i64 = 22 * 60;

/// 会前：最近一场非全天日程在 (now, now+15min] 开始，且这场还没为它起过。
fn meeting_due(db: &Db, now: i64) -> Option<crate::events::Event> {
    if !enabled(db, "meeting") {
        return None;
    }
    let lead = MEETING_LEAD_MIN * 60_000;
    let evs = crate::events::list(db, now, now + lead).ok()?;
    let last = db::setting_get(db, "sched.meeting.last")
        .ok()
        .flatten()
        .unwrap_or_default();
    evs.into_iter()
        .filter(|e| !e.all_day && e.start_at > now && e.start_at <= now + lead)
        .min_by_key(|e| e.start_at)
        .filter(|e| format!("{}:{}", e.id, e.start_at) != last)
}

fn mark_meeting(db: &Db, e: &crate::events::Event) {
    let _ = db::setting_set(db, "sched.meeting.last", &format!("{}:{}", e.id, e.start_at));
}

/// 剪贴板里未固定的条数。
fn clip_pile(db: &Db) -> i64 {
    db.lock()
        .ok()
        .and_then(|c| {
            c.query_row("SELECT COUNT(*) FROM clips WHERE pinned = 0", [], |r| r.get(0))
                .ok()
        })
        .unwrap_or(0)
}

/// 剪贴板堆积：未固定条数到阈值、且今天还没提过。返回条数。
fn clip_due(db: &Db, now: i64) -> Option<i64> {
    if !enabled(db, "clip") || fired_today(db, "clip", now) {
        return None;
    }
    let n = clip_pile(db);
    if n >= CLIP_PILE { Some(n) } else { None }
}

/// 长时间空闲：离开超过 IDLE_MIN 分钟、在白天时段、且这一次离开还没问过。返回 last_active。
fn idle_due(db: &Db, now: i64) -> Option<i64> {
    if !enabled(db, "idle") {
        return None;
    }
    let m = minute_of_day(now);
    if !(IDLE_FROM_MIN..=IDLE_TO_MIN).contains(&m) {
        return None;
    }
    let active = crate::away::last_active(db);
    if active <= 0 || now - active < IDLE_MIN * 60_000 {
        return None;
    }
    let done = db::setting_get(db, "sched.last.idle")
        .ok()
        .flatten()
        .and_then(|s| s.trim().parse::<i64>().ok());
    if done == Some(active) {
        return None;
    }
    Some(active)
}

fn idle_done(db: &Db, active: i64) {
    let _ = db::setting_set(db, "sched.last.idle", &active.to_string());
}

/// 起一条事件触发的任务。返回是否真的起了（排上队也算）。
fn start_event(
    app: &AppHandle,
    db: &Db,
    key: &str,
    goal: &str,
    trigger: &str,
    skill: Option<&str>,
) -> bool {
    let ag = app.state::<crate::agent::Agent>();
    match agent::start_in(app, db, &ag, goal, trigger, skill) {
        Ok(out) => {
            match out.task {
                Some(t) => eprintln!("[helm] 触发 {} 起跑 → 任务 {}", key, t.id),
                None => eprintln!("[helm] 触发 {} 排到第 {} 位", key, out.position),
            }
            true
        }
        Err(e) => {
            eprintln!("[helm] 触发 {} 没起跑：{e}", key);
            false
        }
    }
}

/// 抽屉里那几行要显示真实的下次时间，所以除了「跑没跑」还要能问「下次几点」。
#[derive(serde::Serialize)]
pub struct Info {
    pub key: String,
    /// "08:30"
    pub at: String,
    pub enabled: bool,
    /// 今天跑过了
    pub fired_today: bool,
    /// 下一次到点的时间戳（毫秒）
    pub next_at: i64,
    /// 下一次是不是今天
    pub today: bool,
}

pub fn info(db: &Db) -> Result<Vec<Info>, String> {
    let now = now_ms();
    let m = minute_of_day(now);
    let today_start = now - (m * 60_000) - ((now + crate::events::local_offset_ms()).rem_euclid(60_000));
    let mut out = Vec::new();
    for r in RITUALS {
        let at = at_of(db, r);
        let fired = fired_today(db, r.key, now);
        let today = !fired && m < at;
        out.push(Info {
            key: r.key.to_string(),
            at: format!("{:02}:{:02}", at / 60, at % 60),
            enabled: enabled(db, r.key),
            fired_today: fired,
            next_at: if today {
                today_start + at * 60_000
            } else {
                today_start + 86_400_000 + at * 60_000
            },
            today,
        });
    }
    Ok(out)
}

/// 改到点时间。只认 RITUALS 里的键——多出来的键没有线程会去读，写进去只是垃圾。
pub fn set_at(db: &Db, key: &str, at: &str) -> Result<(), String> {
    let r = RITUALS
        .iter()
        .find(|r| r.key == key)
        .ok_or_else(|| format!("没有叫「{key}」的日程"))?;
    let (h, m) = at
        .split_once(':')
        .ok_or_else(|| format!("时间要写成 HH:MM，收到「{at}」"))?;
    let h: i64 = h.trim().parse().map_err(|_| format!("小时不是数字：「{h}」"))?;
    let m: i64 = m.trim().parse().map_err(|_| format!("分钟不是数字：「{m}」"))?;
    if !(0..24).contains(&h) || !(0..60).contains(&m) {
        return Err(format!("{h:02}:{m:02} 不是一天里的时间"));
    }
    db::setting_set(db, &format!("sched.at.{}", r.key), &(h * 60 + m).to_string())
}

// ---------------------------------------------------------------- 提醒（reminder.create）

/// 重复规则 → 下一次的时间戳。认三种写法：daily/weekly/monthly（或中文每天/每周/每月），
/// 也认 RRULE 子集里含 FREQ=DAILY/WEEKLY/MONTHLY 的串。认不出来就 None（当一次性处理）。
pub(crate) fn next_repeat(at: i64, rule: &str) -> Option<i64> {
    let r = rule.trim().to_lowercase();
    if r.is_empty() {
        return None;
    }
    if r == "daily" || r == "每天" || r.contains("freq=daily") {
        return Some(at + 86_400_000);
    }
    if r == "weekly" || r == "每周" || r.contains("freq=weekly") {
        return Some(at + 7 * 86_400_000);
    }
    if r == "monthly" || r == "每月" || r.contains("freq=monthly") {
        let off = crate::events::local_offset_ms();
        let local = at + off;
        let (y, m, d) = civil_from_days(local.div_euclid(86_400_000));
        let rest = local.rem_euclid(86_400_000);
        let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
        let dim = days_in_month(ny, nm);
        let nd = d.min(dim);
        let days = crate::events::days_from_civil(ny, nm, nd);
        return Some(days * 86_400_000 + rest - off);
    }
    None
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 29 } else { 28 }
        }
        _ => 30,
    }
}

/// 到点的提醒变成通知。**不受模型 Key 限制**——用户自己设的提醒不该等模型配好。
/// 被静音/专注/预算挡下也照样写一条 held 通知（五道闸在 notify::push 里）。
/// 返回响了几条，方便单测。
pub(crate) fn fire_reminders(db: &Db, now: i64) -> usize {
    let Ok(items) = db::reminder_due(db, now) else {
        return 0;
    };
    let mut n = 0;
    for r in items {
        let _ = crate::notify::push(db, r.task_id, Some("reminder"), &r.title, r.note.as_deref(), false);
        match r.repeat_rule.as_deref().and_then(|rule| next_repeat(r.at, rule)) {
            Some(next) => {
                let _ = db::reminder_reschedule(db, r.id, next);
            }
            None => {
                let _ = db::reminder_mark_fired(db, r.id, now);
            }
        }
        n += 1;
    }
    n
}

/// 待办到点（v0.45）：`todos.remind_at` 到点、还没完成、这一次还没提醒过的，落一条通知。
///
/// 与固定日程提醒同一口径：**不受模型 Key 限制**；静音 / 专注 / 今天 3 次用完时照样落表，
/// 只是进折叠区带 why（闸门全在 notify::push_todo 里，这里不重复判断）。
/// 每一条不论落成正常还是被挡下都记 `remind_fired_at`——同一时刻只开口一次，
/// 被挡下的那条一直都在抽屉里，不会因为下一分钟重试而刷屏。
pub(crate) fn fire_todo_reminders(db: &Db, now: i64) -> usize {
    let Ok(items) = db::todo_reminders_due(db, now) else {
        return 0;
    };
    let mut n = 0;
    for t in items {
        let Some(at) = t.remind_at else { continue };
        let body = match t.note.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => match t.due_at {
                Some(d) => format!("截止 {}", agent::fmt_local(d)),
                None => "到点提醒 · 还没完成".to_string(),
            },
        };
        match crate::notify::push_todo(db, None, t.id, Some("todo-reminder"), &t.title, Some(&body), false) {
            Ok(_) => {
                let _ = db::todo_mark_reminded(db, t.id, at);
                n += 1;
            }
            Err(e) => eprintln!("[helm] 待办提醒落表失败（id={}）：{e}", t.id),
        }
    }
    n
}

/// 日程到点（v0.64）：`events.remind_at` 到点、还没结束、这一时刻还没提醒过的，落一条通知。
///
/// 与待办提醒同一口径：**不受模型 Key 限制**；静音 / 专注 / 今天 3 次用完时照样落表，
/// 只是进折叠区带 why（闸门全在 notify::push_event 里）。提醒时刻存 `remind_at - start_at` 换算好的
/// 提前量，文案写「N 分钟后开始」或「已经开始」；响过记 `remind_fired_at`，同一时刻只开口一次。
pub(crate) fn fire_event_reminders(db: &Db, now: i64) -> usize {
    let Ok(items) = crate::events::reminders_due(db, now) else {
        return 0;
    };
    let mut n = 0;
    for ev in items {
        let Some(at) = ev.remind_at else { continue };
        let head = crate::agent::fmt_local(ev.start_at);
        let span = if ev.all_day { "全天".to_string() } else { format!("{head} – {}", crate::agent::fmt_local(ev.end_at).split(' ').nth(1).unwrap_or("")) };
        let lead_min = (ev.start_at - at) / 60_000;
        let body = match ev.note.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => s.to_string(),
            _ if ev.start_at > now && lead_min > 0 => format!("{}后开始 · {}", lead_text(lead_min), span),
            _ if ev.start_at > now => format!("马上开始 · {}", span),
            _ => format!("已经开始 · {}", span),
        };
        match crate::notify::push_event(db, None, ev.id, Some("event-reminder"), &ev.title, Some(&body), false) {
            Ok(_) => {
                let _ = crate::events::mark_reminded(db, ev.id, at);
                n += 1;
            }
            Err(e) => eprintln!("[helm] 日程提醒落表失败（id={}）：{e}", ev.id),
        }
    }
    n
}

/// 提前量的人话：不足 1 小时按分钟，满小时按「N 小时」，整天按「N 天」。往里取整（提前 25 小时说「提前 1 天」）。
fn lead_text(minutes: i64) -> String {
    if minutes >= 1440 {
        let d = minutes / 1440;
        let h = (minutes % 1440) / 60;
        if h > 0 { format!("{d} 天 {h} 小时") } else { format!("{d} 天") }
    } else if minutes >= 60 {
        let h = minutes / 60;
        let m = minutes % 60;
        if m > 0 { format!("{h} 小时 {m} 分钟") } else { format!("{h} 小时") }
    } else {
        format!("{minutes} 分钟")
    }
}

/// 每分钟顺手做的清理：回收站里超过 7 天的条目 + 超过 7 天的被挡通知（v0.73）。
/// 返回值仍是回收站清掉的条数（既有测试据此断言），通知清理不改变它。
pub(crate) fn housekeeping(db: &Db) -> usize {
    crate::notify::purge_old(db, now_ms());
    crate::files::purge_expired(db).unwrap_or(0)
}

/// 每分钟跑一遍事件触发的判断（会前 / 剪贴板堆积 / 空闲）。
///
/// 刻意放在「有没有 Key」之前判断：没 Key 时起跑会失败，所以只在有 Key 时才真起。
/// 已经在跑别的任务时不打断也不丢事件——下一分钟再看，条件还在就还会命中。
/// 抽出来单独成函数，方便单测（不依赖 app，只依赖 db + 一个 start 回调）。
pub(crate) fn check_events(db: &Db, now: i64, mut start: impl FnMut(&str, &str, &str, Option<&str>) -> bool) -> usize {
    let mut fired = 0;
    // 1) 会前 15 分钟：最近一场非全天日程。
    if let Some(ev) = meeting_due(db, now) {
        let when = crate::agent::fmt_local(ev.start_at);
        let goal = format!(
            "准备一下「{}」：{} 开始，把上一个会没写完的东西收起来，把相关笔记和待办摆好，列 3 个待确认的点",
            ev.title, when
        );
        if start("meeting", &goal, "schedule.meeting", Some("pre-meeting")) {
            mark_meeting(db, &ev);
            fired += 1;
        }
    }
    // 2) 剪贴板堆积：未固定的条数到阈值。
    if let Some(n) = clip_due(db, now) {
        let goal = format!(
            "剪贴板已经堆了 {n} 条没固定的记录了，看看有没有值得整理成笔记的，提一句建议（别自作主张清掉）"
        );
        if start("clip", &goal, "schedule.clip", None) {
            mark(db, "clip", now);
            fired += 1;
        }
    }
    // 3) 长时间空闲：离开超过 40 分钟且还在白天。
    if let Some(active) = idle_due(db, now) {
        let mins = (now - active) / 60_000;
        let goal = format!(
            "已经 {mins} 分钟没有操作了，问一句要不要把手头的事情收个尾，或把接下来要做的整理一下"
        );
        if start("idle", &goal, "schedule.idle", None) {
            idle_done(db, active);
            fired += 1;
        }
    }
    fired
}

/// 后台线程。应用启动时调一次，进程退出时随之结束（daemon 线程）。
pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(TICK);
        let state = app.state::<crate::AppState>();
        let db = &state.db;
        // 提醒先跑：用户设的提醒与有没有模型 Key 无关。
        let now = now_ms();
        // 回收站里超过 7 天的条目由这里定时清（不依赖下次进回收站才清）。
        let _ = housekeeping(db);
        let fired = fire_reminders(db, now);
        let fired_todo = fire_todo_reminders(db, now);
        let fired_event = fire_event_reminders(db, now);
        if fired + fired_todo + fired_event > 0 {
            // 通知面板打开着也靠这声 ping 重新拉一次未读与列表（App.vue onChange("agent")）。
            agent::ping(&app, 0);
        }
        // 没有 Key 时干脆不检查：模型没配好，跑起来只会留一堆失败任务。
        if !model::has_key() {
            continue;
        }
        if let Some(r) = due(db, now) {
            fire(&app, db, r);
        }
        // 事件触发排在固定日程之后：同一分钟里先跑日程，再看会不会前/堆积/空闲。
        // 已经在跑任务时 agent::start_in 会排队或返回「还在跑」，这里只把结果计入。
        check_events(db, now, |key, goal, trigger, skill| {
            start_event(&app, db, key, goal, trigger, skill)
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    /// 本地时间某天某点的毫秒数。测试里不写死时区，用 local_offset_ms 反推。
    fn at(y: i64, mo: i64, d: i64, h: i64, mi: i64) -> i64 {
        let days = days_from_civil(y, mo, d);
        days * 86_400_000 + h * 3_600_000 + mi * 60_000 - crate::events::local_offset_ms()
    }

    fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
        let y = if m <= 2 { y - 1 } else { y };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let mp = if m > 2 { m - 3 } else { m + 9 };
        let doy = (153 * mp + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    fn tmp() -> Db {
        // 并行跑测试时 pid+毫秒会撞车（同一毫秒起两个用例），撞了就「database is locked」。
        // 加一个进程内自增序号，路径唯一。
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "helm-sched-{}-{}-{}",
            std::process::id(),
            now_ms(),
            n
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let d = db::open_at(&dir, true).unwrap();
        // v0.73 起默认 22:00–08:00 静默；点提醒的既有用例不关心它，关掉以免受跑测试时刻影响。
        db::setting_set(&d, "notify.quiet", "00:00-00:00").unwrap();
        d
    }

    #[test]
    fn nothing_due_before_eight_thirty() {
        let db = tmp();
        assert!(due(&db, at(2026, 12, 14, 8, 29)).is_none());
    }

    #[test]
    fn morning_fires_at_the_minute_and_not_twice() {
        let db = tmp();
        let r = due(&db, at(2026, 12, 14, 8, 30)).expect("8:30 应该到点");
        assert_eq!(r.key, "morning");
        mark(&db, r.key, at(2026, 12, 14, 8, 30));
        assert!(due(&db, at(2026, 12, 14, 8, 31)).is_none(), "同一天不该第二次");
        // 第二天同一时刻又要跑
        assert!(due(&db, at(2026, 12, 15, 8, 30)).is_some());
    }

    #[test]
    fn late_start_still_counts_within_three_hours() {
        let db = tmp();
        assert!(due(&db, at(2026, 12, 14, 11, 20)).is_some(), "迟到 2h50 还该补");
        assert!(due(&db, at(2026, 12, 14, 11, 40)).is_none(), "迟到 3h10 就不补了");
    }

    #[test]
    fn evening_is_independent_of_morning() {
        let db = tmp();
        mark(&db, "morning", at(2026, 12, 14, 8, 30));
        let r = due(&db, at(2026, 12, 14, 18, 30)).expect("日终不受晨间影响");
        assert_eq!(r.key, "evening");
    }

    #[test]
    fn disabled_trigger_is_skipped() {
        let db = tmp();
        db::setting_set(&db, "pref.v1", r#"{"triggers":{"morning":false}}"#).unwrap();
        assert!(due(&db, at(2026, 12, 14, 8, 30)).is_none());
        // 只有 morning 被关，evening 仍要跑
        assert!(due(&db, at(2026, 12, 14, 18, 30)).is_some());
    }

    #[test]
    fn housekeeping_purges_expired_trash_entries() {
        let db = tmp();
        let now = now_ms();
        let old = now - crate::files::TRASH_TTL_MS - 60_000;
        {
            let conn = db.lock().unwrap();
            conn.execute(
                "INSERT INTO trash (original_path, stored_name, kind, size, created_at) VALUES (?1, ?2, 'file', 3, ?3)",
                rusqlite::params!["C:/tmp/old.txt", "old-stored.txt", old],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO trash (original_path, stored_name, kind, size, created_at) VALUES (?1, ?2, 'file', 3, ?3)",
                rusqlite::params!["C:/tmp/fresh.txt", "fresh-stored.txt", now],
            )
            .unwrap();
        }
        assert_eq!(housekeeping(&db), 1, "只应清掉过期的 1 条");
        let left: i64 = db
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM trash", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 1, "7 天内的条目不能被清掉");
    }

    // ---------------------------------------------------------- 事件触发（v0.35）

    #[test]
    fn meeting_fires_fifteen_minutes_before_and_only_once() {
        let db = tmp();
        let now = at(2026, 12, 14, 9, 0);
        let ev = crate::events::create(&db, "设计评审", now + 10 * 60_000, now + 40 * 60_000, false, "work", None).unwrap();
        let hit = meeting_due(&db, now).expect("10 分钟后开会应该命中");
        assert_eq!(hit.id, ev.id);
        // 太早：还没进 15 分钟窗口
        assert!(meeting_due(&db, now - 10 * 60_000).is_none(), "20 分钟前不该触发");
        // 已经开始了：不再触发
        assert!(meeting_due(&db, now + 11 * 60_000).is_none(), "会已经开了");
        // 全天事件不算
        crate::events::create(&db, "厂休", now + 5 * 60_000, now + 24 * 60 * 60_000, true, "life", None).unwrap();
        assert!(meeting_due(&db, now - 5 * 60_000).is_none(), "全天事件不触发会前准备");
        // 记下这场之后不再重复
        mark_meeting(&db, &hit);
        assert!(meeting_due(&db, now + 60_000).is_none(), "同一场只准备一次");
        // 关了开关也不触发
        db::setting_set(&db, "pref.v1", r#"{"triggers":{"meeting":false}}"#).unwrap();
        assert!(meeting_due(&db, now - 60_000).is_none(), "关掉就不触发");
    }

    #[test]
    fn clip_pile_fires_at_twenty_unpinned_once_a_day() {
        let db = tmp();
        let now = at(2026, 12, 14, 11, 0);
        let seq = std::cell::Cell::new(0i64);
        let add = |n: i64, pinned: bool| {
            let conn = db.lock().unwrap();
            for _ in 0..n {
                let i = seq.get();
                seq.set(i + 1);
                conn.execute(
                    "INSERT INTO clips (kind, content, hash, pinned, created_at) VALUES ('text', ?1, ?2, ?3, ?4)",
                    rusqlite::params![format!("c{i}"), format!("h{i}"), pinned as i64, now],
                )
                .unwrap();
            }
        };
        add(19, false);
        assert!(clip_due(&db, now).is_none(), "19 条还没到阈值");
        add(1, false);
        assert_eq!(clip_due(&db, now), Some(20));
        // 固定的不算
        add(5, true);
        assert_eq!(clip_due(&db, now), Some(20));
        // 今天提过一次就不提
        mark(&db, "clip", now);
        assert!(clip_due(&db, now + 60_000).is_none());
        // 第二天又堆到阈值会再提（因为 fired_today 是日期键）
        assert!(clip_due(&db, now + 86_400_000).is_some());
        // 关掉开关不触发
        db::setting_set(&db, "pref.v1", r#"{"triggers":{"clip":false}}"#).unwrap();
        assert!(clip_due(&db, now + 2 * 86_400_000).is_none());
    }

    #[test]
    fn idle_fires_after_forty_minutes_only_in_daytime_and_once_per_absence() {
        let db = tmp();
        let now = at(2026, 12, 14, 14, 0);
        let active = now - 45 * 60_000;
        crate::away::touch(&db, active).unwrap();
        assert_eq!(idle_due(&db, now), Some(active), "45 分钟没动应该是空闲");
        // 35 分钟不算
        crate::away::touch(&db, now - 35 * 60_000).unwrap();
        // touch 有 30 秒节流：直接写 setting 把 last_active 改到 35 分钟前
        db::setting_set(&db, "away.last_active", &(now - 35 * 60_000).to_string()).unwrap();
        assert!(idle_due(&db, now).is_none(), "35 分钟还没到 40 分钟");
        // 恢复成 45 分钟前
        db::setting_set(&db, "away.last_active", &active.to_string()).unwrap();
        // 记下这一次离开之后不再问
        idle_done(&db, active);
        assert!(idle_due(&db, now + 60_000).is_none(), "同一次离开只问一次");
        // 新的离开（last_active 变了）又会命中
        db::setting_set(&db, "away.last_active", &(now + 120_000 - 45 * 60_000).to_string()).unwrap();
        assert!(idle_due(&db, now + 120_000).is_some(), "换了一次离开要重新问");
        // 半夜不打扰
        let night = at(2026, 12, 14, 23, 30);
        db::setting_set(&db, "away.last_active", &(night - 60 * 60_000).to_string()).unwrap();
        assert!(idle_due(&db, night).is_none(), "晚上十点后不问");
        // 关掉开关不触发
        db::setting_set(&db, "pref.v1", r#"{"triggers":{"idle":false}}"#).unwrap();
        assert!(idle_due(&db, now + 5 * 60_000).is_none());
    }

    #[test]
    fn check_events_runs_all_three_and_records_each_once() {
        let db = tmp();
        let now = at(2026, 12, 14, 10, 0);
        crate::events::create(&db, "周会", now + 8 * 60_000, now + 40 * 60_000, false, "work", None).unwrap();
        db::setting_set(&db, "away.last_active", &(now - 50 * 60_000).to_string()).unwrap();
        {
            let conn = db.lock().unwrap();
            for i in 0..20 {
                conn.execute(
                    "INSERT INTO clips (kind, content, hash, pinned, created_at) VALUES ('text', ?1, ?2, 0, ?3)",
                    rusqlite::params![format!("c{i}"), format!("h{i}"), now],
                )
                .unwrap();
            }
        }
        let mut started: Vec<(String, String, Option<String>)> = Vec::new();
        let n = check_events(&db, now, |key, goal, trigger, skill| {
            started.push((key.to_string(), trigger.to_string(), skill.map(str::to_string)));
            let _ = goal;
            true
        });
        assert_eq!(n, 3, "会前 / 堆积 / 空闲 三条都应该起跑");
        assert!(started.iter().any(|s| s.0 == "meeting" && s.2.as_deref() == Some("pre-meeting")));
        // 第二次跑：三条都记过了，不再重复
        let n2 = check_events(&db, now + 60_000, |_, _, _, _| true);
        assert_eq!(n2, 0, "同一天同一事件只起一次");
        // 起跑失败时不记账，下一分钟条件还在会再试
        let db2 = tmp();
        crate::events::create(&db2, "碰头", now + 5 * 60_000, now + 30 * 60_000, false, "work", None).unwrap();
        let n3 = check_events(&db2, now, |_, _, _, _| false);
        assert_eq!(n3, 0);
        assert!(meeting_due(&db2, now).is_some(), "失败不记账，条件还在");
    }

    #[test]
    fn event_reminders_become_notifications() {
        let db = tmp();
        let now = now_ms();
        let mk = |title: &str, start: i64, end: i64, note: Option<&str>, remind: Option<i64>| {
            crate::events::create_with_remind(&db, title, start, end, false, "work", note, remind).unwrap()
        };
        // 1) 提前 20 分钟提醒，没备注 → 正文说「20 分钟后开始 · HH:MM–HH:MM」，带 event_id 与 skill。
        let a = mk("日程提醒A", now + 20 * 60_000, now + 50 * 60_000, None, Some(now - 1_000));
        assert_eq!(fire_event_reminders(&db, now), 1);
        let list = crate::notify::list(&db).unwrap();
        let hit = list.iter().find(|n| n.title == "日程提醒A").expect("到点的日程应该落成通知");
        assert_eq!(hit.skill.as_deref(), Some("event-reminder"));
        assert_eq!(hit.event_id, Some(a.id));
        assert_eq!(hit.todo_id, None);
        assert!(!hit.held);
        let body = hit.body.clone().unwrap_or_default();
        assert!(body.contains("20 分钟后开始"), "提前量按开始时间算（现在到开始还有约 20 分钟）：{body}");
        assert!(body.contains("–"), "正文带起止时间：{body}");
        // 再扫不重复响。
        assert_eq!(fire_event_reminders(&db, now + 60_000), 0);
        // 2) 有备注用备注正文；未到点的不响。
        let _b = mk("日程提醒B", now + 3 * 60_000, now + 40 * 60_000, Some("带上打印版"), Some(now - 1_000));
        let _c = mk("未来的日程C", now + 3_600_000, now + 7_200_000, None, Some(now + 2_000_000));
        assert_eq!(fire_event_reminders(&db, now), 1, "只有 B 到点");
        let list = crate::notify::list(&db).unwrap();
        assert_eq!(list.iter().find(|n| n.title == "日程提醒B").unwrap().body.as_deref(), Some("带上打印版"));
        assert!(list.iter().all(|n| n.title != "未来的日程C"));
        // 3) 已经开始但还没结束：正文「已经开始」；已结束的不再响。
        let d = mk("进行中的日程D", now - 10 * 60_000, now + 20 * 60_000, None, Some(now - 30 * 60_000));
        assert_eq!(fire_event_reminders(&db, now), 1, "D 已经开始");
        let list = crate::notify::list(&db).unwrap();
        let hd = list.iter().find(|n| n.title == "进行中的日程D").unwrap();
        assert_eq!(hd.event_id, Some(d.id));
        assert!(hd.body.clone().unwrap_or_default().contains("已经开始"), "{:?}", hd.body);
        let _e = mk("已结束的日程E", now - 7_200_000, now - 3_600_000, None, Some(now - 7_200_000));
        assert_eq!(fire_event_reminders(&db, now), 0, "E 已结束不再响");
        // 4) 清掉提醒后不再响。
        let f = mk("清了提醒的F", now + 3 * 3_600_000, now + 4 * 3_600_000, None, Some(now + 3 * 3_600_000 - 900_000));
        crate::events::update_with_remind(&db, f.id, None, None, None, None, None, None, Some(None)).unwrap();
        assert_eq!(fire_event_reminders(&db, now + 3 * 3_600_000 - 900_000), 0);
    }

    #[test]
    fn event_reminder_is_held_when_budget_runs_out() {
        let db = tmp();
        let now = now_ms();
        let mk = |title: &str| crate::events::create_with_remind(&db, title, now + 3_600_000, now + 7_200_000, false, "work", None, Some(now - 100)).unwrap();
        let a = mk("预算一");
        mk("预算二");
        mk("预算三");
        let d = mk("预算四");
        assert_eq!(fire_event_reminders(&db, now), 4);
        let list = crate::notify::list(&db).unwrap();
        let h1 = list.iter().find(|n| n.title == "预算一").unwrap();
        assert!(!h1.held);
        let h4 = list.iter().find(|n| n.title == "预算四").unwrap();
        assert!(h4.held, "超过今天的 3 次预算进折叠区");
        assert!(h4.why.clone().unwrap_or_default().contains("3 次用完"));
        assert_eq!(h4.event_id, Some(d.id));
        // 被挡下也算响过，不重复刷屏。
        assert_eq!(fire_event_reminders(&db, now + 60_000), 0);
        let _ = a;
    }

    #[test]
    fn todo_reminders_become_notifications() {
        let db = tmp();
        let now = now_ms();
        let make = |title: &str, remind: Option<i64>, note: Option<&str>, due: Option<i64>| {
            let t = db::todo_create(&db, title, due, None).unwrap();
            db::todo_update(&db, t.id, None, note, None, Some(remind), None, None).unwrap()
        };
        // 1) 到点响一次：进今天列表、是普通通知不是被挡下、带着 todo_id 与备注正文。
        let a = make("吃药提醒测试A", Some(now - 1_000), Some("饭后吃两粒"), None);
        assert_eq!(fire_todo_reminders(&db, now), 1);
        let list = crate::notify::list(&db).unwrap();
        let hit = list.iter().find(|n| n.title == "吃药提醒测试A").expect("到点的待办应该落成通知");
        assert_eq!(hit.skill.as_deref(), Some("todo-reminder"));
        assert_eq!(hit.todo_id, Some(a.id));
        assert!(!hit.held);
        assert_eq!(hit.body.as_deref(), Some("饭后吃两粒"));
        // 再扫一遍不响第二次。
        assert_eq!(fire_todo_reminders(&db, now + 60_000), 0, "同一时刻只响一次");
        assert_eq!(crate::notify::list(&db).unwrap().len(), 1);

        // 2) 没有备注时正文退到截止时间；没截止就说到点提醒。
        let due = crate::agent::fmt_local(now + 5 * 3_600_000);
        let _b = make("交周报测试B", Some(now - 500), None, Some(now + 5 * 3_600_000));
        // 先把提醒设为未来 → 不响；到点才响。
        let c = make("未来的事测试C", Some(now + 3_600_000), None, None);
        assert_eq!(fire_todo_reminders(&db, now), 1, "只有 B 到点");
        let list = crate::notify::list(&db).unwrap();
        let hb = list.iter().find(|n| n.title == "交周报测试B").expect("B 应该响");
        assert_eq!(hb.body.as_deref(), Some(format!("截止 {due}").as_str()));
        assert!(list.iter().all(|n| n.title != "未来的事测试C"), "没到点不该响");
        assert_eq!(fire_todo_reminders(&db, now + 3_600_000), 1, "C 到点才响");
        let list = crate::notify::list(&db).unwrap();
        let hc = list.iter().find(|n| n.title == "未来的事测试C").expect("C 到点应该响");
        assert_eq!(hc.body.as_deref(), Some("到点提醒 · 还没完成"));
        assert_eq!(hc.todo_id, Some(c.id));

        // 3) 做完了不响，清除提醒也不响。
        let d = make("做完就不响测试D", Some(now - 1), None, None);
        db::todo_toggle(&db, d.id, Some(true)).unwrap();
        let e = make("清除提醒后不响测试E", Some(now - 1), None, None);
        db::todo_update(&db, e.id, None, None, None, Some(None), None, None).unwrap();
        assert_eq!(fire_todo_reminders(&db, now), 0, "已完成与已清除的不该响");

        // 4) 预算：上面已经正常用了 3 次（A/B/C）。新的一天由独立库来测，这里验证第 4 条被挡下、
        //    但照样落表带 why，且 todo 被记成已提醒不再重试。
        let f = make("第四条测试F", Some(now - 1), None, None);
        assert_eq!(fire_todo_reminders(&db, now), 1, "被挡下也算落表一条");
        let list = crate::notify::list(&db).unwrap();
        let hf = list.iter().find(|n| n.title == "第四条测试F").expect("被挡下的也要落表");
        assert!(hf.held, "预算用完应该进折叠区");
        assert_eq!(hf.todo_id, Some(f.id));
        assert!(hf.why.as_deref().unwrap_or("").contains("3 次用完"), "why 要说明是预算挡下的：{:?}", hf.why);
        assert_eq!(fire_todo_reminders(&db, now + 60_000), 0, "被挡下也不重复刷屏");
        // 每天 3 次：A、B、C 三次正常；D/E 没到闸门；F 被挡。
        assert_eq!(crate::notify::state(&db).unwrap().used, 3);
    }

    #[test]
    fn todo_reminder_is_held_when_muted_or_focusing() {
        let db = tmp();
        let now = now_ms();
        // 静音：到点的待办落成 held，why 说静音，不耗预算。
        db::setting_set(&db, "notify.muted", &(now + 3_600_000).to_string()).unwrap();
        let t = db::todo_create(&db, "静音里的提醒测试", None, None).unwrap();
        db::todo_update(&db, t.id, None, None, None, Some(Some(now - 1)), None, None).unwrap();
        assert_eq!(fire_todo_reminders(&db, now), 1);
        let list = crate::notify::list(&db).unwrap();
        let n = list.iter().find(|n| n.title == "静音里的提醒测试").unwrap();
        assert!(n.held);
        assert!(n.why.as_deref().unwrap_or("").contains("静音中"), "why={:?}", n.why);
        assert_eq!(crate::notify::state(&db).unwrap().used, 0, "被挡下不耗预算");
        // 解除静音，进专注：同样被挡下，why 说专注。
        db::setting_set(&db, "notify.muted", "0").unwrap();
        db::setting_set(
            &db,
            "focus.state",
            &format!("{{\"running\":true,\"until\":{}}}", now + 1_800_000),
        )
        .unwrap();
        let t2 = db::todo_create(&db, "专注里的提醒测试", None, None).unwrap();
        db::todo_update(&db, t2.id, None, None, None, Some(Some(now - 1)), None, None).unwrap();
        assert_eq!(fire_todo_reminders(&db, now), 1);
        let list = crate::notify::list(&db).unwrap();
        let n2 = list.iter().find(|n| n.title == "专注里的提醒测试").unwrap();
        assert!(n2.held);
        assert!(n2.why.as_deref().unwrap_or("").contains("专注中"), "why={:?}", n2.why);
        assert_eq!(crate::notify::state(&db).unwrap().used, 0);
    }
}
