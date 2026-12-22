//! 变更日志：Agent 写过的每一处（ARCHITECTURE §16.3 / DESIGN §16）。
//!
//! 为什么要有这张表：时间线回答「它刚才做了什么」，这张表回答「它这两天
//! 到底动过我什么」。前者是过程（读也算），后者只有写操作，按天按任务聚合，
//! 每一条都能单独回滚。
//!
//! 三条约束（DESIGN §16.4）：
//! 1. 不撒谎——不可撤销的写操作（app.launch、将来的 shell.run）也进表，
//!    只是 undoable=0；给不出撤销就直说，不给一个点了没反应的按钮。
//! 2. 不隐藏——回滚过的行留着（undone_at 非空），界面上加删除线。
//! 3. 能整组——一轮任务写了八处，用户想的是「把这次退掉」，所以按 task 也能撤。
//!
//! undo_token 里存的是 JSON：撤销需要的「撤销之前是什么样」。
//! 不存差值（diff）是因为我们的写操作总共就几种（待办 / 笔记 / 记忆），
//! 存快照比存 diff 简单且绝不会算错——数据量也只有一个结构体。
//!
//! checkpoint（ARCHITECTURE §16.3）：每个写操作在 change_log 之前先落一行
//! agent_checkpoints，change_log.checkpoint_id 指回它。SQLite 行类写操作（待办 / 笔记 /
//! 记忆）的撤销凭据（undo_token）本身就是一份完整快照，所以 snapshot_dir 留空、
//! paths_json 记逻辑路径（todos# / notes/ / memory/）；文件类写操作（file.write /
//! file.edit / file.trash）在工具里先拍影子目录快照（checkpoints/pending-…），
//! 这里落完检查点行后把它改名到 checkpoints/<id> 并写回 snapshot_dir，撤销时按
//! undo_token.snapshot 里的 old 字节还原，或者把回收站条目挪回原位。

use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::{self, now_ms, Db};
use crate::memory;

#[derive(Debug, Serialize, Deserialize)]
pub struct Change {
    pub id: i64,
    pub task_id: Option<i64>,
    /// 这一处写操作落下的检查点（agent_checkpoints.id）。面板 meta 行显示它，
    /// 撤销凭据 checkpoint:<id> 也指它。
    pub checkpoint_id: Option<i64>,
    /// 那一轮的目标（LEFT JOIN agent_tasks）。面板上按任务折起来时要有个名字。
    pub task_goal: Option<String>,
    pub tool: String,
    /// create / update / move / trash / run（DESIGN §16.2 的六个标签）
    pub op: String,
    pub path: Option<String>,
    pub added: i64,
    pub removed: i64,
    pub undoable: bool,
    pub undone_at: Option<i64>,
    /// 一句话说明（工具自己的 summary）与逐行差异。都在 undo_token 那坨 JSON 里，
    /// 单独开两列会让 change_log 变成一张什么都往里塞的表。
    pub summary: String,
    pub diff: Value,
    pub created_at: i64,
}

const COLS: &str = "id, task_id, checkpoint_id, tool, op, path, added, removed, undoable, undone_at, created_at, undo_token,
    (SELECT goal FROM agent_tasks t WHERE t.id = change_log.task_id)";

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Change> {
    let token: Option<String> = r.get(11)?;
    let parsed: Value = token
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(Value::Null);
    Ok(Change {
        id: r.get(0)?,
        task_id: r.get(1)?,
        checkpoint_id: r.get(2)?,
        tool: r.get(3)?,
        op: r.get(4)?,
        path: r.get(5)?,
        added: r.get(6)?,
        removed: r.get(7)?,
        undoable: r.get::<_, i64>(8)? != 0,
        undone_at: r.get(9)?,
        created_at: r.get(10)?,
        summary: parsed
            .get("summary")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        diff: parsed.get("diff").cloned().unwrap_or_else(|| Value::Array(vec![])),
        task_goal: r.get(12)?,
    })
}

#[allow(clippy::too_many_arguments)]
fn insert(
    db: &Db,
    task_id: Option<i64>,
    tool: &str,
    op: &str,
    path: &str,
    added: i64,
    removed: i64,
    undoable: bool,
    token: Option<Value>,
) -> Result<i64, String> {
    insert_with_snapshot(db, task_id, tool, op, path, added, removed, undoable, token, None)
}

/// 带影子目录快照的检查点落库：staging 是工具拍完还没归位的目录，
/// 落完 agent_checkpoints 行后改名到 checkpoints/<checkpoint_id>，
/// 并把最终路径写回 snapshot_dir 与 undo_token.snapshot（撤销凭据要能找到旧字节）。
#[allow(clippy::too_many_arguments)]
fn insert_with_snapshot(
    db: &Db,
    task_id: Option<i64>,
    tool: &str,
    op: &str,
    path: &str,
    added: i64,
    removed: i64,
    undoable: bool,
    mut token: Option<Value>,
    staging: Option<&str>,
) -> Result<i64, String> {
    let ts = now_ms();
    let checkpoint_id = {
        let conn = db.lock()?;
        // 每个写操作先落 checkpoint，再落 change_log 并指回它（ARCHITECTURE §16.3/§16.4）。
        // label 是给人看的一行「改了什么」，paths_json 记逻辑路径（SQLite 行用逻辑路径）。
        conn.execute(
            "INSERT INTO agent_checkpoints (task_id, label, paths_json, snapshot_dir, created_at)
             VALUES (?1, ?2, ?3, NULL, ?4)",
            params![task_id.unwrap_or(0), format!("{op} {path}"), json!([path]).to_string(), ts],
        )
        .map_err(|e| format!("写检查点失败：{e}"))?;
        conn.last_insert_rowid()
    };
    if let Some(st) = staging {
        let final_dir = crate::files::checkpoints_dir(db)?.join(checkpoint_id.to_string());
        if let Err(e) = crate::files::move_any(std::path::Path::new(st), &final_dir) {
            // 改名失败不阻止记账：快照还留在 pending-… 里，撤销照样能用。
            eprintln!("[helm] 检查点快照归位失败：{e}");
        } else {
            let final_s = final_dir.display().to_string();
            if let Some(Value::Object(m)) = token.as_mut() {
                m.insert("snapshot".into(), json!(final_s));
            }
            let conn = db.lock()?;
            conn.execute(
                "UPDATE agent_checkpoints SET snapshot_dir=?2 WHERE id=?1",
                params![checkpoint_id, final_s],
            )
            .map_err(|e| format!("写检查点快照路径失败：{e}"))?;
        }
    }
    let conn = db.lock()?;
    conn.execute(
        "INSERT INTO change_log (task_id, checkpoint_id, tool, op, path, added, removed, undoable, undo_token, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            task_id,
            checkpoint_id,
            tool,
            op,
            path,
            added,
            removed,
            undoable as i64,
            token.map(|t| t.to_string()),
            ts
        ],
    )
    .map_err(|e| format!("写变更失败：{e}"))?;
    Ok(conn.last_insert_rowid())
}

/// 一行 diff：'add' / 'del' / 'ctx' 加正文。面板展开时按这个渲染。
fn d(kind: &str, text: &str) -> Value {
    json!({ "kind": kind, "text": text })
}

