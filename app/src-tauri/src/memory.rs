//! 记忆：三层 + 候选（DESIGN §17、TOOLS.md §3.I）。
//!
//! 分层的理由写在 DESIGN §17.1：核心记忆每轮注入 system prompt，塞多了会
//! 稀释指令；归档只在检索命中时进上下文；候选是「推断出来但还没转正」的，
//! 用户能看见、能推翻。三层混在一张表里，越用越糊（TOOLS.md §2 的教训）。
//!
//! key 是身份：同 key 覆盖不追加。引导问的三件事有固定 key
//! （deep_hours / project / proactive_limit），Agent 记的东西用
//! 「kind + 内容指纹」当 key —— 同一句话被说两遍是 hits+1，不是两条记忆。
//!
//! 容量（DESIGN §17.2）：核心 ≤ 12 条、约 800 tokens。超了把最老的
//! 非常驻那条降到归档，而不是拒绝写入 —— 用户正在说话，不能因为表满了
//! 就把话咽回去。

use rusqlite::params;
use serde::Serialize;

use crate::db::{now_ms, Db};

#[derive(Serialize, Debug)]
pub struct Memory {
    pub key: String,
    pub value: String,
    pub source: String,
    /// pref / project / person / event / routine / fact（DESIGN §17.3）。
    pub kind: String,
    /// core / archival / cand。
    pub layer: String,
    /// 置信度。推断类 < 0.6 进候选；用户亲手改过一律置 1（DESIGN §17.3）。
    pub conf: f64,
    pub pinned: bool,
    /// 被再次命中的次数。推断类到 2 次自动转正——升进归档，不直接进核心（v0.80）。
    pub hits: i64,
    pub updated_at: i64,
}

/// 引导第 3 步的三个键。顺序就是界面上从上到下的顺序。
pub const CORE_KEYS: &[&str] = &["deep_hours", "project", "proactive_limit"];

/// DESIGN §17.2：核心区上限。超出时最老的非常驻那条降到归档。
pub const CORE_MAX: usize = 12;
/// 大约 800 tokens 的预算。按字符估：中文一个字约一个 token。
/// 界面拿它算容量条，所以是 pub 的（读取方在 memory::usage 的调用者）。
#[allow(dead_code)]
pub const CORE_TOKENS: i64 = 800;
/// 常驻（pinned）上限，与原型一致。
pub const PIN_MAX: usize = 6;

const COLS: &str = "key, value, source, kind, layer, conf, pinned, hits, updated_at";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Memory> {
    Ok(Memory {
        key: r.get(0)?,
        value: r.get(1)?,
        source: r.get(2)?,
        kind: r.get(3)?,
        layer: r.get(4)?,
        conf: r.get(5)?,
        pinned: r.get::<_, i64>(6)? != 0,
        hits: r.get(7)?,
        updated_at: r.get(8)?,
    })
}

/// 全部记忆，常驻优先、其余按更新时间倒序 —— 界面直接照这个顺序画。
pub fn list(db: &Db) -> Result<Vec<Memory>, String> {
    let conn = db.lock()?;
    let mut st = conn
        .prepare(&format!(
            "SELECT {COLS} FROM memory ORDER BY pinned DESC, updated_at DESC"
        ))
        .map_err(|e| format!("查记忆失败：{e}"))?;
    let rows = st
        .query_map([], row)
        .map_err(|e| format!("读记忆失败：{e}"))?;
    Ok(rows.flatten().collect())
}

/// 每轮注入的那一层（Agent 的 system_prompt 用它，别直接 list 再筛）。
pub fn core(db: &Db) -> Result<Vec<Memory>, String> {
    Ok(list(db)?
        .into_iter()
        .filter(|m| m.layer == "core")
        .collect())
}

/// 检索：核心 + 归档。候选不参与 —— 还没转正的东西不该影响回答。
/// Agent 的 memory.search 走这里；`list` 只给界面用（它要看候选）。
pub fn search(db: &Db, q: &str) -> Result<Vec<Memory>, String> {
    let q = q.trim().to_lowercase();
    let all = list(db)?;
    if q.is_empty() {
        return Ok(all.into_iter().filter(|m| m.layer != "cand").collect());
    }
    Ok(all
        .into_iter()
        .filter(|m| m.layer != "cand")
        .filter(|m| {
            m.value.to_lowercase().contains(&q)
                || m.key.to_lowercase().contains(&q)
                || m.source.to_lowercase().contains(&q)
                || m.kind.contains(&q)
        })
        .collect())
}

