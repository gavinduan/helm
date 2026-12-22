//! 日历：本地事件表。
//!
//! 只存自己要记的那几件事，不接系统日历——首屏这一格回答的是
//! 「这周还剩什么」，不是「我的 Outlook 里有什么」。
//! 分类只有三档（工作 / 个人 / 提醒），对应原型图例的三个颜色；
//! 分类不是标签系统，多一档就要多一种颜色，而颜色多了就分不出来。

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::db::{now_ms, Db};

#[derive(Debug, Serialize, Deserialize)]
pub struct Event {
    pub id: i64,
    pub title: String,
    pub start_at: i64,
    pub end_at: i64,
    pub all_day: bool,
    pub category: String,
    pub note: Option<String>,
    /// 提前提醒的时刻（v0.64）。None = 不提醒。界面上按「提前 N 分钟」算出后写进来。
    pub remind_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

const COLS: &str = "id, title, start_at, end_at, all_day, category, note, remind_at, created_at, updated_at";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Event> {
    Ok(Event {
        id: r.get(0)?,
        title: r.get(1)?,
        start_at: r.get(2)?,
        end_at: r.get(3)?,
        all_day: r.get::<_, i64>(4)? != 0,
        category: r.get(5)?,
        note: r.get(6)?,
        remind_at: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
    })
}

/// 只认三档分类；传了别的一律当工作，免得一条手滑写入的颜色查不到。
fn clean_category(c: &str) -> String {
    match c {
        "personal" | "reminder" => c.to_string(),
        _ => "work".to_string(),
    }
}

/// 取 [from, to) 区间内的事件，按开始时间排。
pub fn list(db: &Db, from: i64, to: i64) -> Result<Vec<Event>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {COLS} FROM events WHERE start_at < ?2 AND end_at > ?1 ORDER BY start_at ASC"
        ))
        .map_err(|e| format!("准备查询失败：{e}"))?;
    let rows = stmt
        .query_map(params![from, to], row)
        .map_err(|e| format!("查询事件失败：{e}"))?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| format!("读事件失败：{e}"))?);
    }
    Ok(out)
}

pub fn week(db: &Db, base: i64) -> Result<Vec<Event>, String> {
    let (from, to) = week_range(base);
    list(db, from, to)
}

/// 本周范围：周一 00:00 到下周一 00:00（本地时区）。
/// 放在 Rust 里而不是前端，是为了让「本周」这个概念只有一处定义。
pub fn week_range(base: i64) -> (i64, i64) {
    let d = local_day_start(base);
    let dow = weekday_mon0(d);
    let from = d - (dow as i64) * 86_400_000;
    (from, from + 7 * 86_400_000)
}

/// 把一个时间戳抹到当天 00:00（本地时区）。
pub(crate) fn local_day_start(ms: i64) -> i64 {
    let offset = local_offset_ms();
    let local = ms + offset;
    local - local.rem_euclid(86_400_000) - offset
}

/// 本地时区相对 UTC 的偏移，单位毫秒。含夏令时。
///
/// 不引 chrono：只用一次，而且只需要「此刻」的偏移——
/// 拿系统时钟的本地墙钟时间减去 UTC 时间就是它，比查时区表短得多。
pub(crate) fn local_offset_ms() -> i64 {
    static OFFSET: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *OFFSET.get_or_init(|| {
        #[cfg(windows)]
        {
            use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
            type SYSTEMTIME = windows::Win32::Foundation::SYSTEMTIME;
            let ms_of = |t: &SYSTEMTIME| {
                let days = days_from_civil(t.wYear as i64, t.wMonth as i64, t.wDay as i64);
                days * 86_400_000
                    + (t.wHour as i64) * 3_600_000
                    + (t.wMinute as i64) * 60_000
                    + (t.wSecond as i64) * 1000
                    + (t.wMilliseconds as i64)
            };
            let local = unsafe { GetLocalTime() };
            let utc = unsafe { GetSystemTime() };
            ms_of(&local) - ms_of(&utc)
        }
        #[cfg(not(windows))]
        {
            // Unix：先用系统时钟取 UTC，再用 libc::localtime_r 把同一时刻换成本地钟点；
            // 两者之差就是此刻的本地偏移（含夏令时）。Windows 走上面 GetLocalTime - GetSystemTime。
            let mut now: libc::time_t = 0;
            let mut local: libc::tm = unsafe { std::mem::zeroed() };
            let mut utc: libc::tm = unsafe { std::mem::zeroed() };
            unsafe {
                libc::time(&mut now);
                libc::localtime_r(&now, &mut local);
                libc::gmtime_r(&now, &mut utc);
            }
            let ms_of = |t: &libc::tm| {
                days_from_civil(t.tm_year as i64 + 1900, t.tm_mon as i64 + 1, t.tm_mday as i64) * 86_400_000
                    + (t.tm_hour as i64) * 3_600_000
                    + (t.tm_min as i64) * 60_000
                    + (t.tm_sec as i64) * 1000
            };
            ms_of(&local) - ms_of(&utc)
        }
    })
}

