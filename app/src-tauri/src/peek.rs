//! 命令面板预览（v0.48）：Ctrl+Enter 在旁边的预览抽屉里看一条结果的完整内容。
//!
//! 为什么不复用 search_all：搜索的 title / snippet 是为了列表截过的（最多几十个字），
//! 预览要的是那一条一个字不少的样子 —— 笔记全文、待办备注、剪贴板整段、记忆全文、
//! 日历备注、应用的分类与路径。所以这里按 kind + id（记忆用 key）重新取一次库，
//! 只读、不改任何数据；已删除 / 已不存在的条目明确报错，前端显示「已经不在了」。

use serde::Serialize;

use crate::db::Db;

/// 预览里的一行补充信息（只放有值的行；值是已经格式化好的可读文本）。
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PeekField {
    pub label: String,
    pub value: String,
}

/// search_peek 的返回：一条结果的完整样子。
#[derive(Serialize, Clone, Debug)]
pub struct Peek {
    /// note / todo / clip / app / event / memory
    pub kind: String,
    pub id: i64,
    /// 与搜索结果的 key 同口径（memory-<key> 等）。
    pub key: String,
    /// 类型说明，与面板行的来源标签一致：速记 / 待办 · 已完成 / 剪贴板 · 链接 / 应用 / 日历 · 工作 / 记忆 · 核心。
    pub kind_label: String,
    pub title: String,
    /// 正文：笔记正文、待办备注、剪贴板内容、日历备注、记忆全文；应用为空串。
    pub body: String,
    /// 补充信息：时间、状态、分类、路径、来源、置信度等。
    pub fields: Vec<PeekField>,
    /// 图片剪贴板的 data URL（其他来源、或图片文件已不在时为 None）。
    pub image: Option<String>,
}

fn field(fields: &mut Vec<PeekField>, label: &str, value: impl Into<String>) {
    let value = value.into();
    if !value.trim().is_empty() {
        fields.push(PeekField { label: label.to_string(), value });
    }
}

fn when(ms: i64) -> String {
    if ms <= 0 {
        String::new()
    } else {
        crate::agent::fmt_local(ms)
    }
}

fn clip_label(kind: &str) -> &'static str {
    match kind {
        "link" => "链接",
        "code" => "代码",
        "image" => "图片",
        "file" => "文件",
        _ => "文本",
    }
}

fn layer_label(layer: &str) -> &'static str {
    match layer {
        "core" => "核心",
        "archival" => "归档",
        "cand" => "候选",
        _ => "归档",
    }
}

fn category_label(cat: &str) -> &'static str {
    match cat {
        "work" => "工作",
        "personal" => "个人",
        "reminder" => "提醒",
        _ => "日程",
    }
}

/// 取一条结果的完整内容。`id` 用于除记忆外的五类；`key` 是记忆的键（去掉 memory- 前缀后的）。
pub fn peek(db: &Db, kind: &str, id: i64, key: &str) -> Result<Peek, String> {
    match kind {
        "note" => peek_note(db, id),
        "todo" => peek_todo(db, id),
        "clip" => peek_clip(db, id),
        "app" => peek_app(db, id),
        "event" => peek_event(db, id),
        "memory" => peek_memory(db, key),
        other => Err(format!("不支持的预览来源：{other}")),
    }
}

fn peek_note(db: &Db, id: i64) -> Result<Peek, String> {
    let n = crate::db::note_get(db, id)?.ok_or_else(|| "这条速记已经不在了（可能被删除或清空）".to_string())?;
    let mut fields = Vec::new();
    if n.pinned {
        field(&mut fields, "置顶", "已置顶");
    }
    field(&mut fields, "字数", format!("{} 字", n.content.chars().count()));
    field(&mut fields, "创建", when(n.created_at));
    field(&mut fields, "更新", when(n.updated_at));
    Ok(Peek {
        kind: "note".into(),
        id: n.id,
        key: format!("note-{}", n.id),
        kind_label: "速记".into(),
        title: if n.title.trim().is_empty() { "（无标题速记）".into() } else { n.title.clone() },
        body: n.content.clone(),
        fields,
        image: None,
    })
}

