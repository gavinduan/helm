//! 全局搜索（ARCHITECTURE §7 / v0.41）：命令面板背后那一个 search_all。
//!
//! 六个来源，两种检索方式：
//! - 笔记 / 待办：先走各自的 FTS5 虚表（bm25 rank 加分），再用 LIKE 补子串命中——
//!   unicode61 把一整段连续中文当成一个 token，「设计稿」很难命中「移动端设计稿配色」，
//!   只靠 MATCH 会漏掉大部分中文。两边按 id 合并去重。
//! - 应用 / 剪贴板 / 日历 / 记忆：量小且没建索引，直接 LIKE（转义 % _ \）。
//!
//! 多词查询按「全部词都出现」取交集（AND）。高亮与片段在这里算好（按字符切，不按字节），
//! 前端只负责把 hit=true 的段包一层 <mark>——这样中英文混排、大小写折叠、截断省略号的
//! 位置都只有一处真相，也方便单测。

use std::cmp::Ordering;

use rusqlite::{params, params_from_iter, types::Value};
use serde::Serialize;

use crate::db::Db;

/// 一段文字。hit=true 表示这一段命中了查询里的某个词。
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Seg {
    pub text: String,
    pub hit: bool,
}

/// 一条统一结果。六种 kind 共用这一个结构，前端拿 kind + id（记忆用 key）决定打开到哪儿。
#[derive(Serialize, Clone, Debug)]
pub struct Hit {
    /// note / todo / clip / app / event / memory
    pub kind: String,
    /// 行 id。记忆没有数字 id，恒为 0，改用 key 定位。
    pub id: i64,
    /// 前端列表 key：note-12 / todo-3 / clip-8 / app-1 / event-5 / memory-<记忆的 key>。
    pub key: String,
    /// 纯文本标题（展示用，可能带省略号）。记忆 / 剪贴板这类整条就是内容的，命中词落在标题上。
    pub title: String,
    /// 纯文本片段（笔记正文 / 待办备注 / 日历备注里命中的那一段）。没有副文本的来源为空串。
    pub snippet: String,
    /// 标题按命中切好的段；text 拼起来 === title。
    pub title_parts: Vec<Seg>,
    /// 片段按命中切好的段；text 拼起来 === snippet。
    pub snippet_parts: Vec<Seg>,
    /// 相关度。跨来源可直接比较大小：来源底分 + 标题/正文命中质量 + FTS 加分。
    pub score: f64,
    /// 时间：笔记/待办/记忆=updated_at，剪贴板=created_at，应用=last_launched_at，日历=start_at。
    pub ts: i64,
    /// 记忆所在层 core / archival / cand（其他来源为 null）。
    pub memory_layer: Option<String>,
    /// 剪贴板类型 text / link / code / image / file（其他来源为 null）。
    pub clip_kind: Option<String>,
    /// 应用分类 / 日历分类 work / personal / reminder。
    pub category: Option<String>,
    /// 待办是否已完成（其他来源为 null）。
    pub done: Option<bool>,
}

#[derive(Default)]
struct Extra {
    memory_layer: Option<String>,
    clip_kind: Option<String>,
    category: Option<String>,
    done: Option<bool>,
}

// 各来源的底分：只是同质量时的先后偏好，真正拉开差距的是标题/正文命中质量（最高 46 分）。
const W_NOTE: f64 = 6.0;
const W_TODO: f64 = 5.0;
const W_APP: f64 = 4.0;
const W_MEMORY: f64 = 4.0;
const W_EVENT: f64 = 3.5;
const W_CLIP: f64 = 2.0;

/// 分页（v0.48）：每个来源一次最多取这么多候选，再全局排序后切页。
/// 为什么不是每个来源各取 offset+limit：全局次序是「分数 → 时间 → key」，
/// 与来源内部的次序不同，只取一页大小的候选会让第 2 页漏掉某些来源里的高分项。
/// 桌面库很小（笔记几十、应用几百），4000 条候选足够覆盖；极端 offset 时按需放大到 2 万。
const CANDIDATE_CAP: i64 = 4000;

/// 来源筛选：None / 空串 / "all" = 六类都要；其余必须是六个 kind 之一。
fn kind_of(kind: Option<&str>) -> Result<Option<&'static str>, String> {
    match kind.unwrap_or("").trim() {
        "" | "all" => Ok(None),
        "note" => Ok(Some("note")),
        "todo" => Ok(Some("todo")),
        "clip" => Ok(Some("clip")),
        "app" => Ok(Some("app")),
        "event" => Ok(Some("event")),
        "memory" => Ok(Some("memory")),
        other => Err(format!("不支持的搜索来源：{other}")),
    }
}

/// 跨六个来源统一检索。空查询（或只有空白）返回空表，不返回「全部」——面板空着时自有建议行。
/// 保留 v0.41 的签名给测试与旧调用方；等价于不带来源筛选、从第 0 条开始的一页。
#[cfg_attr(not(test), allow(dead_code))]
pub fn search_all(db: &Db, q: &str, limit: i64) -> Result<Vec<Hit>, String> {
    search_all_page(db, q, None, 0, limit)
}