/// 民用日期 → 距 1970-01-01 的天数（Howard Hinnant 的算法）。
pub(crate) fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // 0..399
    let mp = (m + 9) % 12; // 3..14 → 0..11
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// 周几，周一 = 0 … 周日 = 6。
pub(crate) fn weekday_mon0(ms: i64) -> i32 {
    let offset = local_offset_ms();
    let days = (ms + offset).div_euclid(86_400_000);
    // 1970-01-01 是周四：days % 7 == 0 → 周四。
    ((days + 3).rem_euclid(7)) as i32
}

/// 新建日程（不带提醒）。保持 v0.1 起的签名不变，老调用点一个都不用改。
pub fn create(
    db: &Db,
    title: &str,
    start_at: i64,
    end_at: i64,
    all_day: bool,
    category: &str,
    note: Option<&str>,
) -> Result<Event, String> {
    create_with_remind(db, title, start_at, end_at, all_day, category, note, None)
}

/// 新建日程并可带一个提前提醒时刻（v0.64）。
///
/// 规则：`remind_at` 可以早于开始（提前提醒），也可以落在日程进行中（中途提醒）；
/// 必须严格早于结束（恰好等于结束也不行——那一刻日程已经结束，提醒不会响）→ Err「提醒得在日程结束之前」。
/// 全天日程也能带提醒。
/// 新建出来的事件 `remind_fired_at` 为空：到点由 sched 的 fire_event_reminders 提醒一次。
#[allow(clippy::too_many_arguments)]
pub fn create_with_remind(
    db: &Db,
    title: &str,
    start_at: i64,
    end_at: i64,
    all_day: bool,
    category: &str,
    note: Option<&str>,
    remind_at: Option<i64>,
) -> Result<Event, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("事件得有个名字".into());
    }
    if end_at < start_at {
        return Err("结束时间比开始时间还早".into());
    }
    // v0.64：必须严格早于结束——恰好等于结束的那一刻日程已经结束，提醒不会响。
    if let Some(r) = remind_at {
        if r >= end_at {
            return Err("提醒得在日程结束之前".into());
        }
    }
    let now = now_ms();
    let cat = clean_category(category);
    let conn = db.lock()?;
    conn.execute(
        "INSERT INTO events (title, start_at, end_at, all_day, category, note, remind_at, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
        params![title, start_at, end_at, all_day as i64, cat, note, remind_at, now],
    )
    .map_err(|e| format!("新建事件失败：{e}"))?;
    let id = conn.last_insert_rowid();
    drop(conn);
    get(db, id)?.ok_or_else(|| "刚建的事件读不回来".to_string())
}

pub fn get(db: &Db, id: i64) -> Result<Option<Event>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(&format!("SELECT {COLS} FROM events WHERE id = ?1"))
        .map_err(|e| format!("准备查询失败：{e}"))?;
    let mut rows = stmt.query(params![id]).map_err(|e| format!("查事件失败：{e}"))?;
    if let Some(r) = rows.next().map_err(|e| format!("读事件失败：{e}"))? {
        return Ok(Some(row(r).map_err(|e| format!("读事件失败：{e}"))?));
    }
    Ok(None)
}

/// 改事件。参数全 Option：界面上常常只改一两个字段。保持 v0.1 签名；提醒按「原提前量跟着开始走」自动平移。
pub fn update(
    db: &Db,
    id: i64,
    title: Option<&str>,
    start_at: Option<i64>,
    end_at: Option<i64>,
    all_day: Option<bool>,
    category: Option<&str>,
    note: Option<&str>,
) -> Result<Event, String> {
    update_ex(db, id, title, start_at, end_at, all_day, category, note, None)
}

