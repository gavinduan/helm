//! 任务队列（DESIGN §23）。
//!
//! 一条规则：**前台一次只跑一个**。你在它跑着的时候又交了一件事，它不是被拒绝，
//! 而是排到第 2 位——「接着说，我记着呢」比「等它说完」友好得多。
//!
//! 三个刻意收窄的地方：
//!
//! 1. **上限 3**（不含正在跑的那个）。排满时明确报「排满了（3 个）」，并且给出口——
//!    不说出路的报错等于让用户自己猜。
//! 2. **降级不丢**。轮到一个排队项要起跑、但前情不对（模型没配 Key）时，
//!    它不静默跳过，而是标成 held 并写清为什么停在它这儿（§23.4）。
//! 3. **队列落在 SQLite**，因为「关机前还有两件在排队」是这个功能的一半。

use rusqlite::params;
use serde::Serialize;

use crate::db::{now_ms, Db};

/// 排队上限（不含正在跑的那个）。§23.3「1 在跑 · 3 等着 · 上限 3」。
pub const LIMIT: i64 = 3;

#[derive(Debug, Serialize, Clone)]
pub struct Item {
    pub id: i64,
    pub goal: String,
    pub trigger: Option<String>,
    pub skill: Option<String>,
    /// [手动] / [技能] / [日程]——抽屉里那个 6.5px 的章。
    pub source: String,
    /// waiting = 正常排队；held = 降级，等你动手（琥珀）。
    pub state: String,
    pub why: Option<String>,
    pub created_at: i64,
}

const COLS: &str = "id, goal, trigger, skill, source, state, why, created_at";

/// 排序只看 pos，不看 id。理由见 jump()：id 是界面的动作参数，
/// 挪位置时不能顺手把它改了，否则你点「插队」之后那一行就点不动了。
const ORDER: &str = "ORDER BY pos ASC, id ASC";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Item> {
    Ok(Item {
        id: r.get(0)?,
        goal: r.get(1)?,
        trigger: r.get(2)?,
        skill: r.get(3)?,
        source: r.get(4)?,
        state: r.get(5)?,
        why: r.get(6)?,
        created_at: r.get(7)?,
    })
}

/// 来源章：人敲的、技能带的、日程自己起来的。文案就是面板上那个词。
pub fn source_of(trigger: &str) -> &'static str {
    if trigger.starts_with("skill.") {
        "技能"
    } else if trigger.starts_with("schedule.") {
        "日程"
    } else {
        "手动"
    }
}

pub fn list(db: &Db) -> Result<Vec<Item>, String> {
    let conn = db.lock()?;
    let mut st = conn
        .prepare(&format!("SELECT {COLS} FROM agent_queue {ORDER} LIMIT 20"))
        .map_err(|e| format!("查队列失败：{e}"))?;
    let rows = st
        .query_map([], row)
        .map_err(|e| format!("查队列失败：{e}"))?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| format!("读队列失败：{e}"))
}

pub fn count(db: &Db) -> i64 {
    db.lock()
        .ok()
        .and_then(|c| {
            c.query_row("SELECT COUNT(*) FROM agent_queue", [], |r| r.get::<_, i64>(0))
                .ok()
        })
        .unwrap_or(0)
}

pub fn add(db: &Db, goal: &str, trigger: &str, skill: Option<&str>) -> Result<(Item, i64), String> {
    let goal = goal.trim();
    if goal.is_empty() {
        return Err("要做什么？先说一句。".into());
    }
    let n = count(db);
    if n >= LIMIT {
        return Err(format!(
            "排满了（{LIMIT} 个）· 先在抽屉里取消一个，或等它跑完"
        ));
    }
    let now = now_ms();
    let src = source_of(trigger);
    let conn = db.lock()?;
    conn.execute(
        "INSERT INTO agent_queue (goal, trigger, skill, source, state, created_at)
         VALUES (?1, ?2, ?3, ?4, 'waiting', ?5)",
        params![goal, trigger, skill, src, now],
    )
    .map_err(|e| format!("排队失败：{e}"))?;
    let id = conn.last_insert_rowid();
    // 新来的排最后：pos 直接取 id（自增即顺序）。
    conn.execute("UPDATE agent_queue SET pos=?2 WHERE id=?1", params![id, id])
        .map_err(|e| format!("排队失败：{e}"))?;
    drop(conn);
    let item = get(db, id)?.ok_or_else(|| "刚排的队读不回来".to_string())?;
    Ok((item, n + 1))
}