/// 带来源筛选与偏移的一页结果（v0.48）。
/// 先取每个来源的全部候选（上限内）→ 全局排序 → skip(offset).take(limit)，
/// 因此同一查询连续翻页不重不漏，单类档位也不必再多取 200 条在前端过滤。
pub fn search_all_page(
    db: &Db,
    q: &str,
    kind: Option<&str>,
    offset: i64,
    limit: i64,
) -> Result<Vec<Hit>, String> {
    let kind = kind_of(kind)?;
    let terms = terms_of(q);
    if terms.is_empty() || limit <= 0 {
        return Ok(vec![]);
    }
    let full = flat(q).to_lowercase();
    let cap = CANDIDATE_CAP.max(offset.max(0).saturating_add(limit)).min(20_000);
    let want = |k: &str| kind.map_or(true, |x| x == k);
    let mut hits: Vec<Hit> = Vec::new();
    if want("note") {
        hits.extend(search_notes(db, &terms, &full, cap)?);
    }
    if want("todo") {
        hits.extend(search_todos(db, &terms, &full, cap)?);
    }
    if want("clip") {
        hits.extend(search_clips(db, &terms, &full, cap)?);
    }
    if want("app") {
        hits.extend(search_apps(db, &terms, &full, cap)?);
    }
    if want("event") {
        hits.extend(search_events(db, &terms, &full, cap)?);
    }
    if want("memory") {
        hits.extend(search_memories(db, &terms, &full, cap)?);
    }
    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(Ordering::Equal)
            .then_with(|| b.ts.cmp(&a.ts))
            .then_with(|| a.key.cmp(&b.key))
    });
    let start = offset.max(0) as usize;
    Ok(hits.into_iter().skip(start).take(limit as usize).collect())
}

// ------------------------------------------------------------------ 六个来源

fn search_notes(db: &Db, terms: &[String], full: &str, limit: i64) -> Result<Vec<Hit>, String> {
    struct Row {
        id: i64,
        title: String,
        content: String,
        updated_at: i64,
        fts: bool,
    }
    let conn = db.lock()?;
    // 1) FTS5：整词命中交给索引排 rank。FTS 出任何错（语法、虚表损坏）都不该拖垮整次搜索，
    //    它只是加分项，下面 LIKE 照样把子串命中的捞回来。
    let mut rows: Vec<Row> = Vec::new();
    let fts_rows: Vec<(i64, String, String, i64)> = if let Some(expr) = fts_expr(terms) {
        let got = (|| -> Result<Vec<(i64, String, String, i64)>, rusqlite::Error> {
            let mut st = conn.prepare(
                "SELECT n.id, n.title, n.content, n.updated_at
                 FROM notes_fts f JOIN notes n ON n.id = f.rowid
                 WHERE f MATCH ?1 AND n.deleted_at IS NULL
                 ORDER BY rank LIMIT ?2",
            )?;
            let mapped = st.query_map(params![expr, limit.saturating_mul(2)], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?;
            mapped.collect()
        })();
        got.unwrap_or_default()
    } else {
        Vec::new()
    };
    for (id, title, content, updated_at) in fts_rows {
        rows.push(Row { id, title, content, updated_at, fts: true });
    }
    // 2) LIKE：每个词都要在标题或正文里出现（子串，中文友好）。
    let mut sql = String::from("SELECT id, title, content, updated_at FROM notes WHERE deleted_at IS NULL");
    let mut args: Vec<Value> = Vec::new();
    for t in terms {
        sql.push_str(" AND (title LIKE ? ESCAPE '\\' OR content LIKE ? ESCAPE '\\')");
        let p = Value::Text(like(t));
        args.push(p.clone());
        args.push(p);
    }
    sql.push_str(" ORDER BY updated_at DESC, id ASC LIMIT ?");
    args.push(Value::Integer(limit));
    let mut st = conn.prepare(&sql).map_err(|e| format!("搜索笔记失败：{e}"))?;
    let mapped = st
        .query_map(params_from_iter(args.iter()), |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?))
        })
        .map_err(|e| format!("搜索笔记失败：{e}"))?;
    for r in mapped.flatten() {
        if let Some(pos) = rows.iter().position(|x| x.id == r.0) {
            let f = rows[pos].fts;
            rows[pos] = Row { id: r.0, title: r.1, content: r.2, updated_at: r.3, fts: f };
        } else {
            rows.push(Row { id: r.0, title: r.1, content: r.2, updated_at: r.3, fts: false });
        }
    }
    // FTS 的 unicode61 会把「100%」折成 token 100 去匹配「1000」、还会去掉变音符号——
    // 索引只负责加分，能不能进结果以「每个词都是字面子串」为准，与 LIKE 路径同一把尺。
    rows.retain(|r| {
        let t = r.title.to_lowercase();
        let c = r.content.to_lowercase();
        terms.iter().all(|term| {
            let n = term.to_lowercase();
            t.contains(&n) || c.contains(&n)
        })
    });

    let mut out = Vec::new();
    for r in rows {
        let title_src = flat(&r.title);
        let body_src = flat(&r.content);
        // 没标题的笔记拿正文开头当标题——列表里不能出现一行空白。
        let (display_title, snippet, q_title) = if title_src.is_empty() {
            let t = excerpt(&body_src, terms, 16, 52);
            (t.clone(), String::new(), t)
        } else {
            let t = fit(&title_src, terms, 80);
            let s = if body_src.is_empty() { String::new() } else { excerpt(&body_src, terms, 14, 46) };
            (t, s, title_src.clone())
        };
        let score = W_NOTE + quality(&q_title, &body_src, terms, full, r.fts);
        out.push(make_hit(
            "note",
            r.id,
            format!("note-{}", r.id),
            display_title,
            snippet,
            terms,
            score,
            r.updated_at,
            Extra::default(),
        ));
    }
    Ok(out)
}

