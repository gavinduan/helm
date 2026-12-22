//! 速记增强（v0.49）：文件夹、标签、置顶。
//!
//! 表早在迁移 0001 就建好了（folders / tags / note_tags，notes.folder_id / pinned），
//! 这里只补读写；db.rs 的旧接口保持原样（列表 / 搜索 / 工具调用仍走它），
//! 前端要的 folder_id 与 tags 由命令层调 attach_tags 补齐。
//!
//! 约定：
//! - 名称 trim 后入库；空、含控制字符、过长直接拒绝（中文按字数算）。
//! - 文件夹可嵌套（v0.54，UI 按 parent_id 画成可折叠的树，层级最多 MAX_FOLDER_DEPTH 层）；
//!   名字在同一父级下不区分大小写唯一；folder_list 的 count 只算直接挂在该文件夹里的速记。
//! - 标签颜色只认六种语义色（与 CSS token 对齐），存名字不存色值 —— 亮暗主题各自取色。
//! - 删文件夹不删笔记：里面的速记回到「未归档」；删标签只拆关联。
//! - 置顶 / 移动不改 updated_at：整理不算编辑，列表的「刚刚更新」不该被它们搅动。
//! - 最近删除（v0.51）：软删写 deleted_at、行还在；这里补列表 / 恢复 / 彻底删除 /
//!   清空。恢复回到原文件夹（目录已删则未归档）、原标签与置顶状态，并刷新 updated_at
//!   让它回到列表最前；彻底删除只允许删已在回收站里的笔记，并一并拆掉 note_tags。
//! - 列表分页（v0.57）：page() 在 SQL 里同时做范围（全部 / 未归档 / 文件夹）、标签与
//!   子串搜索筛选并分页，返回当页 items 与命中总数 total；counts() 给左栏两个准确计数。

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::{Db, Note, NoteTag};

/// 标签可用的语义色（前端 ipc.ts 的 TAG_COLORS 与此一致）。
pub const TAG_COLORS: &[&str] = &["lime", "cyan", "violet", "amber", "red", "coral"];
pub const FOLDER_NAME_MAX: usize = 30;
pub const TAG_NAME_MAX: usize = 20;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Folder {
    pub id: i64,
    pub name: String,
    pub parent_id: Option<i64>,
    pub sort: i64,
    /// 文件夹里未删除的速记数（回收站里的不算）。
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Tag {
    pub id: i64,
    pub name: String,
    pub color: Option<String>,
    /// 挂着这个标签且未删除的速记数。
    pub count: i64,
}

/// 最近删除里的一条速记（v0.51）：软删除的笔记本身 + 删除时刻（deleted_at）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrashNote {
    pub id: i64,
    pub title: String,
    pub content: String,
    pub pinned: bool,
    pub created_at: i64,
    pub updated_at: i64,
    /// 删除时刻（毫秒）：note_trash 把 deleted_at 与 updated_at 写成同一个值。
    pub deleted_at: i64,
    pub folder_id: Option<i64>,
    #[serde(default)]
    pub tags: Vec<NoteTag>,
}

/// 速记列表的筛选条件（v0.57）：范围、标签、子串搜索词同时生效（AND）。
/// - unfiled = true 表示只看未归档（folder_id IS NULL），优先于 folder_id；
/// - folder_id = Some(id) 只看直接挂在该文件夹里的速记（不含子文件夹）；
/// - tag_id 只看贴着这个标签的速记；
/// - q 按空白拆词，每个词都要出现在标题或正文里（不区分大小写、字面子串，与 note_search_like 同口径）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct NoteFilter {
    pub folder_id: Option<i64>,
    pub unfiled: bool,
    pub tag_id: Option<i64>,
    pub q: Option<String>,
}

/// 速记列表的一页（v0.57）。total 是当前筛选条件下的命中总数（与 offset / limit 无关）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotePage {
    pub items: Vec<Note>,
    pub total: i64,
    pub offset: i64,
    pub limit: i64,
}

/// 左栏两个总数（v0.57）：只算未删除的速记。各文件夹 count + unfiled == all。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NoteCounts {
    pub all: i64,
    pub unfiled: i64,
}

fn clean_name(raw: &str, what: &str, max: usize) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(format!("{what}名称不能为空"));
    }
    if s.chars().any(|c| c.is_control()) {
        return Err(format!("{what}名称不能包含换行或控制字符"));
    }
    if s.chars().count() > max {
        return Err(format!("{what}名称最多 {max} 个字"));
    }
    Ok(s.to_string())
}

fn clean_color(color: Option<&str>) -> Result<Option<String>, String> {
    match color.map(|c| c.trim()).filter(|c| !c.is_empty()) {
        None => Ok(None),
        Some(c) if TAG_COLORS.contains(&c) => Ok(Some(c.to_string())),
        Some(c) => Err(format!("不支持的标签颜色：{c}")),
    }
}

// ---------------------------------------------------------------- 文件夹