/// 一轮工具调用之后记一笔。只有写操作会落表——读操作记进来会把面板冲成垃圾。
///
/// 调用点在 agent::exec_and_record：审批通过和自动执行走同一条路，
/// 所以「记变更」也只有一处，漏记不可能发生在一半路径上。
/// 返回值是这条变更的行号（可撤销的才会有 Some）——调用方把它拼成
/// `undoToken`（`change:<id>`）塞回工具结果，模型就有了「回滚这一处」的凭据
/// （TOOLS §7：写操作必返 undoToken）。不可撤销的（app.launch）也落表，只留痕。
pub fn record(db: &Db, task_id: Option<i64>, tool: &str, args: &Value, result: &Value) -> Result<Option<i64>, String> {
    let ok_flag = result.get("ok").and_then(|b| b.as_bool()).unwrap_or(false);
    if !ok_flag {
        // 失败的写操作不留痕：什么都没变，列出来只会让人以为变了。
        return Ok(None);
    }
    let data = result.get("data").cloned().unwrap_or(Value::Null);
    let summary = result
        .get("summary")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    match tool {
        "todo.create" => {
            let id = data.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let due = data.get("due").and_then(|v| v.as_str()).unwrap_or("");
            return Ok(Some(insert(
                db,
                task_id,
                tool,
                "create",
                &format!("todos# {title}"),
                1,
                0,
                true,
                Some(json!({
                    "kind": "todo", "id": id, "summary": summary,
                    // text 里不带 +/− 前缀：符号由面板按 kind 画（带上会显示成「+ + 标题」）。
                    "diff": [d("add", &title), d("ctx", &if due.is_empty() { "截止 —".to_string() } else { format!("截止 {due}") })]
                })),
            )?));
        }
        "todo.update" => {
            // 没有 before 说明工具自己判定「一个字都没改」（只传了 id）。
            // 这种不落表：面板上多一行「修改 todos/ 」只会让人以为自己漏看了。
            let Some(before) = data.get("before").cloned().filter(|v| !v.is_null()) else {
                return Ok(None);
            };
            let id = data.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("");
            // 撤销要的是「改之前是什么样」。工具在改之前自己拍了一张
            // （data.before），不能在这里回查——这时候行已经是新的了。
            return Ok(Some(insert(
                db,
                task_id,
                tool,
                "update",
                &format!("todos# {title}"),
                1,
                1,
                true,
                Some(json!({
                    "kind": "todo", "id": id, "before": before,
                    "summary": summary, "diff": diff_of_todo(&before, &data)
                })),
            )?));
        }
        "note.update" => {
            // 改笔记（note.update 工具接入时复用）：撤销要的是写之前的标题与正文，
            // 由工具放进 data.before；没有 before（判定没改）就不落表。
            let Some(before) = data.get("before").cloned().filter(|v| !v.is_null()) else {
                return Ok(None);
            };
            let id = data.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let old_title = before.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let old_body = before.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let new_body = data.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let mut diff = Vec::new();
            if old_title != title {
                diff.push(d("del", old_title));
                diff.push(d("add", title));
            }
            if old_body != new_body {
                diff.push(d("del", old_body));
                diff.push(d("add", new_body));
            }
            return Ok(Some(insert(
                db,
                task_id,
                tool,
                "update",
                &format!("notes/{}.md", if title.is_empty() { "未命名速记" } else { title }),
                1,
                1,
                true,
                Some(json!({
                    "kind": "note", "id": id, "before": before,
                    "summary": summary, "diff": diff
                })),
            )?));
        }
        "note.create" => {
            let id = data.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("");
            return Ok(Some(insert(
                db,
                task_id,
                tool,
                "create",
                &format!("notes/{}.md", if title.is_empty() { "未命名速记" } else { title }),
                1,
                0,
                true,
                Some(json!({
                    "kind": "note", "id": id, "summary": summary,
                    "diff": [d("add", if title.is_empty() { "未命名速记" } else { title })]
                })),
            )?));
        }
        "note.append" => {
            // 追加 = 改笔记：撤销要的是追加之前的正文快照（工具在改之前放进 data.before）。
            let Some(before) = data.get("before").cloned().filter(|v| !v.is_null()) else {
                return Ok(None);
            };
            let id = data.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let added = args.get("text").and_then(|v| v.as_str()).unwrap_or("");
            let heading = args.get("heading").and_then(|v| v.as_str());
            let mut diff = vec![d("add", &format!("末尾追加 {} 字", added.chars().count()))];
            if let Some(h) = heading {
                diff.push(d("ctx", &format!("小标题「{h}」")));
            }
            let short: String = added.chars().take(80).collect();
            diff.push(d("ctx", &short));
            return Ok(Some(insert(
                db,
                task_id,
                tool,
                "update",
                &format!("notes/{}.md", if title.is_empty() { "未命名速记" } else { title }),
                1,
                0,
                true,
                Some(json!({
                    "kind": "note", "id": id, "before": before,
                    "summary": summary, "diff": diff
                })),
            )?));
        }
        "clipboard.pin" => {
            let ids: Vec<i64> = data
                .get("ids")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_i64()).collect())
                .unwrap_or_default();
            if ids.is_empty() {
                return Ok(None);
            }
            let before = data.get("before").cloned().unwrap_or(Value::Null);
            let note_id = data.get("noteId").and_then(|v| v.as_i64());
            let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("pin");
            let mut diff = Vec::new();
            match action {
                "archive" => diff.push(d("add", &format!("固定 {} 条并归档成笔记「{title}」", ids.len()))),
                "unpin" => diff.push(d("ctx", &format!("取消固定 {} 条剪贴板", ids.len()))),
                _ => diff.push(d("ctx", &format!("固定 {} 条剪贴板", ids.len()))),
            }
            return Ok(Some(insert(
                db,
                task_id,
                tool,
                if note_id.is_some() { "create" } else { "update" },
                &format!("clipboard# {} 条", ids.len()),
                0,
                0,
                true,
                Some(json!({
                    "kind": "clipboard", "ids": ids, "before": before, "noteId": note_id,
                    "summary": summary, "diff": diff
                })),
            )?));
        }
        "clipboard.copy" => {
            // 写回剪贴板会把当前内容顶掉，撤不回来：只留痕。
            insert(
                db, task_id, tool, "run", &format!("clipboard · {}", short_cmd(&summary)), 0, 0, false,
                Some(json!({
                    "summary": summary,
                    "diff": [d("ctx", "覆盖了当前剪贴板（不可撤销）")]
                })),
            )?;
            return Ok(None);
        }
        "file.move" => {
            let moved = data.get("moved").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            if moved.is_empty() {
                return Ok(None);
            }
            let mut diff: Vec<Value> = Vec::new();
            let mut moves: Vec<Value> = Vec::new();
            for m in &moved {
                let from = m.get("from").and_then(|v| v.as_str()).unwrap_or("");
                let to = m.get("to").and_then(|v| v.as_str()).unwrap_or("");
                diff.push(d("del", &format!("{from}")));
                diff.push(d("add", &format!("{to}")));
                moves.push(json!({ "from": from, "to": to }));
            }
            let first = moved[0].get("from").and_then(|v| v.as_str()).unwrap_or("");
            let first_to = moved[0].get("to").and_then(|v| v.as_str()).unwrap_or("");
            let label = if moved.len() == 1 {
                format!("{first} → {first_to}")
            } else {
                format!("{first} 等 {} 项", moved.len())
            };
            let token = json!({
                "kind": "file", "moves": moves, "summary": summary, "diff": diff
            });
            return Ok(Some(insert(
                db, task_id, tool, "move", &format!("files · {label}"), 1, 1, true, Some(token),
            )?));
        }
        "reminder.create" => {
            let id = data.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            if id == 0 {
                return Ok(None);
            }
            let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let at_local = data.get("atLocal").and_then(|v| v.as_str()).unwrap_or("");
            let repeat = data.get("repeat").and_then(|v| v.as_str());
            let mut diff = vec![d("add", title), d("ctx", &format!("到点 {at_local}"))];
            if let Some(r) = repeat {
                diff.push(d("ctx", &format!("重复：{r}")));
            }
            return Ok(Some(insert(
                db,
                task_id,
                tool,
                "create",
                &format!("reminders# {title}"),
                1,
                0,
                true,
                Some(json!({
                    "kind": "reminder", "id": id, "summary": summary, "diff": diff
                })),
            )?));
        }
        "memory.save" => {
            // 记忆也是写操作（DESIGN §16.4）：记错了要能收回。before 是写之前那行，
            // 没有就说明新建的——撤销 = 删掉；有就按快照还原（值、层、置信、命中数）。
            let key = data.get("key").and_then(|v| v.as_str()).unwrap_or("");
            if key.is_empty() {
                return Ok(None);
            }
            let text = data
                .get("value")
                .and_then(|v| v.as_str())
                .or_else(|| args.get("text").and_then(|v| v.as_str()))
                .unwrap_or("");
            let before = data.get("before").cloned().filter(|v| !v.is_null());
            let old = before
                .as_ref()
                .and_then(|b| b.get("value").and_then(|v| v.as_str()))
                .unwrap_or("");
            let changed = before.is_some() && old != text;
            let mut diff = Vec::new();
            if changed {
                diff.push(d("del", old));
            }
            diff.push(d("add", text));
            return Ok(Some(insert(
                db,
                task_id,
                tool,
                if before.is_some() { "update" } else { "create" },
                &format!("memory/{key}"),
                1,
                if changed { 1 } else { 0 },
                true,
                Some(json!({
                    "kind": "memory", "key": key, "before": before,
                    "summary": summary, "diff": diff
                })),
            )?));
        }
        "memory.edit" => {
            // 改写 / 合并记忆：before 是改之前那一行，merged 里是被并掉的那些
            // （各自带 before 快照）；撤销时逐个按快照还原，链一条不少。
            let key = data.get("id").and_then(|v| v.as_str())
                .or_else(|| data.get("key").and_then(|v| v.as_str()))
                .unwrap_or("");
            if key.is_empty() {
                return Ok(None);
            }
            let text = data.get("text").and_then(|v| v.as_str())
                .or_else(|| args.get("text").and_then(|v| v.as_str()))
                .unwrap_or("");
            let before = data.get("before").cloned().filter(|v| !v.is_null());
            let old = before
                .as_ref()
                .and_then(|b| b.get("value").and_then(|v| v.as_str()))
                .unwrap_or("");
            let merged = data.get("merged").cloned().unwrap_or_else(|| json!([]));
            let merged_n = merged.as_array().map(|a| a.len()).unwrap_or(0);
            let mut diff = vec![d("del", old), d("add", text)];
            if merged_n > 0 {
                diff.push(d("ctx", &format!("并入 {merged_n} 条重复记忆")));
            }
            return Ok(Some(insert(
                db,
                task_id,
                tool,
                "update",
                &format!("memory/{key}"),
                1,
                1,
                true,
                Some(json!({
                    "kind": "memory", "key": key, "before": before,
                    "merged": merged, "summary": summary, "diff": diff
                })),
            )?));
        }
        "memory.forget" => {
            // 硬删除不进回收站（ARCHITECTURE §16.9「用户说忘掉，就是忘掉」）：
            // 只落 change_log 留痕（undoable=0），不给撤销按钮；拦人的是审批卡上的输入确认。
            let items = data.get("items").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            let keys: Vec<String> = items
                .iter()
                .filter_map(|x| x.get("key").and_then(|v| v.as_str()).map(|s| s.to_string()))
                .collect();
            let label = data.get("label").and_then(|v| v.as_str()).unwrap_or("");
            let mut diff = Vec::new();
            for x in items.iter() {
                if let Some(v) = x.get("value").and_then(|v| v.as_str()) {
                    diff.push(d("del", v));
                }
            }
            if diff.is_empty() {
                diff.push(d("ctx", &format!("删掉 {label} 的记忆（硬删除，不可撤销）")));
            }
            insert(
                db,
                task_id,
                tool,
                "trash",
                &format!("memory · {label}"),
                0,
                keys.len() as i64,
                false,
                Some(json!({ "summary": summary, "diff": diff })),
            )?;
            return Ok(None);
        }
        "app.launch" => {
            // 打开一个程序改不了什么，但「它开过什么」也是要能看的。
            let name = data.get("name").and_then(|v| v.as_str())
                .or_else(|| args.get("name").and_then(|v| v.as_str()))
                .unwrap_or("");
            insert(
                db,
                task_id,
                tool,
                "run",
                &format!("app.launch · {name}"),
                0,
                0,
                false,
                Some(json!({
                    "summary": summary,
                    "diff": [d("ctx", &format!("启动 {name}，已在前台或已还原"))]
                })),
            )?;
            return Ok(None);
        }
        "shell.run" => {
            // 命令改不了 Helm 的数据，但「跑过什么」必须留痕；不可撤销（TOOLS.md §D）：
            // undoable=0，变更面板只显示「不可撤销」不给撤销按钮。
            let cmd = data.get("cmd").and_then(|v| v.as_str())
                .or_else(|| args.get("cmd").and_then(|v| v.as_str()))
                .unwrap_or("");
            let code = data.get("code").and_then(|v| v.as_i64());
            let timed_out = data.get("timed_out").and_then(|v| v.as_bool()).unwrap_or(false);
            let tail = if timed_out {
                "已超时中断（不可撤销）".to_string()
            } else {
                match code {
                    Some(c) => format!("退出码 {c}（不可撤销）"),
                    None => "已结束，拿不到退出码（不可撤销）".to_string(),
                }
            };
            let label = short_cmd(cmd);
            insert(
                db, task_id, tool, "run", &format!("shell.run · {label}"), 0, 0, false,
                Some(json!({
                    "summary": summary,
                    "diff": [d("ctx", &format!("执行 {label} · {tail}"))]
                })),
            )?;
            return Ok(None);
        }
        "shell.job" => {
            if args.get("op").and_then(|v| v.as_str()) == Some("start") {
                let cmd = data.get("cmd").and_then(|v| v.as_str())
                    .or_else(|| args.get("cmd").and_then(|v| v.as_str()))
                    .unwrap_or("");
                let label = short_cmd(cmd);
                insert(
                    db, task_id, tool, "run", &format!("shell.job · {label}"), 0, 0, false,
                    Some(json!({
                        "summary": summary,
                        "diff": [d("ctx", &format!("后台任务 {label}（不可撤销；可 kill）"))]
                    })),
                )?;
            }
            return Ok(None);
        }
        "calendar.create" => {
            let id = data.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("");
            if id == 0 {
                return Ok(None);
            }
            let start = data.get("start").and_then(|v| v.as_str()).unwrap_or("");
            let end = data.get("end").and_then(|v| v.as_str()).unwrap_or("");
            let all_day = data.get("all_day").and_then(|v| v.as_bool()).unwrap_or(false);
            let conflicts = data.get("conflicts").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            let mut diff = vec![
                d("add", &format!("{title}（{}）", if all_day { "全天" } else { "日程" })),
                d("ctx", &format!("{start} → {end}")),
            ];
            if !conflicts.is_empty() {
                diff.push(d("ctx", &format!("和 {} 撞时间", conflicts.iter().filter_map(|c| c.as_str()).collect::<Vec<_>>().join("、"))));
            }
            return Ok(Some(insert(
                db,
                task_id,
                tool,
                "create",
                &format!("calendar# {title}"),
                1,
                0,
                true,
                Some(json!({
                    "kind": "event", "id": id, "summary": summary, "diff": diff
                })),
            )?));
        }
        "file.write" => {
            let path = data.get("path").and_then(|v| v.as_str()).unwrap_or("");
            if path.is_empty() {
                return Ok(None);
            }
            let created = data.get("created").and_then(|v| v.as_bool()).unwrap_or(false);
            let bytes = data.get("bytes").and_then(|v| v.as_i64()).unwrap_or(0);
            let lines = data.get("lines").and_then(|v| v.as_i64()).unwrap_or(0);
            let old_lines = data.get("old_lines").and_then(|v| v.as_i64()).unwrap_or(0);
            let snapshot = data.get("snapshot").and_then(|v| v.as_str());
            // v0.83：diff 是真行级差异（files::write 落盘时算好放在 data.diff）。
            // 旧版记录没有 data.diff（回放旧结果）时退到「整段删 + 整段加」的字节摘要。
            let mut diff = Vec::new();
            let (added, removed) = match data.get("diff").and_then(|v| v.as_array()) {
                Some(lines_v) => {
                    diff = lines_v.clone();
                    (
                        data.get("diff_added").and_then(|v| v.as_i64()).unwrap_or(0),
                        data.get("diff_removed").and_then(|v| v.as_i64()).unwrap_or(0),
                    )
                }
                None => {
                    if created {
                        diff.push(d("add", &format!("{path}（{bytes} 字节 · {lines} 行）")));
                    } else {
                        diff.push(d("del", &format!("旧内容 {old_lines} 行")));
                        diff.push(d("add", &format!("新内容 {lines} 行 · {bytes} 字节")));
                    }
                    (lines, if created { 0 } else { 1 })
                }
            };
            let token = json!({
                "kind": "file", "path": path, "existed": !created, "snapshot": snapshot,
                "summary": summary, "diff": diff
            });
            return Ok(Some(insert_with_snapshot(
                db, task_id, tool, if created { "create" } else { "update" }, path, added, removed,
                true, Some(token), snapshot,
            )?));
        }
        "file.edit" => {
            let path = data.get("path").and_then(|v| v.as_str()).unwrap_or("");
            if path.is_empty() {
                return Ok(None);
            }
            let snapshot = data.get("snapshot").and_then(|v| v.as_str());
            let old = args.get("old").and_then(|v| v.as_str()).unwrap_or("");
            let new = args.get("new").and_then(|v| v.as_str()).unwrap_or("");
            let short = |s: &str| -> String {
                let line = s.lines().next().unwrap_or(s);
                let cut: String = line.chars().take(80).collect();
                if cut.len() < s.chars().count() { format!("{cut}…") } else { cut }
            };
            let count = data.get("replaced").and_then(|v| v.as_i64()).unwrap_or(1).max(1);
            // v0.83：真行级差异（files::edit 落盘时算好放在 data.diff）。
            // 老记录 / 回放结果没有 data.diff 时退回首行摘要。
            let (diff, added, removed) = match data.get("diff").and_then(|v| v.as_array()) {
                Some(lines_v) => (
                    lines_v.clone(),
                    data.get("diff_added").and_then(|v| v.as_i64()).unwrap_or(count),
                    data.get("diff_removed").and_then(|v| v.as_i64()).unwrap_or(count),
                ),
                None => (vec![d("del", &short(old)), d("add", &short(new))], count, count),
            };
            let token = json!({
                "kind": "file", "path": path, "existed": true, "snapshot": snapshot,
                "summary": summary, "diff": diff
            });
            return Ok(Some(insert_with_snapshot(
                db, task_id, tool, "update", path, added, removed, true, Some(token), snapshot,
            )?));
        }
        "file.trash" => {
            let trashed = data.get("trashed").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            if trashed.is_empty() {
                return Ok(None);
            }
            let snapshot = data.get("snapshot").and_then(|v| v.as_str());
            let paths: Vec<String> = trashed
                .iter()
                .filter_map(|t| t.get("path").and_then(|v| v.as_str()).map(|s| s.to_string()))
                .collect();
            let entries: Vec<Value> = trashed
                .iter()
                .filter_map(|t| {
                    Some(json!({
                        "id": t.get("id")?.as_i64()?,
                        "path": t.get("path")?.as_str()?
                    }))
                })
                .collect();
            let label = if paths.len() == 1 {
                paths[0].clone()
            } else {
                format!("{} 等 {} 项", paths.first().cloned().unwrap_or_default(), paths.len())
            };
            let diff: Vec<Value> = paths
                .iter()
                .map(|p| d("del", &format!("{p}（进回收站，7 天可恢复）")))
                .collect();
            let token = json!({
                "kind": "file", "trash": entries, "path": label,
                "summary": summary, "diff": diff
            });
            return Ok(Some(insert_with_snapshot(
                db, task_id, tool, "trash", &format!("files · {label}"), 0, paths.len() as i64, true,
                Some(token), snapshot,
            )?));
        }
        "skill.run" => {
            // 技能子循环里的写操作已经各自落了一行 change_log（并回填了各自的 undoToken）。
            // 这里再记一笔「这一轮技能」的总账：撤销凭据里存着子变更的 token 列表，
            // 撤回它 = 按倒序把整条链上的每一步都退回（整链撤回）。
            // 抽屉与 resume 都不消费这一笔汇总：event 本身带有全部 undoToken，汇总行
            // 同样是写类（kind=run / undoable=1）。已经撤过的子变更由 undo() 跳过（返回 Ok），
            // 计数口径与其它整组撤销保持一致。
            let child_tokens: Vec<String> = data
                .get("undoTokens")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            if child_tokens.is_empty() {
                // 一轮技能没写任何东西：变化面板只记写操作，这里不落账。
                return Ok(None);
            }
            let skill = data.get("skill").and_then(|v| v.as_str()).unwrap_or("");
            let title = data
                .get("title")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(skill);
            let steps = data.get("steps").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            let mut diff = vec![d(
                "ctx",
                &format!(
                    "技能「{title}」跑了 {} 步，其中 {} 处写操作可整链撤回",
                    steps.len(),
                    child_tokens.len()
                ),
            )];
            for s in steps.iter() {
                let Some(t) = s.get("tool").and_then(|v| v.as_str()) else { continue; };
                let ok_flag = s.get("ok").and_then(|v| v.as_bool()).unwrap_or(true);
                let sm = s.get("summary").and_then(|v| v.as_str()).unwrap_or("");
                let line: String = sm.chars().take(80).collect();
                let mark = if ok_flag { "" } else { "（没成）" };
                diff.push(d("ctx", &format!("{t}{mark} · {line}")));
            }
            let key = if title.is_empty() { "未命名技能" } else { title };
            return Ok(Some(insert(
                db,
                task_id,
                tool,
                "run",
                &format!("skill · {key}"),
                0,
                0,
                true,
                Some(json!({
                    "kind": "skill", "skill": skill, "title": title, "tokens": child_tokens,
                    "summary": summary, "diff": diff
                })),
            )?));
        }
        _ => {}
    }
    Ok(None)
}