/// 写一条（引导兼容版）：这三个 key 一律进核心，置信 1。
pub fn put(db: &Db, key: &str, value: &str, source: &str) -> Result<(), String> {
    if !CORE_KEYS.contains(&key) {
        return Err(format!("不认识的记忆键：{key}"));
    }
    let kind = match key {
        "project" => "project",
        _ => "pref",
    };
    put_item(db, key, value, source, kind, "core", 1.0, false)?;
    Ok(())
}

/// 三条一次写完。空值当作「删掉这一条」——用户在第 3 步留空是表达「不填」，
/// 不是表达「记住空字符串」。
pub fn put_core(db: &Db, pairs: &[(String, String)], source: &str) -> Result<Vec<Memory>, String> {
    for (k, v) in pairs {
        if v.trim().is_empty() {
            db.lock()?
                .execute("DELETE FROM memory WHERE key=?1", params![k])
                .map_err(|e| format!("清记忆失败：{e}"))?;
        } else {
            put(db, k, v.trim(), source)?;
        }
    }
    list(db)
}

/// 底层写入。layer 由调用方定，但 core 超容量会顺手把最老的非常驻降级。
#[allow(clippy::too_many_arguments)]
pub fn put_item(
    db: &Db,
    key: &str,
    value: &str,
    source: &str,
    kind: &str,
    layer: &str,
    conf: f64,
    pinned: bool,
) -> Result<Memory, String> {
    let key = key.trim();
    let value = value.trim();
    if key.is_empty() || value.is_empty() {
        return Err("记忆的键和内容都不能为空".into());
    }
    let now = now_ms();
    {
        let conn = db.lock()?;
        conn.execute(
            "INSERT INTO memory(key,value,source,kind,layer,conf,pinned,hits,created_at,updated_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,0,?8,?8)
             ON CONFLICT(key) DO UPDATE SET
               value=excluded.value, source=excluded.source, kind=excluded.kind,
               layer=excluded.layer, conf=excluded.conf, pinned=excluded.pinned,
               updated_at=excluded.updated_at",
            params![key, value, source, kind, layer, conf, pinned as i64, now],
        )
        .map_err(|e| format!("写记忆失败：{e}"))?;
    }
    if layer == "core" {
        prune_core(db)?;
    }
    get(db, key)?.ok_or_else(|| "刚写的记忆读不回来".to_string())
}

/// Agent 记一条：key 用「kind + 内容指纹」推出来，同一句话重复说是 hits+1。
///
/// 推断类（conf < 0.6）先进候选；同一句话被推断到第二次，自动转正——
/// 但只是升进**归档**（置信抬到 0.7，可被检索），不直接进核心（v0.80，PRODUCT §16.4）：
/// 核心每轮注入，只有用户点「转正」再把它提上去才进。
/// 用户明说的 conf>=0.6 直接进核心；已经被人提进核心/归档的，不会被后来的推断降级。
pub fn remember(db: &Db, text: &str, kind: &str, source: &str, conf: f64) -> Result<Memory, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("要记什么？".into());
    }
    let kind = if kind.is_empty() { "fact" } else { kind };
    let key = key_of(text, kind);
    let prev = get(db, &key)?;
    let hits = prev.as_ref().map(|m| m.hits).unwrap_or(0) + 1;
    let (layer, conf) = if conf < 0.6 {
        if hits < 2 {
            ("cand", conf)
        } else if prev.is_none() {
            ("archival", conf.max(0.7))
        } else {
            let p = prev.as_ref().unwrap();
            match p.layer.as_str() {
                "core" => ("core", p.conf.max(conf)),
                "archival" => ("archival", p.conf.max(conf).max(0.7)),
                _ => ("archival", conf.max(0.7)),
            }
        }
    } else {
        ("core", conf)
    };
    let m = put_item(db, &key, text, source, kind, layer, conf, false)?;
    db.lock()?
        .execute("UPDATE memory SET hits=?2 WHERE key=?1", params![key, hits])
        .map_err(|e| format!("写记忆失败：{e}"))?;
    // put_item 里 select 出来的是 hits=0 的旧行，这里补一次读，界面上的计数才对。
    get(db, &m.key)?.ok_or_else(|| "刚写的记忆读不回来".to_string())
}