fn peek_todo(db: &Db, id: i64) -> Result<Peek, String> {
    let t = crate::db::todo_get(db, id)?.ok_or_else(|| "这条待办已经不在了".to_string())?;
    let mut fields = Vec::new();
    field(&mut fields, "状态", if t.done { "已完成" } else { "未完成" });
    field(&mut fields, "优先级", match t.priority { 0 => "低", 1 => "中", _ => "高" });
    if t.pinned {
        field(&mut fields, "置顶", "已置顶");
    }
    if let Some(due) = t.due_at {
        field(&mut fields, "截止", when(due));
    }
    if let Some(rem) = t.remind_at {
        field(&mut fields, "提醒", when(rem));
    }
    field(&mut fields, "创建", when(t.created_at));
    field(&mut fields, "更新", when(t.updated_at));
    Ok(Peek {
        kind: "todo".into(),
        id: t.id,
        key: format!("todo-{}", t.id),
        kind_label: if t.done { "待办 · 已完成".into() } else { "待办".into() },
        title: if t.title.trim().is_empty() { "（无标题待办）".into() } else { t.title.clone() },
        body: t.note.clone().unwrap_or_default(),
        fields,
        image: None,
    })
}

fn peek_clip(db: &Db, id: i64) -> Result<Peek, String> {
    let c = crate::clips::get(db, id)?.ok_or_else(|| "这条剪贴板记录已经不在了".to_string())?;
    let mut fields = Vec::new();
    field(&mut fields, "类型", clip_label(&c.kind));
    if c.pinned {
        field(&mut fields, "置顶", "已置顶");
    }
    field(&mut fields, "时间", when(c.created_at));
    let mut image = None;
    if c.kind == "image" {
        if let Some(p) = c.image_path.as_deref() {
            field(&mut fields, "原图", p);
        }
        // 图片读不出来（文件被移走 / 损坏）不该让整次预览失败：正文空着，说明写在字段里。
        match crate::clips::image_data_url(db, id) {
            Ok(v) => image = v,
            Err(e) => field(&mut fields, "图片", e),
        }
    } else if let Some(p) = c.image_path.as_deref() {
        field(&mut fields, "文件", p);
    }
    // 列表行里剪贴板整条就是标题；预览里标题只在头部占一行，所以压成一行短标题，全文放正文（避免同一段字出现两遍）。
    let raw = c.content.clone().unwrap_or_default();
    let one_line = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = if c.kind == "image" && one_line.is_empty() {
        "（图片）".to_string()
    } else if one_line.chars().count() > 48 {
        format!("{}…", one_line.chars().take(48).collect::<String>())
    } else {
        one_line
    };
    Ok(Peek {
        kind: "clip".into(),
        id: c.id,
        key: format!("clip-{}", c.id),
        kind_label: format!("剪贴板 · {}", clip_label(&c.kind)),
        title,
        body: raw,
        fields,
        image,
    })
}

fn peek_app(db: &Db, id: i64) -> Result<Peek, String> {
    let a = crate::apps::by_id(db, id)?.ok_or_else(|| "这个应用已经不在了（可能重新扫描后移除了）".to_string())?;
    let mut fields = Vec::new();
    field(&mut fields, "类型", if a.kind == "system" { "系统工具" } else { "应用" });
    if let Some(cat) = a.category.as_deref() {
        field(&mut fields, "分类", cat);
    }
    field(&mut fields, "启动次数", format!("{} 次", a.launch_count));
    field(&mut fields, "上次启动", if a.last_launched_at.unwrap_or(0) > 0 { when(a.last_launched_at.unwrap_or(0)) } else { "还没有用过".into() });
    field(&mut fields, "路径", a.target.clone());
    Ok(Peek {
        kind: "app".into(),
        id: a.id,
        key: format!("app-{}", a.id),
        kind_label: "应用".into(),
        title: a.name.clone(),
        body: String::new(),
        fields,
        image: None,
    })
}

fn peek_event(db: &Db, id: i64) -> Result<Peek, String> {
    let e = crate::events::get(db, id)?.ok_or_else(|| "这条日程已经不在了".to_string())?;
    let mut fields = Vec::new();
    field(&mut fields, "分类", category_label(&e.category));
    field(&mut fields, "开始", when(e.start_at));
    field(&mut fields, "结束", when(e.end_at));
    if e.all_day {
        field(&mut fields, "全天", "是");
    }
    Ok(Peek {
        kind: "event".into(),
        id: e.id,
        key: format!("event-{}", e.id),
        kind_label: format!("日历 · {}", category_label(&e.category)),
        title: if e.title.trim().is_empty() { "（无标题日程）".into() } else { e.title.clone() },
        body: e.note.clone().unwrap_or_default(),
        fields,
        image: None,
    })
}