fn update_ex(
    db: &Db,
    id: i64,
    title: Option<&str>,
    start_at: Option<i64>,
    end_at: Option<i64>,
    all_day: Option<bool>,
    category: Option<&str>,
    note: Option<&str>,
    remind: Option<Option<i64>>,
) -> Result<Event, String> {
    let cur = get(db, id)?.ok_or_else(|| format!("没有 id={id} 的事件"))?;
    let title = title.map(|t| t.trim().to_string()).unwrap_or(cur.title);
    if title.is_empty() {
        return Err("事件得有个名字".into());
    }
    let start = start_at.unwrap_or(cur.start_at);
    let end = end_at.unwrap_or(cur.end_at);
    if end < start {
        return Err("结束时间比开始时间还早".into());
    }
    let cat = category.map(clean_category).unwrap_or(cur.category);
    let note = note.map(|s| s.to_string()).or(cur.note);
    let all = all_day.unwrap_or(cur.all_day);
    // v0.64：起止变了而调用方没明说提醒怎么动 → 保持原来的提前量（start - remind）跟着新开始走。
    // 这样拖动改期、改时间都不会让提醒停在旧时刻。提醒被挪了就重新武装（remind_fired_at 清空）。
    let new_remind: Option<i64> = match remind {
        Some(r) => r,
        None => match cur.remind_at {
            Some(r) if start != cur.start_at => Some(start - (cur.start_at - r)),
            _ => cur.remind_at,
        },
    };
    if let Some(r) = new_remind {
        if r >= end {
            return Err("提醒得在日程结束之前".into());
        }
    }
    let rearm = new_remind != cur.remind_at;
    let conn = db.lock()?;
    conn.execute(
        "UPDATE events SET title=?2, start_at=?3, end_at=?4, all_day=?5, category=?6, note=?7,
         remind_at=?8, remind_fired_at=CASE WHEN ?9 THEN NULL ELSE remind_fired_at END,
         updated_at=?10 WHERE id=?1",
        params![id, title, start, end, all as i64, cat, note, new_remind, rearm, now_ms()],
    )
    .map_err(|e| format!("改事件失败：{e}"))?;
    drop(conn);
    get(db, id)?.ok_or_else(|| format!("改完读不回来 id={id}"))
}

/// v0.64 的更新入口：在 v0.1 的 `update` 之上多一个「这一次要不要动提醒」。
///
/// `remind`：
/// - `None`（外层没传）= 没明说；若起止变了则按原提前量平移（见 update）；
/// - `Some(None)`（clear_remind）= 清掉提醒，返回后 remind_at 为 None；
/// - `Some(Some(ms))` = 设成这个时刻（必须早于结束时间，否则 Err「提醒得在日程结束之前」）。
#[allow(clippy::too_many_arguments)]
pub fn update_with_remind(
    db: &Db,
    id: i64,
    title: Option<&str>,
    start_at: Option<i64>,
    end_at: Option<i64>,
    all_day: Option<bool>,
    category: Option<&str>,
    note: Option<&str>,
    remind: Option<Option<i64>>,
) -> Result<Event, String> {
    update_ex(db, id, title, start_at, end_at, all_day, category, note, remind)
}

pub fn delete(db: &Db, id: i64) -> Result<(), String> {
    let conn = db.lock()?;
    let n = conn
        .execute("DELETE FROM events WHERE id = ?1", params![id])
        .map_err(|e| format!("删事件失败：{e}"))?;
    if n == 0 {
        return Err(format!("没有 id={id} 的事件"));
    }
    Ok(())
}

/// 到点该提醒的日程（v0.64）：remind_at ≤ now、这一时刻还没提醒过（remind_fired_at 为 NULL 或 ≠ remind_at）。
/// 已结束的日程不再提醒（end_at ≤ now → 已经过去了，提醒没有意义）。
pub fn reminders_due(db: &Db, now: i64) -> Result<Vec<Event>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {COLS} FROM events
             WHERE remind_at IS NOT NULL AND remind_at <= ?1
               AND (remind_fired_at IS NULL OR remind_fired_at != remind_at)
               AND end_at > ?1
             ORDER BY remind_at ASC LIMIT 20"
        ))
        .map_err(|e| format!("准备查询失败：{e}"))?;
    let rows = stmt
        .query_map(params![now], row)
        .map_err(|e| format!("查询事件失败：{e}"))?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| format!("读事件失败：{e}"))?);
    }
    Ok(out)
}