fn search_todos(db: &Db, terms: &[String], full: &str, limit: i64) -> Result<Vec<Hit>, String> {
    struct Row {
        id: i64,
        title: String,
        note: Option<String>,
        completed_at: Option<i64>,
        updated_at: i64,
        fts: bool,
    }
    let conn = db.lock()?;
    let mut rows: Vec<Row> = Vec::new();
    let fts_rows: Vec<(i64, String, Option<String>, Option<i64>, i64)> = if let Some(expr) = fts_expr(terms) {
        let got = (|| -> Result<Vec<(i64, String, Option<String>, Option<i64>, i64)>, rusqlite::Error> {
            let mut st = conn.prepare(
                "SELECT t.id, t.title, t.note, t.completed_at, t.updated_at
                 FROM todos_fts f JOIN todos t ON t.id = f.rowid
                 WHERE f MATCH ?1 ORDER BY rank LIMIT ?2",
            )?;
            let mapped = st.query_map(params![expr, limit.saturating_mul(2)], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?;
            mapped.collect()
        })();
        got.unwrap_or_default()
    } else {
        Vec::new()
    };
    for (id, title, note, completed_at, updated_at) in fts_rows {
        rows.push(Row { id, title, note, completed_at, updated_at, fts: true });
    }
    let mut sql = String::from("SELECT id, title, note, completed_at, updated_at FROM todos WHERE 1=1");
    let mut args: Vec<Value> = Vec::new();
    for t in terms {
        sql.push_str(" AND (title LIKE ? ESCAPE '\\' OR IFNULL(note, '') LIKE ? ESCAPE '\\')");
        let p = Value::Text(like(t));
        args.push(p.clone());
        args.push(p);
    }
    sql.push_str(" ORDER BY updated_at DESC, id ASC LIMIT ?");
    args.push(Value::Integer(limit));
    let mut st = conn.prepare(&sql).map_err(|e| format!("搜索待办失败：{e}"))?;
    let mapped = st
        .query_map(params_from_iter(args.iter()), |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<i64>>(3)?, r.get::<_, i64>(4)?))
        })
        .map_err(|e| format!("搜索待办失败：{e}"))?;
    for r in mapped.flatten() {
        if let Some(pos) = rows.iter().position(|x| x.id == r.0) {
            let f = rows[pos].fts;
            rows[pos] = Row { id: r.0, title: r.1, note: r.2, completed_at: r.3, updated_at: r.4, fts: f };
        } else {
            rows.push(Row { id: r.0, title: r.1, note: r.2, completed_at: r.3, updated_at: r.4, fts: false });
        }
    }
    rows.retain(|r| {
        let t = r.title.to_lowercase();
        let n = r.note.as_deref().unwrap_or("").to_lowercase();
        terms.iter().all(|term| {
            let x = term.to_lowercase();
            t.contains(&x) || n.contains(&x)
        })
    });
    let mut out = Vec::new();
    for r in rows {
        let title_src = flat(&r.title);
        let body_src = flat(r.note.as_deref().unwrap_or(""));
        let display_title = if title_src.is_empty() { "（无标题待办）".to_string() } else { fit(&title_src, terms, 80) };
        let snippet = if body_src.is_empty() { String::new() } else { excerpt(&body_src, terms, 14, 46) };
        let q_title = if title_src.is_empty() { display_title.clone() } else { title_src.clone() };
        let score = W_TODO + quality(&q_title, &body_src, terms, full, r.fts);
        let extra = Extra { done: Some(r.completed_at.is_some()), ..Extra::default() };
        out.push(make_hit(
            "todo",
            r.id,
            format!("todo-{}", r.id),
            display_title,
            snippet,
            terms,
            score,
            r.updated_at,
            extra,
        ));
    }
    Ok(out)
}

fn search_clips(db: &Db, terms: &[String], full: &str, limit: i64) -> Result<Vec<Hit>, String> {
    let conn = db.lock()?;
    let mut sql = String::from("SELECT id, kind, content, created_at FROM clips WHERE content IS NOT NULL");
    let mut args: Vec<Value> = Vec::new();
    for t in terms {
        sql.push_str(" AND content LIKE ? ESCAPE '\\'");
        args.push(Value::Text(like(t)));
    }
    // 固定的在前，其余新的在前；和剪贴板页的次序一致。
    sql.push_str(" ORDER BY pinned DESC, created_at DESC, id ASC LIMIT ?");
    args.push(Value::Integer(limit));
    let mut st = conn.prepare(&sql).map_err(|e| format!("搜索剪贴板失败：{e}"))?;
    let mapped = st
        .query_map(params_from_iter(args.iter()), |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?))
        })
        .map_err(|e| format!("搜索剪贴板失败：{e}"))?;
    let mut out = Vec::new();
    for (id, kind, content, created_at) in mapped.flatten() {
        let text = flat(&content);
        if text.is_empty() {
            continue;
        }
        let title = excerpt(&text, terms, 16, 52);
        let score = W_CLIP + quality(&text, "", terms, full, false);
        let extra = Extra { clip_kind: Some(kind), ..Extra::default() };
        out.push(make_hit("clip", id, format!("clip-{id}"), title, String::new(), terms, score, created_at, extra));
    }
    Ok(out)
}