fn peek_memory(db: &Db, key: &str) -> Result<Peek, String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("缺少记忆的 key".into());
    }
    let m = crate::memory::list(db)?
        .into_iter()
        .find(|m| m.key == key)
        .ok_or_else(|| "这条记忆已经不在了（可能被移除或合并）".to_string())?;
    let mut fields = Vec::new();
    field(&mut fields, "层", layer_label(&m.layer));
    field(&mut fields, "类型", m.kind.clone());
    field(&mut fields, "来源", m.source.clone());
    field(&mut fields, "置信度", format!("{:.2}", m.conf));
    if m.pinned {
        field(&mut fields, "常驻", "是");
    }
    field(&mut fields, "被命中", format!("{} 次", m.hits));
    field(&mut fields, "更新", when(m.updated_at));
    Ok(Peek {
        kind: "memory".into(),
        id: 0,
        key: format!("memory-{}", m.key),
        kind_label: format!("记忆 · {}", layer_label(&m.layer)),
        title: m.key.clone(),
        body: m.value.clone(),
        fields,
        image: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{migrate, now_ms, todo_create, todo_toggle, Db};
    use rusqlite::params;
    use rusqlite::Connection;
    use std::path::PathBuf;
    use std::sync::Mutex;

    fn mem() -> Db {
        let conn = Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        Db { conn: Mutex::new(conn), path: PathBuf::from(":memory:"), portable: false }
    }

    fn has_field(p: &Peek, label: &str, value: &str) -> bool {
        p.fields.iter().any(|f| f.label == label && f.value == value)
    }

    #[test]
    fn note_peek_returns_full_body_not_the_excerpt() {
        let db = mem();
        let prefix = "开头先略过。".repeat(10);
        let suffix = "结尾也略过。".repeat(10);
        let content = format!("{prefix}核心关键词藏在中间{suffix}");
        let n = crate::db::note_create(&db, "长文标题", &content).unwrap();
        let p = peek(&db, "note", n.id, "").unwrap();
        assert_eq!(p.kind_label, "速记");
        assert_eq!(p.key, format!("note-{}", n.id));
        assert_eq!(p.title, "长文标题");
        assert_eq!(p.body, content, "预览必须是全文，不能是搜索片段");
        assert!(p.image.is_none());
        assert!(has_field(&p, "更新", &when(n.updated_at)));
        assert!(has_field(&p, "字数", &format!("{} 字", content.chars().count())));
        // 删除之后不能再预览到
        crate::db::note_trash(&db, n.id).unwrap();
        assert!(peek(&db, "note", n.id, "").is_err());
    }

    #[test]
    fn todo_and_event_expose_state_and_full_note() {
        let db = mem();
        let t = todo_create(&db, "交季度总结", Some(now_ms() + 3_600_000), Some(2)).unwrap();
        let note = "备注第一行。\n备注第二行：把总结发给评审组。";
        db.lock().unwrap().execute("UPDATE todos SET remind_at=?2 WHERE id=?1", params![t.id, now_ms() + 7_200_000]).unwrap();
        db.lock().unwrap().execute("UPDATE todos SET note=?2 WHERE id=?1", params![t.id, note]).unwrap();
        todo_toggle(&db, t.id, Some(true)).unwrap();
        let p = peek(&db, "todo", t.id, "").unwrap();
        assert_eq!(p.kind_label, "待办 · 已完成");
        assert_eq!(p.title, "交季度总结");
        assert_eq!(p.body, note);
        assert!(has_field(&p, "状态", "已完成"));
        assert!(has_field(&p, "优先级", "高"));
        assert!(p.fields.iter().any(|f| f.label == "截止" && !f.value.is_empty()));
        assert!(p.fields.iter().any(|f| f.label == "提醒" && !f.value.is_empty()));
        todo_toggle(&db, t.id, Some(false)).unwrap();
        assert_eq!(peek(&db, "todo", t.id, "").unwrap().kind_label, "待办");
        assert!(peek(&db, "todo", 9999, "").is_err());

        let now = now_ms();
        let ev = crate::events::create(&db, "评审会", now, now + 3_600_000, false, "work", Some("带打印版设计稿")).unwrap();
        let p = peek(&db, "event", ev.id, "").unwrap();
        assert_eq!(p.kind_label, "日历 · 工作");
        assert_eq!(p.title, "评审会");
        assert_eq!(p.body, "带打印版设计稿");
        assert!(has_field(&p, "分类", "工作"));
        assert!(has_field(&p, "开始", &when(now)));
        assert!(peek(&db, "event", 9999, "").is_err());
    }

    #[test]
    fn clip_peek_covers_text_and_images_without_failing_on_missing_file() {
        let db = mem();
        let c = crate::clips::record_text(&db, "https://example.com/a/very/long/咖啡指南").unwrap().unwrap();
        let p = peek(&db, "clip", c.id, "").unwrap();
        assert_eq!(p.kind_label, "剪贴板 · 链接");
        assert_eq!(p.body, "https://example.com/a/very/long/咖啡指南");
        assert!(p.image.is_none());
        assert!(has_field(&p, "类型", "链接"));
        assert!(peek(&db, "clip", 9999, "").is_err());

        // 图片剪贴板：文件在 → data URL；文件丢 → 仍然成功返回，只是没有图
        let dir = std::env::temp_dir().join(format!("helm-peek-test-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let img = dir.join("shot.png");
        std::fs::write(&img, [137u8, 80, 78, 71]).unwrap();
        db.lock().unwrap().execute("INSERT INTO clips (kind, content, image_path, hash, created_at, pinned) VALUES ('image', NULL, ?1, 'h-peek-test', ?2, 1)", params![img.to_string_lossy().to_string(), now_ms()]).unwrap();
        let iid = db.lock().unwrap().last_insert_rowid();
        let p = peek(&db, "clip", iid, "").unwrap();
        assert_eq!(p.kind_label, "剪贴板 · 图片");
        assert_eq!(p.title, "（图片）");
        assert!(p.body.is_empty());
        assert!(p.image.as_deref().unwrap_or("").starts_with("data:image/png;base64,"));
        assert!(has_field(&p, "置顶", "已置顶"));
        std::fs::remove_file(&img).unwrap();
        let p = peek(&db, "clip", iid, "").unwrap();
        assert!(p.image.is_none());
        assert!(p.fields.iter().any(|f| f.label == "图片" && f.value.contains("读图片失败")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn app_peek_shows_category_path_and_launch_count() {
        let db = mem();
        let now = now_ms();
        db.lock().unwrap().execute("INSERT INTO apps (name, kind, target, category, launch_count, last_launched_at) VALUES ('Figma', 'exe', 'C:/Apps/Figma.exe', '设计', 5, ?1)", params![now]).unwrap();
        let id = db.lock().unwrap().last_insert_rowid();
        let p = peek(&db, "app", id, "").unwrap();
        assert_eq!(p.kind_label, "应用");
        assert_eq!(p.title, "Figma");
        assert!(p.body.is_empty());
        assert!(has_field(&p, "分类", "设计"));
        assert!(has_field(&p, "启动次数", "5 次"));
        assert!(has_field(&p, "上次启动", &when(now)));
        assert!(has_field(&p, "路径", "C:/Apps/Figma.exe"));
        assert!(peek(&db, "app", 9999, "").is_err());
    }

    #[test]
    fn memory_peek_looks_up_by_key_and_rejects_bad_input() {
        let db = mem();
        let long = format!("{}记忆的完整内容不能截断。", "很早以前说过的话。".repeat(20));
        crate::memory::put_item(&db, "pref:coffee", &long, "user", "pref", "cand", 0.72, false).unwrap();
        let p = peek(&db, "memory", 0, "pref:coffee").unwrap();
        assert_eq!(p.kind_label, "记忆 · 候选");
        assert_eq!(p.key, "memory-pref:coffee");
        assert_eq!(p.id, 0);
        assert_eq!(p.title, "pref:coffee");
        assert_eq!(p.body, long);
        assert!(has_field(&p, "层", "候选"));
        assert!(has_field(&p, "置信度", "0.72"));
        assert!(has_field(&p, "来源", "user"));
        assert!(peek(&db, "memory", 0, "nope").is_err());
        assert!(peek(&db, "memory", 0, "  ").is_err());
        assert!(peek(&db, "weird", 1, "").is_err());
    }
}