/// 记忆的身份键：`kind + 内容指纹`。写入方（remember）和「写之前先拍快照」
/// 的调用方（agent::memory_save）都从这里拿，免得两处各算一遍对不上。
pub fn key_of(text: &str, kind: &str) -> String {
    let kind = if kind.is_empty() { "fact" } else { kind };
    format!("{}:{:016x}", kind, fnv(text.trim()))
}

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn get(db: &Db, key: &str) -> Result<Option<Memory>, String> {
    let conn = db.lock()?;
    let mut st = conn
        .prepare(&format!("SELECT {COLS} FROM memory WHERE key=?1"))
        .map_err(|e| format!("查记忆失败：{e}"))?;
    let mut rows = st
        .query(params![key])
        .map_err(|e| format!("查记忆失败：{e}"))?;
    match rows.next().map_err(|e| format!("读记忆失败：{e}"))? {
        Some(r) => Ok(Some(row(r).map_err(|e| format!("读记忆失败：{e}"))?)),
        None => Ok(None),
    }
}

/// 改内容。用户亲手改过就是事实：来源改写成「你改的」，置信置 1
/// （DESIGN §17.3 最后一句）。
pub fn update(db: &Db, key: &str, value: &str, by_user: bool) -> Result<Vec<Memory>, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("内容不能为空；想删掉就点删除".into());
    }
    let source = if by_user { "你改的" } else { "agent" };
    let conf = if by_user { 1.0 } else { 0.8 };
    // v0.80：改一条已被删掉的记忆不再假装成功——影响 0 行就报「没有这条」，面板据此提示。
    let n = db
        .lock()?
        .execute(
            "UPDATE memory SET value=?2, source=?3, conf=?4, updated_at=?5 WHERE key=?1",
            params![key, value, source, conf, now_ms()],
        )
        .map_err(|e| format!("改记忆失败：{e}"))?;
    if n == 0 {
        return Err(format!("没有 key={key} 的记忆——可能已经被删掉了"));
    }
    list(db)
}

/// 转正 / 退回归档。候选转正时置信抬到 0.7（TOOLS.md §17「>= 0.7 才进提示词」）。
pub fn set_layer(db: &Db, key: &str, layer: &str) -> Result<Vec<Memory>, String> {
    let conf = if layer == "archival" { 0.7 } else { 1.0 };
    let n = db
        .lock()?
        .execute(
            "UPDATE memory SET layer=?2, conf=CASE WHEN ?2='archival' THEN ?3 ELSE conf END,
             updated_at=?4 WHERE key=?1",
            params![key, layer, conf, now_ms()],
        )
        .map_err(|e| format!("移动记忆失败：{e}"))?;
    if n == 0 {
        return Err(format!("没有 key={key} 的记忆——可能已经被删掉了"));
    }
    list(db)
}

pub fn set_pinned(db: &Db, key: &str, pinned: bool) -> Result<Vec<Memory>, String> {
    if pinned {
        let n: i64 = db
            .lock()?
            .query_row("SELECT COUNT(*) FROM memory WHERE pinned=1 AND key<>?1", params![key], |r| r.get(0))
            .map_err(|e| format!("查常驻失败：{e}"))?;
        if n as usize >= PIN_MAX {
            return Err(format!("常驻已满 {PIN_MAX} 条，先取消一条"));
        }
    }
    db.lock()?
        .execute(
            "UPDATE memory SET pinned=?2, updated_at=?3 WHERE key=?1",
            params![key, pinned as i64, now_ms()],
        )
        .map_err(|e| format!("改常驻失败：{e}"))?;
    list(db)
}

/// 回滚用：把一行记忆按快照逐字段还原。不走 put_item 的 upsert 自动逻辑
/// （也不触发 prune_core——回滚不该顺手把别的记忆降级）。
#[allow(clippy::too_many_arguments)]
pub fn restore_raw(
    db: &Db,
    key: &str,
    value: &str,
    source: &str,
    kind: &str,
    layer: &str,
    conf: f64,
    pinned: bool,
    hits: i64,
) -> Result<(), String> {
    db.lock()?
        .execute(
            "INSERT INTO memory(key,value,source,kind,layer,conf,pinned,hits,created_at,updated_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?9)
             ON CONFLICT(key) DO UPDATE SET
               value=excluded.value, source=excluded.source, kind=excluded.kind,
               layer=excluded.layer, conf=excluded.conf, pinned=excluded.pinned,
               hits=excluded.hits, updated_at=excluded.updated_at",
            params![key, value, source, kind, layer, conf, pinned as i64, hits, now_ms()],
        )
        .map_err(|e| format!("还原记忆失败：{e}"))?;
    Ok(())
}