/// 命令留痕时的短标签：一行放得下。
fn short_cmd(cmd: &str) -> String {
    let c: Vec<char> = cmd.chars().collect();
    if c.len() <= 72 {
        cmd.to_string()
    } else {
        format!("{}…", c[..72].iter().collect::<String>())
    }
}

/// 改一条待办前后的差异。只列真的变了的字段——没变的字段也列出来，
/// 面板就成了复读机，八处变更里七处是噪声。
fn diff_of_todo(before: &Value, after: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    let b = |k: &str| before.get(k).cloned().unwrap_or(Value::Null);
    let a = |k: &str| after.get(k).cloned().unwrap_or(Value::Null);
    let show = |v: &Value| -> String {
        match v {
            Value::Null => "—".to_string(),
            Value::Number(n) => n.to_string(),
            Value::Bool(x) => (if *x { "是" } else { "否" }).to_string(),
            Value::String(s) if s.is_empty() => "—".to_string(),
            Value::String(s) => s.clone(),
            other => other.to_string(),
        }
    };
    let mut note = |label: &str, from: &str, to: &str| {
        out.push(d("del", &format!("{label}：{from}")));
        out.push(d("add", &format!("{label}：{to}")));
    };
    if b("title") != a("title") {
        note("标题", &show(&b("title")), &show(&a("title")));
    }
    if b("due_at") != a("due_at") {
        note("截止", &ms_label(&b("due_at")), &ms_label(&a("due_at")));
    }
    if b("priority") != a("priority") {
        note("优先级", &pri_label(&b("priority")), &pri_label(&a("priority")));
    }
    if b("done") != a("done") {
        note("完成", &show(&b("done")), &show(&a("done")));
    }
    if b("pinned") != a("pinned") {
        note("置顶", &show(&b("pinned")), &show(&a("pinned")));
    }
    if b("note") != a("note") {
        note("备注", &show(&b("note")), &show(&a("note")));
    }
    // 重复规则（v0.52）：只在真的变了时列一行。
    if b("repeat_rule") != a("repeat_rule") {
        let label = |v: &Value| -> String {
            match v.as_str() {
                Some(r) => crate::repeat::label(Some(r)).map(|s| s.to_string()).unwrap_or_else(|| r.to_string()),
                None => "一次性".to_string(),
            }
        };
        note("重复", &label(&b("repeat_rule")), &label(&a("repeat_rule")));
    }
    if out.is_empty() {
        out.push(d("ctx", "字段没有变化"));
    }
    out
}

fn ms_label(v: &Value) -> String {
    match v.as_i64() {
        Some(ms) => crate::agent::fmt_local(ms),
        None => "—".to_string(),
    }
}

fn pri_label(v: &Value) -> String {
    match v.as_i64() {
        Some(0) => "低".to_string(),
        Some(1) => "中".to_string(),
        Some(2) => "高".to_string(),
        _ => "—".to_string(),
    }
}