fn search_apps(db: &Db, terms: &[String], full: &str, limit: i64) -> Result<Vec<Hit>, String> {
    let conn = db.lock()?;
    let mut sql = String::from("SELECT id, name, category, launch_count, last_launched_at FROM apps WHERE 1=1");
    let mut args: Vec<Value> = Vec::new();
    for t in terms {
        sql.push_str(" AND name LIKE ? ESCAPE '\\'");
        args.push(Value::Text(like(t)));
    }
    sql.push_str(" ORDER BY launch_count DESC, name ASC LIMIT ?");
    args.push(Value::Integer(limit));
    let mut st = conn.prepare(&sql).map_err(|e| format!("搜索应用失败：{e}"))?;
    let mapped = st
        .query_map(params_from_iter(args.iter()), |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, Option<i64>>(4)?,
            ))
        })
        .map_err(|e| format!("搜索应用失败：{e}"))?;
    let mut out = Vec::new();
    for (id, name, category, launch_count, last_launched) in mapped.flatten() {
        let name_src = flat(&name);
        let title = fit(&name_src, terms, 60);
        // 很少用的应用在底分上让一点，常用应用同名时排前面。
        let freq = (launch_count.max(0) as f64).min(20.0) * 0.15;
        let score = W_APP + freq + quality(&name_src, "", terms, full, false);
        let category = category.filter(|c| !c.trim().is_empty());
        let extra = Extra { category, ..Extra::default() };
        out.push(make_hit(
            "app",
            id,
            format!("app-{id}"),
            title,
            String::new(),
            terms,
            score,
            last_launched.unwrap_or(0),
            extra,
        ));
    }
    Ok(out)
}

fn search_events(db: &Db, terms: &[String], full: &str, limit: i64) -> Result<Vec<Hit>, String> {
    let conn = db.lock()?;
    let mut sql = String::from("SELECT id, title, start_at, category, note FROM events WHERE 1=1");
    let mut args: Vec<Value> = Vec::new();
    for t in terms {
        sql.push_str(" AND (title LIKE ? ESCAPE '\\' OR IFNULL(note, '') LIKE ? ESCAPE '\\')");
        let p = Value::Text(like(t));
        args.push(p.clone());
        args.push(p);
    }
    sql.push_str(" ORDER BY start_at DESC, id ASC LIMIT ?");
    args.push(Value::Integer(limit));
    let mut st = conn.prepare(&sql).map_err(|e| format!("搜索日历失败：{e}"))?;
    let mapped = st
        .query_map(params_from_iter(args.iter()), |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
            ))
        })
        .map_err(|e| format!("搜索日历失败：{e}"))?;
    let mut out = Vec::new();
    for (id, title, start_at, category, note) in mapped.flatten() {
        let title_src = flat(&title);
        let body_src = flat(note.as_deref().unwrap_or(""));
        let display_title = if title_src.is_empty() { "（无标题日程）".to_string() } else { fit(&title_src, terms, 80) };
        let snippet = if body_src.is_empty() { String::new() } else { excerpt(&body_src, terms, 14, 46) };
        let score = W_EVENT + quality(&title_src, &body_src, terms, full, false);
        let extra = Extra { category: Some(category), ..Extra::default() };
        out.push(make_hit(
            "event",
            id,
            format!("event-{id}"),
            display_title,
            snippet,
            terms,
            score,
            start_at,
            extra,
        ));
    }
    Ok(out)
}

fn search_memories(db: &Db, terms: &[String], full: &str, limit: i64) -> Result<Vec<Hit>, String> {
    let conn = db.lock()?;
    let mut sql = String::from("SELECT key, value, layer, updated_at FROM memory WHERE 1=1");
    let mut args: Vec<Value> = Vec::new();
    for t in terms {
        sql.push_str(" AND value LIKE ? ESCAPE '\\'");
        args.push(Value::Text(like(t)));
    }
    // 常驻优先、新的在前；候选层也搜——「它把我什么话记成了候选」同样该找得到。
    sql.push_str(" ORDER BY pinned DESC, updated_at DESC, key ASC LIMIT ?");
    args.push(Value::Integer(limit));
    let mut st = conn.prepare(&sql).map_err(|e| format!("搜索记忆失败：{e}"))?;
    let mapped = st
        .query_map(params_from_iter(args.iter()), |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?))
        })
        .map_err(|e| format!("搜索记忆失败：{e}"))?;
    let mut out = Vec::new();
    for (key, value, layer, updated_at) in mapped.flatten() {
        let text = flat(&value);
        if text.is_empty() {
            continue;
        }
        let title = excerpt(&text, terms, 16, 52);
        let score = W_MEMORY + quality(&text, "", terms, full, false);
        let extra = Extra { memory_layer: Some(layer), ..Extra::default() };
        out.push(make_hit("memory", 0, format!("memory-{key}"), title, String::new(), terms, score, updated_at, extra));
    }
    Ok(out)
}

// ------------------------------------------------------------------ 打分 / 文本工具

fn make_hit(
    kind: &str,
    id: i64,
    key: String,
    title: String,
    snippet: String,
    terms: &[String],
    score: f64,
    ts: i64,
    extra: Extra,
) -> Hit {
    let title_parts = parts(&title, terms);
    let snippet_parts = if snippet.is_empty() { Vec::new() } else { parts(&snippet, terms) };
    Hit {
        kind: kind.to_string(),
        id,
        key,
        title,
        snippet,
        title_parts,
        snippet_parts,
        score: (score * 100.0).round() / 100.0,
        ts,
        memory_layer: extra.memory_layer,
        clip_kind: extra.clip_kind,
        category: extra.category,
        done: extra.done,
    }
}

/// 命中质量：标题（整句/前缀/包含/含全部词）> 正文命中；FTS 命中再加一点。
fn quality(title: &str, body: &str, terms: &[String], full: &str, fts: bool) -> f64 {
    let t = title.to_lowercase();
    let b = body.to_lowercase();
    let all_in_title = !terms.is_empty() && terms.iter().all(|x| t.contains(&x.to_lowercase()));
    let all_in_body = !terms.is_empty() && terms.iter().all(|x| b.contains(&x.to_lowercase()));
    let mut s = 0.0;
    if !full.is_empty() && t == full {
        s += 46.0;
    } else if !full.is_empty() && t.starts_with(full) {
        s += 38.0;
    } else if !full.is_empty() && t.contains(full) {
        s += 30.0;
    } else if all_in_title {
        s += 24.0;
    }
    if !full.is_empty() && b.contains(full) {
        s += 12.0;
    } else if all_in_body {
        s += 8.0;
    }
    if fts {
        s += 8.0;
    }
    s
}