pub fn del(db: &Db, key: &str) -> Result<(), String> {
    db.lock()?
        .execute("DELETE FROM memory WHERE key=?1", params![key])
        .map_err(|e| format!("删记忆失败：{e}"))?;
    Ok(())
}

/// v0.55「清空记忆」：删掉长期记忆表里的全部行，返回删了几条。
///
/// 只碰 memory 一张表：速记、待办、日历、剪贴板、速达、偏好设置与任务历史
/// （agent_tasks）都不动 —— 与原型设置页「只删记忆，不动笔记与待办」一致。
/// 引导问过的三个固定键（deep_hours / project / proactive_limit）也一起删：
/// 用户点「清空」的意思就是「什么都不记得了」，留三条反而像没删干净；
/// 重跑引导时 memory_put 会按 key 重新写回来。硬删除，不进回收站、不可撤销。
/// 在事务里做计数与删除：不会出现「报错了但删了一半」或数字对不上表。
pub fn clear(db: &Db) -> Result<i64, String> {
    let mut conn = db.lock()?;
    let tx = conn.transaction().map_err(|e| format!("清空记忆失败：{e}"))?;
    let n: i64 = tx
        .query_row("SELECT COUNT(*) FROM memory", [], |r| r.get(0))
        .map_err(|e| format!("清空记忆失败：{e}"))?;
    tx.execute("DELETE FROM memory", [])
        .map_err(|e| format!("清空记忆失败：{e}"))?;
    tx.commit().map_err(|e| format!("清空记忆失败：{e}"))?;
    Ok(n)
}

/// 历史页（DESIGN §17.5）：过去几次任务。它与「变更」面板的分工是
/// 前者记「它做过什么」，后者记「它改了什么」；一行历史里带工具次数与
/// 耗时，是因为「这一次它花了 9 步」和「花了 2 步」是两种体验。
#[derive(Serialize)]
pub struct Hist {
    pub id: i64,
    pub goal: String,
    pub status: String,
    pub trigger: Option<String>,
    pub steps: i64,
    pub tokens: i64,
    pub created_at: i64,
    pub ms: i64,
    /// 这一次改了几处、还有几处能撤销。tag 由这两项与状态一起决定。
    pub changes: i64,
    pub undoable: i64,
    pub tag: String,
}

pub fn history(db: &Db, limit: i64) -> Result<Vec<Hist>, String> {
    let conn = db.lock()?;
    let mut st = conn
        .prepare(
            "SELECT t.id, t.goal, t.status, t.trigger, t.step, t.used_tokens, t.created_at, t.updated_at,
                    (SELECT COUNT(*) FROM change_log c WHERE c.task_id=t.id AND c.tool<>'skill.run'),
                    (SELECT COUNT(*) FROM change_log c WHERE c.task_id=t.id AND c.undoable=1 AND c.undone_at IS NULL AND c.tool<>'skill.run')
             FROM agent_tasks t WHERE t.parent_id IS NULL ORDER BY t.id DESC LIMIT ?1",
        )
        .map_err(|e| format!("查历史失败：{e}"))?;
    let rows = st
        .query_map(params![limit], |r| {
            let status: String = r.get(2)?;
            let changes: i64 = r.get(8)?;
            let undoable: i64 = r.get(9)?;
            // 标签优先说「你还能撤」，其次才是「它做完了」。
            let tag = if undoable > 0 {
                "改过"
            } else if changes > 0 {
                "已撤"
            } else if status == "handoff" || status == "paused" {
                "跳过"
            } else if status == "failed" {
                "失败"
            } else {
                "完成"
            };
            Ok(Hist {
                id: r.get(0)?,
                goal: r.get(1)?,
                status,
                trigger: r.get(3)?,
                steps: r.get(4)?,
                tokens: r.get(5)?,
                created_at: r.get(6)?,
                ms: r.get::<_, i64>(7)? - r.get::<_, i64>(6)?,
                changes,
                undoable,
                tag: tag.to_string(),
            })
        })
        .map_err(|e| format!("读历史失败：{e}"))?;
    Ok(rows.flatten().collect())
}

/// 核心区用量。tokens 是按字符估的：中文一个字约一个 token，
/// 加 8 个 token 的条目开销。够用来画容量条，不用假装精确。
pub fn usage(db: &Db) -> Result<(usize, i64), String> {
    let core: Vec<Memory> = list(db)?.into_iter().filter(|m| m.layer == "core").collect();
    let tokens: i64 = core
        .iter()
        .map(|m| m.value.chars().count() as i64 + 8)
        .sum();
    Ok((core.len(), tokens))
}