/// 列表。filter：all / today / undo / no（与面板四个筛选一致）。
pub fn list(db: &Db, filter: &str, limit: i64) -> Result<Vec<Change>, String> {
    let conn = db.lock()?;
    let today0 = crate::events::local_day_start(now_ms());
    // 四个筛选各拼一条完整 SQL：rusqlite 的具名参数不允许「声明了但 SQL 里没有」，
    // 动态拼 WHERE 再动态传参反而更绕。四条语句短得能一眼看全，就这样。
    // 技能汇总行（tool='skill.run'）只是「整链撤回」的把手，不是一次独立的写操作：
    // 面板按子变更逐条展示，不把它自己列成一行（否则同一处写会显示两遍）。
    let sql = match filter {
        "today" => format!("SELECT {COLS} FROM change_log WHERE created_at >= ?1 AND tool<>'skill.run' ORDER BY created_at DESC, id DESC LIMIT ?2"),
        "undo" => format!("SELECT {COLS} FROM change_log WHERE undoable=1 AND undone_at IS NULL AND tool<>'skill.run' ORDER BY created_at DESC, id DESC LIMIT ?2"),
        "no" => format!("SELECT {COLS} FROM change_log WHERE undoable=0 AND tool<>'skill.run' ORDER BY created_at DESC, id DESC LIMIT ?2"),
        _ => format!("SELECT {COLS} FROM change_log WHERE tool<>'skill.run' ORDER BY created_at DESC, id DESC LIMIT ?2"),
    };
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![today0, limit], row)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

pub fn by_id(db: &Db, id: i64) -> Result<Option<Change>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(&format!("SELECT {COLS} FROM change_log WHERE id=?1"))
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query(params![id]).map_err(|e| e.to_string())?;
    match rows.next().map_err(|e| e.to_string())? {
        Some(r) => Ok(Some(row(r).map_err(|e| e.to_string())?)),
        None => Ok(None),
    }
}

fn token_of(db: &Db, id: i64) -> Result<Value, String> {
    let conn = db.lock()?;
    let s: Option<String> = conn
        .query_row(
            "SELECT undo_token FROM change_log WHERE id=?1",
            params![id],
            |r| r.get(0),
        )
        .map_err(|_| format!("没有 id={id} 的变更"))?;
    match s {
        Some(s) => serde_json::from_str(&s).map_err(|e| format!("撤销凭据坏了：{e}")),
        None => Err("这一处本来就没有撤销凭据".to_string()),
    }
}

/// 撤销凭据的对外形式：`change:<change_log.id>`。工具结果里的 undoToken
/// 就是这个字符串，revert 工具再把它拆回行号。
pub fn token_string(id: i64) -> String {
    format!("change:{id}")
}

pub fn id_from_token(s: &str) -> Option<i64> {
    s.trim().strip_prefix("change:")?.trim().parse::<i64>().ok()
}

/// 检查点凭据：`checkpoint:<agent_checkpoints.id>`。与 change:<id> 一样可以
/// 塞进 revert 的 undoToken（TOOLS §4.J：按 undo_token / checkpoint 回滚）。
pub fn checkpoint_token(id: i64) -> String {
    format!("checkpoint:{id}")
}

pub fn checkpoint_id_from_token(s: &str) -> Option<i64> {
    s.trim().strip_prefix("checkpoint:")?.trim().parse::<i64>().ok()
}

fn change_ids_where(db: &Db, sql: &str, arg: i64) -> Result<Vec<i64>, String> {
    let conn = db.lock()?;
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![arg], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<i64>>>()
        .map_err(|e| e.to_string())
}

/// 一个检查点挂着的变更行（按 id 倒序）。面板与 revert 都靠它按 checkpoint 回滚。
pub fn changes_of_checkpoint(db: &Db, checkpoint_id: i64) -> Result<Vec<Change>, String> {
    let ids = change_ids_where(
        db,
        "SELECT id FROM change_log WHERE checkpoint_id=?1 ORDER BY id DESC",
        checkpoint_id,
    )?;
    let mut out = Vec::new();
    for id in ids {
        if let Some(c) = by_id(db, id)? {
            out.push(c);
        }
    }
    Ok(out)
}