/// 查词：按空白切，去掉控制字符，丢掉空项。
fn terms_of(q: &str) -> Vec<String> {
    q.split_whitespace()
        .map(|t| t.chars().filter(|c| !c.is_control()).collect::<String>())
        .filter(|t| !t.is_empty())
        .collect()
}

/// 压成一行：换行/制表/连续空格都折叠成一个空格，首尾去掉。片段与标题都先过这一道。
fn flat(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 给 LIKE 的 %term%：用户写的 % _ \ 是字面量，不是通配符。
fn like(term: &str) -> String {
    let mut out = String::from("%");
    for c in term.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('%');
    out
}

/// 每个词包成 FTS5 的短语（引号内的 - * OR 都是字面量）；引号本身换成空格。
fn fts_expr(terms: &[String]) -> Option<String> {
    let parts: Vec<String> = terms
        .iter()
        .filter_map(|t| {
            let clean: String = t.chars().map(|c| if c == '"' || c.is_control() { ' ' } else { c }).collect();
            let clean = clean.trim();
            if clean.is_empty() {
                None
            } else {
                Some(format!("\"{clean}\""))
            }
        })
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

/// 小写折叠后的字符流 + 每个原字符在折叠流里的起点（末尾多一个总长哨兵）。
/// 大多数文字逐字符 1:1；个别字符小写后会变长（如 İ），所以不能直接拿折叠流的索引当原索引。
fn folded(text: &str) -> (Vec<char>, Vec<usize>) {
    let mut hay = Vec::new();
    let mut starts = Vec::new();
    for ch in text.chars() {
        starts.push(hay.len());
        hay.extend(ch.to_lowercase());
    }
    starts.push(hay.len());
    (hay, starts)
}

/// 所有命中区间（原文字符索引，半开），大小写不敏感、不重叠、已合并排序。
fn find_spans(text: &str, terms: &[String]) -> Vec<(usize, usize)> {
    let (hay, starts) = folded(text);
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for term in terms {
        let needle: Vec<char> = term.to_lowercase().chars().collect();
        if needle.is_empty() || needle.len() > hay.len() {
            continue;
        }
        let mut from = 0usize;
        while from + needle.len() <= hay.len() {
            if hay[from..from + needle.len()] == needle[..] {
                // 折叠区间 [from, end) → 原文区间 [a, b)
                let a = starts.partition_point(|&s| s <= from) - 1;
                let end_folded = from + needle.len();
                let b = starts.partition_point(|&s| s < end_folded);
                if b > a {
                    spans.push((a, b.min(starts.len().saturating_sub(1))));
                }
                from = end_folded;
            } else {
                from += 1;
            }
        }
    }
    spans.sort();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (a, b) in spans {
        if let Some(last) = merged.last_mut() {
            if a <= last.1 {
                if b > last.1 {
                    last.1 = b;
                }
                continue;
            }
        }
        merged.push((a, b));
    }
    merged
}

/// 按命中把文字切成普通段与高亮段；拼回去与原文完全相等。
fn parts(text: &str, terms: &[String]) -> Vec<Seg> {
    let chars: Vec<char> = text.chars().collect();
    let spans = find_spans(text, terms);
    let mut out: Vec<Seg> = Vec::new();
    let mut pos = 0usize;
    for (a, b) in spans {
        let a = a.min(chars.len());
        let b = b.min(chars.len());
        if a > pos {
            out.push(Seg { text: chars[pos..a].iter().collect(), hit: false });
        }
        if b > a {
            out.push(Seg { text: chars[a..b].iter().collect(), hit: true });
        }
        pos = pos.max(b);
    }
    if pos < chars.len() {
        out.push(Seg { text: chars[pos..].iter().collect(), hit: false });
    }
    out
}

/// 截一段窗口（按字符，不按字节）。有命中时窗口围绕第一处命中，否则取开头；
/// 窗口外有内容就加省略号。短文本原样返回。
fn excerpt(text: &str, terms: &[String], before: usize, after: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let total = chars.len();
    let win = before.saturating_add(after).max(1);
    if total <= win {
        return text.to_string();
    }
    let spans = find_spans(text, terms);
    let (start, end) = match spans.first() {
        Some(&(a, b)) => {
            let mut s = a.saturating_sub(before);
            let e = b.saturating_add(after).min(total);
            if e - s < win {
                s = e.saturating_sub(win);
            }
            (s.min(total), e)
        }
        None => (0, win.min(total)),
    };
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    out.extend(chars[start..end].iter());
    if end < total {
        out.push('…');
    }
    out
}

/// 标题：短的原样；超长的居中截一段，尽量让命中词留在可见处。
fn fit(text: &str, terms: &[String], max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let before = max / 3;
        excerpt(text, terms, before, max - before)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{migrate, now_ms, todo_create, todo_toggle, Db};
    use rusqlite::Connection;
    use std::path::PathBuf;
    use std::sync::Mutex;

    fn mem() -> Db {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        Db { conn: Mutex::new(conn), path: PathBuf::from(":memory:"), portable: false }
    }

    fn kinds(hits: &[Hit]) -> Vec<&str> {
        hits.iter().map(|h| h.kind.as_str()).collect()
    }

    fn joined(segs: &[Seg]) -> String {
        segs.iter().map(|s| s.text.as_str()).collect()
    }

    fn hits_text(segs: &[Seg]) -> Vec<String> {
        segs.iter().filter(|s| s.hit).map(|s| s.text.clone()).collect()
    }

    #[test]
    fn cjk_substring_hit_has_highlight_segments() {
        let db = mem();
        let n = crate::db::note_create(&db, "周会纪要", "周五下午讨论移动端设计稿的配色与间距").unwrap();
        let hits = search_all(&db, "设计稿", 20).unwrap();
        let h = hits.iter().find(|h| h.kind == "note" && h.id == n.id).expect("中文子串应命中（unicode61 切不出子词，LIKE 补上）");
        assert_eq!(h.title, "周会纪要");
        assert!(h.snippet.contains("设计稿"));
        assert_eq!(joined(&h.title_parts), h.title);
        assert_eq!(joined(&h.snippet_parts), h.snippet);
        assert_eq!(hits_text(&h.snippet_parts), vec!["设计稿".to_string()]);
        assert_eq!(h.key, format!("note-{}", n.id));
        assert!(h.ts >= n.created_at);
    }

    #[test]
    fn title_prefix_outranks_body_match() {
        let db = mem();
        let a = crate::db::note_create(&db, "咖啡豆采购清单", "周末去店里").unwrap();
        let b = crate::db::note_create(&db, "周末计划", "顺路买咖啡豆，再去取快递").unwrap();
        let hits = search_all(&db, "咖啡豆", 20).unwrap();
        let ia = hits.iter().position(|h| h.id == a.id).unwrap();
        let ib = hits.iter().position(|h| h.id == b.id).unwrap();
        assert!(ia < ib, "标题命中的应排在只有正文命中的前面");
        let ha = &hits[ia];
        assert!(hits_text(&ha.title_parts).contains(&"咖啡豆".to_string()));
        let hb = &hits[ib];
        assert!(hits_text(&hb.title_parts).is_empty());
        assert_eq!(hits_text(&hb.snippet_parts), vec!["咖啡豆".to_string()]);
        assert!(ha.score > hb.score);
    }

    #[test]
    fn exact_title_match_scores_highest() {
        let db = mem();
        let exact = crate::db::note_create(&db, "速记", "").unwrap();
        let partial = crate::db::note_create(&db, "速记模板整理", "").unwrap();
        let hits = search_all(&db, "速记", 20).unwrap();
        let ie = hits.iter().position(|h| h.id == exact.id).unwrap();
        let ip = hits.iter().position(|h| h.id == partial.id).unwrap();
        assert!(ie < ip);
        // 没标题的笔记：拿正文开头当标题，不能出现空行
        let untitled = crate::db::note_create(&db, "", "一条没有标题的速记内容").unwrap();
        let hits = search_all(&db, "速记内容", 20).unwrap();
        let h = hits.iter().find(|h| h.id == untitled.id).unwrap();
        assert!(h.title.contains("速记内容"));
        assert!(hits_text(&h.title_parts).contains(&"速记内容".to_string()));
    }

    #[test]
    fn trashed_notes_are_not_returned() {
        let db = mem();
        let n = crate::db::note_create(&db, "临时草稿", "要删掉的内容").unwrap();
        let keep = crate::db::note_create(&db, "保留草稿", "要留下的内容").unwrap();
        crate::db::note_trash(&db, n.id).unwrap();
        let hits = search_all(&db, "草稿", 20).unwrap();
        assert!(hits.iter().any(|h| h.kind == "note" && h.id == keep.id));
        assert!(!hits.iter().any(|h| h.id == n.id));
    }

    #[test]
    fn todo_done_state_and_note_match() {
        let db = mem();
        let t = todo_create(&db, "交季度总结", None, None).unwrap();
        db.lock().unwrap().execute("UPDATE todos SET note=?2 WHERE id=?1", params![t.id, "把总结发给评审组"]).unwrap();
        let hits = search_all(&db, "评审组", 20).unwrap();
        let h = hits.iter().find(|h| h.kind == "todo" && h.id == t.id).expect("待办备注应被搜到");
        assert_eq!(h.done, Some(false));
        assert_eq!(h.title, "交季度总结");
        assert_eq!(hits_text(&h.snippet_parts), vec!["评审组".to_string()]);
        todo_toggle(&db, t.id, Some(true)).unwrap();
        let hits = search_all(&db, "季度总结", 20).unwrap();
        let h = hits.iter().find(|h| h.kind == "todo" && h.id == t.id).unwrap();
        assert_eq!(h.done, Some(true));
        assert!(hits_text(&h.title_parts).contains(&"季度总结".to_string()));
    }

    #[test]
    fn fts_expression_survives_punctuation_and_operators() {
        let db = mem();
        crate::db::note_create(&db, "a-b 与 OR 的笔记", "引号 \" 和括号 ) 都是字面量").unwrap();
        // 这些查询以前直接 MATCH 会报语法错；现在不能 Err，能 LIKE 命中的照样命中。
        for q in ["a-b", "\"OR\"", "f(", "%", "_", "\\", "NOT AND", "\"引号"] {
            let got = search_all(&db, q, 20);
            assert!(got.is_ok(), "查询 {q:?} 不该报错：{got:?}");
        }
        let hits = search_all(&db, "括号", 20).unwrap();
        assert_eq!(hits.len(), 1);
        let hits = search_all(&db, "引号", 20).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits_text(&hits[0].snippet_parts), vec!["引号".to_string()]);
        assert!(search_all(&db, "OR", 20).is_ok());
    }

    #[test]
    fn like_wildcards_are_literal() {
        let db = mem();
        let pct = crate::db::note_create(&db, "进度 100% 完成", "只剩收尾").unwrap();
        let other = crate::db::note_create(&db, "进度 1000 完成", "只剩收尾").unwrap();
        let under = crate::db::note_create(&db, "变量 a_b 的含义", "下划线").unwrap();
        let plain = crate::db::note_create(&db, "变量 axb 的含义", "没有下划线").unwrap();
        let hits = search_all(&db, "100%", 20).unwrap();
        assert!(hits.iter().any(|h| h.id == pct.id));
        assert!(!hits.iter().any(|h| h.id == other.id), "% 不能当通配符把 1000 也搜出来");
        let hits = search_all(&db, "a_b", 20).unwrap();
        assert!(hits.iter().any(|h| h.id == under.id));
        assert!(!hits.iter().any(|h| h.id == plain.id), "_ 不能当单字符通配符");
        // 单独一个 % 只能命中真有 % 的那条
        let hits = search_all(&db, "%", 20).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, pct.id);
    }

    #[test]
    fn multi_term_query_requires_all_terms() {
        let db = mem();
        let both = crate::db::note_create(&db, "设计稿评审", "周五下午三点，带打印版").unwrap();
        let only_one = crate::db::note_create(&db, "设计稿初稿", "周二上午").unwrap();
        let hits = search_all(&db, "设计稿 打印版", 20).unwrap();
        assert!(hits.iter().any(|h| h.id == both.id));
        assert!(!hits.iter().any(|h| h.id == only_one.id));
        // 两个词分别在标题和正文里也算
        let hits = search_all(&db, "评审 打印版", 20).unwrap();
        assert!(hits.iter().any(|h| h.id == both.id));
        // 大小写不敏感 + 命中段保留原文大小写
        crate::db::note_create(&db, "Rust Weekly", "borrow checker notes").unwrap();
        let hits = search_all(&db, "rust", 20).unwrap();
        let h = hits.iter().find(|h| h.title == "Rust Weekly").unwrap();
        assert_eq!(hits_text(&h.title_parts), vec!["Rust".to_string()]);
    }

    #[test]
    fn all_six_sources_are_searched_and_deduped() {
        let db = mem();
        let now = now_ms();
        crate::db::note_create(&db, "咖啡笔记", "手冲咖啡的水温").unwrap();
        let t = todo_create(&db, "买咖啡豆", None, None).unwrap();
        let clip = crate::clips::record_text(&db, "https://example.com/咖啡指南").unwrap().unwrap();
        db.lock()
            .unwrap()
            .execute(
                "INSERT INTO apps (name, kind, target, category, launch_count, last_launched_at) VALUES (?1, 'exe', ?2, ?3, 5, ?4)",
                params!["咖啡冲煮计时器", "C:/x/coffee.exe", "效率", now - 1000],
            )
            .unwrap();
        let app_id = db.lock().unwrap().last_insert_rowid();
        let ev = crate::events::create(&db, "咖啡品鉴会", now + 86_400_000, now + 86_400_000 + 3_600_000, false, "personal", Some("带一包耶加雪菲咖啡豆")).unwrap();
        let memo = crate::memory::put_item(&db, "pref:coffee", "早上先喝一杯手冲咖啡再开始工作", "user", "pref", "core", 1.0, true).unwrap();
        let cand = crate::memory::put_item(&db, "fact:cafe", "楼下咖啡店周三休息", "infer", "fact", "cand", 0.5, false).unwrap();

        let hits = search_all(&db, "咖啡", 50).unwrap();
        for k in ["note", "todo", "clip", "app", "event", "memory"] {
            assert!(kinds(&hits).contains(&k), "六个来源都该有结果，缺了 {k}：{:?}", kinds(&hits));
        }
        // 去重：每个 key 只出现一次
        let mut keys: Vec<&str> = hits.iter().map(|h| h.key.as_str()).collect();
        let total = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), total);

        let ch = hits.iter().find(|h| h.kind == "clip").unwrap();
        assert_eq!(ch.id, clip.id);
        assert_eq!(ch.clip_kind.as_deref(), Some("link"));
        assert!(ch.title.contains("咖啡指南"));
        assert!(!hits_text(&ch.title_parts).is_empty());

        let ah = hits.iter().find(|h| h.kind == "app").unwrap();
        assert_eq!(ah.id, app_id);
        assert_eq!(ah.category.as_deref(), Some("效率"));
        assert_eq!(ah.ts, now - 1000);

        let eh = hits.iter().find(|h| h.kind == "event").unwrap();
        assert_eq!(eh.id, ev.id);
        assert_eq!(eh.category.as_deref(), Some("personal"));
        assert_eq!(eh.ts, ev.start_at);
        assert!(hits_text(&eh.title_parts).contains(&"咖啡".to_string()));

        let mh = hits.iter().find(|h| h.kind == "memory" && h.memory_layer.as_deref() == Some("core")).unwrap();
        assert_eq!(mh.id, 0);
        assert_eq!(mh.key, format!("memory-{}", memo.key));
        assert!(mh.title.contains("手冲咖啡"));
        assert_eq!(hits_text(&mh.title_parts), vec!["咖啡".to_string()]);

        let mh2 = hits.iter().find(|h| h.memory_layer.as_deref() == Some("cand")).expect("候选层也该被搜到");
        assert!(mh2.key.ends_with(&cand.key));

        let th = hits.iter().find(|h| h.kind == "todo").unwrap();
        assert_eq!(th.id, t.id);
        assert_eq!(th.done, Some(false));
    }

    #[test]
    fn limit_truncates_and_order_is_stable() {
        let db = mem();
        for i in 0..8 {
            crate::db::note_create(&db, &format!("批量笔记 {i}"), "同一主题的内容").unwrap();
        }
        let all = search_all(&db, "批量笔记", 50).unwrap();
        assert_eq!(all.len(), 8);
        let two = search_all(&db, "批量笔记", 2).unwrap();
        assert_eq!(two.len(), 2);
        assert_eq!(two[0].key, all[0].key);
        assert_eq!(two[1].key, all[1].key);
        for w in all.windows(2) {
            assert!(w[0].score >= w[1].score);
            if w[0].score == w[1].score {
                assert!(w[0].ts >= w[1].ts);
            }
        }
    }

    #[test]
    fn empty_query_returns_nothing() {
        let db = mem();
        crate::db::note_create(&db, "有内容", "有内容").unwrap();
        assert!(search_all(&db, "", 20).unwrap().is_empty());
        assert!(search_all(&db, "   \t\n ", 20).unwrap().is_empty());
        assert!(search_all(&db, "内容", 0).unwrap().is_empty());
    }

    #[test]
    fn excerpt_centers_on_match_with_ellipsis_and_parts_reassemble() {
        let db = mem();
        let long_prefix: String = "前言部分先略过。".repeat(12);
        let long_suffix: String = "后记部分也略过。".repeat(12);
        let content = format!("{long_prefix}核心关键词藏在中段{long_suffix}");
        crate::db::note_create(&db, "长文", &content).unwrap();
        let hits = search_all(&db, "核心关键词", 20).unwrap();
        let h = hits.iter().find(|h| h.kind == "note").unwrap();
        assert!(h.snippet.chars().count() < 80, "片段应该截短而不是整段：{}", h.snippet.chars().count());
        assert!(h.snippet.starts_with('…') && h.snippet.ends_with('…'));
        assert!(h.snippet.contains("核心关键词"));
        assert_eq!(hits_text(&h.snippet_parts), vec!["核心关键词".to_string()]);
        assert_eq!(joined(&h.snippet_parts), h.snippet);
        assert!(!h.title.contains('…'));

        // 大小写不同的词都高亮；相邻/重叠命中合并且不丢字
        let segs = parts("aaa-bbb-ccc", &["aaa".into(), "bbb".into()]);
        assert_eq!(joined(&segs), "aaa-bbb-ccc");
        assert_eq!(hits_text(&segs), vec!["aaa".to_string(), "bbb".to_string()]);
        let segs = parts("abcd abcd", &["abcd".into(), "cd a".into()]);
        assert_eq!(joined(&segs), "abcd abcd");
        let segs = parts("", &["x".into()]);
        assert!(segs.is_empty());
        let segs = parts("没有命中", &["zzz".into()]);
        assert_eq!(segs, vec![Seg { text: "没有命中".into(), hit: false }]);

        // 换行压成空格后再算片段
        let hits = search_all(&db, "长文", 20).unwrap();
        assert!(hits.iter().any(|h| h.title == "长文"));
    }

    #[test]
    fn newline_whitespace_is_flattened() {
        let db = mem();
        crate::db::note_create(&db, "多行\n标题", "第一行\n第二行   关键词\n第三行").unwrap();
        let hits = search_all(&db, "关键词", 20).unwrap();
        let h = hits.iter().find(|h| h.kind == "note").unwrap();
        assert_eq!(h.title, "多行 标题");
        assert!(h.snippet.contains("第二行 关键词 第三行"));
        assert!(!h.snippet.contains('\n'));
    }

    #[test]
    fn pages_stitch_back_to_the_unpaginated_order() {
        let db = mem();
        for i in 0..7 {
            crate::db::note_create(&db, &format!("分页主题 笔记 {i}"), "同样的内容").unwrap();
        }
        let t = todo_create(&db, "分页主题 待办", None, None).unwrap();
        let all = search_all(&db, "分页主题", 50).unwrap();
        assert_eq!(all.len(), 8);
        // 3 + 3 + 2：每页顺序与整表一致，不重不漏。
        let mut stitched: Vec<Hit> = Vec::new();
        for off in [0i64, 3, 6] {
            let page = search_all_page(&db, "分页主题", None, off, 3).unwrap();
            assert!(page.len() <= 3);
            stitched.extend(page);
        }
        let keys: Vec<&str> = stitched.iter().map(|h| h.key.as_str()).collect();
        let expect: Vec<&str> = all.iter().map(|h| h.key.as_str()).collect();
        assert_eq!(keys, expect);
        // 越界页是空表，不是报错
        assert!(search_all_page(&db, "分页主题", None, 100, 3).unwrap().is_empty());
        // 负数偏移按 0 处理；负/零 limit 给空表
        assert_eq!(search_all_page(&db, "分页主题", None, -5, 2).unwrap()[0].key, all[0].key);
        assert!(search_all_page(&db, "分页主题", Some("note"), 0, 0).unwrap().is_empty());
        assert!(search_all_page(&db, "分页主题", Some("note"), 0, -1).unwrap().is_empty());
        // 单类档位直接由后端过滤：只有笔记，且待办不会挤占它的页
        let only_notes = search_all_page(&db, "分页主题", Some("note"), 0, 50).unwrap();
        assert_eq!(only_notes.len(), 7);
        assert!(only_notes.iter().all(|h| h.kind == "note"));
        let second = search_all_page(&db, "分页主题", Some("note"), 6, 3).unwrap();
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].key, only_notes[6].key);
        // 空值 / all 等同不过滤
        for k in [None, Some(""), Some("all")] {
            assert_eq!(search_all_page(&db, "分页主题", k, 0, 50).unwrap().len(), 8);
        }
        // 未知来源明确报错，而不是静默返回空表
        assert!(search_all_page(&db, "分页主题", Some("weird"), 0, 50).is_err());
        let _ = t;
    }
}