/// 记下「这一时刻的提醒已经开口过了」。值存当时响的那一个 remind_at（同 todos）。
pub fn mark_reminded(db: &Db, id: i64, at: i64) -> Result<(), String> {
    let conn = db.lock()?;
    conn.execute("UPDATE events SET remind_fired_at = ?2 WHERE id = ?1", params![id, at])
        .map_err(|e| format!("记日程提醒失败：{e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn tmp() -> Db {
        // 并行跑测试时 now_ms() 会撞名，两个测试共用同一个临时库就会撞锁。
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("helm-ev-{}-{}", now_ms(), n));
        db::open_at(&dir, false).unwrap()
    }

    #[test]
    fn create_and_list_in_range() {
        let d = tmp();
        let base = 1_800_000_000_000i64;
        let e = create(&d, " 设计评审 ", base, base + 3_600_000, false, "work", None).unwrap();
        assert_eq!(e.title, "设计评审");
        assert_eq!(e.category, "work");
        let got = list(&d, base - 1000, base + 1000).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].id, e.id);
        // 区间外（事件整体在查询范围之前）
        assert!(list(&d, base - 10_000, base - 5_000).unwrap().is_empty());
    }

    #[test]
    fn rejects_empty_title_and_backwards_range() {
        let d = tmp();
        assert!(create(&d, "   ", 0, 0, false, "work", None).is_err());
        assert!(create(&d, "x", 100, 50, false, "work", None).is_err());
    }

    #[test]
    fn unknown_category_falls_back_to_work() {
        let d = tmp();
        let e = create(&d, "随便", 0, 10, false, "rainbow", None).unwrap();
        assert_eq!(e.category, "work");
    }

    #[test]
    fn update_only_given_fields_and_delete() {
        let d = tmp();
        let e = create(&d, "周会", 1000, 2000, false, "work", Some("带上进度")).unwrap();
        let up = update(&d, e.id, None, Some(3000), Some(4000), None, Some("personal"), None).unwrap();
        assert_eq!(up.title, "周会");
        assert_eq!(up.start_at, 3000);
        assert_eq!(up.category, "personal");
        assert_eq!(up.note.as_deref(), Some("带上进度"));
        delete(&d, e.id).unwrap();
        assert!(get(&d, e.id).unwrap().is_none());
        assert!(delete(&d, e.id).is_err());
    }

    #[test]
    fn week_range_starts_monday_midnight() {
        // 2026-12-14 周一 00:00（本地）附近
        let (from, to) = week_range(1_797_139_200_000);
        assert_eq!(to - from, 7 * 86_400_000);
        assert_eq!(weekday_mon0(from), 0);
    }

    #[test]
    fn remind_is_validated_shifted_and_rearmed() {
        let d = tmp();
        let base = 1_800_000_000_000i64;
        // 不带提醒：remind_at 为空；提前 15 分钟：落库；晚于结束：拒；恰好等于结束：也拒。
        let plain = create(&d, "无提醒", base, base + 3_600_000, false, "work", None).unwrap();
        assert_eq!(plain.remind_at, None);
        let e = create_with_remind(&d, "评审", base, base + 3_600_000, false, "work", None, Some(base - 900_000)).unwrap();
        assert_eq!(e.remind_at, Some(base - 900_000));
        assert_eq!(create_with_remind(&d, "太晚", base, base + 3_600_000, false, "work", None, Some(base + 3_600_001)).unwrap_err(), "提醒得在日程结束之前");
        assert_eq!(create_with_remind(&d, "正好等于结束", base, base + 3_600_000, false, "work", None, Some(base + 3_600_000)).unwrap_err(), "提醒得在日程结束之前", "恰好等于结束也不行");
        assert!(create_with_remind(&d, "最后一毫秒", base, base + 3_600_000, false, "work", None, Some(base + 3_600_000 - 1)).is_ok());
        assert_eq!(reminders_due(&d, base - 900_000).unwrap().iter().filter(|x| x.id == e.id).count(), 1, "到点该出现在待提醒里");
        assert!(reminders_due(&d, base - 900_001).unwrap().iter().all(|x| x.id != e.id), "差 1 毫秒还不到点");
        // 响过：同一时刻不再出现；再响同一时刻也不重复。
        mark_reminded(&d, e.id, base - 900_000).unwrap();
        assert!(reminders_due(&d, base - 900_000).unwrap().iter().all(|x| x.id != e.id));
        // 平移开始时间（拖动 / 改期）：保持 15 分钟提前量，且重新武装。
        let moved = update(&d, e.id, None, Some(base + 86_400_000), Some(base + 86_400_000 + 3_600_000), None, None, None).unwrap();
        assert_eq!(moved.remind_at, Some(base + 86_400_000 - 900_000), "提醒跟着日程走");
        let due = reminders_due(&d, base + 86_400_000 - 900_000).unwrap();
        assert!(due.iter().any(|x| x.id == e.id), "改期后重新武装");
        // 只改标题不动提醒，已响过的仍算响过。
        mark_reminded(&d, e.id, base + 86_400_000 - 900_000).unwrap();
        let renamed = update(&d, e.id, Some("评审会"), None, None, None, None, None).unwrap();
        assert_eq!(renamed.remind_at, moved.remind_at);
        assert!(reminders_due(&d, base + 86_400_000 - 900_000).unwrap().iter().all(|x| x.id != e.id));
        // 显式设提醒（新的将来时刻）会重新武装；显式清除清掉并重新武装。
        let r2 = update_with_remind(&d, e.id, None, None, None, None, None, None, Some(Some(base + 86_400_000 - 600_000))).unwrap();
        assert_eq!(r2.remind_at, Some(base + 86_400_000 - 600_000));
        assert!(reminders_due(&d, base + 86_400_000 - 600_000).unwrap().iter().any(|x| x.id == e.id));
        let r3 = update_with_remind(&d, e.id, None, None, None, None, None, None, Some(Some(base + 86_400_000 - 600_000))).unwrap();
        mark_reminded(&d, r3.id, base + 86_400_000 - 600_000).unwrap();
        let same = update_with_remind(&d, e.id, None, None, None, None, None, None, Some(Some(base + 86_400_000 - 600_000))).unwrap();
        assert_eq!(same.remind_at, Some(base + 86_400_000 - 600_000), "设成同一时刻不算挪动");
        let cleared = update_with_remind(&d, e.id, None, None, None, None, None, None, Some(None)).unwrap();
        assert_eq!(cleared.remind_at, None);
        assert!(reminders_due(&d, base + 86_400_000 - 600_000).unwrap().iter().all(|x| x.id != e.id));
        // 把开始挪到提醒之后 → 提前量变负仍跟着走：remind = start - lead；若 remind >= end 则拒。
        let late = create_with_remind(&d, "晚", base, base + 3_600_000, false, "work", None, Some(base - 600_000)).unwrap();
        let mid = create_with_remind(&d, "中途提醒", base, base + 3_600_000, false, "work", None, Some(base + 600_000)).unwrap();
        assert_eq!(mid.remind_at, Some(base + 600_000), "提醒可以落在日程进行中");
        assert_eq!(update_with_remind(&d, late.id, None, None, Some(base + 600_000), None, None, None, None).unwrap().remind_at, Some(base - 600_000), "只收短结束时间到提醒仍在其前 → 保留提前量");
        assert!(update_with_remind(&d, mid.id, None, None, Some(base + 300_000), None, None, None, None).is_err(), "结束缩到提醒之前 → 提醒不再早于结束就拒");
        let shifted = update(&d, late.id, None, Some(base + 10_000), None, None, None, None).unwrap();
        assert_eq!(shifted.remind_at, Some(base - 590_000), "开始挪晚一点，原提前量（10 分钟）跟着走");
        // 已结束的日程不再提醒。
        let old = create_with_remind(&d, "过去了", 1000, 2000, false, "work", None, Some(1500)).unwrap();
        assert!(reminders_due(&d, 2000).unwrap().iter().all(|x| x.id != old.id), "已结束不再提醒");
        assert!(reminders_due(&d, 1500).unwrap().iter().any(|x| x.id == old.id));
        // 未知 id 报错仍走原串。
        assert!(update(&d, 999_999, None, None, None, None, None, None).is_err());
        // 删掉事件后不再待提醒。
        delete(&d, e.id).unwrap();
        assert!(reminders_due(&d, base + 86_400_000).unwrap().iter().all(|x| x.id != e.id));
    }
}