pub fn get(db: &Db, id: i64) -> Result<Option<Item>, String> {
    let conn = db.lock()?;
    let mut st = conn
        .prepare(&format!("SELECT {COLS} FROM agent_queue WHERE id=?1"))
        .map_err(|e| format!("查队列失败：{e}"))?;
    let mut rows = st.query(params![id]).map_err(|e| format!("查队列失败：{e}"))?;
    match rows.next().map_err(|e| format!("读队列失败：{e}"))? {
        Some(r) => Ok(Some(row(r).map_err(|e| format!("读队列失败：{e}"))?)),
        None => Ok(None),
    }
}

pub fn cancel(db: &Db, id: i64) -> Result<Item, String> {
    let item = get(db, id)?.ok_or_else(|| "这条不在队列里了".to_string())?;
    db.lock()?
        .execute("DELETE FROM agent_queue WHERE id=?1", params![id])
        .map_err(|e| format!("取消排队失败：{e}"))?;
    Ok(item)
}

/// 插队：挪到队首。它已经在最前面时返回 false，好让界面说「它已经在最前面了」
/// 而不是假装做了一次（§23.5）。
pub fn jump(db: &Db, id: i64) -> Result<bool, String> {
    let items = list(db)?;
    let Some(idx) = items.iter().position(|i| i.id == id) else {
        return Err("这条不在队列里了".to_string());
    };
    if idx == 0 {
        return Ok(false);
    }
    // 只动排序列：把这一条挪到队首前面一点。id 一点都不动，
    // 界面上那几行手里的 id 因此一直有效。
    let head_pos = pos_of(db, items[0].id)?;
    let conn = db.lock()?;
    conn.execute(
        "UPDATE agent_queue SET pos=?2 WHERE id=?1",
        params![id, head_pos - 1],
    )
    .map_err(|e| format!("插队失败：{e}"))?;
    Ok(true)
}

/// 这一条排第几。插队要拿队首的 pos 做参照。
fn pos_of(db: &Db, id: i64) -> Result<i64, String> {
    db.lock()?
        .query_row("SELECT pos FROM agent_queue WHERE id=?1", params![id], |r| r.get::<_, i64>(0))
        .map_err(|e| format!("读队列顺序失败：{e}"))
}

/// 队首。降级中的不参与——它要人先动手（§23.4）。
pub fn head(db: &Db) -> Result<Option<Item>, String> {
    Ok(list(db)?.into_iter().find(|i| i.state == "waiting"))
}

pub fn take(db: &Db, id: i64) -> Result<Option<Item>, String> {
    let Some(item) = get(db, id)? else { return Ok(None) };
    db.lock()?
        .execute("DELETE FROM agent_queue WHERE id=?1", params![id])
        .map_err(|e| format!("出队失败：{e}"))?;
    Ok(Some(item))
}

/// 降级：写清为什么停在它这儿。文案进抽屉里的说明行，所以必须是「模型没配 Key」
/// 这种人话，不能写「等待中」（§23.7）。
pub fn hold(db: &Db, id: i64, why: &str) -> Result<(), String> {
    db.lock()?
        .execute(
            "UPDATE agent_queue SET state='held', why=?2 WHERE id=?1",
            params![id, why],
        )
        .map_err(|e| format!("降级失败：{e}"))?;
    Ok(())
}

/// 「去处理」：降级的回到正常排队，接着会被 pump 接上（§23.5「它会接在队尾，不插队」）。
pub fn unhold(db: &Db, id: i64) -> Result<(), String> {
    db.lock()?
        .execute(
            "UPDATE agent_queue SET state='waiting', why=NULL WHERE id=?1",
            params![id],
        )
        .map_err(|e| format!("恢复排队失败：{e}"))?;
    Ok(())
}