/// 检查点是否存在（app.launch 这类不可撤销的写也落检查点，只留痕）。
pub fn checkpoint_exists(db: &Db, checkpoint_id: i64) -> Result<bool, String> {
    let conn = db.lock()?;
    let n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM agent_checkpoints WHERE id=?1",
            params![checkpoint_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(n > 0)
}

/// 按检查点回滚：把挂在这个检查点下、还站着的可撤销变更逐条退回。
/// 返回实际退回的写操作数：普通变更 1；技能汇总行返回它链上仍有效的子变更数。
pub fn undo_checkpoint(db: &Db, checkpoint_id: i64) -> Result<i64, String> {
    if !checkpoint_exists(db, checkpoint_id)? {
        return Err(format!("没有 id={checkpoint_id} 的检查点"));
    }
    let rows: Vec<(i64, String, Option<String>)> = {
        let conn = db.lock()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, tool, undo_token FROM change_log
                 WHERE checkpoint_id=?1 AND undoable=1 AND undone_at IS NULL AND tool<>'skill.run'
                 ORDER BY id DESC",
            )
            .map_err(|e| e.to_string())?;
        let mapped = stmt
            .query_map(params![checkpoint_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .map_err(|e| e.to_string())?;
        mapped
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?
    };
    let mut n = 0;
    for (id, _tool, _raw) in rows {
        if undo(db, id).is_ok() {
            n += 1;
        }
    }
    // 汇总行统一最后处理：事务性的整链撤回，撤退回不去的子变更时也不重复计数。
    let groups: Vec<(i64, Option<String>)> = {
        let conn = db.lock()?;
        let mut stmt = conn
            .prepare("SELECT id, undo_token FROM change_log WHERE checkpoint_id=?1 AND undoable=1 AND undone_at IS NULL AND tool='skill.run'")
            .map_err(|e| e.to_string())?;
        let mapped = stmt
            .query_map(params![checkpoint_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| e.to_string())?;
        mapped
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?
    };
    for (id, raw) in groups {
        let token: Value = raw
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or(Value::Null);
        n += live_skill_children(db, id, &token)?.len() as i64;
        let _ = undo(db, id);
    }
    settle_skill_groups(db)?;
    Ok(n)
}

/// 技能汇总行凭据里的子变更行号（change:<id>）。
fn skill_tokens(token: &Value) -> Vec<i64> {
    token
        .get("tokens")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str()).filter_map(id_from_token).collect())
        .unwrap_or_default()
}

/// 技能汇总行下还站着的子变更（按执行顺序）。重复 token、坏凭据、指向自己的环都丢掉。
fn live_skill_children(db: &Db, summary_id: i64, token: &Value) -> Result<Vec<i64>, String> {
    let mut out = Vec::new();
    for cid in skill_tokens(token) {
        if cid == summary_id || out.contains(&cid) {
            continue;
        }
        if let Some(c) = by_id(db, cid)? {
            if c.undoable && c.undone_at.is_none() {
                out.push(cid);
            }
        }
    }
    Ok(out)
}

/// 技能汇总行只是「整链撤回」的把手，不单独计数也不进变化面板：
/// 子变更全撤完了，它就跟着标成已回滚。
fn settle_skill_groups(db: &Db) -> Result<(), String> {
    let rows: Vec<(i64, Option<String>)> = {
        let conn = db.lock()?;
        let mut stmt = conn
            .prepare("SELECT id, undo_token FROM change_log WHERE tool='skill.run' AND undoable=1 AND undone_at IS NULL")
            .map_err(|e| e.to_string())?;
        let mapped = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| e.to_string())?;
        mapped
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?
    };
    for (id, raw) in rows {
        let token: Value = raw
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or(Value::Null);
        if live_skill_children(db, id, &token)?.is_empty() {
            let conn = db.lock()?;
            let cleared = {
                let mut t = token.clone();
                if let Some(obj) = t.as_object_mut() {
                    obj.insert("diff".into(), Value::Array(vec![]));
                    Some(t.to_string())
                } else {
                    None
                }
            };
            match cleared {
                Some(t) => conn.execute(
                    "UPDATE change_log SET undone_at=?2, undo_token=?3 WHERE id=?1 AND undone_at IS NULL",
                    params![id, now_ms(), t],
                ),
                None => conn.execute(
                    "UPDATE change_log SET undone_at=?2 WHERE id=?1 AND undone_at IS NULL",
                    params![id, now_ms()],
                ),
            }
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// 撤回一处，并返回实际退回去的写操作数：普通变更 1；技能汇总行是仍有效的子变更数；
/// 已经撤过的返回 0。
pub fn undo_with_count(db: &Db, id: i64) -> Result<(Change, i64), String> {
    let before = by_id(db, id)?.ok_or_else(|| format!("没有 id={id} 的变更"))?;
    if !before.undoable {
        return Err(format!("「{}」撤不回来，只留痕", before.tool));
    }
    if before.undone_at.is_some() {
        return Ok((before, 0));
    }
    let mut count = 1;
    if before.tool == "skill.run" {
        let token = token_of(db, id)?;
        count = live_skill_children(db, id, &token)?.len() as i64;
    }
    let after = undo(db, id)?;
    Ok((after, count))
}

/// 回滚一处。回滚之后行还留着（undone_at 非空），界面上加删除线——留痕优先。
pub fn undo(db: &Db, id: i64) -> Result<Change, String> {
    let ch = by_id(db, id)?.ok_or_else(|| format!("没有 id={id} 的变更"))?;
    if !ch.undoable {
        return Err(format!("「{}」撤不回来，只留痕", ch.tool));
    }
    if ch.undone_at.is_some() {
        // 重复点不该报错：界面上的按钮可能刚好连点两下。
        return Ok(ch);
    }
    let token = token_of(db, id)?;
    let kind = token.get("kind").and_then(|v| v.as_str()).unwrap_or("");
    match kind {
        "todo" => {
            let todo_id = token.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            match ch.op.as_str() {
                "create" => {
                    // 建了又撤：真的删掉。软删除会让「回滚」看起来没发生。
                    db::todo_delete(db, todo_id).or_else(|e| {
                        if e.contains("没有") {
                            Ok(())
                        } else {
                            Err(e)
                        }
                    })?;
                }
                _ => {
                    let b = token.get("before").cloned().unwrap_or(Value::Null);
                    let s = |k: &str| b.get(k).and_then(|v| v.as_str()).map(|x| x.to_string());
                    let i = |k: &str| b.get(k).and_then(|v| v.as_i64());
                    let bo = |k: &str| b.get(k).and_then(|v| v.as_bool());
                    // 重复规则（v0.52）：before 里带 repeat_rule 时按旧值还原三态（None→清成一次性；
                    // 有值→设回旧规则）。旧日志没有这个键就当作「不动」。
                    let repeat_back: Option<Option<&str>> = match b.get("repeat_rule") {
                        Some(Value::Null) => Some(None),
                        Some(Value::String(r)) => Some(Some(r.as_str())),
                        _ => None,
                    };
                    db::todo_update_full(
                        db,
                        todo_id,
                        s("title").as_deref(),
                        s("note").as_deref(),
                        Some(i("due_at")),
                        Some(i("remind_at")),
                        i("priority"),
                        bo("pinned"),
                        repeat_back,
                    )?;
                    if let Some(done) = bo("done") {
                        db::todo_toggle(db, todo_id, Some(done))?;
                    }
                }
            }
        }
        "note" => {
            let note_id = token.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            if ch.op == "update" {
                // 改过的笔记：按写之前的快照还原标题与正文（note.update 工具接入前
                // 走不到这里，但约定先摆好，免得加工具时漏掉撤销分支）。
                let b = token.get("before").cloned().unwrap_or(Value::Null);
                let title = b.get("title").and_then(|v| v.as_str()).unwrap_or("");
                let content = b.get("content").and_then(|v| v.as_str()).unwrap_or("");
                if !title.is_empty() || !content.is_empty() {
                    db::note_update(db, note_id, title, content)?;
                }
            } else {
                // 笔记从来不真删（还有回收站），所以撤销「新建笔记」= 进回收站。
                db::note_trash(db, note_id).or_else(|e| {
                    if e.contains("没有") {
                        Ok(())
                    } else {
                        Err(e)
                    }
                })?;
            }
        }
        "memory" => {
            let key = token.get("key").and_then(|v| v.as_str()).unwrap_or("");
            if key.is_empty() {
                return Err("这一处的撤销凭据认不出来".to_string());
            }
            match token.get("before").cloned().filter(|v| !v.is_null()) {
                // 新建的记忆：撤 = 删掉。
                None => memory::del(db, key)?,
                // 改过的记忆：按写之前的快照逐字段还原（值、层、置信、固定、命中数）。
                Some(b) => {
                    let s = |k: &str| b.get(k).and_then(|v| v.as_str()).unwrap_or("");
                    memory::restore_raw(
                        db,
                        key,
                        s("value"),
                        s("source"),
                        s("kind"),
                        s("layer"),
                        b.get("conf").and_then(|v| v.as_f64()).unwrap_or(0.7),
                        b.get("pinned").and_then(|v| v.as_bool()).unwrap_or(false),
                        b.get("hits").and_then(|v| v.as_i64()).unwrap_or(0),
                    )?;
                }
            }
            // 被并掉的其它记忆（memory.edit merge）：按各自的 before 快照逐条还原。
            if let Some(arr) = token.get("merged").and_then(|v| v.as_array()) {
                for m in arr {
                    let mk = m.get("key").and_then(|v| v.as_str()).unwrap_or("");
                    let b = m.get("before").cloned().unwrap_or(Value::Null);
                    if mk.is_empty() || b.is_null() {
                        continue;
                    }
                    let s = |k: &str| b.get(k).and_then(|v| v.as_str()).unwrap_or("");
                    memory::restore_raw(
                        db,
                        mk,
                        s("value"),
                        s("source"),
                        s("kind"),
                        s("layer"),
                        b.get("conf").and_then(|v| v.as_f64()).unwrap_or(0.7),
                        b.get("pinned").and_then(|v| v.as_bool()).unwrap_or(false),
                        b.get("hits").and_then(|v| v.as_i64()).unwrap_or(0),
                    )?;
                }
            }
        }
        "file" => {
            crate::files::undo_file_change(db, &token)?;
        }
        "event" => {
            let event_id = token.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            if event_id == 0 {
                return Err("这一处的撤销凭据认不出来".to_string());
            }
            // 撤新建的日程 = 删掉它。事件没有回收站；删了就是没了。
            crate::events::delete(db, event_id).or_else(|e| {
                if e.contains("没有") {
                    Ok(())
                } else {
                    Err(e)
                }
            })?;
        }
        "clipboard" => {
            // 撤销固定/归档：每条按 before 的 pinned 还原；archive 新建的归档笔记进回收站。
            if let Some(arr) = token.get("before").and_then(|v| v.as_array()) {
                for b in arr {
                    let id = b.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                    let pinned = b.get("pinned").and_then(|v| v.as_bool()).unwrap_or(false);
                    if id > 0 {
                        let _ = crate::clips::pin(db, id, Some(pinned));
                    }
                }
            }
            if let Some(note_id) = token.get("noteId").and_then(|v| v.as_i64()) {
                if note_id > 0 {
                    let _ = db::note_trash(db, note_id);
                }
            }
        }
        "reminder" => {
            let id = token.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            if id == 0 {
                return Err("这一处的撤销凭据认不出来".to_string());
            }
            db::reminder_delete(db, id).or_else(|e| {
                if e.contains("没有") {
                    Ok(())
                } else {
                    Err(e)
                }
            })?;
        }
        "skill" => {
            // 整链撤回：按子变更的倒序一条条退。子变更自己也会写 undone_at，
            // 所以即使中途有一条已经被人单独撤过或退不回去，也不会重复退。
            let children = live_skill_children(db, id, &token)?;
            for cid in children.into_iter().rev() {
                let _ = undo(db, cid);
            }
            settle_skill_groups(db)?;
        }
        _ => return Err("这一处的撤销凭据认不出来".to_string()),
    }
    {
        // v0.83：撤回之后把 undo_token 里的逐行差异清空。文件已经回去了，
        // 旧 diff 再摆出来会让人以为「回滚了还留着改动」；操作凭据（snapshot 等）留在 JSON 里不动，
        // 面板只读 diff 字段，读到空数组就显示「已还原 · 这里和改动前一模一样」。
        let conn = db.lock()?;
        let token: Option<String> = conn
            .query_row("SELECT undo_token FROM change_log WHERE id=?1", params![id], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let cleared = token.and_then(|raw| {
            let mut t: Value = serde_json::from_str(&raw).ok()?;
            t.as_object_mut()?.insert("diff".into(), Value::Array(vec![]));
            Some(t.to_string())
        });
        match cleared {
            Some(t) => conn.execute(
                "UPDATE change_log SET undone_at=?2, undo_token=?3 WHERE id=?1",
                params![id, now_ms(), t],
            ),
            None => conn.execute(
                "UPDATE change_log SET undone_at=?2 WHERE id=?1",
                params![id, now_ms()],
            ),
        }
        .map_err(|e| e.to_string())?;
    }
    // 单独撤掉一条子变更后，若技能链上已经没有站着的子变更，
    // 汇总行也跟着标成已回滚（它只是把手，不单独计数）。
    settle_skill_groups(db)?;
    by_id(db, id)?.ok_or_else(|| "回滚后读不回来".to_string())
}

/// 整组撤销：一轮任务里还站着的每一处都退回。返回实际撤了几处。
/// 技能汇总行（tool='skill.run'）按它链上还站着的子变更数计，不重复计数。
pub fn undo_task(db: &Db, task_id: i64) -> Result<i64, String> {
    let ids: Vec<i64> = {
        let conn = db.lock()?;
        let mut stmt = conn
            .prepare(
                "SELECT id FROM change_log
                 WHERE task_id=?1 AND undoable=1 AND undone_at IS NULL AND tool<>'skill.run'
                 ORDER BY id DESC",
            )
            .map_err(|e| e.to_string())?;
        let mapped = stmt
            .query_map(params![task_id], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        mapped
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?
    };
    let mut n = 0;
    for id in ids {
        if undo(db, id).is_ok() {
            n += 1;
        }
    }
    // 技能汇总行不在上面扫（已过滤）；它链上还有站着的子变更时，
    // 由 settle_skill_groups 在最后收口：子变更都撤完了它就跟着标已回滚。
    settle_skill_groups(db)?;
    Ok(n)
}

/// 计数：侧栏「变更 N」与抽屉标题上的角标用。
/// 技能汇总行是「整链撤回」的把手，不是一次写操作——计它会让一次技能写两处显示成三处。
pub fn pending(db: &Db) -> Result<i64, String> {
    let conn = db.lock()?;
    conn.query_row(
        "SELECT COUNT(*) FROM change_log WHERE undoable=1 AND undone_at IS NULL AND tool<>'skill.run'",
        [],
        |r| r.get(0),
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::Mutex;

    fn mem() -> Db {
        let conn = rusqlite::Connection::open_in_memory().expect("内存库");
        db::migrate(&conn).expect("迁移");
        Db {
            conn: Mutex::new(conn),
            path: PathBuf::from(":memory:"),
            portable: false,
        }
    }

    #[test]
    fn calendar_create_undo_removes_the_event() {
        let db = mem();
        let start = crate::agent::parse_local("2026-12-14 10:00").unwrap();
        let e = crate::events::create(&db, "评审", start, start + 3_600_000, false, "work", None).unwrap();
        let res = json!({"ok": true, "summary": "新建日程「评审」", "data": {
            "id": e.id, "title": e.title, "start": "2026-12-14 10:00", "end": "2026-12-14 11:00",
            "all_day": false, "conflicts": ["报周报 2026-12-14 10:30"]
        }});
        let id = record(&db, Some(9), "calendar.create", &json!({"title": "评审"}), &res).unwrap().expect("记了一处");
        let rows = list(&db, "all", 50).unwrap();
        assert_eq!(rows[0].op, "create");
        assert_eq!(rows[0].path.as_deref(), Some("calendar# 评审"));
        assert!(rows[0].undoable);
        assert!(rows[0].diff.as_array().map(|a| a.len() >= 2).unwrap_or(false));
        undo(&db, id).unwrap();
        assert!(crate::events::get(&db, e.id).unwrap().is_none(), "撤销新建应删掉事件");
        // 再撤一次不报错
        let twice = undo(&db, id).unwrap();
        assert!(twice.undone_at.is_some());
    }

    #[test]
    fn reading_tools_are_not_logged() {
        let db = mem();
        record(&db, Some(1), "todo.list", &json!({}), &json!({"ok": true})).unwrap();
        assert_eq!(list(&db, "all", 50).unwrap().len(), 0);
    }

    #[test]
    fn failed_writes_are_not_logged() {
        let db = mem();
        record(&db, Some(1), "todo.create", &json!({}), &json!({"ok": false})).unwrap();
        assert_eq!(list(&db, "all", 50).unwrap().len(), 0);
    }

    #[test]
    fn create_then_undo_removes_the_todo() {
        let db = mem();
        let t = db::todo_create(&db, "买咖啡豆", None, None).unwrap();
        record(
            &db,
            Some(7),
            "todo.create",
            &json!({ "title": t.title }),
            &json!({"ok": true, "data": {"id": t.id, "title": t.title}}),
        )
        .unwrap();
        let rows = list(&db, "all", 50).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].op, "create");
        assert!(rows[0].undoable);
        undo(&db, rows[0].id).unwrap();
        assert!(db::todo_get(&db, t.id).unwrap().is_none(), "撤新建应当把行删掉");
        // 行留着，只是标了已回滚。
        let again = list(&db, "all", 50).unwrap();
        assert_eq!(again.len(), 1);
        assert!(again[0].undone_at.is_some());
        // 再撤一次不报错，也不改时间。
        let twice = undo(&db, again[0].id).unwrap();
        assert_eq!(twice.undone_at, again[0].undone_at);
    }

    #[test]
    fn note_undo_goes_to_trash_not_hard_delete() {
        let db = mem();
        let n = db::note_create(&db, "评审要点", "三条").unwrap();
        record(
            &db,
            None,
            "note.create",
            &json!({ "title": "评审要点" }),
            &json!({"ok": true, "summary": "写了「评审要点」", "data": {"id": n.id, "title": n.title}}),
        )
        .unwrap();
        let rows = list(&db, "all", 50).unwrap();
        assert_eq!(rows[0].op, "create");
        assert_eq!(rows[0].path.as_deref(), Some("notes/评审要点.md"));
        assert!(rows[0].diff.as_array().map(|a| !a.is_empty()).unwrap_or(false), "有 diff 才好在面板里展开");
        undo(&db, rows[0].id).unwrap();
        // 笔记有回收站，所以「撤销新建」= 进回收站，不是真删。
        let conn = db.lock().unwrap();
        let trashed: Option<i64> = conn
            .query_row("SELECT deleted_at FROM notes WHERE id=?1", params![n.id], |r| r.get(0))
            .unwrap();
        assert!(trashed.is_some(), "撤销新建笔记应当落进回收站");
    }

    #[test]
    fn undo_task_walks_the_whole_round_and_pending_counts() {
        let db = mem();
        for t in ["甲", "乙", "丙"] {
            let row = db::todo_create(&db, t, None, None).unwrap();
            record(
                &db,
                Some(42),
                "todo.create",
                &json!({ "title": t }),
                &json!({"ok": true, "data": {"id": row.id, "title": row.title}}),
            )
            .unwrap();
        }
        // 另一个任务的一处不该被牵连。
        let other = db::todo_create(&db, "别的", None, None).unwrap();
        record(
            &db,
            Some(43),
            "todo.create",
            &json!({ "title": "别的" }),
            &json!({"ok": true, "data": {"id": other.id, "title": other.title}}),
        )
        .unwrap();
        assert_eq!(pending(&db).unwrap(), 4);
        assert_eq!(undo_task(&db, 42).unwrap(), 3);
        assert_eq!(pending(&db).unwrap(), 1, "另一轮的那一处还站着");
        // 整组再撤一次是 0，不该报错。
        assert_eq!(undo_task(&db, 42).unwrap(), 0);
    }

    #[test]
    fn update_undo_restores_previous_values() {
        let db = mem();
        let t = db::todo_create(&db, "吃药", Some(1000), Some(1)).unwrap();
        db::todo_update(&db, t.id, Some("吃药"), None, Some(Some(2000)), None, Some(2), None).unwrap();
        record(
            &db,
            None,
            "todo.update",
            &json!({ "id": t.id }),
            &json!({"ok": true, "data": {
                "id": t.id,
                "title": "吃药",
                "before": { "title": "吃药", "note": null, "due_at": 1000, "remind_at": null, "priority": 1, "pinned": false, "done": false }
            }}),
        )
        .unwrap();
        let rows = list(&db, "all", 50).unwrap();
        undo(&db, rows[0].id).unwrap();
        let back = db::todo_get(&db, t.id).unwrap().expect("行还在");
        assert_eq!(back.due_at, Some(1000), "撤销要回到改之前");
        assert_eq!(back.priority, 1);
    }

    #[test]
    fn memory_save_create_undo_deletes_it() {
        let db = mem();
        let m = memory::remember(&db, "偏好：评审材料用周三那版", "pref", "agent", 0.7).unwrap();
        let res = json!({"ok": true, "data": {"key": m.key, "value": "偏好：评审材料用周三那版", "before": null}});
        let id = record(&db, Some(5), "memory.save", &json!({"text": "偏好：评审材料用周三那版"}), &res)
            .unwrap()
            .expect("记了一处变更");
        assert_eq!(token_string(id), format!("change:{id}"));
        assert_eq!(id_from_token(&token_string(id)), Some(id));
        let row = by_id(&db, id).unwrap().unwrap();
        assert_eq!(row.op, "create");
        assert_eq!(row.path.as_deref(), Some(format!("memory/{}", m.key).as_str()));
        assert!(row.undoable);
        undo(&db, id).unwrap();
        assert!(memory::get(&db, &m.key).unwrap().is_none(), "撤新建的记忆应当删掉");
    }

    #[test]
    fn memory_save_update_undo_restores_previous() {
        let db = mem();
        let m = memory::put_item(&db, "mem/x", "旧值", "agent", "pref", "core", 0.8, true).unwrap();
        let before = memory::get(&db, &m.key).unwrap().unwrap();
        memory::put_item(&db, &m.key, "新值", "agent", "pref", "core", 0.9, true).unwrap();
        let res = json!({"ok": true, "data": {
            "key": m.key,
            "value": "新值",
            "before": {"value": before.value, "source": before.source, "kind": before.kind, "layer": before.layer, "conf": before.conf, "pinned": before.pinned, "hits": before.hits}
        }});
        let id = record(&db, None, "memory.save", &json!({"text": "新值"}), &res).unwrap().unwrap();
        let row = by_id(&db, id).unwrap().unwrap();
        assert_eq!(row.op, "update");
        undo(&db, id).unwrap();
        let back = memory::get(&db, &m.key).unwrap().unwrap();
        assert_eq!(back.value, "旧值", "撤销要回到改之前");
        assert_eq!(back.conf, 0.8);
        assert_eq!(back.hits, before.hits);
    }

    #[test]
    fn record_creates_a_checkpoint_and_links_the_row() {
        let db = mem();
        let t = db::todo_create(&db, "买咖啡豆", None, None).unwrap();
        let id = record(
            &db,
            Some(3),
            "todo.create",
            &json!({ "title": t.title }),
            &json!({"ok": true, "data": {"id": t.id, "title": t.title}}),
        )
        .unwrap()
        .unwrap();
        let row = by_id(&db, id).unwrap().unwrap();
        let cp = row.checkpoint_id.expect("change_log 行要挂上检查点");
        assert!(checkpoint_exists(&db, cp).unwrap());
        let (label, paths, dir): (String, String, Option<String>) = {
            let conn = db.lock().unwrap();
            conn.query_row(
                "SELECT label, paths_json, snapshot_dir FROM agent_checkpoints WHERE id=?1",
                params![cp],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap()
        };
        assert_eq!(label, "create todos# 买咖啡豆");
        assert_eq!(paths, json!(["todos# 买咖啡豆"]).to_string());
        assert!(dir.is_none(), "SQLite 行的撤销凭据已经足够，不落影子目录");
        assert_eq!(checkpoint_token(cp), format!("checkpoint:{cp}"));
        assert_eq!(checkpoint_id_from_token(&checkpoint_token(cp)), Some(cp));
        assert_eq!(id_from_token(&checkpoint_token(cp)), None, "两种凭据前缀不能混");
        assert_eq!(changes_of_checkpoint(&db, cp).unwrap().len(), 1);
    }

    #[test]
    fn undo_checkpoint_reverts_only_that_checkpoint() {
        let db = mem();
        let a = db::todo_create(&db, "甲", None, None).unwrap();
        let b = db::todo_create(&db, "乙", None, None).unwrap();
        let ia = record(
            &db,
            Some(5),
            "todo.create",
            &json!({ "title": "甲" }),
            &json!({"ok": true, "data": {"id": a.id, "title": a.title}}),
        )
        .unwrap()
        .unwrap();
        record(
            &db,
            Some(5),
            "todo.create",
            &json!({ "title": "乙" }),
            &json!({"ok": true, "data": {"id": b.id, "title": b.title}}),
        )
        .unwrap();
        let cp = by_id(&db, ia).unwrap().unwrap().checkpoint_id.unwrap();
        assert_eq!(undo_checkpoint(&db, cp).unwrap(), 1);
        assert!(db::todo_get(&db, a.id).unwrap().is_none(), "甲该被撤回");
        assert!(db::todo_get(&db, b.id).unwrap().is_some(), "乙不在这个检查点里，不能动");
        assert_eq!(undo_checkpoint(&db, cp).unwrap(), 0, "同一个检查点再撤是 0");
        assert!(undo_checkpoint(&db, 999_999).is_err(), "不存在的检查点要报错");
    }

    #[test]
    fn note_update_undo_restores_title_and_body() {
        let db = mem();
        let n = db::note_create(&db, "旧标题", "旧正文").unwrap();
        db::note_update(&db, n.id, "新标题", "新正文").unwrap();
        let res = json!({"ok": true, "summary": "改了「新标题」", "data": {
            "id": n.id, "title": "新标题", "content": "新正文",
            "before": { "title": "旧标题", "content": "旧正文" }
        }});
        let id = record(&db, None, "note.update", &json!({"id": n.id, "content": "新正文"}), &res)
            .unwrap()
            .unwrap();
        assert_eq!(by_id(&db, id).unwrap().unwrap().op, "update");
        undo(&db, id).unwrap();
        let back = db::note_get(&db, n.id).unwrap().unwrap();
        assert_eq!(back.title, "旧标题");
        assert_eq!(back.content, "旧正文");
    }

    #[test]
    fn file_write_and_trash_attach_snapshots_and_undo() {
        let dir = std::env::temp_dir().join(format!("helm_changes_file_{}", now_ms()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = db::open_at(&dir, true).unwrap();
        let work = dir.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let f = work.join("a.txt");
        std::fs::write(&f, "old\n").unwrap();
        let fp = f.display().to_string();
        // 覆盖写：快照目录挂到检查点上，撤销还原旧字节
        let res = crate::files::write(&db, &json!({ "path": fp, "content": "new\n", "overwrite": true })).unwrap();
        let r = json!({ "ok": true, "summary": res.summary, "data": res.data });
        let id = record(&db, None, "file.write", &json!({ "path": fp, "content": "new\n" }), &r)
            .unwrap()
            .unwrap();
        let row = by_id(&db, id).unwrap().unwrap();
        let cp = row.checkpoint_id.unwrap();
        let snap: Option<String> = {
            let conn = db.lock().unwrap();
            conn.query_row("SELECT snapshot_dir FROM agent_checkpoints WHERE id=?1", params![cp], |r| r.get(0)).unwrap()
        };
        assert!(snap.is_some(), "文件写入要挂影子目录快照");
        assert!(std::path::Path::new(snap.as_ref().unwrap()).join("old").exists());
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "new\n");
        undo(&db, id).unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "old\n");
        // 移到回收站：撤销挪回原位
        let res = crate::files::trash(&db, &json!({ "paths": [fp] })).unwrap();
        let r = json!({ "ok": true, "summary": res.summary, "data": res.data });
        let id = record(&db, None, "file.trash", &json!({ "paths": [fp] }), &r).unwrap().unwrap();
        assert!(!f.exists());
        undo(&db, id).unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "old\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v026_tools_undo_restores_notes_clipboard_moves_and_reminders() {
        let dir = std::env::temp_dir().join(format!("helm_changes_v026_{}", now_ms()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = db::open_at(&dir, true).unwrap();
        let work = dir.join("work");
        std::fs::create_dir_all(&work).unwrap();

        // note.append：撤销写回旧正文
        let n = db::note_create(&db, "周报", "旧正文").unwrap();
        let res = json!({"ok": true, "summary": "追加了", "data": {
            "id": n.id, "title": n.title, "length": 6, "before": {"title": "周报", "content": "旧正文"}
        }});
        let id = record(&db, None, "note.append", &json!({"id": n.id, "text": "新段"}), &res).unwrap().unwrap();
        assert_eq!(db::note_get(&db, n.id).unwrap().unwrap().content, "旧正文");
        // 模拟已经追加过，再撤销：回到旧正文
        db::note_update(&db, n.id, "周报", "旧正文\n新段").unwrap();
        undo(&db, id).unwrap();
        assert_eq!(db::note_get(&db, n.id).unwrap().unwrap().content, "旧正文");

        // file.move：撤销挪回原位
        let a = work.join("a.txt");
        let b = work.join("b.txt");
        std::fs::write(&a, "A").unwrap();
        let res = crate::files::move_file(&db, &json!({"from": [a.display().to_string()], "to": b.display().to_string()})).unwrap();
        let r = json!({"ok": true, "summary": res.summary, "data": res.data});
        let id = record(&db, None, "file.move", &json!({"from": [a.display().to_string()], "to": b.display().to_string()}), &r).unwrap().unwrap();
        assert!(b.exists() && !a.exists());
        let row = by_id(&db, id).unwrap().unwrap();
        assert_eq!(row.op, "move");
        undo(&db, id).unwrap();
        assert!(a.exists() && !b.exists());

        // reminder.create：撤销删掉提醒
        let at = crate::agent::parse_local("2099-01-01 09:00").unwrap();
        let rid = db::reminder_create(&db, "喝水", None, at, None, None).unwrap();
        let res = json!({"ok": true, "summary": "设了提醒", "data": {"id": rid, "title": "喝水", "atLocal": "2099-01-01 09:00"}});
        let id = record(&db, None, "reminder.create", &json!({"title": "喝水", "at": "2099-01-01 09:00"}), &res).unwrap().unwrap();
        assert_eq!(by_id(&db, id).unwrap().unwrap().path.as_deref(), Some("reminders# 喝水"));
        undo(&db, id).unwrap();
        assert!(db::reminder_delete(&db, rid).unwrap_err().contains("没有"));

        // clipboard.copy：不可撤销只留痕
        let res = json!({"ok": true, "summary": "把 5 字写回剪贴板", "data": {"ok": true}});
        let id = record(&db, None, "clipboard.copy", &json!({"text": "hello"}), &res).unwrap();
        assert!(id.is_none());
        let rows = list(&db, "all", 50).unwrap();
        let copy_row = rows.iter().find(|r| r.tool == "clipboard.copy").unwrap();
        assert!(!copy_row.undoable);

        // clipboard.pin：按 before 还原 pinned；archive 的笔记进回收站
        let _ = db.lock().unwrap().execute(
            "INSERT INTO clips (kind, content, hash, created_at, pinned) VALUES ('text', 'abc', 'h1', ?1, 0)",
            params![now_ms()],
        );
        let cid: i64 = db.lock().unwrap().query_row("SELECT id FROM clips ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).unwrap();
        let nid = db::note_create(&db, "归档", "x").unwrap().id;
        crate::clips::pin(&db, cid, Some(true)).unwrap();
        let res = json!({"ok": true, "summary": "归档", "data": {"pinned": 1, "noteId": nid, "ids": [cid], "before": [{"id": cid, "pinned": false}]}});
        let id = record(&db, None, "clipboard.pin", &json!({"ids": [cid], "action": "archive"}), &res).unwrap().unwrap();
        undo(&db, id).unwrap();
        assert!(!crate::clips::get(&db, cid).unwrap().unwrap().pinned, "撤销固定应还原 pinned=false");
        assert!(db::note_get(&db, nid).unwrap().is_none(), "归档笔记进回收站");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shell_commands_are_traced_but_not_undoable() {
        let db = mem();
        let res = json!({"ok": true, "summary": "命令跑完了，退出码 0", "data": {
            "cmd": "git status --short", "code": 0, "timed_out": false, "irreversible": true
        }});
        record(&db, Some(9), "shell.run", &json!({"cmd": "git status --short"}), &res).unwrap();
        // shell.run 不进撤销凭据（record 返回 None），但表里有一行只留痕。
        let rows = list(&db, "all", 50).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].op, "run");
        assert_eq!(rows[0].tool, "shell.run");
        assert!(!rows[0].undoable, "shell.run 必须标不可撤销");
        assert!(rows[0].path.as_deref().unwrap_or("").contains("git status --short"));
        let err = undo(&db, rows[0].id).unwrap_err();
        assert!(err.contains("撤不回来"), "{err}");
        // 超时也留痕
        let to = json!({"ok": true, "summary": "命令 15 秒还没返回，已超时中断", "data": {
            "cmd": "ping -n 99 127.0.0.1", "code": 1, "timed_out": true
        }});
        record(&db, Some(9), "shell.run", &json!({"cmd": "ping -n 99 127.0.0.1"}), &to).unwrap();
        let rows = list(&db, "all", 50).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].tool, "shell.run");
        // shell.job 只在 start 时留痕
        let started = json!({"ok": true, "summary": "后台任务 job-1 已启动", "data": {
            "jobId": "job-1", "cmd": "npm run build", "state": "running"
        }});
        record(&db, Some(9), "shell.job", &json!({"op": "start", "cmd": "npm run build"}), &started).unwrap();
        record(&db, Some(9), "shell.job", &json!({"op": "status", "jobId": "job-1"}), &started).unwrap();
        let rows = list(&db, "all", 50).unwrap();
        assert_eq!(rows.len(), 3, "status 不该多记一行");
        assert!(rows[0].path.as_deref().unwrap_or("").contains("shell.job · npm run build"));
        assert!(!rows[0].undoable);
    }

    #[test]
    fn memory_edit_undo_restores_merged_and_memory_forget_is_untraceable() {
        let db = mem();
        let a = memory::put_item(&db, "pref:a", "旧文本", "agent", "pref", "core", 0.8, true).unwrap();
        let b = memory::put_item(&db, "pref:b", "重复的一条", "agent", "pref", "core", 0.7, false).unwrap();
        memory::update(&db, &a.key, "新文本", false).unwrap();
        assert!(memory::get(&db, &b.key).unwrap().is_some());
        let res = json!({"ok": true, "data": {
            "id": a.key, "key": a.key, "text": "新文本", "value": "新文本", "layer": "core",
            "before": {"value": "旧文本", "source": "agent", "kind": "pref", "layer": "core", "conf": 0.8, "pinned": true, "hits": 0},
            "merged": [{"key": b.key, "value": "重复的一条", "before": {"value": "重复的一条", "source": "agent", "kind": "pref", "layer": "core", "conf": 0.7, "pinned": false, "hits": 0}}]
        }});
        let id = record(&db, Some(7), "memory.edit", &json!({"id": a.key, "text": "新文本", "merge": [b.key]}), &res).unwrap().unwrap();
        let row = by_id(&db, id).unwrap().unwrap();
        assert_eq!(row.op, "update");
        assert!(row.undoable);
        assert_eq!(row.path.as_deref(), Some(format!("memory/{}", a.key).as_str()));
        memory::del(&db, &b.key).unwrap();
        undo(&db, id).unwrap();
        let back = memory::get(&db, &a.key).unwrap().unwrap();
        assert_eq!(back.value, "旧文本", "撤销要回到改之前");
        assert!(back.pinned);
        let bback = memory::get(&db, &b.key).unwrap().expect("被并掉的也要还原");
        assert_eq!(bback.value, "重复的一条");
        assert_eq!(bback.conf, 0.7);
        // memory.forget：硬删除只留痕，没有 undoToken，撤销给「撤不回来」
        let f = json!({"ok": true, "summary": "忘掉 1 条记忆（x），删了不回来", "data": {"removed": 1, "keys": ["pref:a"], "items": [], "label": "x"}});
        assert!(record(&db, Some(7), "memory.forget", &json!({"topic": "x"}), &f).unwrap().is_none());
        let rows = list(&db, "all", 50).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].tool, "memory.forget");
        assert_eq!(rows[0].op, "trash");
        assert!(!rows[0].undoable, "memory.forget 必须标不可撤销");
        let err = undo(&db, rows[0].id).unwrap_err();
        assert!(err.contains("撤不回来"), "{err}");
    }

    #[test]
    fn skill_run_undo_reverts_the_whole_chain_once() {
        let db = mem();
        // 一轮技能里写了两条待办：每次写各自记一行 change_log。
        let a = db::todo_create(&db, "一", None, None).unwrap();
        let id_a = record(
            &db,
            Some(77),
            "todo.create",
            &json!({ "title": "一" }),
            &json!({"ok": true, "summary": "记了「一」", "data": {"id": a.id, "title": a.title}}),
        )
        .unwrap()
        .unwrap();
        let b = db::todo_create(&db, "二", None, None).unwrap();
        let id_b = record(
            &db,
            Some(77),
            "todo.create",
            &json!({ "title": "二" }),
            &json!({"ok": true, "summary": "记了「二」", "data": {"id": b.id, "title": b.title}}),
        )
        .unwrap()
        .unwrap();
        // 技能汇总行：凭据里挂着两个子变更 token。
        let res = json!({"ok": true, "summary": "按技能「收件箱清零」跑了 3 步：记了「一」", "data": {
            "skill": "inbox-zero", "title": "收件箱清零",
            "undoTokens": [token_string(id_a), token_string(id_b)],
            "steps": [
                {"tool": "todo.create", "ok": true, "summary": "记了「一」"},
                {"tool": "note.create", "ok": false, "summary": "写笔记失败"},
                {"tool": "todo.create", "ok": true, "summary": "记了「二」"}
            ]
        }});
        let summary = record(&db, Some(77), "skill.run", &json!({"name": "inbox-zero"}), &res)
            .unwrap()
            .expect("技能汇总行要落账");
        // pending 只数子变更，不数汇总行。
        assert_eq!(pending(&db).unwrap(), 2, "汇总行不该把计数撑成 3");
        // 面板列表只列子变更（汇总行不进面板）；汇总行本身仍能 by_id 读到。
        let rows = list(&db, "all", 50).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(list(&db, "undo", 50).unwrap().len(), 2);
        let sum = by_id(&db, summary).unwrap().unwrap();
        assert_eq!(sum.tool, "skill.run");
        assert_eq!(sum.op, "run");
        assert_eq!(sum.path.as_deref(), Some("skill · 收件箱清零"));
        assert!(sum.undoable);
        assert!(sum.summary.contains("收件箱清零"));
        let diff = sum.diff.as_array().cloned().unwrap_or_default();
        let has_fail = diff.iter().any(|d| {
            d.get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .contains("note.create（没成）")
        });
        assert!(has_fail, "没成的步骤也要标出来");
        // 撤一条子变更：汇总行还站着。
        undo(&db, id_a).unwrap();
        assert_eq!(pending(&db).unwrap(), 1);
        assert!(by_id(&db, summary).unwrap().unwrap().undone_at.is_none());
        // undo_with_count 撤汇总行：只剩一条子变更可退，计数报 1，链上两条都退了。
        let (done, n) = undo_with_count(&db, summary).unwrap();
        assert_eq!(n, 1);
        assert!(done.undone_at.is_some());
        assert_eq!(pending(&db).unwrap(), 0);
        assert!(db::todo_get(&db, a.id).unwrap().is_none());
        assert!(db::todo_get(&db, b.id).unwrap().is_none());
        // 再撤一次是 0，不报错。
        let (_, again) = undo_with_count(&db, summary).unwrap();
        assert_eq!(again, 0);

        // undo_task 同样：汇总行 + 子变更在一轮里，计数按实际退回去的处数算。
        let c = db::todo_create(&db, "三", None, None).unwrap();
        let id_c = record(
            &db,
            Some(78),
            "todo.create",
            &json!({ "title": "三" }),
            &json!({"ok": true, "data": {"id": c.id, "title": c.title}}),
        )
        .unwrap()
        .unwrap();
        let d = db::todo_create(&db, "四", None, None).unwrap();
        let id_d = record(
            &db,
            Some(78),
            "todo.create",
            &json!({ "title": "四" }),
            &json!({"ok": true, "data": {"id": d.id, "title": d.title}}),
        )
        .unwrap()
        .unwrap();
        let res2 = json!({"ok": true, "data": {
            "skill": "inbox-zero", "title": "收件箱清零",
            "undoTokens": [token_string(id_c), token_string(id_d)],
            "steps": [{"tool": "todo.create", "ok": true, "summary": "写了两条"}]
        }});
        record(&db, Some(78), "skill.run", &json!({"name": "inbox-zero"}), &res2).unwrap();
        assert_eq!(pending(&db).unwrap(), 2);
        assert_eq!(undo_task(&db, 78).unwrap(), 2, "一轮两条写操作就报 2，不因汇总行翻倍");
        assert_eq!(pending(&db).unwrap(), 0);
        assert_eq!(undo_task(&db, 78).unwrap(), 0);
        assert!(db::todo_get(&db, c.id).unwrap().is_none());
        assert!(db::todo_get(&db, d.id).unwrap().is_none());
    }

    #[test]
    fn skill_run_with_no_writes_is_not_logged() {
        let db = mem();
        let res = json!({"ok": true, "summary": "按技能「读一读」跑了 1 步：没写东西", "data": {
            "skill": "read-only", "title": "读一读", "undoTokens": [],
            "steps": [{"tool": "note.search", "ok": true, "summary": "搜了 0 条"}]
        }});
        assert!(record(&db, Some(80), "skill.run", &json!({"name": "read-only"}), &res).unwrap().is_none());
        assert_eq!(list(&db, "all", 50).unwrap().len(), 0);
        assert_eq!(pending(&db).unwrap(), 0);
    }

    #[test]
    fn v083_file_changes_carry_real_line_diff_and_clear_it_after_undo() {
        // v0.83：变更面板展开要逐行读，记录里存的是真行级 diff；撤回后 diff 清空（文件已还原）。
        let dir = std::env::temp_dir().join(format!("helm_changes_v083_{}", now_ms()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = db::open_at(&dir, true).unwrap();
        let work = dir.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let fp = work.join("a.txt").display().to_string();
        // 新建文件：全增
        let res = crate::files::write(&db, &json!({ "path": fp, "content": "l1\nl2\nl3\n" })).unwrap();
        let r = json!({ "ok": true, "summary": res.summary, "data": res.data });
        let id_new = record(&db, None, "file.write", &json!({ "path": fp, "content": "l1\nl2\nl3\n" }), &r).unwrap().unwrap();
        let row = by_id(&db, id_new).unwrap().unwrap();
        assert_eq!(row.op, "create");
        let texts: Vec<&str> = row.diff.as_array().unwrap().iter().map(|v| v["text"].as_str().unwrap()).collect();
        assert_eq!(texts, vec!["l1", "l2", "l3"]);
        assert!(row.diff.as_array().unwrap().iter().all(|v| v["kind"] == json!("add")));
        assert_eq!((row.added, row.removed), (3, 0));
        // 覆盖写：只留改动行与紧邻上下文，省略没变的部分
        let res = crate::files::write(&db, &json!({ "path": fp, "content": "l1\nL2\nl3\n", "overwrite": true })).unwrap();
        let r = json!({ "ok": true, "summary": res.summary, "data": res.data });
        let id_w = record(&db, None, "file.write", &json!({ "path": fp, "content": "l1\nL2\nl3\n" }), &r).unwrap().unwrap();
        let row = by_id(&db, id_w).unwrap().unwrap();
        let got: Vec<(&str, &str)> = row.diff.as_array().unwrap().iter().map(|v| (v["kind"].as_str().unwrap(), v["text"].as_str().unwrap())).collect();
        assert_eq!(got, vec![("ctx", "l1"), ("del", "l2"), ("add", "L2"), ("ctx", "l3")]);
        assert_eq!((row.added, row.removed), (1, 1));
        // 撤回：文件字节还原，记录仍在但 diff 清空 → 面板能显示「已还原 · 这里和改动前一模一样」
        let back = undo(&db, id_w).unwrap();
        assert_eq!(std::fs::read_to_string(&fp).unwrap(), "l1\nl2\nl3\n");
        assert!(back.undone_at.is_some());
        assert_eq!(back.diff, json!([]));
        let reread = by_id(&db, id_w).unwrap().unwrap();
        assert_eq!(reread.diff, json!([]), "撤回后落库的 diff 也要为空");
        // 撤新建：文件被删掉，diff 同样清空
        let back = undo(&db, id_new).unwrap();
        assert!(!std::path::Path::new(&fp).exists());
        assert_eq!(back.diff, json!([]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v083_file_edit_diff_and_legacy_records_without_diff_fall_back() {
        let dir = std::env::temp_dir().join(format!("helm_changes_v083e_{}", now_ms()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = db::open_at(&dir, true).unwrap();
        let work = dir.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let f = work.join("e.md");
        std::fs::write(&f, "alpha\nbeta\ngamma\n").unwrap();
        let fp = f.display().to_string();
        // file.edit：data.diff 是真行级，计数按真实增删
        let ed = crate::files::edit(&db, &json!({ "path": fp, "old": "beta", "new": "BETA\ninserted" })).unwrap();
        let r = json!({ "ok": true, "summary": ed.summary, "data": ed.data });
        let id = record(&db, None, "file.edit", &json!({ "path": fp, "old": "beta", "new": "BETA\ninserted" }), &r).unwrap().unwrap();
        let row = by_id(&db, id).unwrap().unwrap();
        let got: Vec<(&str, &str)> = row.diff.as_array().unwrap().iter().map(|v| (v["kind"].as_str().unwrap(), v["text"].as_str().unwrap())).collect();
        assert_eq!(got, vec![("ctx", "alpha"), ("del", "beta"), ("add", "BETA"), ("add", "inserted"), ("ctx", "gamma")]);
        assert_eq!((row.added, row.removed), (2, 1));
        undo(&db, id).unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "alpha\nbeta\ngamma\n");
        assert_eq!(by_id(&db, id).unwrap().unwrap().diff, json!([]));
        // 旧日志 / 回放结果里没有 data.diff：退回摘要，不报错
        let res = json!({ "ok": true, "data": { "path": fp, "created": false, "lines": 9, "old_lines": 2 } });
        let old = record(&db, None, "file.write", &json!({ "path": fp }), &res).unwrap().unwrap();
        let row = by_id(&db, old).unwrap().unwrap();
        assert_eq!(row.diff.as_array().unwrap().len(), 2, "旧记录退到整段删/加摘要：{:?}", row.diff);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v083_undo_task_restores_three_files_and_empties_every_diff() {
        // 整组撤销：一次任务的 3 处文件写入（2 个新建 + 1 处改）全部退回，3 行的 diff 全清空。
        let dir = std::env::temp_dir().join(format!("helm_changes_v083t_{}", now_ms()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = db::open_at(&dir, true).unwrap();
        let work = dir.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let task = crate::agent::create(&db, "v0.83 整组撤销", "manual", None).unwrap().id;
        let f1 = work.join("one.txt");
        let f2 = work.join("two.txt");
        let f3 = work.join("three.txt");
        std::fs::write(&f3, "old\n").unwrap();
        let write_and_record = |path: &str, content: &str, overwrite: bool| -> i64 {
            let res = crate::files::write(&db, &json!({ "path": path, "content": content, "overwrite": overwrite })).unwrap();
            let r = json!({ "ok": true, "summary": res.summary, "data": res.data });
            record(&db, Some(task), "file.write", &json!({ "path": path, "content": content }), &r).unwrap().unwrap()
        };
        let i1 = write_and_record(&f1.display().to_string(), "a\nb\n", false);
        let i2 = write_and_record(&f2.display().to_string(), "c\nd\n", false);
        let i3 = write_and_record(&f3.display().to_string(), "old\nnew\n", true);
        // 3 行都在、都带 diff、都还站着
        for id in [i1, i2, i3] {
            let row = by_id(&db, id).unwrap().unwrap();
            assert!(row.undoable && row.undone_at.is_none());
            assert!(!row.diff.as_array().unwrap().is_empty(), "id={id} 要有逐行 diff");
        }
        // 整组撤：返回 3（3 处文件写入）
        assert_eq!(undo_task(&db, task).unwrap(), 3);
        assert!(!f1.exists() && !f2.exists(), "新建的文件要被删掉");
        assert_eq!(std::fs::read_to_string(&f3).unwrap(), "old\n", "改过的文件要还原旧字节");
        for id in [i1, i2, i3] {
            let row = by_id(&db, id).unwrap().unwrap();
            assert!(row.undone_at.is_some(), "id={id} 要标成已回滚");
            assert_eq!(row.diff, json!([]), "id={id} 撤回后 diff 要清空");
        }
        // 再整组撤一次：0，不报错、不重复改文件
        assert_eq!(undo_task(&db, task).unwrap(), 0);
        assert_eq!(std::fs::read_to_string(&f3).unwrap(), "old\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