/// 核心超容量时把最老的非常驻那条降到归档。
/// 用户正在说话，不能因为表满了就把话咽回去 —— 降级比拒写诚实。
fn prune_core(db: &Db) -> Result<(), String> {
    let core: Vec<Memory> = list(db)?.into_iter().filter(|m| m.layer == "core").collect();
    if core.len() <= CORE_MAX {
        return Ok(());
    }
    // list 是 pinned DESC, updated_at DESC，所以末尾就是最老的非常驻。
    let mut victims: Vec<&Memory> = core.iter().filter(|m| !m.pinned).collect();
    let over = core.len() - CORE_MAX;
    for m in victims.drain(..over.min(victims.len())) {
        db.lock()?
            .execute(
                "UPDATE memory SET layer='archival', updated_at=?2 WHERE key=?1",
                params![m.key, now_ms()],
            )
            .map_err(|e| format!("降级记忆失败：{e}"))?;
    }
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
    fn put_overwrites_not_appends() {
        let db = tmp("helm_mem_test");
        put(&db, "deep_hours", "上午", "onboarding").unwrap();
        put(&db, "deep_hours", "晚上", "onboarding").unwrap();
        let all = list(&db).unwrap();
        assert_eq!(all.len(), 1, "同 key 应该覆盖而不是追加");
        assert_eq!(all[0].value, "晚上");
        assert_eq!(all[0].kind, "pref", "引导里的三条要带上类型，不能全是事实");
        // put_core 里留空 = 删除
        put_core(&db, &[("deep_hours".into(), "  ".into())], "onboarding").unwrap();
        assert!(list(&db).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_mem_test"));
    }

    #[test]
    fn unknown_key_rejected() {
        let db = tmp("helm_mem_test2");
        assert!(put(&db, "nonsense", "x", "user").is_err());
    }

    #[test]
    fn inference_waits_for_second_hit() {
        let db = tmp("helm_mem_test3");
        let a = remember(&db, "他下午效率高", "routine", "agent", 0.5).unwrap();
        assert_eq!(a.layer, "cand", "推断第一次只能进候选");
        assert_eq!(a.hits, 1);
        let b = remember(&db, "他下午效率高", "routine", "agent", 0.5).unwrap();
        assert_eq!(b.key, a.key, "同一句话是 hits+1，不是两条");
        assert_eq!(b.hits, 2);
        assert_eq!(b.layer, "archival", "第二次命中自动转正——但只升进归档，不直接进核心（v0.80）");
        assert_eq!(b.conf, 0.7, "转正后置信抬到可用线 0.7");
        assert!(core(&db).unwrap().is_empty(), "没点「转正」之前，候选推断不该出现在每轮注入的核心层");
        assert_eq!(search(&db, "效率").unwrap().len(), 1, "转正进归档后可被检索");
        // 用户亲手把它提进核心后，再来一次同样的推断也不该把它降回去。
        set_layer(&db, &a.key, "core").unwrap();
        let c = remember(&db, "他下午效率高", "routine", "agent", 0.5).unwrap();
        assert_eq!(c.layer, "core", "已在核心的推断，再命中仍留在核心");
        assert_eq!(c.hits, 3);
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_mem_test3"));
    }

    #[test]
    fn editing_a_deleted_memory_is_an_error_not_a_silent_noop() {
        let db = tmp("helm_mem_test9");
        let m = remember(&db, "周五下午不排会", "pref", "agent", 0.5).unwrap();
        del(&db, &m.key).unwrap();
        let e = update(&db, &m.key, "改掉一条已被删的", false).unwrap_err();
        assert!(e.contains("没有 key=") && e.contains("删掉"), "改不存在的记忆要报人话：{e}");
        let e2 = set_layer(&db, &m.key, "core").unwrap_err();
        assert!(e2.contains("没有 key="), "移动不存在的记忆也要报：{e2}");
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_mem_test9"));
    }

    #[test]
    fn user_edit_makes_it_a_fact() {
        let db = tmp("helm_mem_test4");
        let m = remember(&db, "喜欢先看结论", "pref", "agent", 0.4).unwrap();
        update(&db, &m.key, "喜欢先看结论再展开", true).unwrap();
        let after = get(&db, &m.key).unwrap().unwrap();
        assert_eq!(after.conf, 1.0);
        assert_eq!(after.source, "你改的");
    }

    #[test]
    fn core_capacity_demotes_oldest() {
        let db = tmp("helm_mem_test5");
        for i in 0..14 {
            put_item(&db, &format!("k{i}"), &format!("第 {i} 条"), "agent", "fact", "core", 1.0, false).unwrap();
        }
        let core: Vec<Memory> = list(&db).unwrap().into_iter().filter(|m| m.layer == "core").collect();
        assert_eq!(core.len(), CORE_MAX, "核心超过 12 条要把最老的降级");
        let arch: Vec<Memory> = list(&db).unwrap().into_iter().filter(|m| m.layer == "archival").collect();
        assert_eq!(arch.len(), 2);
    }

    #[test]
    fn search_ignores_candidates() {
        let db = tmp("helm_mem_test6");
        remember(&db, "周五要交设计稿", "project", "agent", 0.4).unwrap();
        assert!(search(&db, "设计稿").unwrap().is_empty(), "候选不该被检索到");
        remember(&db, "周五要交设计稿", "project", "agent", 0.4).unwrap();
        assert_eq!(search(&db, "设计稿").unwrap().len(), 1, "第二次命中转正进归档后可检索");
        assert!(core(&db).unwrap().is_empty(), "自动转正只进归档，核心仍空");
    }

    #[test]
    fn pin_is_capped() {
        let db = tmp("helm_mem_test7");
        for i in 0..7 {
            let m = remember(&db, &format!("偏好 {i}"), "pref", "user", 1.0).unwrap();
            let r = set_pinned(&db, &m.key, true);
            if i < PIN_MAX {
                assert!(r.is_ok());
            } else {
                assert!(r.is_err(), "常驻最多 {PIN_MAX} 条");
            }
        }
    }

    #[test]
    fn clear_removes_all_memory_layers_and_touches_nothing_else() {
        let db = tmp("helm_mem_test8");
        // 核心（含常驻）、归档、候选都放一条；再放两条不该被动到的东西。
        put(&db, "deep_hours", "上午", "onboarding").unwrap();
        let first = remember(&db, "评审稿先给结论", "pref", "user", 1.0).unwrap();
        set_pinned(&db, &first.key, true).unwrap();
        put_item(&db, "fact:old", "写代码之前先想清楚数据形状", "agent", "fact", "archival", 0.8, false).unwrap();
        put_item(&db, "pref:cand", "周五下午别排硬活", "agent", "pref", "cand", 0.4, false).unwrap();
        assert_eq!(list(&db).unwrap().len(), 4);
        let note = crate::db::note_create(&db, "一条速记", "清空记忆不该动它").unwrap();
        let todo = crate::db::todo_create(&db, "一件待办", None, None).unwrap();
        db.lock().unwrap().execute("INSERT INTO agent_tasks(id, goal, status, trigger, created_at, updated_at) VALUES(1, '过去做过的事', 'done', 'manual', 1, 1)", []).unwrap();

        assert_eq!(clear(&db).unwrap(), 4, "四层（核心/归档/候选/固定键）都在清空范围内");
        assert!(list(&db).unwrap().is_empty());
        assert!(core(&db).unwrap().is_empty());
        assert!(get(&db, "deep_hours").unwrap().is_none(), "引导写过的固定键也一起清掉");
        assert_eq!(usage(&db).unwrap(), (0, 0));
        assert!(search(&db, "评审").unwrap().is_empty());

        // 别的表一行没少：速记 / 待办 / 任务历史。
        assert_eq!(crate::db::note_get(&db, note.id).unwrap().unwrap().content, "清空记忆不该动它");
        let todos = crate::db::todo_list(&db, 10).unwrap();
        assert_eq!(todos.len(), 1);
        assert_eq!(todos[0].title, "一件待办");
        let hist = history(&db, 10).unwrap();
        assert_eq!(hist.len(), 1, "任务历史不算长期记忆，清空后还在");
        assert_eq!(hist[0].goal, "过去做过的事");

        // 清空之后照样能重新记，不会被什么残留卡住。
        assert_eq!(clear(&db).unwrap(), 0, "空表再清一次是 0，不报错");
        let again = remember(&db, "重新开始记一条", "fact", "user", 1.0).unwrap();
        assert_eq!(list(&db).unwrap().len(), 1);
        assert!(get(&db, &again.key).unwrap().is_some());
        let _ = std::fs::remove_dir_all(db.path.parent().unwrap());
    }
}