/// 「先放着」：留在降级块里，但把理由改成「先放着 · 24 小时内可继续」。
/// 不删，是因为删了就等于替用户决定放弃。
pub fn park(db: &Db, id: i64) -> Result<(), String> {
    db.lock()?
        .execute(
            "UPDATE agent_queue SET state='held', why='先放着 · 24 小时内可继续' WHERE id=?1",
            params![id],
        )
        .map_err(|e| format!("放置失败：{e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> Db {
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        crate::db::open_at(&dir, true).unwrap()
    }

    #[test]
    fn add_reports_its_position() {
        let db = tmp("helm_q_add");
        let (a, p1) = add(&db, "第一件", "manual", None).unwrap();
        assert_eq!(p1, 1);
        assert_eq!(a.source, "手动");
        let (b, p2) = add(&db, "第二件", "skill.inbox-zero", None).unwrap();
        assert_eq!(p2, 2);
        assert_eq!(b.source, "技能");
        let ids: Vec<i64> = list(&db).unwrap().iter().map(|i| i.id).collect();
        assert_eq!(ids, vec![a.id, b.id], "新来的排最后");
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_q_add"));
    }

    #[test]
    fn full_queue_says_why_and_what_to_do() {
        let db = tmp("helm_q_full");
        for i in 0..LIMIT {
            add(&db, &format!("第 {i} 件"), "manual", None).unwrap();
        }
        let e = add(&db, "多出来的", "manual", None).unwrap_err();
        assert!(e.contains("排满了"), "{e}");
        assert!(e.contains("取消"), "报错要给出口：{e}");
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_q_full"));
    }

    #[test]
    fn empty_goal_is_rejected() {
        let db = tmp("helm_q_empty");
        assert!(add(&db, "   ", "manual", None).is_err());
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_q_empty"));
    }

    #[test]
    fn jump_moves_it_and_keeps_the_id_usable() {
        let db = tmp("helm_q_jump");
        let a = add(&db, "第一件", "manual", None).unwrap().0;
        let b = add(&db, "第二件", "manual", None).unwrap().0;
        let c = add(&db, "第三件", "manual", None).unwrap().0;

        assert!(jump(&db, c.id).unwrap(), "第三件可以插队");
        let order: Vec<i64> = list(&db).unwrap().iter().map(|i| i.id).collect();
        assert_eq!(order, vec![c.id, a.id, b.id]);

        // 插队不该把 id 改掉：改了就点不动了（这就是 M0011 那列存在的理由）。
        assert!(cancel(&db, c.id).is_ok(), "插队后这一行还要能取消");
        assert_eq!(list(&db).unwrap().len(), 2);

        // 已经在队首时返回 false，界面据此说「它已经在最前面了」。
        assert!(!jump(&db, a.id).unwrap());
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_q_jump"));
    }

    #[test]
    fn head_skips_held_items() {
        let db = tmp("helm_q_head");
        let a = add(&db, "降级的那件", "manual", None).unwrap().0;
        let b = add(&db, "正常排队", "manual", None).unwrap().0;
        hold(&db, a.id, "模型还没配 Key").unwrap();
        assert_eq!(head(&db).unwrap().unwrap().id, b.id, "降级的不该被接走");
        unhold(&db, a.id).unwrap();
        assert_eq!(head(&db).unwrap().unwrap().id, a.id, "恢复了就回到队首");
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_q_head"));
    }

    #[test]
    fn park_keeps_the_item() {
        let db = tmp("helm_q_park");
        let a = add(&db, "先放着那件", "manual", None).unwrap().0;
        park(&db, a.id).unwrap();
        let it = get(&db, a.id).unwrap().unwrap();
        assert_eq!(it.state, "held");
        assert!(it.why.unwrap().contains("先放着"));
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_q_park"));
    }
}