pub fn folder_list(db: &Db) -> Result<Vec<Folder>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(
            "SELECT f.id, f.name, f.parent_id, f.sort,
                    (SELECT COUNT(*) FROM notes n WHERE n.folder_id = f.id AND n.deleted_at IS NULL)
             FROM folders f ORDER BY f.sort ASC, f.id ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Folder {
                id: r.get(0)?,
                name: r.get(1)?,
                parent_id: r.get(2)?,
                sort: r.get(3)?,
                count: r.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

pub fn folder_create(db: &Db, name: &str, parent_id: Option<i64>) -> Result<Folder, String> {
    let name = clean_name(name, "文件夹", FOLDER_NAME_MAX)?;
    let conn = db.lock()?;
    if let Some(pid) = parent_id {
        let exists: i64 = conn
            .query_row("SELECT COUNT(*) FROM folders WHERE id=?1", params![pid], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if exists == 0 {
            return Err(format!("没有 id={pid} 的文件夹"));
        }
        // v0.54：新建也受嵌套层数上限约束（父级已在最深层则不能再挂子文件夹）。
        if folder_ancestors(&conn, pid)?.len() >= MAX_FOLDER_DEPTH {
            return Err(format!("文件夹最多嵌套 {MAX_FOLDER_DEPTH} 层"));
        }
    }
    let dup: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM folders
             WHERE name = ?1 COLLATE NOCASE AND IFNULL(parent_id, 0) = IFNULL(?2, 0)",
            params![name, parent_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if dup > 0 {
        return Err(format!("已有同名文件夹「{name}」"));
    }
    let sort: i64 = conn
        .query_row("SELECT COALESCE(MAX(sort), 0) + 1 FROM folders", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO folders (name, parent_id, sort) VALUES (?1, ?2, ?3)",
        params![name, parent_id, sort],
    )
    .map_err(|e| e.to_string())?;
    Ok(Folder { id: conn.last_insert_rowid(), name, parent_id, sort, count: 0 })
}

pub fn folder_rename(db: &Db, id: i64, name: &str) -> Result<(), String> {
    let name = clean_name(name, "文件夹", FOLDER_NAME_MAX)?;
    let conn = db.lock()?;
    let parent: Option<i64> = match conn.query_row("SELECT parent_id FROM folders WHERE id=?1", params![id], |r| r.get(0)) {
        Ok(p) => p,
        Err(rusqlite::Error::QueryReturnedNoRows) => return Err(format!("没有 id={id} 的文件夹")),
        Err(e) => return Err(e.to_string()),
    };
    let dup: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM folders
             WHERE name = ?1 COLLATE NOCASE AND IFNULL(parent_id, 0) = IFNULL(?2, 0) AND id <> ?3",
            params![name, parent, id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if dup > 0 {
        return Err(format!("已有同名文件夹「{name}」"));
    }
    conn.execute("UPDATE folders SET name=?2 WHERE id=?1", params![id, name])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// 删文件夹：里面的速记（含回收站里的）回到未归档，子文件夹提到顶层；返回受影响的笔记数。
pub fn folder_delete(db: &Db, id: i64) -> Result<usize, String> {
    let mut conn = db.lock()?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let exists: i64 = tx
        .query_row("SELECT COUNT(*) FROM folders WHERE id=?1", params![id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if exists == 0 {
        return Err(format!("没有 id={id} 的文件夹"));
    }
    let moved = tx
        .execute("UPDATE notes SET folder_id=NULL WHERE folder_id=?1", params![id])
        .map_err(|e| e.to_string())?;
    tx.execute("UPDATE folders SET parent_id=NULL WHERE parent_id=?1", params![id])
        .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM folders WHERE id=?1", params![id])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(moved)
}

/// 文件夹最多嵌套几层（根是第 1 层）。v0.54。
pub const MAX_FOLDER_DEPTH: usize = 5;

/// 某个文件夹的祖先链（从直接父级往上，不含自己）。v0.54：用于防环与算深度。
fn folder_ancestors(conn: &Connection, id: i64) -> Result<Vec<i64>, String> {
    let mut out = Vec::new();
    let mut cur = Some(id);
    while let Some(pid) = cur {
        if out.len() > 64 {
            return Err("文件夹层级出现环".to_string());
        }
        out.push(pid);
        cur = conn
            .query_row("SELECT parent_id FROM folders WHERE id=?1", params![pid], |r| r.get::<_, Option<i64>>(0))
            .ok()
            .flatten();
    }
    Ok(out)
}

/// 把文件夹挪到另一个父级下（v0.54；None = 顶层）。
/// - 目标父级必须存在（否则「没有 id=… 的文件夹」）；
/// - 不能挪到自己或自己的子孙下面（否则「不能把文件夹挪到它自己或子文件夹下面」）；
/// - 新位置下重名（不区分大小写）拒绝；
/// - 目录深度不超过 MAX_FOLDER_DEPTH（否则「文件夹最多嵌套 5 层」）；
/// - 挪到新父级后排在该父级已有子文件夹的最后；什么也没变（同父级）时不改 sort、不报错；
/// - 只改 folders.parent_id / sort，不影响速记、标签、计数与名称。
pub fn folder_move(db: &Db, id: i64, parent_id: Option<i64>) -> Result<Folder, String> {
    let mut conn = db.lock()?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let (name, old_parent, sort): (String, Option<i64>, i64) = match tx.query_row(
        "SELECT name, parent_id, sort FROM folders WHERE id=?1",
        params![id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    ) {
        Ok(v) => v,
        Err(rusqlite::Error::QueryReturnedNoRows) => return Err(format!("没有 id={id} 的文件夹")),
        Err(e) => return Err(e.to_string()),
    };
    if let Some(pid) = parent_id {
        if pid == id {
            return Err("不能把文件夹挪到它自己或子文件夹下面".to_string());
        }
        let exists: i64 = tx
            .query_row("SELECT COUNT(*) FROM folders WHERE id=?1", params![pid], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if exists == 0 {
            return Err(format!("没有 id={pid} 的文件夹"));
        }
        // 防环：目标父级的祖先链里不能有自己。
        if folder_ancestors(&tx, pid)?.contains(&id) {
            return Err("不能把文件夹挪到它自己或子文件夹下面".to_string());
        }
    }
    if old_parent == parent_id {
        let count: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM notes n WHERE n.folder_id=?1 AND n.deleted_at IS NULL",
                params![id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        return Ok(Folder { id, name, parent_id, sort, count });
    }
    let dup: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM folders
             WHERE name = ?1 COLLATE NOCASE AND IFNULL(parent_id, 0) = IFNULL(?2, 0) AND id <> ?3",
            params![name, parent_id, id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if dup > 0 {
        return Err(format!("已有同名文件夹「{name}」"));
    }
    // 深度：自己的最高子树深度 + 新父级的深度 ≤ MAX_FOLDER_DEPTH。
    let mut children: HashMap<Option<i64>, Vec<i64>> = HashMap::new();
    {
        let mut stmt = tx.prepare("SELECT id, parent_id FROM folders").map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?)))
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (cid, cpid) = row.map_err(|e| e.to_string())?;
            children.entry(cpid).or_default().push(cid);
        }
    }
    fn height(children: &HashMap<Option<i64>, Vec<i64>>, id: i64) -> usize {
        match children.get(&Some(id)) {
            Some(kids) if !kids.is_empty() => 1 + kids.iter().map(|k| height(children, *k)).max().unwrap_or(0),
            _ => 1,
        }
    }
    let my_height = height(&children, id);
    let parent_depth = match parent_id {
        Some(_pid) => {
            let mut d = 1usize; // 目标父级自身占一层
            let mut cur = parent_id;
            while let Some(p) = cur {
                let next: Option<i64> = tx
                    .query_row("SELECT parent_id FROM folders WHERE id=?1", params![p], |r| r.get(0))
                    .map_err(|e| e.to_string())?;
                if next.is_some() {
                    d += 1;
                }
                cur = next;
                if d > 64 {
                    break;
                }
            }
            d
        }
        None => 0,
    };
    if parent_depth + my_height > MAX_FOLDER_DEPTH {
        return Err(format!("文件夹最多嵌套 {MAX_FOLDER_DEPTH} 层"));
    }
    let new_sort: i64 = tx
        .query_row(
            "SELECT COALESCE(MAX(sort), 0) + 1 FROM folders WHERE IFNULL(parent_id, 0) = IFNULL(?1, 0)",
            params![parent_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE folders SET parent_id=?2, sort=?3 WHERE id=?1",
        params![id, parent_id, new_sort],
    )
    .map_err(|e| e.to_string())?;
    let count: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM notes n WHERE n.folder_id=?1 AND n.deleted_at IS NULL",
            params![id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(Folder { id, name, parent_id, sort: new_sort, count })
}

// ---------------------------------------------------------------- 标签

pub fn tag_list(db: &Db) -> Result<Vec<Tag>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(
            "SELECT t.id, t.name, t.color,
                    (SELECT COUNT(*) FROM note_tags nt JOIN notes n ON n.id = nt.note_id
                     WHERE nt.tag_id = t.id AND n.deleted_at IS NULL)
             FROM tags t ORDER BY t.name COLLATE NOCASE ASC, t.id ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Tag {
                id: r.get(0)?,
                name: r.get(1)?,
                color: r.get(2)?,
                count: r.get(3)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

pub fn tag_create(db: &Db, name: &str, color: Option<&str>) -> Result<Tag, String> {
    let name = clean_name(name, "标签", TAG_NAME_MAX)?;
    let color = clean_color(color)?;
    let conn = db.lock()?;
    let dup: i64 = conn
        .query_row("SELECT COUNT(*) FROM tags WHERE name = ?1 COLLATE NOCASE", params![name], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if dup > 0 {
        return Err(format!("已有同名标签「{name}」"));
    }
    conn.execute("INSERT INTO tags (name, color) VALUES (?1, ?2)", params![name, color])
        .map_err(|e| e.to_string())?;
    Ok(Tag { id: conn.last_insert_rowid(), name, color, count: 0 })
}

/// 改标签（v0.53）：改名 / 换色，两样都可单独改。`name` 为 None 表示不改名；
/// `color` 为 None 表示不改色，`Some("")` 表示清成无色，其余必须是 TAG_COLORS 里的语义色。
/// 只动 tags 表这一行：速记上的关联、内容与 updated_at 都不变，所以不用重建 FTS / 计数。
/// 成功返回标签最新状态（count 仍是挂着它的未删速记数）。
pub fn tag_update(db: &Db, id: i64, name: Option<&str>, color: Option<&str>) -> Result<Tag, String> {
    let new_name = match name {
        Some(raw) => Some(clean_name(raw, "标签", TAG_NAME_MAX)?),
        None => None,
    };
    let new_color = match color {
        Some(raw) => Some(clean_color(Some(raw))?),
        None => None,
    };
    let mut conn = db.lock()?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let (cur_name, cur_color): (String, Option<String>) = tx
        .query_row("SELECT name, color FROM tags WHERE id=?1", params![id], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| format!("没有 id={id} 的标签"))?;
    let name = new_name.unwrap_or(cur_name);
    // 同名（忽略大小写）只能是自己：改大小写或只换色都允许。
    let dup: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM tags WHERE id != ?1 AND name = ?2 COLLATE NOCASE",
            params![id, name],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if dup > 0 {
        return Err(format!("已有同名标签「{name}」"));
    }
    let color = new_color.unwrap_or(cur_color);
    tx.execute("UPDATE tags SET name=?2, color=?3 WHERE id=?1", params![id, name, color])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM note_tags nt JOIN notes n ON n.id = nt.note_id
             WHERE nt.tag_id = ?1 AND n.deleted_at IS NULL",
            params![id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(Tag { id, name, color, count })
}

/// 删标签：只拆关联，不删笔记；返回拆掉的关联条数。
pub fn tag_delete(db: &Db, id: i64) -> Result<usize, String> {
    let mut conn = db.lock()?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let exists: i64 = tx
        .query_row("SELECT COUNT(*) FROM tags WHERE id=?1", params![id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if exists == 0 {
        return Err(format!("没有 id={id} 的标签"));
    }
    let unlinked = tx
        .execute("DELETE FROM note_tags WHERE tag_id=?1", params![id])
        .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM tags WHERE id=?1", params![id])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(unlinked)
}

fn tags_of(conn: &Connection, note_id: i64) -> Result<Vec<NoteTag>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT t.id, t.name, t.color FROM note_tags nt JOIN tags t ON t.id = nt.tag_id
             WHERE nt.note_id = ?1 ORDER BY t.name COLLATE NOCASE ASC, t.id ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![note_id], |r| {
            Ok(NoteTag { id: r.get(0)?, name: r.get(1)?, color: r.get(2)? })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- 最近删除（v0.51）

/// 最近删除列表：只列软删的速记，最近删除的在前（deleted_at 倒序），并补上删除前所属的标签。
/// limit 由调用方夹在 1..=500（命令层）；internal 测试可用任意值。
pub fn deleted_list(db: &Db, limit: i64) -> Result<Vec<TrashNote>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(
            "SELECT id, title, content, pinned, created_at, updated_at, deleted_at, folder_id FROM notes
             WHERE deleted_at IS NOT NULL ORDER BY deleted_at DESC, id DESC LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit], |r| {
            Ok(TrashNote {
                id: r.get(0)?,
                title: r.get(1)?,
                content: r.get(2)?,
                pinned: r.get::<_, i64>(3)? != 0,
                created_at: r.get(4)?,
                updated_at: r.get(5)?,
                deleted_at: r.get(6)?,
                folder_id: r.get(7)?,
                tags: Vec::new(),
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out: Vec<TrashNote> = rows.collect::<rusqlite::Result<Vec<_>>>().map_err(|e| e.to_string())?;
    if out.is_empty() {
        return Ok(out);
    }
    let mut ts = conn
        .prepare(
            "SELECT nt.note_id, t.id, t.name, t.color FROM note_tags nt JOIN tags t ON t.id = nt.tag_id
             ORDER BY t.name COLLATE NOCASE ASC, t.id ASC",
        )
        .map_err(|e| e.to_string())?;
    let tag_rows = ts
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                NoteTag { id: r.get(1)?, name: r.get(2)?, color: r.get(3)? },
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut map: HashMap<i64, Vec<NoteTag>> = HashMap::new();
    for row in tag_rows {
        let (nid, tag) = row.map_err(|e| e.to_string())?;
        map.entry(nid).or_default().push(tag);
    }
    for n in out.iter_mut() {
        n.tags = map.remove(&n.id).unwrap_or_default();
    }
    Ok(out)
}

/// 从最近删除恢复到速记列表。回到删除前所在的文件夹（文件夹若已被删则回到未归档），
/// 保留删除前的标签与置顶；updated_at 置为恢复时刻（用户视角是「刚找回来」，列表按最近更新排在前）。
/// 只对已在回收站里的笔记生效；不在回收站或不存在都报「没有 id=… 的已删除笔记」。
pub fn note_restore(db: &Db, id: i64) -> Result<Note, String> {
    let now = crate::db::now_ms();
    {
        let conn = db.lock()?;
        // 文件夹可能已被删：只有仍存在于 folders 表里的 folder_id 才保留，否则回未归档。
        let n = conn
            .execute(
                "UPDATE notes SET deleted_at=NULL, updated_at=?2,
                 folder_id=CASE WHEN folder_id IN (SELECT id FROM folders) THEN folder_id ELSE NULL END
                 WHERE id=?1 AND deleted_at IS NOT NULL",
                params![id, now],
            )
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Err(format!("没有 id={id} 的已删除笔记"));
        }
    }
    let got = crate::db::note_get(db, id)?.ok_or_else(|| format!("没有 id={id} 的已删除笔记"))?;
    let mut one = vec![got];
    attach_tags(db, &mut one)?;
    Ok(one.pop().unwrap())
}
/// 彻底删除一条已在回收站里的笔记（不可恢复）。会先拆掉 note_tags 关联；
/// 未删除的笔记与不存在的 id 都报「没有 id=… 的已删除笔记」，避免把正常笔记误删。
pub fn note_purge(db: &Db, id: i64) -> Result<(), String> {
    let mut conn = db.lock()?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let n = tx
        .execute("DELETE FROM notes WHERE id=?1 AND deleted_at IS NOT NULL", params![id])
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err(format!("没有 id={id} 的已删除笔记"));
    }
    tx.execute("DELETE FROM note_tags WHERE note_id=?1", params![id])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

/// 清空最近删除：删掉所有软删的速记并拆掉它们的标签关联，返回删掉的条数。
/// 一条都没有时返回 0（不是错误）；正常笔记不受影响。
pub fn note_purge_all(db: &Db) -> Result<usize, String> {
    let mut conn = db.lock()?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "DELETE FROM note_tags WHERE note_id IN (SELECT id FROM notes WHERE deleted_at IS NOT NULL)",
        [],
    )
    .map_err(|e| e.to_string())?;
    let n = tx.execute("DELETE FROM notes WHERE deleted_at IS NOT NULL", []).map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(n)
}

// ---------------------------------------------------------------- 笔记上的操作

/// 把一篇速记挪进文件夹（folder=None 表示未归档）。两种失败都是「不存在或不在了」。
pub fn note_move(db: &Db, id: i64, folder: Option<i64>) -> Result<(), String> {
    let conn = db.lock()?;
    if let Some(fid) = folder {
        let exists: i64 = conn
            .query_row("SELECT COUNT(*) FROM folders WHERE id=?1", params![fid], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if exists == 0 {
            return Err(format!("没有 id={fid} 的文件夹"));
        }
    }
    let n = conn
        .execute(
            "UPDATE notes SET folder_id=?2 WHERE id=?1 AND deleted_at IS NULL",
            params![id, folder],
        )
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err(format!("没有 id={id} 的笔记"));
    }
    Ok(())
}

/// 置顶 / 取消置顶（不改 updated_at）。
pub fn note_pin(db: &Db, id: i64, pinned: bool) -> Result<(), String> {
    let conn = db.lock()?;
    let n = conn
        .execute(
            "UPDATE notes SET pinned=?2 WHERE id=?1 AND deleted_at IS NULL",
            params![id, if pinned { 1 } else { 0 }],
        )
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err(format!("没有 id={id} 的笔记"));
    }
    Ok(())
}

/// 用给定的一整组标签替换这篇速记的标签（去重；未知标签整个事务回滚）。
pub fn note_tags_set(db: &Db, note_id: i64, tag_ids: &[i64]) -> Result<Vec<NoteTag>, String> {
    let mut ids: Vec<i64> = tag_ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let mut conn = db.lock()?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let live: i64 = tx
        .query_row("SELECT COUNT(*) FROM notes WHERE id=?1 AND deleted_at IS NULL", params![note_id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if live == 0 {
        return Err(format!("没有 id={note_id} 的笔记"));
    }
    for tid in &ids {
        let c: i64 = tx
            .query_row("SELECT COUNT(*) FROM tags WHERE id=?1", params![tid], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if c == 0 {
            return Err(format!("没有 id={tid} 的标签"));
        }
    }
    tx.execute("DELETE FROM note_tags WHERE note_id=?1", params![note_id])
        .map_err(|e| e.to_string())?;
    for tid in &ids {
        tx.execute("INSERT INTO note_tags (note_id, tag_id) VALUES (?1, ?2)", params![note_id, tid])
            .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    tags_of(&conn, note_id)
}

/// 给一批速记挂上 tags（一次查全表关联再分发；笔记数 ≤ 2000 时足够快）。
pub fn attach_tags(db: &Db, notes: &mut [Note]) -> Result<(), String> {
    if notes.is_empty() {
        return Ok(());
    }
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(
            "SELECT nt.note_id, t.id, t.name, t.color FROM note_tags nt JOIN tags t ON t.id = nt.tag_id
             ORDER BY t.name COLLATE NOCASE ASC, t.id ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                NoteTag { id: r.get(1)?, name: r.get(2)?, color: r.get(3)? },
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut map: HashMap<i64, Vec<NoteTag>> = HashMap::new();
    for row in rows {
        let (nid, tag) = row.map_err(|e| e.to_string())?;
        map.entry(nid).or_default().push(tag);
    }
    for n in notes.iter_mut() {
        n.tags = map.remove(&n.id).unwrap_or_default();
    }
    Ok(())
}

// ---------------------------------------------------------------- 列表分页（v0.57）

/// 绑定顺序：1..n 是 LIKE 的模式串，最后两个是 limit / offset。
fn filter_sql(f: &NoteFilter) -> (String, Vec<String>) {
    let mut sql = String::from(
        "SELECT id, title, content, pinned, created_at, updated_at, folder_id FROM notes WHERE deleted_at IS NULL",
    );
    let mut args: Vec<String> = Vec::new();
    if f.unfiled {
        sql.push_str(" AND folder_id IS NULL");
    } else if let Some(fid) = f.folder_id {
        sql.push_str(" AND folder_id = ?");
        args.push(fid.to_string());
    }
    if let Some(tid) = f.tag_id {
        sql.push_str(" AND EXISTS (SELECT 1 FROM note_tags nt WHERE nt.note_id = notes.id AND nt.tag_id = ?)");
        args.push(tid.to_string());
    }
    let terms: Vec<String> = f.q.as_deref().unwrap_or("").split_whitespace().map(|t| t.to_lowercase()).collect();
    for t in &terms {
        sql.push_str(" AND (lower(title) LIKE ? ESCAPE '\\' OR lower(content) LIKE ? ESCAPE '\\')");
        let mut pat = String::with_capacity(t.len() + 2);
        pat.push('%');
        for ch in t.chars() {
            if matches!(ch, '%' | '_' | '\\') {
                pat.push('\\');
            }
            pat.push(ch);
        }
        pat.push('%');
        args.push(pat.clone());
        args.push(pat);
    }
    (sql, args)
}

/// 速记列表分页（v0.57）：范围 / 标签 / 子串搜索都在 SQL 里筛选，先算命中总数再取当页；
/// 排序固定为置顶优先、再按 updated_at 倒序、id 升序 —— 打开顺序与 offset 翻页不会漏、不会重。
/// 返回的每条都带好 tags。offset 负数按 0，limit <= 0 仍返回空页与总数（不报错）。
/// 未知的文件夹 / 标签 id 不是错误：匹配 0 条，total = 0。
pub fn page(db: &Db, filter: &NoteFilter, limit: i64, offset: i64) -> Result<NotePage, String> {
    let limit = limit.max(0);
    let offset = offset.max(0);
    let (base, args) = filter_sql(filter);
    let conn = db.lock()?;
    let mut count_args: Vec<rusqlite::types::Value> = args.iter().map(|a| rusqlite::types::Value::Text(a.clone())).collect();
    let total: i64 = conn
        .query_row(&format!("SELECT COUNT(*) FROM ({base})"), rusqlite::params_from_iter(count_args.iter()), |r| r.get(0))
        .map_err(|e| format!("读取速记列表失败：{e}"))?;
    let mut items: Vec<Note> = Vec::new();
    if limit > 0 && total > 0 {
        let sql = format!("{base} ORDER BY pinned DESC, updated_at DESC, id ASC LIMIT ? OFFSET ?");
        let mut stmt = conn.prepare(&sql).map_err(|e| format!("读取速记列表失败：{e}"))?;
        count_args.push(rusqlite::types::Value::Integer(limit));
        count_args.push(rusqlite::types::Value::Integer(offset));
        let rows = stmt
            .query_map(rusqlite::params_from_iter(count_args.iter()), |r| {
                Ok(Note {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    content: r.get(2)?,
                    pinned: r.get::<_, i64>(3)? != 0,
                    created_at: r.get(4)?,
                    updated_at: r.get(5)?,
                    folder_id: r.get(6)?,
                    tags: Vec::new(),
                })
            })
            .map_err(|e| format!("读取速记列表失败：{e}"))?;
        items = rows.collect::<rusqlite::Result<Vec<_>>>().map_err(|e| format!("读取速记列表失败：{e}"))?;
    }
    drop(conn);
    attach_tags(db, &mut items)?;
    Ok(NotePage { items, total, offset, limit })
}

/// 左栏两个准确计数（v0.57）：全部未删速记数、其中未归档的条数。不随分页 / 筛选变化。
/// 速记双链（v0.65）：正文里用 [[标题]] 引用别的速记。这里给出「指向 id 的反向链接」——
/// 哪些未删速记的正文里写了 [[它的标题]]（去首尾空白、不区分大小写；[[#标签]] 不算）。
/// 解析规则与前端 src/lib/noteLinks.ts 的 parseLinks 同口径：名字不跨行、≤60 字、空名不算，
/// 未闭合当普通文字，嵌套 [[ 时从内层重新开。
pub const LINK_NAME_MAX: usize = 60;

#[derive(Debug, Clone, Serialize)]
pub struct NoteLink {
    pub id: i64,
    pub title: String,
}

/// 正文 body 里是否有 [[...]] 指向标题 key（已去空白小写）。
fn body_mentions(body: &str, key: &str) -> bool {
    let chars: Vec<char> = body.chars().collect();
    let n = chars.len();
    let mut i = 0usize;
    while i < n {
        // 找下一个 '['
        if !(chars[i] == '[' && i + 1 < n && chars[i + 1] == '[') {
            i += 1;
            continue;
        }
        let a = i;
        // 找 ']]' 与嵌套的 '[['
        let mut j = i + 2;
        let mut close: Option<usize> = None;
        let mut nest: Option<usize> = None;
        while j + 1 < n {
            if chars[j] == ']' && chars[j + 1] == ']' {
                close = Some(j);
                break;
            }
            if nest.is_none() && chars[j] == '[' && chars[j + 1] == '[' {
                nest = Some(j);
            }
            j += 1;
        }
        let Some(b) = close else { break };
        if let Some(k) = nest {
            i = k;
            continue;
        }
        let inner: String = chars[a + 2..b].iter().collect();
        i = b + 2;
        if inner.contains('\n') || inner.contains('\r') {
            continue;
        }
        let inner = inner.replace('\u{0}', "");
        let trimmed = inner.trim();
        if trimmed.is_empty() || trimmed.chars().count() > LINK_NAME_MAX {
            continue;
        }
        if trimmed.starts_with('#') {
            continue;
        }
        if trimmed.to_lowercase() == key {
            return true;
        }
    }
    false
}

/// 指向 id 的反向链接（来源速记按 id 升序；自己不算；软删的来源不算）。
pub fn links(db: &Db, id: i64) -> Result<Vec<NoteLink>, String> {
    let conn = db.lock()?;
    let title: Option<String> = conn
        .query_row(
            "SELECT title FROM notes WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("读取速记链接失败：{e}"))?;
    let Some(title) = title else {
        return Err(format!("没有 id={id} 的笔记"));
    };
    let key = title.trim().to_lowercase();
    let mut out = Vec::new();
    if key.is_empty() {
        return Ok(out);
    }
    let mut st = conn
        .prepare("SELECT id, title, content FROM notes WHERE deleted_at IS NULL AND id != ?1 ORDER BY id")
        .map_err(|e| format!("读取速记链接失败：{e}"))?;
    let rows = st
        .query_map(params![id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?))
        })
        .map_err(|e| format!("读取速记链接失败：{e}"))?;
    for row in rows {
        let (nid, ntitle, content) = row.map_err(|e| format!("读取速记链接失败：{e}"))?;
        if body_mentions(&content.unwrap_or_default(), &key) {
            out.push(NoteLink { id: nid, title: ntitle });
        }
    }
    Ok(out)
}

pub fn counts(db: &Db) -> Result<NoteCounts, String> {
    let conn = db.lock()?;
    let (all, unfiled): (i64, i64) = conn
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(CASE WHEN folder_id IS NULL THEN 1 ELSE 0 END), 0) FROM notes WHERE deleted_at IS NULL",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| format!("读取速记计数失败：{e}"))?;
    Ok(NoteCounts { all, unfiled })
}

/// 按文件夹 / 未归档 / 标签就地筛选（在 attach_tags 之后调用；保持原有顺序）。
#[cfg(test)]
pub fn filter_notes(notes: &mut Vec<Note>, folder: Option<i64>, unfiled: bool, tag: Option<i64>) {
    notes.retain(|n| {
        let by_folder = if unfiled { n.folder_id.is_none() } else { folder.map_or(true, |f| n.folder_id == Some(f)) };
        let by_tag = tag.map_or(true, |t| n.tags.iter().any(|x| x.id == t));
        by_folder && by_tag
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("helm-notes-{name}-{}", db::now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn folders_crud_move_and_delete_unfiles_notes() {
        let dir = tmp("folders");
        let db = db::open_at(&dir, false).unwrap();
        let n = db::note_create(&db, "周报", "本周做了三件事").unwrap();
        assert!(n.folder_id.is_none() && n.tags.is_empty());

        let work = folder_create(&db, "  工作  ", None).unwrap();
        assert_eq!(work.name, "工作");
        assert_eq!(work.sort, 1);
        // 同名（忽略大小写、去空白）拒绝；英文大小写不敏感。
        let en = folder_create(&db, "Inbox", None).unwrap();
        assert!(folder_create(&db, " inbox ", None).unwrap_err().contains("同名"));
        assert!(folder_create(&db, "工作", None).unwrap_err().contains("同名"));
        // 空名 / 过长 / 控制字符 / 未知父级
        assert!(folder_create(&db, "   ", None).unwrap_err().contains("不能为空"));
        assert!(folder_create(&db, &"长".repeat(FOLDER_NAME_MAX + 1), None).unwrap_err().contains("最多"));
        assert!(folder_create(&db, "坏\n名", None).unwrap_err().contains("控制字符"));
        assert!(folder_create(&db, "子目录", Some(9999)).unwrap_err().contains("没有 id=9999"));
        // 恰好在限制内可以
        assert!(folder_create(&db, &"长".repeat(FOLDER_NAME_MAX), None).is_ok());

        // 移动、计数
        note_move(&db, n.id, Some(work.id)).unwrap();
        assert_eq!(db::note_get(&db, n.id).unwrap().unwrap().folder_id, Some(work.id));
        // 移动不改 updated_at
        assert_eq!(db::note_get(&db, n.id).unwrap().unwrap().updated_at, n.updated_at);
        let list = folder_list(&db).unwrap();
        assert_eq!(list.iter().find(|f| f.id == work.id).unwrap().count, 1);
        assert_eq!(list.iter().find(|f| f.id == en.id).unwrap().count, 0);
        // 移到不存在的文件夹 / 不存在的笔记
        assert!(note_move(&db, n.id, Some(8888)).unwrap_err().contains("没有 id=8888"));
        assert!(note_move(&db, 7777, Some(work.id)).unwrap_err().contains("没有 id=7777"));
        // 原名改名冲突：改成 Inbox 应被拒；改自己（大小写变化）可以
        assert!(folder_rename(&db, work.id, "inbox").unwrap_err().contains("同名"));
        folder_rename(&db, work.id, "项目").unwrap();
        folder_rename(&db, work.id, "项目").unwrap();
        assert!(folder_rename(&db, 9999, "随便").unwrap_err().contains("没有 id=9999"));
        assert_eq!(folder_list(&db).unwrap().iter().find(|f| f.id == work.id).unwrap().name, "项目");

        // 回收站里的笔记不进计数
        db::note_trash(&db, n.id).unwrap();
        assert_eq!(folder_list(&db).unwrap().iter().find(|f| f.id == work.id).unwrap().count, 0);
        // 已删笔记拒绝置顶 / 移动
        assert!(note_pin(&db, n.id, true).unwrap_err().contains("没有 id="));
        assert!(note_move(&db, n.id, None).unwrap_err().contains("没有 id="));

        // 删文件夹：笔记回到未归档
        let moved = folder_delete(&db, work.id).unwrap();
        assert_eq!(moved, 1);
        // 这条已经在回收站里，note_get 看不到；直接查行确认 folder_id 已清空。
        assert!(db::note_get(&db, n.id).unwrap().is_none());
        let folder_in_db: Option<i64> = db
            .lock()
            .unwrap()
            .query_row("SELECT folder_id FROM notes WHERE id=?1", params![n.id], |r| r.get(0))
            .unwrap();
        assert!(folder_in_db.is_none(), "删文件夹后笔记应回到未归档");
        assert!(folder_delete(&db, work.id).unwrap_err().contains("没有 id="));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_delete_keeps_notes_and_lifts_children() {
        let dir = tmp("folder-del");
        let db = db::open_at(&dir, false).unwrap();
        let parent = folder_create(&db, "资料", None).unwrap();
        let child = folder_create(&db, "子项", Some(parent.id)).unwrap();
        let n = db::note_create(&db, "读书笔记", "正文").unwrap();
        note_move(&db, n.id, Some(parent.id)).unwrap();
        assert_eq!(folder_delete(&db, parent.id).unwrap(), 1);
        let left = folder_list(&db).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, child.id);
        assert!(left[0].parent_id.is_none(), "子文件夹应提到顶层，而不是跟着被删");
        let got = db::note_get(&db, n.id).unwrap().unwrap();
        assert!(got.folder_id.is_none());
        assert_eq!(got.title, "读书笔记");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_move_nests_guards_cycles_and_depth() {
        let dir = tmp("folder-move");
        let db = db::open_at(&dir, false).unwrap();
        let a = folder_create(&db, "资料", None).unwrap();
        let b = folder_create(&db, "读书", None).unwrap();
        let c = folder_create(&db, "已读", None).unwrap();
        let n = db::note_create(&db, "一本好书", "正文").unwrap();
        note_move(&db, n.id, Some(c.id)).unwrap();
        // 搬到别的父级下
        let moved = folder_move(&db, c.id, Some(b.id)).unwrap();
        assert_eq!(moved.parent_id, Some(b.id));
        assert_eq!(moved.count, 1);
        // 深一层仍可，且 count 只算直接挂的速记
        folder_move(&db, b.id, Some(a.id)).unwrap();
        let list = folder_list(&db).unwrap();
        let get = |id: i64| list.iter().find(|f| f.id == id).unwrap().clone();
        assert_eq!(get(a.id).parent_id, None);
        assert_eq!(get(a.id).count, 0);
        assert_eq!(get(b.id).parent_id, Some(a.id));
        assert_eq!(get(c.id).parent_id, Some(b.id));
        assert_eq!(get(c.id).count, 1, "孙文件夹的速记仍只计在它自己头上");
        // 速记的 folder_id / updated_at 不受影响
        let got = db::note_get(&db, n.id).unwrap().unwrap();
        assert_eq!(got.folder_id, Some(c.id));
        assert_eq!(got.updated_at, n.updated_at);
        // 同一父级再挪一次：原样返回、不改 sort
        let same = folder_move(&db, c.id, Some(b.id)).unwrap();
        assert_eq!(same.sort, get(c.id).sort);
        // 不能挪到自己或自己的子孙下面
        assert!(folder_move(&db, b.id, Some(b.id)).unwrap_err().contains("自己或子文件夹"));
        assert!(folder_move(&db, a.id, Some(c.id)).unwrap_err().contains("自己或子文件夹"));
        // 目标父级不存在 / 自己不存在
        assert!(folder_move(&db, a.id, Some(9999)).unwrap_err().contains("没有 id=9999"));
        assert!(folder_move(&db, 9999, None).unwrap_err().contains("没有 id=9999"));
        // 重名（大小写不敏感）拒绝；不同父级可以同名
        let inbox = folder_create(&db, "Inbox", None).unwrap();
        let inbox2 = folder_create(&db, "Inbox", Some(a.id)).unwrap();
        assert_eq!(inbox2.parent_id, Some(a.id));
        assert!(folder_move(&db, inbox.id, Some(a.id)).unwrap_err().contains("已有同名文件夹「Inbox」"));
        // 挪回顶层
        let up = folder_move(&db, c.id, None).unwrap();
        assert!(up.parent_id.is_none());
        assert_eq!(folder_list(&db).unwrap().iter().find(|f| f.id == c.id).unwrap().parent_id, None);
        // 深度上限：现在 a(1) > b(2)；再往下挂到第 5 层可以，第 6 层拒绝
        let mut parent = b.id;
        for i in 3..=MAX_FOLDER_DEPTH {
            let d = folder_create(&db, &format!("层{i}"), Some(parent)).unwrap();
            parent = d.id;
        }
        let deep = parent;
        // 第 5 层下面既不能新建也不能搬进去
        assert!(folder_create(&db, "再深", Some(deep)).unwrap_err().contains("最多嵌套"));
        let err = folder_move(&db, inbox2.id, Some(deep)).unwrap_err();
        assert!(err.contains("最多嵌套"), "got {err}");
        // 移动子树时按整棵子树高度算：另起一条独立链 L1 > L2 > … > L5，把两层的 P > Q 挂到 L4 → Q 变第 6 层，拒绝；挂到 L3 可以。
        let l1 = folder_create(&db, "L1", None).unwrap();
        let mut chain = vec![l1.id];
        let mut par = l1.id;
        for i in 2..=MAX_FOLDER_DEPTH {
            let d = folder_create(&db, &format!("L{i}"), Some(par)).unwrap();
            par = d.id;
            chain.push(d.id);
        }
        let p = folder_create(&db, "P", None).unwrap();
        let q = folder_create(&db, "Q", Some(p.id)).unwrap();
        assert!(folder_move(&db, p.id, Some(chain[MAX_FOLDER_DEPTH - 2])).unwrap_err().contains("最多嵌套"));
        folder_move(&db, p.id, Some(chain[MAX_FOLDER_DEPTH - 3])).unwrap();
        let list2 = folder_list(&db).unwrap();
        assert_eq!(list2.iter().find(|f| f.id == q.id).unwrap().parent_id, Some(p.id));
        assert_eq!(list2.iter().find(|f| f.id == p.id).unwrap().parent_id, Some(chain[MAX_FOLDER_DEPTH - 3]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tags_assign_replace_detach_and_counts() {
        let dir = tmp("tags");
        let db = db::open_at(&dir, false).unwrap();
        let n = db::note_create(&db, "设计稿", "配色与排版").unwrap();
        let a = tag_create(&db, " 设计 ", Some("lime")).unwrap();
        assert_eq!(a.name, "设计");
        assert_eq!(a.color.as_deref(), Some("lime"));
        let b = tag_create(&db, "想法", None).unwrap();
        assert!(tag_create(&db, "设计", None).unwrap_err().contains("同名"));
        assert!(tag_create(&db, "", None).unwrap_err().contains("不能为空"));
        assert!(tag_create(&db, &"标".repeat(TAG_NAME_MAX + 1), None).unwrap_err().contains("最多"));
        assert!(tag_create(&db, "颜色错", Some("gold")).unwrap_err().contains("不支持的标签颜色"));
        assert!(tag_create(&db, "空色", Some("  ")).unwrap().color.is_none());

        // 设置整组（重复 id 去重），返回按名字排序
        let got = note_tags_set(&db, n.id, &[b.id, a.id, a.id]).unwrap();
        assert_eq!(got.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), vec!["想法", "设计"]);
        let list = tag_list(&db).unwrap();
        assert_eq!(list.iter().find(|t| t.id == a.id).unwrap().count, 1);
        assert_eq!(list.iter().find(|t| t.id == b.id).unwrap().count, 1);

        // 替换成子集
        let got = note_tags_set(&db, n.id, &[b.id]).unwrap();
        assert_eq!(got.len(), 1);
        let list = tag_list(&db).unwrap();
        assert_eq!(list.iter().find(|t| t.id == a.id).unwrap().count, 0);

        // 未知标签：报错且不改动现有标签
        assert!(note_tags_set(&db, n.id, &[a.id, 4321]).unwrap_err().contains("没有 id=4321"));
        // 不存在的笔记
        assert!(note_tags_set(&db, 9876, &[a.id]).unwrap_err().contains("没有 id=9876"));
        // 清空
        assert!(note_tags_set(&db, n.id, &[]).unwrap().is_empty());
        assert_eq!(tag_list(&db).unwrap().len(), 3);

        // 重新挂上后删标签：只拆关联，笔记还在
        note_tags_set(&db, n.id, &[a.id]).unwrap();
        let unlinked = tag_delete(&db, a.id).unwrap();
        assert_eq!(unlinked, 1);
        assert!(tag_delete(&db, a.id).unwrap_err().contains("没有 id="));
        assert!(tag_list(&db).unwrap().iter().all(|t| t.id != a.id));
        let still = db::note_get(&db, n.id).unwrap().unwrap();
        assert_eq!(still.content, "配色与排版");
        let mut v = vec![still];
        attach_tags(&db, &mut v).unwrap();
        assert!(v[0].tags.is_empty());

        // 回收站里的笔记不计数
        let b2 = tag_create(&db, "归档", Some("cyan")).unwrap();
        note_tags_set(&db, n.id, &[b2.id]).unwrap();
        assert_eq!(tag_list(&db).unwrap().iter().find(|t| t.id == b2.id).unwrap().count, 1);
        db::note_trash(&db, n.id).unwrap();
        assert_eq!(tag_list(&db).unwrap().iter().find(|t| t.id == b2.id).unwrap().count, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tag_update_renames_recolors_and_keeps_notes() {
        let dir = tmp("tag-update");
        let db = db::open_at(&dir, false).unwrap();
        let n = db::note_create(&db, "设计稿", "配色与排版").unwrap();
        let before = db::note_get(&db, n.id).unwrap().unwrap();
        let a = tag_create(&db, "设计", Some("lime")).unwrap();
        let b = tag_create(&db, "想法", None).unwrap();
        note_tags_set(&db, n.id, &[a.id]).unwrap();

        // 改名：不影响颜色、挂着的速记、速记的 updated_at 与计数
        let got = tag_update(&db, a.id, Some("  方案  "), None).unwrap();
        assert_eq!(got.name, "方案");
        assert_eq!(got.color.as_deref(), Some("lime"));
        assert_eq!(got.count, 1);
        let listed = tag_list(&db).unwrap();
        let row = listed.iter().find(|t| t.id == a.id).unwrap();
        assert_eq!(row.name, "方案");
        assert_eq!(row.count, 1);
        let after = db::note_get(&db, n.id).unwrap().unwrap();
        assert_eq!(after.updated_at, before.updated_at);
        let mut v = vec![after];
        attach_tags(&db, &mut v).unwrap();
        assert_eq!(v[0].tags[0].name, "方案", "速记载体上的标签名应跟着库走");
        assert_eq!(v[0].tags[0].color.as_deref(), Some("lime"));

        // 换色：不影响名字、关联；清无色（空串）；非法颜色被拒且不改动
        let got = tag_update(&db, a.id, None, Some("violet")).unwrap();
        assert_eq!(got.name, "方案");
        assert_eq!(got.color.as_deref(), Some("violet"));
        assert_eq!(got.count, 1);
        assert!(tag_update(&db, a.id, None, Some("gold")).unwrap_err().contains("不支持的标签颜色"));
        assert_eq!(tag_list(&db).unwrap().iter().find(|t| t.id == a.id).unwrap().color.as_deref(), Some("violet"));
        let got = tag_update(&db, a.id, None, Some("  ")).unwrap();
        assert!(got.color.is_none());
        assert_eq!(got.name, "方案");

        // 校验：不能改成别人的名字（大小写不敏感）、空名、过长、控制字符；改成自己的大小写可以
        let upper = " 设计 ";
        let got = tag_update(&db, a.id, Some(upper), Some("cyan")).unwrap();
        assert_eq!(got.name, "设计");
        assert_eq!(got.color.as_deref(), Some("cyan"));
        let tb = tag_create(&db, "配色", Some("amber")).unwrap();
        assert!(tag_update(&db, a.id, Some(" 配色 "), None).unwrap_err().contains("同名"));
        assert!(tag_update(&db, a.id, Some("   "), None).unwrap_err().contains("不能为空"));
        assert!(tag_update(&db, a.id, Some(&"标".repeat(TAG_NAME_MAX + 1)), None).unwrap_err().contains("最多"));
        assert!(tag_update(&db, a.id, Some("坏\t名"), None).unwrap_err().contains("控制字符"));
        assert_eq!(tag_list(&db).unwrap().iter().find(|t| t.id == a.id).unwrap().name, "设计", "失败的改名不应落库");
        assert_eq!(tag_update(&db, a.id, Some("design"), None).unwrap().name, "design", "只改自己的大小写不算重名");
        tag_update(&db, a.id, Some("设计"), None).unwrap();
        assert_eq!(tag_update(&db, tb.id, None, Some("lime")).unwrap().name, "配色");

        // 不存在的 id
        assert!(tag_update(&db, 9999, Some("随便"), Some("lime")).unwrap_err().contains("没有 id=9999"));
        // 删掉另一个标签后原有标签的计数在改色时仍正确；回收站里的速记不计数
        db::note_trash(&db, n.id).unwrap();
        let got = tag_update(&db, a.id, None, Some("red")).unwrap();
        assert_eq!(got.count, 0);
        assert_eq!(got.color.as_deref(), Some("red"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn attach_and_filter_by_folder_unfiled_and_tag() {
        let dir = tmp("filter");
        let db = db::open_at(&dir, false).unwrap();
        let f = folder_create(&db, "工作", None).unwrap();
        let t = tag_create(&db, "重要", Some("amber")).unwrap();
        let n1 = db::note_create(&db, "甲", "一").unwrap();
        let n2 = db::note_create(&db, "乙", "二").unwrap();
        let n3 = db::note_create(&db, "丙", "三").unwrap();
        note_move(&db, n1.id, Some(f.id)).unwrap();
        note_move(&db, n2.id, Some(f.id)).unwrap();
        note_tags_set(&db, n2.id, &[t.id]).unwrap();
        note_pin(&db, n3.id, true).unwrap();

        // 列表：置顶优先，带 folder_id 与 tags
        let mut all = db::note_list(&db, 50).unwrap();
        attach_tags(&db, &mut all).unwrap();
        assert_eq!(all[0].id, n3.id, "置顶应排最前");
        assert!(all[0].pinned);
        let two = all.iter().find(|n| n.id == n2.id).unwrap();
        assert_eq!(two.folder_id, Some(f.id));
        assert_eq!(two.tags, vec![NoteTag { id: t.id, name: "重要".into(), color: Some("amber".into()) }]);

        let mut v = all.clone();
        filter_notes(&mut v, Some(f.id), false, None);
        // 同毫秒创建的两条 updated_at 相同，先后看列表原顺序：筛选只做保留、不重排。
        let expect: Vec<i64> = all.iter().filter(|n| n.folder_id == Some(f.id)).map(|n| n.id).collect();
        assert_eq!(expect.len(), 2);
        assert_eq!(v.iter().map(|n| n.id).collect::<Vec<_>>(), expect);
        let mut v = all.clone();
        filter_notes(&mut v, None, true, None);
        assert_eq!(v.iter().map(|n| n.id).collect::<Vec<_>>(), vec![n3.id]);
        let mut v = all.clone();
        filter_notes(&mut v, None, false, Some(t.id));
        assert_eq!(v.iter().map(|n| n.id).collect::<Vec<_>>(), vec![n2.id]);
        let mut v = all.clone();
        filter_notes(&mut v, Some(f.id), false, Some(t.id));
        assert_eq!(v.iter().map(|n| n.id).collect::<Vec<_>>(), vec![n2.id]);
        let mut v = all.clone();
        filter_notes(&mut v, Some(f.id + 100), false, None);
        assert!(v.is_empty());
        // 取消置顶后 pinned 变回 false，且不丢标签 / 文件夹
        note_pin(&db, n3.id, false).unwrap();
        let got = db::note_get(&db, n3.id).unwrap().unwrap();
        assert!(!got.pinned);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ------------------------------------------------------------ 最近删除（v0.51）

    #[test]
    fn trash_list_restore_keeps_folder_tags_and_pin() {
        let dir = tmp("trash-restore");
        let db = db::open_at(&dir, false).unwrap();
        let live = db::note_create(&db, "还在的", "正常速记").unwrap();
        let n = db::note_create(&db, "周报", "本周做了三件事").unwrap();
        let other = db::note_create(&db, "想法", "也许可以做").unwrap();
        let work = folder_create(&db, "工作", None).unwrap();
        let t1 = tag_create(&db, "会议", Some("cyan")).unwrap();
        let t2 = tag_create(&db, "重要", Some("red")).unwrap();
        note_move(&db, n.id, Some(work.id)).unwrap();
        note_tags_set(&db, n.id, &[t1.id, t2.id]).unwrap();
        note_pin(&db, n.id, true).unwrap();
        let before = db::note_get(&db, n.id).unwrap().unwrap();
        // 还没删时，最近删除是空的；恢复 / 彻底删除也不认未删除的笔记。
        assert!(deleted_list(&db, 50).unwrap().is_empty());
        assert!(note_restore(&db, n.id).unwrap_err().contains("没有 id="));
        assert!(note_purge(&db, n.id).unwrap_err().contains("没有 id="));
        assert!(db::note_get(&db, n.id).unwrap().is_some(), "彻底删除不能动正常笔记");
        // 软删：正常列表 / 搜索 / 计数看不到；最近删除里出现，带正文、删除前文件夹 / 标签 / 置顶。
        std::thread::sleep(std::time::Duration::from_millis(3));
        db::note_trash(&db, n.id).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(3));
        db::note_trash(&db, other.id).unwrap();
        assert!(db::note_list(&db, 50).unwrap().iter().all(|x| x.id != n.id && x.id != other.id));
        assert!(db::note_search_like(&db, "周报", 50).unwrap().is_empty(), "回收站里的不应被列表搜索命中");
        let trash = deleted_list(&db, 50).unwrap();
        assert_eq!(trash.len(), 2);
        // 后删的排在前面（deleted_at 倒序）。
        assert_eq!(trash[0].id, other.id);
        let hit = trash.iter().find(|x| x.id == n.id).unwrap();
        assert_eq!(hit.title, "周报");
        assert_eq!(hit.content, "本周做了三件事");
        assert_eq!(hit.folder_id, Some(work.id));
        assert!(hit.pinned);
        assert_eq!(hit.tags.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), vec!["会议", "重要"]);
        assert!(hit.deleted_at > before.updated_at, "deleted_at 应晚于编辑时间");
        // limit 生效
        assert_eq!(deleted_list(&db, 1).unwrap().len(), 1);
        assert_eq!(deleted_list(&db, 1).unwrap()[0].id, other.id);
        // 回收站里的不计入文件夹 / 标签计数
        assert_eq!(folder_list(&db).unwrap().iter().find(|f| f.id == work.id).unwrap().count, 0);
        assert_eq!(tag_list(&db).unwrap().iter().find(|t| t.id == t1.id).unwrap().count, 0);
        // 恢复：回到列表、保留文件夹 / 标签 / 置顶，updated_at 刷新为恢复时刻，从最近删除消失。
        std::thread::sleep(std::time::Duration::from_millis(3));
        let back = note_restore(&db, n.id).unwrap();
        assert_eq!(back.id, n.id);
        assert_eq!(back.folder_id, Some(work.id));
        assert!(back.pinned);
        assert_eq!(back.tags.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), vec!["会议", "重要"]);
        assert!(back.updated_at > before.updated_at, "恢复应刷新 updated_at");
        assert_eq!(back.created_at, before.created_at);
        assert_eq!(back.title, "周报");
        assert_eq!(back.content, "本周做了三件事");
        let got = db::note_get(&db, n.id).unwrap().unwrap();
        assert_eq!(got.folder_id, Some(work.id));
        let list = db::note_list(&db, 50).unwrap();
        // 置顶的回到最前；未置顶的 live 在后
        assert_eq!(list.iter().map(|x| x.id).collect::<Vec<_>>(), vec![n.id, live.id]);
        assert_eq!(deleted_list(&db, 50).unwrap().iter().map(|x| x.id).collect::<Vec<_>>(), vec![other.id]);
        assert_eq!(folder_list(&db).unwrap().iter().find(|f| f.id == work.id).unwrap().count, 1);
        assert_eq!(tag_list(&db).unwrap().iter().find(|t| t.id == t1.id).unwrap().count, 1);
        // 恢复后已是正常笔记：不能再次恢复，可以正常置顶 / 编辑 / 被搜索。
        assert!(note_restore(&db, n.id).unwrap_err().contains("没有 id="));
        note_pin(&db, n.id, false).unwrap();
        db::note_update(&db, n.id, "周报（改）", "改过了").unwrap();
        assert_eq!(db::note_get(&db, n.id).unwrap().unwrap().title, "周报（改）");
        let found = db::note_search_like(&db, "周报", 50).unwrap();
        assert_eq!(found.iter().map(|x| x.id).collect::<Vec<_>>(), vec![n.id]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trash_restore_after_folder_deleted_falls_back_to_unfiled() {
        let dir = tmp("trash-folder-gone");
        let db = db::open_at(&dir, false).unwrap();
        let n = db::note_create(&db, "资料", "收集到的链接").unwrap();
        let f = folder_create(&db, "临时", None).unwrap();
        note_move(&db, n.id, Some(f.id)).unwrap();
        db::note_trash(&db, n.id).unwrap();
        // 删除文件夹：回收站里的速记 folder_id 被置空
        folder_delete(&db, f.id).unwrap();
        let back = note_restore(&db, n.id).unwrap();
        assert!(back.folder_id.is_none(), "原文件夹已删：恢复后应回到未归档");
        assert!(back.tags.is_empty());
        assert!(!back.pinned);
        assert!(folder_list(&db).unwrap().iter().all(|x| x.id != f.id));
        // 即使 folders 表里的行被直接删掉（绕过 folder_delete），恢复时也会兜底回未归档。
        let f2 = folder_create(&db, "手动删", None).unwrap();
        note_move(&db, n.id, Some(f2.id)).unwrap();
        db::note_trash(&db, n.id).unwrap();
        db.lock().unwrap().execute("DELETE FROM folders WHERE id=?1", params![f2.id]).unwrap();
        assert_eq!(deleted_list(&db, 10).unwrap()[0].folder_id, Some(f2.id));
        let back2 = note_restore(&db, n.id).unwrap();
        assert!(back2.folder_id.is_none(), "原文件夹行不在时应兜底回未归档");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trash_purge_and_purge_all_only_touch_trashed_rows() {
        let dir = tmp("trash-purge");
        let db = db::open_at(&dir, false).unwrap();
        let live = db::note_create(&db, "留下的", "别删我").unwrap();
        let a = db::note_create(&db, "草稿 A", "要彻底删掉的").unwrap();
        let b = db::note_create(&db, "草稿 B", "也要清掉").unwrap();
        let t = tag_create(&db, "临时", Some("amber")).unwrap();
        note_tags_set(&db, a.id, &[t.id]).unwrap();
        note_tags_set(&db, b.id, &[t.id]).unwrap();
        db::note_trash(&db, a.id).unwrap();
        db::note_trash(&db, b.id).unwrap();
        // 彻底删除一条：行真的没了、标签关联也没了；不能再恢复，也不能再删一次。
        note_purge(&db, a.id).unwrap();
        assert!(db::note_get(&db, a.id).unwrap().is_none());
        let left: i64 = db
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM note_tags WHERE note_id=?1", params![a.id], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0, "彻底删除应一并拆掉 note_tags");
        assert!(note_restore(&db, a.id).unwrap_err().contains("没有 id="));
        assert!(note_purge(&db, a.id).unwrap_err().contains("没有 id="));
        assert_eq!(deleted_list(&db, 50).unwrap().iter().map(|x| x.id).collect::<Vec<_>>(), vec![b.id]);
        // 正常笔记不受影响；清空只删回收站里的
        assert!(note_purge(&db, live.id).unwrap_err().contains("没有 id="));
        assert_eq!(note_purge_all(&db).unwrap(), 1);
        assert!(deleted_list(&db, 50).unwrap().is_empty());
        assert!(db::note_get(&db, b.id).unwrap().is_none());
        let kept = db::note_get(&db, live.id).unwrap().unwrap();
        assert_eq!(kept.title, "留下的");
        let tag_rows: i64 = db.lock().unwrap().query_row("SELECT COUNT(*) FROM note_tags", [], |r| r.get(0)).unwrap();
        assert_eq!(tag_rows, 0);
        // 空的回收站再清一次返回 0，不报错
        assert_eq!(note_purge_all(&db).unwrap(), 0);
        // 把留下的也删了：清空删掉它，但标签本身仍在
        db::note_trash(&db, live.id).unwrap();
        assert_eq!(note_purge_all(&db).unwrap(), 1);
        assert!(db::note_list(&db, 50).unwrap().is_empty());
        assert!(tag_list(&db).unwrap().iter().any(|x| x.id == t.id));
        // FTS 触发器与行同步：彻底删掉的行不会在 notes_fts 留下可命中的残影
        let ghost: i64 = db
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM notes_fts WHERE notes_fts MATCH '草稿'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ghost, 0, "彻底删除应触发 notes_ad 清掉 FTS 索引");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn page_filters_pages_and_counts_accurately() {
        let dir = tmp("page");
        let db = db::open_at(&dir, false).unwrap();
        let work = folder_create(&db, "工作", None).unwrap();
        let sub = folder_create(&db, "周报", Some(work.id)).unwrap();
        let t_hot = tag_create(&db, "紧急", Some("red")).unwrap();
        let t_ok = tag_create(&db, "常规", None).unwrap();
        // 7 条未删 + 1 条软删；给每条不同的 updated_at 让顺序完全确定（越大越靠前）。
        let mut ids = Vec::new();
        for i in 0..7 {
            let n = db::note_create(&db, &format!("速记 {i}"), &format!("正文 {i}")).unwrap();
            db.lock()
                .unwrap()
                .execute("UPDATE notes SET updated_at=?2 WHERE id=?1", params![n.id, 1000 + i])
                .unwrap();
            ids.push(n.id);
        }
        let gone = db::note_create(&db, "回收站里的", "站会").unwrap();
        db::note_trash(&db, gone.id).unwrap();
        // ids[6] 最新 → 排序 [6,5,4,3,2,1,0]
        let desc: Vec<i64> = ids.iter().rev().copied().collect();
        // 置顶：最老的 ids[0] 置顶后排最前
        note_pin(&db, ids[0], true).unwrap();
        let mut order = vec![ids[0]];
        order.extend(desc.iter().filter(|&&x| x != ids[0]));
        // 整理：0,1 在 工作；2 在 周报（子）；3 未归档；4,5,6 未归档
        note_move(&db, ids[0], Some(work.id)).unwrap();
        note_move(&db, ids[1], Some(work.id)).unwrap();
        note_move(&db, ids[2], Some(sub.id)).unwrap();
        // 标签：0,2,4 贴 紧急；4 也贴 常规
        note_tags_set(&db, ids[0], &[t_hot.id]).unwrap();
        note_tags_set(&db, ids[2], &[t_hot.id]).unwrap();
        note_tags_set(&db, ids[4], &[t_hot.id, t_ok.id]).unwrap();
        // 搜索词：把 ids[5] 的正文加「站会 100%」；ids[3] 标题加「站会」
        db.lock()
            .unwrap()
            .execute("UPDATE notes SET content=?2 WHERE id=?1", params![ids[5], "站会记录 100% 完成"])
            .unwrap();
        db.lock()
            .unwrap()
            .execute("UPDATE notes SET title=?2 WHERE id=?1", params![ids[3], "站会速记"])
            .unwrap();

        let pick = |page: &NotePage| -> Vec<i64> { page.items.iter().map(|n| n.id).collect() };
        // 1) 空筛选分页：每页 total 都一样，翻完恰好 7 条、无重复、无遗漏、保持顺序。
        let f = NoteFilter::default();
        let p1 = page(&db, &f, 3, 0).unwrap();
        let p2 = page(&db, &f, 3, 3).unwrap();
        let p3 = page(&db, &f, 3, 6).unwrap();
        let p4 = page(&db, &f, 3, 9).unwrap();
        assert_eq!((p1.total, p2.total, p3.total, p4.total), (7, 7, 7, 7), "回收站里的不计入 total");
        assert_eq!(pick(&p1), order[0..3].to_vec());
        assert_eq!(pick(&p2), order[3..6].to_vec());
        assert_eq!(pick(&p3), order[6..7].to_vec());
        assert!(p4.items.is_empty());
        let mut seen: Vec<i64> = [&p1, &p2, &p3].iter().flat_map(|p| pick(p)).collect();
        seen.sort();
        let mut want = ids.clone();
        want.sort();
        assert_eq!(seen, want, "翻页不漏不重");
        assert!(p1.items.iter().all(|n| n.id != gone.id), "软删的不出现");
        assert_eq!(p2.offset, 3);
        assert_eq!(p1.limit, 3);
        // 标签随条目返回
        assert_eq!(p1.items[0].tags.len(), 1);
        assert_eq!(p1.items[0].tags[0].name, "紧急");
        // 2) 边界：offset 负数按 0；limit <= 0 仍返回总数；limit 巨大也只给全部。
        assert_eq!(pick(&page(&db, &f, 2, -5).unwrap()), order[0..2].to_vec());
        let zero = page(&db, &f, 0, 0).unwrap();
        assert!(zero.items.is_empty() && zero.total == 7 && zero.limit == 0);
        assert_eq!(pick(&page(&db, &f, 100, 0).unwrap()).len(), 7);
        // 3) 只算直接挂在文件夹里的：工作 有 0,1；周报 只有 2。
        let in_work = page(&db, &NoteFilter { folder_id: Some(work.id), ..Default::default() }, 50, 0).unwrap();
        assert_eq!(in_work.total, 2);
        assert_eq!(pick(&in_work), vec![ids[0], ids[1]]);
        let in_sub = page(&db, &NoteFilter { folder_id: Some(sub.id), ..Default::default() }, 50, 0).unwrap();
        assert_eq!(pick(&in_sub), vec![ids[2]]);
        // 4) 未归档 4 条：4,5,6,3（按顺序 6,5,4,3）。
        let unf = page(&db, &NoteFilter { unfiled: true, ..Default::default() }, 50, 0).unwrap();
        assert_eq!(unf.total, 4);
        assert_eq!(pick(&unf), vec![ids[6], ids[5], ids[4], ids[3]]);
        // unfiled 优先于 folder_id
        let both = page(&db, &NoteFilter { unfiled: true, folder_id: Some(work.id), ..Default::default() }, 50, 0).unwrap();
        assert_eq!(pick(&both), vec![ids[6], ids[5], ids[4], ids[3]]);
        // 5) 标签筛选：紧急 3 条（0,2,4）；再叠加未归档只剩 4；再叠加文件夹工作只剩 0。
        let hot = page(&db, &NoteFilter { tag_id: Some(t_hot.id), ..Default::default() }, 50, 0).unwrap();
        assert_eq!(pick(&hot), vec![ids[0], ids[4], ids[2]]);
        let hot_unf = page(&db, &NoteFilter { tag_id: Some(t_hot.id), unfiled: true, ..Default::default() }, 50, 0).unwrap();
        assert_eq!(pick(&hot_unf), vec![ids[4]]);
        let hot_work = page(&db, &NoteFilter { tag_id: Some(t_hot.id), folder_id: Some(work.id), ..Default::default() }, 50, 0).unwrap();
        assert_eq!(pick(&hot_work), vec![ids[0]]);
        let ok_only = page(&db, &NoteFilter { tag_id: Some(t_ok.id), ..Default::default() }, 50, 0).unwrap();
        assert_eq!(pick(&ok_only), vec![ids[4]]);
        // 6) 子串搜索：站会 命中 3（标题）与 5（正文）；不命中回收站里的；100% 字面量只命中 5；多词 AND。
        let q = |s: &str| NoteFilter { q: Some(s.to_string()), ..Default::default() };
        assert_eq!(pick(&page(&db, &q("站会"), 50, 0).unwrap()), vec![ids[5], ids[3]]);
        assert_eq!(page(&db, &q("站会"), 50, 0).unwrap().total, 2);
        assert_eq!(pick(&page(&db, &q("100%"), 50, 0).unwrap()), vec![ids[5]]);
        assert_eq!(pick(&page(&db, &q("站会 100%"), 50, 0).unwrap()), vec![ids[5]]);
        assert_eq!(pick(&page(&db, &q("站会 完成"), 50, 0).unwrap()), vec![ids[5]]);
        assert!(page(&db, &q("%"), 50, 0).unwrap().total <= 1, "百分号当字面量");
        assert_eq!(page(&db, &q("   "), 50, 0).unwrap().total, 7, "空查询等于不搜索");
        // 7) 组合：未归档 + 紧急 + 搜索「站会」交集为空；去掉搜索只剩 4；再加 常规标签交集仍是 4。
        let combo_none = page(&db, &NoteFilter { unfiled: true, tag_id: Some(t_hot.id), q: Some("站会".into()), ..Default::default() }, 50, 0).unwrap();
        assert_eq!(combo_none.total, 0);
        assert!(combo_none.items.is_empty());
        let combo = page(&db, &NoteFilter { unfiled: true, tag_id: Some(t_hot.id), q: None, ..Default::default() }, 3, 0).unwrap();
        assert_eq!(combo.total, 1);
        // 搜索 + 分页：空结果页仍带正确 total
        let paged_q = page(&db, &q("正文"), 2, 2).unwrap();
        assert_eq!(paged_q.total, 6, "正文 7 条里 ids[5] 的正文已被换成站会记录，只剩 6 条");
        let body_hits: Vec<i64> = order.iter().copied().filter(|&id| id != ids[5]).collect();
        assert_eq!(pick(&paged_q), body_hits[2..4].to_vec());
        // 8) 未知文件夹 / 标签不是错误，匹配 0 条。
        assert_eq!(page(&db, &NoteFilter { folder_id: Some(99999), ..Default::default() }, 50, 0).unwrap().total, 0);
        assert_eq!(page(&db, &NoteFilter { tag_id: Some(99999), ..Default::default() }, 50, 0).unwrap().total, 0);
        // 9) 计数不随筛选变化：全部 7、未归档 4；删一条未归档、移一条到工作区、恢复它都会跟着变。
        assert_eq!(counts(&db).unwrap(), NoteCounts { all: 7, unfiled: 4 });
        db::note_trash(&db, ids[6]).unwrap();
        assert_eq!(counts(&db).unwrap(), NoteCounts { all: 6, unfiled: 3 });
        assert_eq!(page(&db, &f, 50, 0).unwrap().total, 6);
        note_move(&db, ids[3], Some(sub.id)).unwrap();
        assert_eq!(counts(&db).unwrap(), NoteCounts { all: 6, unfiled: 2 });
        note_restore(&db, ids[6]).unwrap();
        assert_eq!(counts(&db).unwrap(), NoteCounts { all: 7, unfiled: 3 });
        // 与文件夹 count 对账：各文件夹直接 count + unfiled == all。
        let fl = folder_list(&db).unwrap();
        assert_eq!(fl.iter().map(|x| x.count).sum::<i64>() + counts(&db).unwrap().unfiled, 7);
        // 10) 空库
        let dir2 = tmp("page-empty");
        let db2 = db::open_at(&dir2, false).unwrap();
        let e = page(&db2, &NoteFilter::default(), 10, 0).unwrap();
        assert_eq!(e.total, 0);
        assert!(e.items.is_empty());
        assert_eq!(counts(&db2).unwrap(), NoteCounts { all: 0, unfiled: 0 });
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }
    #[test]
    fn links_finds_backlinks_by_title_rules_and_ignores_self_deleted_and_tags() {
        let dir = tmp("links");
        let db = db::open_at(&dir, false).unwrap();
        let target = db::note_create(&db, "设计评审", "自己的正文 [[设计评审]] 不算").unwrap();
        let _a = db::note_create(&db, "会议纪要", "结论见 [[设计评审]]。").unwrap();
        let _b = db::note_create(&db, "周报", "见 [[ 设计评审 ]]，还有 [[设计评审]] 两次只算一条；[[#设计评审]] 是标签不算；[[跨\n行]] 不算。").unwrap();
        let _c = db::note_create(&db, "无关", "[[其他]]").unwrap();
        let _d = db::note_create(&db, "大小写", "[[DRAFT]]").unwrap();
        let _upper = db::note_create(&db, "Draft", "x").unwrap();
        let gone = db::note_create(&db, "已删的来源", "[[设计评审]]").unwrap();
        db::note_trash(&db, gone.id).unwrap();
        let back = links(&db, target.id).unwrap();
        let titles: Vec<&str> = back.iter().map(|l| l.title.as_str()).collect();
        assert_eq!(titles, vec!["会议纪要", "周报"], "自己、软删、标签引用、未闭合都不算");
        assert_eq!(links(&db, _upper.id).unwrap().len(), 1);
        assert_eq!(links(&db, _upper.id).unwrap()[0].title, "大小写");
        // 改名后旧标题不再命中，新标题命中
        db::note_update(&db, target.id, "设计评审会", "x").unwrap();
        assert_eq!(links(&db, target.id).unwrap().len(), 0);
        let _e = db::note_create(&db, "改名后", "见 [[设计评审会]]").unwrap();
        assert_eq!(links(&db, target.id).unwrap().len(), 1);
        // 未知 / 软删的目标
        let err = links(&db, 999_999).unwrap_err();
        assert!(err.contains("没有 id=999999 的笔记"), "{err}");
        assert!(links(&db, gone.id).unwrap_err().contains("没有 id="));
        // 嵌套只认内层；超长不解析
        let long = "x".repeat(LINK_NAME_MAX);
        assert!(body_mentions("[[外层 [[设计评审]] 尾", "设计评审"));
        assert!(!body_mentions("[[外层 [[别的]] 尾", "外层"));
        assert!(body_mentions(&format!("[[{long}]]"), &long));
        let longer = format!("{long}x");
        assert!(!body_mentions(&format!("[[{longer}]]"), &long), "超过 60 字的名字不解析");
        let _ = std::fs::remove_dir_all(&dir);
    }

}
