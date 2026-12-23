//! SQLite 初始化、迁移与查询。
//!
//! 规则（ARCHITECTURE §2）：UI 不直接碰 SQL，全部经 command；
//! 所有写操作走同一个 `Db`（内部 Mutex<Connection>），读多写少，WAL 足够。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

pub struct Db {
    pub conn: Mutex<Connection>,
    pub path: PathBuf,
    pub portable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: i64,
    pub title: String,
    pub content: String,
    pub pinned: bool,
    pub created_at: i64,
    pub updated_at: i64,
    /// 所在文件夹（v0.49）；None = 未归档（「全部速记」以外单独列在「未归档」）。
    pub folder_id: Option<i64>,
    /// 标签（v0.49）。db.rs 的旧查询不填（空数组），由 notes.rs 补齐后再回给前端。
    #[serde(default)]
    pub tags: Vec<NoteTag>,
}

/// 挂在一篇速记上的标签（v0.49）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NoteTag {
    pub id: i64,
    pub name: String,
    pub color: Option<String>,
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn portable_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.to_path_buf();
    if dir.join("portable").exists() {
        Some(dir.join("data"))
    } else {
        None
    }
}

/// 数据目录：便携模式用 exe\data，否则 %APPDATA%\Helm（ARCHITECTURE §4）。
pub fn data_dir(app: &AppHandle) -> Result<(PathBuf, bool), String> {
    if let Some(dir) = portable_dir() {
        return Ok((dir, true));
    }
    // Tauri 的 app_data_dir 会拼上 identifier（%APPDATA%\app.helm.desktop），
    // 而 ARCHITECTURE §4 定的是 %APPDATA%\Helm——用户能一眼找到的地方。
    // 所以这里显式取 Roaming 再拼目录名，不跟 identifier 走。
    #[cfg(windows)]
    {
        if let Ok(roaming) = std::env::var("APPDATA") {
            if !roaming.is_empty() {
                return Ok((PathBuf::from(roaming).join("Helm"), false));
            }
        }
    }
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("取不到数据目录：{e}"))?;
    Ok((dir, false))
}

/// 迁移 0001：P0 数据模型（ARCHITECTURE §4 的子集：笔记 / 待办 / 速达 / 剪贴板 / 设置）。
const M0001: &str = r#"
CREATE TABLE IF NOT EXISTS notes (
  id INTEGER PRIMARY KEY,
  title TEXT NOT NULL DEFAULT '',
  content TEXT NOT NULL DEFAULT '',
  folder_id INTEGER,
  pinned INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  deleted_at INTEGER
);
CREATE INDEX IF NOT EXISTS idx_notes_updated ON notes(updated_at DESC);

CREATE TABLE IF NOT EXISTS folders (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  parent_id INTEGER,
  sort INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS tags (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  color TEXT
);

CREATE TABLE IF NOT EXISTS note_tags (
  note_id INTEGER NOT NULL,
  tag_id INTEGER NOT NULL,
  PRIMARY KEY (note_id, tag_id)
);

CREATE TABLE IF NOT EXISTS todos (
  id INTEGER PRIMARY KEY,
  title TEXT NOT NULL,
  note TEXT,
  due_at INTEGER,
  remind_at INTEGER,
  priority INTEGER NOT NULL DEFAULT 1,
  completed_at INTEGER,
  pinned INTEGER NOT NULL DEFAULT 0,
  repeat_rule TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS todo_tags (
  todo_id INTEGER NOT NULL,
  tag_id INTEGER NOT NULL,
  PRIMARY KEY (todo_id, tag_id)
);

CREATE TABLE IF NOT EXISTS apps (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  kind TEXT NOT NULL,
  target TEXT NOT NULL,
  args TEXT,
  icon_path TEXT,
  category TEXT,
  zone TEXT,
  launch_count INTEGER NOT NULL DEFAULT 0,
  last_launched_at INTEGER
);

CREATE TABLE IF NOT EXISTS clips (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL,
  content TEXT,
  image_path TEXT,
  hash TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  pinned INTEGER NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_clips_hash ON clips(hash);

CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);

CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(title, content, content='notes', content_rowid='id');
CREATE VIRTUAL TABLE IF NOT EXISTS todos_fts USING fts5(title, note, content='todos', content_rowid='id');

CREATE TRIGGER IF NOT EXISTS notes_ai AFTER INSERT ON notes BEGIN
  INSERT INTO notes_fts(rowid, title, content) VALUES (new.id, new.title, new.content);
END;
CREATE TRIGGER IF NOT EXISTS notes_ad AFTER DELETE ON notes BEGIN
  INSERT INTO notes_fts(notes_fts, rowid, title, content) VALUES ('delete', old.id, old.title, old.content);
END;
CREATE TRIGGER IF NOT EXISTS notes_au AFTER UPDATE ON notes BEGIN
  INSERT INTO notes_fts(notes_fts, rowid, title, content) VALUES ('delete', old.id, old.title, old.content);
  INSERT INTO notes_fts(rowid, title, content) VALUES (new.id, new.title, new.content);
END;
"#;

/// M0002：待办要能被搜到、要能按截止时间排序。
/// 补上 todos 的 FTS 触发器（M0001 只给了 notes），并重建一次索引把历史行补进去。
/// 另外给 due_at / completed_at 加索引——「今天」「逾期」两个查询会一直扫全表。
const M0002: &str = r#"
CREATE INDEX IF NOT EXISTS idx_todos_due ON todos(due_at);
CREATE INDEX IF NOT EXISTS idx_todos_done ON todos(completed_at);

CREATE TRIGGER IF NOT EXISTS todos_ai AFTER INSERT ON todos BEGIN
  INSERT INTO todos_fts(rowid, title, note) VALUES (new.id, new.title, new.note);
END;
CREATE TRIGGER IF NOT EXISTS todos_ad AFTER DELETE ON todos BEGIN
  INSERT INTO todos_fts(todos_fts, rowid, title, note) VALUES ('delete', old.id, old.title, old.note);
END;
CREATE TRIGGER IF NOT EXISTS todos_au AFTER UPDATE ON todos BEGIN
  INSERT INTO todos_fts(todos_fts, rowid, title, note) VALUES ('delete', old.id, old.title, old.note);
  INSERT INTO todos_fts(rowid, title, note) VALUES (new.id, new.title, new.note);
END;

INSERT INTO todos_fts(todos_fts) VALUES('rebuild');
"#;

/// M0003：日历。只存本地事件，不接系统日历——
/// 首屏这一格要回答「这周还剩什么」，接 ICS 是 M6 的事（ARCHITECTURE §12）。
const M0003: &str = r#"
CREATE TABLE IF NOT EXISTS events (
  id INTEGER PRIMARY KEY,
  title TEXT NOT NULL,
  start_at INTEGER NOT NULL,
  end_at INTEGER NOT NULL,
  all_day INTEGER NOT NULL DEFAULT 0,
  category TEXT NOT NULL DEFAULT 'work',
  note TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_events_start ON events(start_at);
"#;

/// M0004：Agent 的核心记忆（ARCHITECTURE §17.2 第 3 步）。
/// 引导里问的三件事直接写进这里，source='onboarding'；
/// 重跑引导时按 key 就地更新，不然重跑三次就有九条「上午做深度工作」。
const M0004: &str = r#"
CREATE TABLE IF NOT EXISTS memory (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL,
  source TEXT NOT NULL DEFAULT 'user',
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
"#;

/// M0005：Agent 运行时的两张表（ARCHITECTURE §16.3）。
///
/// 只建最少的两张：任务与事件。change_log / checkpoints 是「能撤销」的地基，
/// 等有真正会改文件、跑命令的工具时再建——现在建了也没有写入方。
///
/// agent_tasks 里 waiting_id 是原表没有的一列：审批/提问在界面上的 id。
/// 没有它，重启后一条「等你确认」的任务就再也接不上了。
const M0005: &str = r#"
CREATE TABLE IF NOT EXISTS agent_tasks (
  id INTEGER PRIMARY KEY,
  goal TEXT NOT NULL,
  status TEXT NOT NULL,
  waiting_kind TEXT,
  waiting_id TEXT,
  trigger TEXT,
  skill TEXT,
  plan_json TEXT,
  step INTEGER NOT NULL DEFAULT 0,
  budget_tokens INTEGER NOT NULL DEFAULT 30000,
  used_tokens INTEGER NOT NULL DEFAULT 0,
  error TEXT,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_agent_tasks_created ON agent_tasks(created_at DESC);

CREATE TABLE IF NOT EXISTS agent_events (
  id INTEGER PRIMARY KEY,
  task_id INTEGER NOT NULL,
  kind TEXT NOT NULL,
  tool TEXT,
  summary TEXT NOT NULL,
  payload_json TEXT,
  undo_token TEXT,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_agent_events_task ON agent_events(task_id, id);
"#;

/// M0006：变更日志与检查点（ARCHITECTURE §16.3、DESIGN §16）。
///
/// change_log 与 M0005 注释里写的「等有写入方再建」正好对上：现在
/// todo.create / todo.update / note.create / app.launch 是真的会改东西的
/// 工具，changes::record 是它们的唯一写入方。
///
/// 与文档的两处偏差，都有理由：
/// 1. path 可空——app.launch 这类没有文件路径，写空串比写假路径诚实。
/// 2. 不建 undo_token 之外的快照表：撤销凭据就是一坨 JSON，塞在一行里，
///    删行即删凭据，不用管外键级联。
const M0006: &str = r#"
CREATE TABLE IF NOT EXISTS change_log (
  id INTEGER PRIMARY KEY,
  task_id INTEGER,
  checkpoint_id INTEGER,
  tool TEXT NOT NULL,
  op TEXT NOT NULL,
  path TEXT,
  added INTEGER NOT NULL DEFAULT 0,
  removed INTEGER NOT NULL DEFAULT 0,
  undoable INTEGER NOT NULL DEFAULT 0,
  undone_at INTEGER,
  undo_token TEXT,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_change_task ON change_log(task_id);
CREATE INDEX IF NOT EXISTS idx_change_created ON change_log(created_at DESC);

CREATE TABLE IF NOT EXISTS agent_checkpoints (
  id INTEGER PRIMARY KEY,
  task_id INTEGER NOT NULL,
  label TEXT NOT NULL,
  paths_json TEXT,
  snapshot_dir TEXT,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_ckpt_task ON agent_checkpoints(task_id);
"#;

/// M0007：记忆分层（DESIGN §17）。
///
/// M0004 只有 key/value/source，三层混在一张「核心记忆」表里。分开之后：
/// layer 决定进不进每轮上下文，conf 让「它猜的」在界面上看得见，
/// hits 让「推断两次才转正」这条规则有地方落账。
///
/// 存量四行全归 core：它们本来就是引导问出来的、每轮注入的那几句。
const M0007: &str = r#"
ALTER TABLE memory ADD COLUMN kind TEXT NOT NULL DEFAULT 'fact';
ALTER TABLE memory ADD COLUMN layer TEXT NOT NULL DEFAULT 'core';
ALTER TABLE memory ADD COLUMN conf REAL NOT NULL DEFAULT 1.0;
ALTER TABLE memory ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
ALTER TABLE memory ADD COLUMN hits INTEGER NOT NULL DEFAULT 0;
UPDATE memory SET kind='pref' WHERE key IN ('deep_hours','proactive_limit');
UPDATE memory SET kind='project' WHERE key='project';
CREATE INDEX IF NOT EXISTS idx_memory_layer ON memory(layer, updated_at DESC);
"#;

/// M0008：技能跑的轮次要能按 trigger 反查（面板的「最近几次」）。
/// skill 列已经在 M0005 的建表语句里——补一次 ALTER 会让旧库报
/// duplicate column name，所以这条只加索引。
const M0008: &str = r#"
CREATE INDEX IF NOT EXISTS idx_agent_tasks_trigger ON agent_tasks(trigger);
"#;

const M0009: &str = r#"
CREATE TABLE IF NOT EXISTS notifications (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  skill TEXT,
  title TEXT NOT NULL,
  body TEXT,
  ritual INTEGER NOT NULL DEFAULT 0,
  held INTEGER NOT NULL DEFAULT 0,
  why TEXT,
  read INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  day TEXT NOT NULL,
  task_id INTEGER
);
CREATE INDEX IF NOT EXISTS idx_notifications_day ON notifications(day, held, id);
"#;

/// M0010：任务队列（DESIGN §23）。一条排队项只存「要做什么」和它从哪儿来，
/// 真的任务行在它出队那一刻才建——否则历史里会堆满从没跑过的空任务。
const M0010: &str = r#"
CREATE TABLE IF NOT EXISTS agent_queue (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  goal TEXT NOT NULL,
  trigger TEXT,
  skill TEXT,
  source TEXT NOT NULL DEFAULT '手动',
  state TEXT NOT NULL DEFAULT 'waiting',
  why TEXT,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_agent_queue_state ON agent_queue(state, id);
"#;

/// M0011：队列顺序单独一列。
///
/// 早先插队是直接改 id（改成队首减一），因为 id 排序即顺序。但 id 同时是界面的
/// 动作参数——插队一改，前端手里那个 id 就失效了，点「取消」会说「这条不在队列里了」。
/// 顺序和身份分开，两件事才能各自成立。
const M0011: &str = r#"
ALTER TABLE agent_queue ADD COLUMN pos INTEGER NOT NULL DEFAULT 0;
UPDATE agent_queue SET pos = id WHERE pos = 0;
CREATE INDEX IF NOT EXISTS idx_agent_queue_pos ON agent_queue(pos, id);
"#;

/// M0012：接着做时步数与预算的起点（DESIGN §20.5）。
///
/// 「接着做」不能把 step 归零：界面上计划是「已完成 2 / 3」，
/// 归零会让前两步重新变回没做。所以 step 继续累加，另记一个起点，
/// 循环判断的是「这一趟走了几步」，不是「这辈子走了几步」。
const M0012: &str = r#"
ALTER TABLE agent_tasks ADD COLUMN step_base INTEGER NOT NULL DEFAULT 0;
ALTER TABLE agent_tasks ADD COLUMN token_base INTEGER NOT NULL DEFAULT 0;
"#;

/// M0013：提问（TOOLS §21 / ARCHITECTURE §23）。
///
/// 不加新状态：复用 waiting，靠 waiting_kind='ask' 区分；ask_json 存题目快照、
/// ask_answers 存 {"q1":["opt0"]}、ask_assumed 存被猜过的题号（逗号分隔）。
/// ask_history 记问过的题，去重键 (goal_norm, qid)，猜过又被改的题下次重问。
const M0013: &str = r#"
ALTER TABLE agent_tasks ADD COLUMN ask_json TEXT;
ALTER TABLE agent_tasks ADD COLUMN ask_answers TEXT;
ALTER TABLE agent_tasks ADD COLUMN ask_assumed TEXT;
ALTER TABLE agent_tasks ADD COLUMN ask_count INTEGER NOT NULL DEFAULT 0;
CREATE TABLE IF NOT EXISTS ask_history (
  id INTEGER PRIMARY KEY,
  goal_norm TEXT NOT NULL,
  qid TEXT NOT NULL,
  question TEXT NOT NULL,
  answer TEXT NOT NULL,
  assumed INTEGER NOT NULL DEFAULT 0,
  accepted INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_ask_history_goal ON ask_history(goal_norm, qid);
"#;

/// M0014：给 v0.19 之前遗留的 change_log 行补检查点。
///
/// v0.19 起每个写操作先落一行 agent_checkpoints，再写 change_log.checkpoint_id；
/// 之前旧库里的 change_log 行 checkpoint_id 全是 NULL。这里按行补一行检查点
/// （label = `{tool} {op} {path}`，paths_json = `[path]`，snapshot_dir 留空），
/// 让变更面板的「checkpoint #N」和 revert 的 checkpointId 对老数据也成立。
const M0014: &str = r#"
INSERT INTO agent_checkpoints (task_id, label, paths_json, snapshot_dir, created_at)
SELECT COALESCE(task_id, 0), tool || ' ' || op || ' ' || COALESCE(path, ''), json_array(COALESCE(path, '')), NULL, created_at
FROM change_log
WHERE checkpoint_id IS NULL;
UPDATE change_log
SET checkpoint_id = (
  SELECT id FROM agent_checkpoints c
  WHERE c.task_id = COALESCE(change_log.task_id, 0)
    AND c.created_at = change_log.created_at
    AND c.label = change_log.tool || ' ' || change_log.op || ' ' || COALESCE(change_log.path, '')
  ORDER BY c.id DESC LIMIT 1
)
WHERE checkpoint_id IS NULL;
"#;

/// M0015：数据目录里的回收站（file.trash / 覆盖写备份 / 撤销新建文件都进这里）。
/// 7 天后由 files::purge_expired 自动清掉。
const M0015: &str = r#"
CREATE TABLE IF NOT EXISTS trash (
  id INTEGER PRIMARY KEY,
  original_path TEXT NOT NULL,
  stored_name TEXT NOT NULL,
  kind TEXT NOT NULL,
  size INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_trash_created ON trash(created_at);
"#;

/// M0016：提醒（reminder.create 落库，sched 每分钟扫一次到点的）。
/// repeat_rule 为空 = 一次性；daily / weekly / monthly 触发后把 at 往后挪、fired_at 留空。
const M0016: &str = r#"
CREATE TABLE IF NOT EXISTS reminders (
  id INTEGER PRIMARY KEY,
  title TEXT NOT NULL,
  note TEXT,
  at INTEGER NOT NULL,
  repeat_rule TEXT,
  task_id INTEGER,
  fired_at INTEGER,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_reminders_at ON reminders(fired_at, at);
"#;

/// M0017：子 Agent 留痕（v0.34）。task.spawn 现在会建一条带 parent_id 的子任务行，
/// 它有自己的事件流、步数与 token 记账，但不进「最近任务」「历史」「忙碌判断」。
const M0017: &str = r#"
ALTER TABLE agent_tasks ADD COLUMN parent_id INTEGER;
CREATE INDEX IF NOT EXISTS idx_agent_tasks_parent ON agent_tasks(parent_id);
"#;

/// M0018：桌面贴图（v0.42）。每一行是一张钉在桌面上的截图：
/// PNG 落在 `<数据目录>/stickers/<id>.png`，这里只存路径、位置（逻辑像素，左上角）与尺寸。
const M0018: &str = r#"
CREATE TABLE IF NOT EXISTS stickers (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  path TEXT NOT NULL,
  x INTEGER NOT NULL,
  y INTEGER NOT NULL,
  w INTEGER NOT NULL,
  h INTEGER NOT NULL,
  created_at INTEGER NOT NULL
);
"#;

/// M0019：待办提醒（v0.45）。`todos.remind_at` 从 v0.1 起就在表里，但一直没人扫它。
/// `remind_fired_at` 记住「这一次提醒时刻已经开口过了」——值存的是当时响的那一个 `remind_at`，
/// 所以改期（remind_at 变了）或清除再设（todo_update 会清空它）都会自然重新武装；
/// 不改表里的 Todo 结构，前端拿到的待办字段一个不变。
const M0019: &str = r#"
ALTER TABLE todos ADD COLUMN remind_fired_at INTEGER;
CREATE INDEX IF NOT EXISTS idx_todos_remind ON todos(remind_at);
ALTER TABLE notifications ADD COLUMN todo_id INTEGER;
"#;

/// M0020：待办重复（v0.52）。todos.repeat_rule 从 v0.1 起就在表里但一直没人读写；这里只补两列内部簿记：
/// repeat_due_origin 是这条重复序列的「锚」（第一次的截止时间戳）——monthly 靠它记住 31 号，
/// 免得经过二月之后永久退化成每月 28 号；yearly（v0.63）靠它记住 2 月 29 日，平年落到 28 日、闰年回到 29 日；done_spawned_todo_id 是「完成后自动生成的下一次」的 id，
/// 撤销完成时靠它撤回那一条（只要它还没被改过）。
const M0020: &str = r#"
ALTER TABLE todos ADD COLUMN repeat_due_origin INTEGER;
ALTER TABLE todos ADD COLUMN done_spawned_todo_id INTEGER;
"#;

/// M0021：日程提醒（v0.64）。events 从 v0.1 起没有提醒列；这里补上「提前提醒时刻」与内部簿记
/// remind_fired_at（同 todos：值存当时响的那一个 remind_at，改期或清除再设都会自然重新武装）。
/// notifications 加 event_id：日程提醒的「打开」跳回日历里那一条。
const M0021: &str = r#"
ALTER TABLE events ADD COLUMN remind_at INTEGER;
ALTER TABLE events ADD COLUMN remind_fired_at INTEGER;
CREATE INDEX IF NOT EXISTS idx_events_remind ON events(remind_at);
ALTER TABLE notifications ADD COLUMN event_id INTEGER;
"#;

/// M0022：写工具幂等表（v0.70）。同一任务里同名同参（或同 idempotencyKey）的写调用
/// 只真正执行一次：重放时直接取第一次的结果，不重复落库、不重复记变更。
const M0022: &str = r#"
CREATE TABLE IF NOT EXISTS agent_idem (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  task_id INTEGER NOT NULL,
  tool TEXT NOT NULL,
  fp TEXT NOT NULL,
  result_json TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  UNIQUE(task_id, tool, fp)
);
"#;

/// M0023：速达自定义（v0.97）。任何条目（扫描的或手动添加的）都可以改显示名、置顶、隐藏：
/// alias 是用户起的显示名（NULL = 沿用 name）；pinned 置顶；hidden 从常用/全部里收起，但行还在、可恢复。
const M0023: &str = r#"
ALTER TABLE apps ADD COLUMN alias TEXT;
ALTER TABLE apps ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
ALTER TABLE apps ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0;
"#;
/// M0024：速达手动添加绿色软件（v0.100）。给任意速达条目加可选的启动参数与工作目录：
/// launch_args 是用户填写的参数串（原样保存，启动时追加在程序自带参数之后）；launch_dir 是工作目录（空 = 程序自己的目录）。
const M0024: &str = r#"
ALTER TABLE apps ADD COLUMN launch_args TEXT;
ALTER TABLE apps ADD COLUMN launch_dir TEXT;
"#;
const MIGRATIONS: &[&str] = &[
    M0001, M0002, M0003, M0004, M0005, M0006, M0007, M0008, M0009, M0010, M0011, M0012, M0013,
    M0014, M0015, M0016, M0017, M0018, M0019, M0020, M0021, M0022, M0023, M0024,
];

/// 当前代码预期的数据库 schema 版本（迁移条数）。备份校验用：备份比它新就拒绝恢复。
pub fn schema_version() -> i64 {
    MIGRATIONS.len() as i64
}

pub(crate) fn migrate(conn: &Connection) -> Result<(), String> {
    let current: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|e| format!("读 user_version 失败：{e}"))?;
    for (i, sql) in MIGRATIONS.iter().enumerate() {
        let ver = (i + 1) as i64;
        if current < ver {
            let batch = format!("BEGIN;{sql}PRAGMA user_version={ver};COMMIT;");
            conn.execute_batch(&batch)
                .map_err(|e| format!("迁移 {ver} 失败：{e}"))?;
        }
    }
    Ok(())
}

/// 在指定目录打开（或新建）数据库。纯路径参数，好测——测试里指到临时目录就行。
pub fn open_at(dir: &Path, portable: bool) -> Result<Db, String> {
    fs::create_dir_all(dir).map_err(|e| format!("建数据目录失败：{e}"))?;
    fs::create_dir_all(dir.join("logs")).ok();
    fs::create_dir_all(dir.join("icons")).ok();

    let path = dir.join("app.db");
    let conn = Connection::open(&path).map_err(|e| format!("打开数据库失败：{e}"))?;
    // journal_mode 会返回一行，必须走 query_row 而不是 pragma_update。
    let mode: String = conn
        .query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))
        .map_err(|e| format!("开 WAL 失败：{e}"))?;
    if !mode.eq_ignore_ascii_case("wal") {
        eprintln!("[helm] 警告：journal_mode={mode}，不是 wal");
    }
    conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=NORMAL;")
        .map_err(|e| format!("设置 pragma 失败：{e}"))?;

    migrate(&conn)?;

    Ok(Db {
        conn: Mutex::new(conn),
        path,
        portable,
    })
}

/// 应用启动时用：先定数据目录（便携 or %APPDATA%），再开库。
pub fn init(app: &AppHandle) -> Result<Db, String> {
    let (dir, portable) = data_dir(app)?;
    open_at(&dir, portable)
}

impl Db {
    pub fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>, String> {
        self.conn
            .lock()
            .map_err(|_| "数据库锁被污染（某个 command panic 过）".to_string())
    }
}

fn row_to_note(row: &rusqlite::Row<'_>) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get(0)?,
        title: row.get(1)?,
        content: row.get(2)?,
        pinned: row.get::<_, i64>(3)? != 0,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
        folder_id: row.get(6)?,
        tags: Vec::new(),
    })
}

pub fn note_list(db: &Db, limit: i64) -> Result<Vec<Note>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(
            "SELECT id, title, content, pinned, created_at, updated_at, folder_id FROM notes
             WHERE deleted_at IS NULL ORDER BY pinned DESC, updated_at DESC LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit], row_to_note)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

pub fn note_create(db: &Db, title: &str, content: &str) -> Result<Note, String> {
    let conn = db.lock()?;
    let ts = now_ms();
    conn.execute(
        "INSERT INTO notes (title, content, created_at, updated_at) VALUES (?1, ?2, ?3, ?4)",
        params![title, content, ts, ts],
    )
    .map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    Ok(Note {
        id,
        title: title.to_string(),
        content: content.to_string(),
        pinned: false,
        created_at: ts,
        updated_at: ts,
        folder_id: None,
        tags: Vec::new(),
    })
}

/// 读单篇（回收站里的不算；note.read 工具与回收站还原前用）。
pub fn note_get(db: &Db, id: i64) -> Result<Option<Note>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(
            "SELECT id, title, content, pinned, created_at, updated_at, folder_id FROM notes
             WHERE id=?1 AND deleted_at IS NULL",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query(params![id]).map_err(|e| e.to_string())?;
    match rows.next().map_err(|e| e.to_string())? {
        Some(r) => Ok(Some(row_to_note(r).map_err(|e| e.to_string())?)),
        None => Ok(None),
    }
}

pub fn note_update(db: &Db, id: i64, title: &str, content: &str) -> Result<(), String> {
    let conn = db.lock()?;
    let n = conn
        .execute(
            "UPDATE notes SET title=?2, content=?3, updated_at=?4 WHERE id=?1 AND deleted_at IS NULL",
            params![id, title, content, now_ms()],
        )
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err(format!("没有 id={id} 的笔记"));
    }
    Ok(())
}

/// 软删除：写 deleted_at，行还在（撤销与「最近删除」都靠它）。
pub fn note_trash(db: &Db, id: i64) -> Result<(), String> {
    let conn = db.lock()?;
    let n = conn
        .execute(
            "UPDATE notes SET deleted_at=?2, updated_at=?2 WHERE id=?1 AND deleted_at IS NULL",
            params![id, now_ms()],
        )
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err(format!("没有 id={id} 的笔记"));
    }
    Ok(())
}

pub fn note_search(db: &Db, q: &str, limit: i64) -> Result<Vec<Note>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(
            "SELECT n.id, n.title, n.content, n.pinned, n.created_at, n.updated_at, n.folder_id
             FROM notes_fts f JOIN notes n ON n.id = f.rowid
             WHERE notes_fts MATCH ?1 AND n.deleted_at IS NULL
             ORDER BY rank LIMIT ?2",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![q, limit], row_to_note)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

/// 子串搜索（v0.49）：FTS5 的 unicode61 分词把连续的中文当成一个整词，
/// 搜「站会」找不到标题「站会速记 2026-12-14」，所以速记列表的搜索框另走这一条。
/// 每个空白分隔的词都必须是标题或正文里的字面子串；`%` `_` `\` 按字面转义。
pub fn note_search_like(db: &Db, q: &str, limit: i64) -> Result<Vec<Note>, String> {
    let terms: Vec<String> = q.split_whitespace().map(|t| t.to_lowercase()).collect();
    if terms.is_empty() || limit <= 0 {
        return Ok(vec![]);
    }
    let conn = db.lock()?;
    let mut sql = String::from(
        "SELECT id, title, content, pinned, created_at, updated_at, folder_id FROM notes WHERE deleted_at IS NULL",
    );
    let mut args: Vec<String> = Vec::new();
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
    sql.push_str(" ORDER BY pinned DESC, updated_at DESC, id ASC LIMIT ?");
    let mut stmt = conn.prepare(&sql).map_err(|e| format!("搜索笔记失败：{e}"))?;
    let mut all: Vec<rusqlite::types::Value> = args.into_iter().map(rusqlite::types::Value::Text).collect();
    all.push(rusqlite::types::Value::Integer(limit));
    let rows = stmt
        .query_map(rusqlite::params_from_iter(all.iter()), row_to_note)
        .map_err(|e| format!("搜索笔记失败：{e}"))?;
    rows.collect::<rusqlite::Result<Vec<_>>>().map_err(|e| format!("搜索笔记失败：{e}"))
}
// ---------------------------------------------------------------- 提醒（reminder.create / sched）

pub struct Reminder {
    pub id: i64,
    pub title: String,
    pub note: Option<String>,
    pub at: i64,
    pub repeat_rule: Option<String>,
    pub task_id: Option<i64>,
}

pub fn reminder_create(
    db: &Db,
    title: &str,
    note: Option<&str>,
    at: i64,
    repeat_rule: Option<&str>,
    task_id: Option<i64>,
) -> Result<i64, String> {
    let conn = db.lock()?;
    conn.execute(
        "INSERT INTO reminders (title, note, at, repeat_rule, task_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![title, note, at, repeat_rule, task_id, now_ms()],
    )
    .map_err(|e| format!("记提醒失败：{e}"))?;
    Ok(conn.last_insert_rowid())
}

/// 到点且还没响的提醒（sched 每分钟调一次）。
pub fn reminder_due(db: &Db, now: i64) -> Result<Vec<Reminder>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(
            "SELECT id, title, note, at, repeat_rule, task_id FROM reminders
             WHERE fired_at IS NULL AND at <= ?1 ORDER BY at LIMIT 20",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![now], |r| {
            Ok(Reminder {
                id: r.get(0)?,
                title: r.get(1)?,
                note: r.get(2)?,
                at: r.get(3)?,
                repeat_rule: r.get(4)?,
                task_id: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

/// 重复提醒响过之后：at 挪到下一次，fired_at 清空等下一轮。
pub fn reminder_reschedule(db: &Db, id: i64, next_at: i64) -> Result<(), String> {
    let conn = db.lock()?;
    conn.execute(
        "UPDATE reminders SET at=?2, fired_at=NULL WHERE id=?1",
        params![id, next_at],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// 一次性提醒响过：记下 fired_at（行留着，变更面板还能撤销/审计）。
pub fn reminder_mark_fired(db: &Db, id: i64, now: i64) -> Result<(), String> {
    let conn = db.lock()?;
    conn.execute(
        "UPDATE reminders SET fired_at=?2 WHERE id=?1",
        params![id, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn reminder_delete(db: &Db, id: i64) -> Result<(), String> {
    let conn = db.lock()?;
    let n = conn
        .execute("DELETE FROM reminders WHERE id=?1", params![id])
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err(format!("没有 id={id} 的提醒"));
    }
    Ok(())
}

pub fn setting_get(db: &Db, key: &str) -> Result<Option<String>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare("SELECT value FROM settings WHERE key=?1")
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query(params![key]).map_err(|e| e.to_string())?;
    match rows.next().map_err(|e| e.to_string())? {
        Some(r) => Ok(Some(r.get(0).map_err(|e| e.to_string())?)),
        None => Ok(None),
    }
}

pub fn setting_set(db: &Db, key: &str, value: &str) -> Result<(), String> {
    let conn = db.lock()?;
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[allow(dead_code)]
pub fn exists(p: &Path) -> bool {
    p.exists()
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Todo {
    pub id: i64,
    pub title: String,
    /// 备注。待办视图里展开一行才看得到，首屏卡片不显示。
    pub note: Option<String>,
    pub done: bool,
    pub due_at: Option<i64>,
    pub remind_at: Option<i64>,
    /// 0 低 / 1 中 / 2 高（ARCHITECTURE §4 表定义）。
    pub priority: i64,
    pub pinned: bool,
    /// 重复规则（v0.52，v0.63 加 yearly）：None = 一次性；daily / weekdays / weekly / monthly / yearly。
    pub repeat_rule: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

fn row_to_todo(row: &rusqlite::Row<'_>) -> rusqlite::Result<Todo> {
    Ok(Todo {
        id: row.get(0)?,
        title: row.get(1)?,
        note: row.get(2)?,
        done: row.get::<_, Option<i64>>(3)?.is_some(),
        due_at: row.get(4)?,
        remind_at: row.get(5)?,
        priority: row.get(6)?,
        pinned: row.get::<_, i64>(7)? != 0,
        repeat_rule: row.get(10)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}

/// 列表统一用这一串列，免得改结构时漏改某个 SELECT 之后 index 错位。
const TODO_COLS: &str = "id, title, note, completed_at, due_at, remind_at, priority, pinned, created_at, updated_at, repeat_rule";
/// 联表时用这个：title / note 在 todos 与 todos_fts 里都有，不加前缀 SQLite 会判歧义。
const TODO_COLS_T: &str =
    "t.id, t.title, t.note, t.completed_at, t.due_at, t.remind_at, t.priority, t.pinned, t.created_at, t.updated_at, t.repeat_rule";

/// 未完成的在前，已完成的在后（按完成时间倒序），与「今天」卡片一致。
pub fn todo_list(db: &Db, limit: i64) -> Result<Vec<Todo>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {TODO_COLS} FROM todos
             ORDER BY (completed_at IS NOT NULL), completed_at DESC, pinned DESC,
                      (due_at IS NULL), due_at ASC, created_at ASC
             LIMIT ?1"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit], row_to_todo)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

/// 新建。截止/提醒/优先级都可选——首屏那个输入框只传标题。
pub fn todo_create(
    db: &Db,
    title: &str,
    due_at: Option<i64>,
    priority: Option<i64>,
) -> Result<Todo, String> {
    let conn = db.lock()?;
    let ts = now_ms();
    let pri = priority.unwrap_or(1).clamp(0, 2);
    conn.execute(
        "INSERT INTO todos (title, due_at, priority, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?4)",
        params![title, due_at, pri, ts],
    )
    .map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    todo_by_id(&conn, id)?.ok_or_else(|| "刚建的待办读不回来".to_string())
}

fn todo_by_id(conn: &Connection, id: i64) -> Result<Option<Todo>, String> {
    let mut stmt = conn
        .prepare(&format!("SELECT {TODO_COLS} FROM todos WHERE id=?1"))
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query(params![id]).map_err(|e| e.to_string())?;
    match rows.next().map_err(|e| e.to_string())? {
        Some(r) => Ok(Some(row_to_todo(r).map_err(|e| e.to_string())?)),
        None => Ok(None),
    }
}

pub fn todo_get(db: &Db, id: i64) -> Result<Option<Todo>, String> {
    let conn = db.lock()?;
    todo_by_id(&conn, id)
}

/// 改一条待办的任意字段。`None` 表示「这次不动它」。
///
/// 为什么用一堆 Option 而不是直接传整个结构：调用方经常只改一个字段
/// （拖动改截止、点星标置顶），传整个结构就要先把旧值读出来再写回去，
/// 中间那一瞬间的并发改动会被覆盖掉。
///
/// v0.52 起多了一个 `repeat_rule` 三态参数（见 [`todo_update_full`]）；这个旧签名转发过去，
/// 现有调用方一行不用改。
#[allow(clippy::too_many_arguments)]
pub fn todo_update(
    db: &Db,
    id: i64,
    title: Option<&str>,
    note: Option<&str>,
    due_at: Option<Option<i64>>,
    remind_at: Option<Option<i64>>,
    priority: Option<i64>,
    pinned: Option<bool>,
) -> Result<Todo, String> {
    todo_update_full(db, id, title, note, due_at, remind_at, priority, pinned, None)
}

/// 完整版：多一个重复规则三态 `repeat_rule`（外 None = 不动；Some(None) = 改成一次性；Some(Some) = 设规则）。
///
/// 规则只认 repeat::RULES 里的五种小写写法；不合法直接报错、整条更新不落库。
/// 规则或截止日变了 → 把序列锚 `repeat_due_origin` 重设为新的 due_at（monthly 靠它记住日号）；
/// 规则变更还会清掉 `done_spawned_todo_id`（旧规则生成的那条「下一次」不归新规则管）。
#[allow(clippy::too_many_arguments)]
pub fn todo_update_full(
    db: &Db,
    id: i64,
    title: Option<&str>,
    note: Option<&str>,
    due_at: Option<Option<i64>>,
    remind_at: Option<Option<i64>>,
    priority: Option<i64>,
    pinned: Option<bool>,
    repeat_rule: Option<Option<&str>>,
) -> Result<Todo, String> {
    let conn = db.lock()?;
    let cur = todo_by_id(&conn, id)?.ok_or_else(|| format!("没有 id={id} 的待办"))?;
    let cur_origin: Option<i64> = conn
        .query_row("SELECT repeat_due_origin FROM todos WHERE id=?1", params![id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    // 先留一份旧值：cur 的 title/note 后面会被 move 进新值里，比较「这次到底改没改」要用旧值。
    let prev_title = cur.title.clone();
    let prev_note = cur.note.clone();
    let title = match title {
        Some(t) if !t.trim().is_empty() => t.trim().to_string(),
        _ => cur.title,
    };
    let note = note.map(|s| s.to_string()).or(cur.note);
    let due = due_at.unwrap_or(cur.due_at);
    let remind = remind_at.unwrap_or(cur.remind_at);
    let pri = priority.unwrap_or(cur.priority).clamp(0, 2);
    let pin = pinned.unwrap_or(cur.pinned);
    // 规则三态：外 None = 不动；Some(None) = 清成一次性；Some(Some(raw)) = 校验并归一化。
    let rule: Option<String> = match repeat_rule {
        None => cur.repeat_rule.clone(),
        Some(None) => None,
        Some(Some(raw)) => match crate::repeat::normalize_repeat(raw)? {
            Some(r) => Some(r),
            // 传了空字符串 = 清掉重复。
            None => None,
        },
    };
    // 重复待办必须有截止日：没有截止日就无从「下一次」，与其静默不生成，不如直接拒绝。
    if rule.is_some() && due.is_none() {
        return Err("重复待办得先有截止日期".into());
    }
    let rule_changed = rule != cur.repeat_rule;
    let due_changed = due != cur.due_at;
    // 锚：规则刚设上/换过、或截止日改了 → 用新的 due_at；否则保留原来的锚（monthly 的日号不丢）。
    let origin: Option<i64> = if rule.is_none() {
        None
    } else if rule_changed || due_changed || cur_origin.is_none() {
        due
    } else {
        cur_origin
    };
    // 只有「这次把提醒时刻改成了另一个值」才重新武装：改标题、置顶、改截止、甚至把同一时刻再存一遍，
    // 都不该让已经响过的提醒再响一遍（撤销一条只改了标题的更新时也会把旧的 remind_at 写回来）。
    let rearm = matches!(remind_at, Some(v) if v != cur.remind_at);
    // 规则变了 → 之前那条「完成后生成的下一次」的归属作废（CASE 里按 rule_changed 清空）。
    let changed = title != prev_title
        || note != prev_note
        || due != cur.due_at
        || remind != cur.remind_at
        || pri != cur.priority
        || pin != cur.pinned
        || rule_changed;
    conn.execute(
        "UPDATE todos SET title=?2, note=?3, due_at=?4, remind_at=?5, priority=?6, pinned=?7, updated_at=?8,
                remind_fired_at = CASE WHEN ?9 THEN NULL ELSE remind_fired_at END,
                repeat_rule=?10, repeat_due_origin=?11,
                done_spawned_todo_id = CASE WHEN ?12 THEN NULL ELSE done_spawned_todo_id END
         WHERE id=?1",
        params![id, title, note, due, remind, pri, pin as i64, now_ms(), rearm as i64, rule, origin, rule_changed as i64],
    )
    .map_err(|e| e.to_string())?;
    // 这条待办若是某条重复待办「完成后自动生成的下一次」，而这次真的改了它（哪怕只是改标题）：
    // 它就成了用户亲手编辑过的条目，不再归原条目管辖——撤掉原条目的链接，撤销完成时就不会把它当草稿撤回。
    // 不靠「updated_at == created_at」判「没动过」来兜这个场景，是因为同一毫秒内的两次写入时间戳会相等。
    if changed {
        conn.execute("UPDATE todos SET done_spawned_todo_id=NULL WHERE done_spawned_todo_id=?1", params![id])
            .map_err(|e| e.to_string())?;
    }
    todo_by_id(&conn, id)?.ok_or_else(|| format!("改完之后找不到 id={id}"))
}

/// 到点了、还没响过、也还没做完的待办。上限 20 与固定日程提醒一致——每分钟一轮，积压再多也不会把后面的永远饿死。
pub fn todo_reminders_due(db: &Db, now: i64) -> Result<Vec<Todo>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {TODO_COLS} FROM todos
             WHERE completed_at IS NULL AND remind_at IS NOT NULL AND remind_at <= ?1
               AND (remind_fired_at IS NULL OR remind_fired_at != remind_at)
             ORDER BY remind_at ASC LIMIT 20"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![now], row_to_todo)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

/// 记下「remind_at 这个时刻已经提醒过了」。不动 updated_at：这不是用户改的。
pub fn todo_mark_reminded(db: &Db, id: i64, at: i64) -> Result<(), String> {
    let conn = db.lock()?;
    conn.execute(
        "UPDATE todos SET remind_fired_at=?2 WHERE id=?1",
        params![id, at],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// 彻底删掉（不是软删除）。待办不像笔记，删错了重打一遍就好。
pub fn todo_delete(db: &Db, id: i64) -> Result<(), String> {
    let conn = db.lock()?;
    let n = conn
        .execute("DELETE FROM todos WHERE id=?1", params![id])
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err(format!("没有 id={id} 的待办"));
    }
    Ok(())
}

/// 搜标题与备注。走 FTS5，失败让上层降级——和笔记一致。
pub fn todo_search(db: &Db, q: &str, limit: i64) -> Result<Vec<Todo>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {TODO_COLS_T} FROM todos t JOIN todos_fts f ON f.rowid = t.id
             WHERE todos_fts MATCH ?1
             ORDER BY (t.completed_at IS NOT NULL), rank LIMIT ?2"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![q, limit], row_to_todo)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

/// 勾选/取消的结果（v0.52）。`spawned` 是这次完成后按重复规则生成的下一条（没有就是 None），
/// `retracted` 是撤销完成时被一并撤回的「下一次」的 id（没撤回就是 None）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodoToggleOut {
    pub done: bool,
    pub spawned: Option<Todo>,
    pub retracted: Option<i64>,
}

/// 勾选/取消。传 None 时按当前状态取反——UI 只关心「点一下」。旧签名，行为同 [`todo_toggle_ex`]。
pub fn todo_toggle(db: &Db, id: i64, done: Option<bool>) -> Result<bool, String> {
    Ok(todo_toggle_ex(db, id, done)?.done)
}

/// 勾选/取消（v0.52 带重复）。
///
/// 完成一条设了重复规则的待办：
/// 1. 原条目记下 completed_at、updated_at（它自己保留在「已完成」里）；
/// 2. 同一个事务里插入下一条：标题 / 备注 / 优先级 / 置顶 / 规则 / 序列锚照抄，截止日按规则推进
///    （逾期完成会一路推到严格晚于现在的下一格，见 repeat::next_todo_due）；
///    提醒随下一次继承（v0.61）：子条的 remind_at 与下一次截止保持父条的同一份提前量（见 repeat::next_remind），
///    算出的提醒已不晚于完成时刻时这一期不带提醒；新子条的 remind_fired_at 为空，到点照常由调度线程提醒一次；
/// 3. 原条目记下 done_spawned_todo_id，供撤销完成时撤回。
///
/// 取消完成：如果它名下的「下一次」还在、没被改过（没被 todo_update_full 改过，链接还在；外加
/// updated_at == created_at 的兜底）、也没被勾完成，就把它删掉——否则撤销一次误点会永久多出一条重复。
/// 改过的不动（todo_update_full 在改动子条目时会主动清掉父条目的链接），只把父条目的链接清掉。
///
/// 重复规则没有截止日、或规则认不出时不生成下一次（前者在设置规则时就会被 todo_update_full 拒绝）。
pub fn todo_toggle_ex(db: &Db, id: i64, done: Option<bool>) -> Result<TodoToggleOut, String> {
    let conn = db.lock()?;
    let row: Option<(Option<i64>, Option<String>, Option<i64>, Option<i64>)> = conn
        .query_row(
            "SELECT completed_at, repeat_rule, repeat_due_origin, done_spawned_todo_id FROM todos WHERE id=?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .ok();
    let Some((completed_at, rule, origin, spawn_link)) = row else {
        return Err(format!("没有 id={id} 的待办"));
    };
    let cur_done = completed_at.is_some();
    let next = done.unwrap_or(!cur_done);
    if next == cur_done {
        // 幂等：已经是这个状态就什么都不写（重复点、连点两下都不该生成第二条）。
        return Ok(TodoToggleOut { done: next, spawned: None, retracted: None });
    }
    let ts = now_ms();
    if next {
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        tx.execute(
            "UPDATE todos SET completed_at=?2, updated_at=?3, done_spawned_todo_id=NULL WHERE id=?1",
            params![id, ts, ts],
        )
        .map_err(|e| e.to_string())?;
        let mut spawned_id: Option<i64> = None;
        if let (Some(rule), Some(origin_due)) = (rule.as_deref(), origin) {
            let cur = todo_by_id(&tx, id)?.ok_or_else(|| format!("没有 id={id} 的待办"))?;
            if let (Some(due), Some(next_due)) = (
                cur.due_at,
                cur.due_at.and_then(|d| {
                    crate::repeat::next_todo_due(d, rule, ts, crate::events::local_offset_ms(), origin_due, None)
                }),
            ) {
                let _ = due;
                // v0.61：提醒也跟着下一次走——与下一次截止保持父条的同一份提前量；算出来已经过去就这一期不带。
                let next_remind = crate::repeat::next_remind(due, cur.remind_at, next_due, ts);
                tx.execute(
                    "INSERT INTO todos (title, note, due_at, remind_at, priority, pinned, repeat_rule, repeat_due_origin, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
                    params![cur.title, cur.note, next_due, next_remind, cur.priority, cur.pinned as i64, rule, origin_due, ts],
                )
                .map_err(|e| e.to_string())?;
                spawned_id = Some(tx.last_insert_rowid());
                tx.execute(
                    "UPDATE todos SET done_spawned_todo_id=?2 WHERE id=?1",
                    params![id, spawned_id],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        let spawned = match spawned_id {
            Some(sid) => todo_by_id(&conn, sid)?,
            None => None,
        };
        Ok(TodoToggleOut { done: true, spawned, retracted: None })
    } else {
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        let mut retracted: Option<i64> = None;
        if let Some(sid) = spawn_link {
            let s = todo_by_id(&tx, sid)?;
            if let Some(s) = s {
                // 「没动过」的判据：创建后从未被更新（updated_at == created_at），也没被勾完成。
                let untouched = s.updated_at == s.created_at && !s.done;
                if untouched {
                    tx.execute("DELETE FROM todos WHERE id=?1", params![sid])
                        .map_err(|e| e.to_string())?;
                    retracted = Some(sid);
                }
            }
        }
        tx.execute(
            "UPDATE todos SET completed_at=NULL, updated_at=?2, done_spawned_todo_id=NULL WHERE id=?1",
            params![id, ts],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(TodoToggleOut { done: false, spawned: None, retracted })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem() -> Db {
        let conn = Connection::open_in_memory().expect("内存库");
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        migrate(&conn).expect("迁移");
        Db {
            conn: Mutex::new(conn),
            path: PathBuf::from(":memory:"),
            portable: false,
        }
    }

    #[test]
    fn migration_sets_user_version() {
        let db = mem();
        let v: i64 = db
            .lock()
            .unwrap()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, MIGRATIONS.len() as i64);
    }

    #[test]
    fn migration_is_idempotent() {
        // 重跑不该报错、也不该把 user_version 往回拨——升级路径的正确性靠这条。
        let db = mem();
        let conn = db.lock().unwrap();
        migrate(&conn).expect("二次迁移");
        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, MIGRATIONS.len() as i64);
    }

    #[test]
    fn m0014_backfills_checkpoints_for_legacy_change_rows() {
        // 模拟 v0.18 旧库：先迁到 M0013，写一行没有检查点的 change_log，再跑到 M0014。
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        for (i, sql) in MIGRATIONS.iter().take(13).enumerate() {
            let ver = (i + 1) as i64;
            conn.execute_batch(&format!("BEGIN;{sql}PRAGMA user_version={ver};COMMIT;"))
                .unwrap();
        }
        conn.execute(
            "INSERT INTO change_log (task_id, tool, op, path, added, removed, undoable, undo_token, created_at)
             VALUES (7, 'todo.create', 'create', 'todos# 买咖啡豆', 1, 0, 1, NULL, 1000)",
            [],
        )
        .unwrap();
        migrate(&conn).unwrap();
        let (cid, n, label, paths): (i64, i64, String, String) = conn
            .query_row(
                "SELECT cl.checkpoint_id, (SELECT COUNT(*) FROM agent_checkpoints),
                        cp.label, cp.paths_json
                 FROM change_log cl JOIN agent_checkpoints cp ON cp.id = cl.checkpoint_id",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert!(cid > 0, "旧行应回填 checkpoint_id");
        assert_eq!(n, 1, "只补一行检查点");
        assert_eq!(label, "todo.create create todos# 买咖啡豆");
        assert_eq!(paths, json_array_of("todos# 买咖啡豆"));
    }

    fn json_array_of(s: &str) -> String {
        format!("[{}]", serde_json::to_string(s).unwrap())
    }

    #[test]
    fn note_crud_roundtrip() {
        let db = mem();
        let n = note_create(&db, "周会记录", "① 首屏 ② 天气 ③ 快捷键").unwrap();
        assert_eq!(n.title, "周会记录");
        assert_eq!(note_list(&db, 10).unwrap().len(), 1);

        note_update(&db, n.id, "周会记录 · 改", "新正文").unwrap();
        let got = &note_list(&db, 10).unwrap()[0];
        assert_eq!(got.title, "周会记录 · 改");
        assert_eq!(got.content, "新正文");

        note_trash(&db, n.id).unwrap();
        assert!(note_list(&db, 10).unwrap().is_empty(), "软删除后不该出现在列表");
        // 软删除只写 deleted_at，行还在——撤销与「最近删除」都靠它。
        let alive: i64 = db
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM notes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(alive, 1);
    }

    #[test]
    fn note_update_missing_id_errors() {
        let db = mem();
        let e = note_update(&db, 999, "x", "y").unwrap_err();
        assert!(e.contains("999"), "错误里要带 id，否则用户不知道该找哪条：{e}");
    }

    #[test]
    fn fts_index_follows_crud() {
        // 触发器是手写的，最容易写错方向；这条断言保证「改完能搜到新词」。
        let db = mem();
        let n = note_create(&db, "alpha", "首屏要在三秒内看懂").unwrap();
        assert_eq!(note_search(&db, "\"alpha\"", 10).unwrap().len(), 1);
        note_update(&db, n.id, "beta", "复杂任务从这里发射").unwrap();
        assert_eq!(note_search(&db, "\"beta\"", 10).unwrap().len(), 1);
        assert!(note_search(&db, "\"alpha\"", 10).unwrap().is_empty(), "旧词应已从索引移除");
        note_trash(&db, n.id).unwrap();
        assert!(note_search(&db, "\"beta\"", 10).unwrap().is_empty(), "已删的笔记不该被搜到");
    }

    #[test]
    fn todo_crud_roundtrip() {
        let db = mem();
        let t = todo_create(&db, "买咖啡豆", None, None).unwrap();
        assert_eq!(t.title, "买咖啡豆");
        assert_eq!(t.priority, 1, "默认中优先级");
        assert!(!t.done);

        let t = todo_update(
            &db,
            t.id,
            Some("买咖啡豆 · 深烘"),
            None,
            Some(Some(1_700_000_000_000)),
            None,
            Some(2),
            Some(true),
        )
        .unwrap();
        assert_eq!(t.title, "买咖啡豆 · 深烘");
        assert_eq!(t.due_at, Some(1_700_000_000_000));
        assert_eq!(t.priority, 2);
        assert!(t.pinned);

        // 只传 None 的字段保持不变——部分更新的正确性靠这条。
        let t = todo_update(&db, t.id, None, None, None, None, None, None).unwrap();
        assert_eq!(t.title, "买咖啡豆 · 深烘");
        assert_eq!(t.priority, 2);

        assert!(todo_toggle(&db, t.id, Some(true)).unwrap());
        assert!(todo_get(&db, t.id).unwrap().unwrap().done);

        todo_delete(&db, t.id).unwrap();
        assert!(todo_get(&db, t.id).unwrap().is_none());
        assert!(todo_delete(&db, t.id).unwrap_err().contains("没有"));
    }

    #[test]
    fn todo_search_finds_after_create_and_update() {
        // M0002 才给 todos 补的触发器，这里守着它别在将来被改坏。
        let db = mem();
        let t = todo_create(&db, "alpha", None, None).unwrap();
        assert_eq!(todo_search(&db, "\"alpha\"", 10).unwrap().len(), 1);
        todo_update(&db, t.id, Some("beta"), None, None, None, None, None).unwrap();
        assert_eq!(todo_search(&db, "\"beta\"", 10).unwrap().len(), 1);
        assert!(todo_search(&db, "\"alpha\"", 10).unwrap().is_empty(), "旧词应已从索引移除");
    }

    #[test]
    fn todo_list_puts_open_before_done_and_due_first() {
        let db = mem();
        let a = todo_create(&db, "没有截止", None, None).unwrap();
        let b = todo_create(&db, "明天到期", Some(1_700_000_000_000), None).unwrap();
        let c = todo_create(&db, "已经做完", None, None).unwrap();
        todo_toggle(&db, c.id, Some(true)).unwrap();

        let got = todo_list(&db, 100).unwrap();
        let titles: Vec<_> = got.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, vec!["明天到期", "没有截止", "已经做完"]);
        // 已完成的按完成时间排在最后，不该混在未完成里。
        assert_eq!(got[0].id, b.id);
        assert_eq!(got[1].id, a.id);
    }

    #[test]
    fn todo_priority_is_clamped() {
        let db = mem();
        let t = todo_create(&db, "越界优先级", None, Some(9)).unwrap();
        assert_eq!(t.priority, 2, "超过 2 应该夹到 2，而不是原样存下去");
    }

    #[test]
    fn todo_reminder_fires_once_and_rearms() {
        let db = mem();
        let t = todo_create(&db, "吃药", None, None).unwrap();
        let at = 1_800_000_000_000;
        let t = todo_update(&db, t.id, None, None, None, Some(Some(at)), None, None).unwrap();
        assert_eq!(t.remind_at, Some(at));
        assert!(todo_reminders_due(&db, at - 1).unwrap().is_empty(), "没到点不该响");
        let due = todo_reminders_due(&db, at).unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].id, t.id);
        todo_mark_reminded(&db, t.id, at).unwrap();
        assert!(todo_reminders_due(&db, at + 60_000).unwrap().is_empty(), "同一时刻只响一次");
        // 改标题不该重新武装。
        let t = todo_update(&db, t.id, Some("吃药（饭后）"), None, None, None, None, None).unwrap();
        assert_eq!(t.remind_at, Some(at));
        assert!(todo_reminders_due(&db, at + 60_000).unwrap().is_empty(), "只改标题不该再响");
        // 改到新的时刻会重新武装，但新时刻没到之前不响。
        let later = at + 3_600_000;
        todo_update(&db, t.id, None, None, None, Some(Some(later)), None, None).unwrap();
        assert!(todo_reminders_due(&db, at + 60_000).unwrap().is_empty());
        assert_eq!(todo_reminders_due(&db, later).unwrap().len(), 1);
        // 清除提醒后再设回同一时刻也要重新武装（清除时已复位）。
        todo_update(&db, t.id, None, None, None, Some(None), None, None).unwrap();
        assert!(todo_reminders_due(&db, later).unwrap().is_empty(), "清掉提醒就不该响");
        todo_update(&db, t.id, None, None, None, Some(Some(at)), None, None).unwrap();
        assert_eq!(todo_reminders_due(&db, at).unwrap().len(), 1);
        // 做完了就不提醒。
        todo_toggle(&db, t.id, Some(true)).unwrap();
        assert!(todo_reminders_due(&db, at).unwrap().is_empty(), "做完了不该提醒");
        todo_toggle(&db, t.id, Some(false)).unwrap();
        assert_eq!(todo_reminders_due(&db, at).unwrap().len(), 1);
    }

    // ── v0.52 待办重复 ─────────────────────────────────────────────

    /// 测试钟：把「几天后的本地 10:00」折成时间戳（离现在足够远，按时完成时下一次就是 due 的下一格）。
    /// 不写死日期常量，否则跑到那天之后「逾期完成会跳到 now 之后」的语义会把测试本身弄红。
    fn future_due(days_ahead: i64) -> i64 {
        let off = crate::events::local_offset_ms();
        let today = (now_ms() + off).div_euclid(86_400_000);
        (today + days_ahead) * 86_400_000 + 10 * 3_600_000 - off
    }

    /// 本地日序号 → (年, 月, 日)。Howard Hinnant 的 civil_from_days，测试里独立写一份，不借生产代码。
    fn civil(day: i64) -> (i64, i64, i64) {
        let z = day + 719_468;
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

    /// (年, 月, 日) → 本地日序号。
    fn day_of(y: i64, m: i64, d: i64) -> i64 {
        let y = if m <= 2 { y - 1 } else { y };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    fn local_at(y: i64, m: i64, d: i64) -> i64 {
        let off = crate::events::local_offset_ms();
        day_of(y, m, d) * 86_400_000 + 10 * 3_600_000 - off
    }

    fn rep_err(fut: Result<impl std::fmt::Debug, String>) -> String {
        match fut {
            Ok(v) => panic!("本来该报错，却成功了：{v:?}"),
            Err(e) => e,
        }
    }

    #[test]
    fn m0020_adds_repeat_columns_to_legacy_db() {
        // 模拟 v0.51 旧库：只跑到 M0019，写一条旧待办，再迁到最新。
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        for (i, sql) in MIGRATIONS.iter().take(19).enumerate() {
            let ver = (i + 1) as i64;
            conn.execute_batch(&format!("BEGIN;{sql}PRAGMA user_version={ver};COMMIT;"))
                .unwrap();
        }
        conn.execute(
            "INSERT INTO todos (title, note, due_at, priority, pinned, created_at, updated_at) VALUES ('旧待办', NULL, 123, 1, 0, 1, 1)",
            [],
        )
        .unwrap();
        migrate(&conn).unwrap();
        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert!(v >= 20, "v0.52 的迁移号是 20，之后只会往上加（现在是 {v}）");
        let (rule, origin, link): (Option<String>, Option<i64>, Option<i64>) = conn
            .query_row("SELECT repeat_rule, repeat_due_origin, done_spawned_todo_id FROM todos WHERE id=1", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        assert_eq!((rule, origin, link), (None, None, None), "旧待办应当是一次性、没有锚、没有生成链接");
    }

    #[test]
    fn m0021_adds_event_remind_columns_to_legacy_db() {
        // 模拟 v0.63 旧库：只跑到 M0020，写一条旧日程与一条旧通知，再迁到最新。
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        for (i, sql) in MIGRATIONS.iter().take(20).enumerate() {
            let ver = (i + 1) as i64;
            conn.execute_batch(&format!("BEGIN;{sql}PRAGMA user_version={ver};COMMIT;"))
                .unwrap();
        }
        conn.execute(
            "INSERT INTO events (title, start_at, end_at, all_day, category, created_at, updated_at) VALUES ('旧日程', 1000, 2000, 0, 'work', 1, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO notifications (skill, title, body, ritual, held, why, read, created_at, day) VALUES (NULL, '旧通知', NULL, 0, 0, NULL, 0, 1, '2026-12-18')",
            [],
        )
        .unwrap();
        migrate(&conn).unwrap();
        let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, MIGRATIONS.len() as i64, "迁移号跟着 MIGRATIONS 走");
        let (ra, rf): (Option<i64>, Option<i64>) = conn
            .query_row("SELECT remind_at, remind_fired_at FROM events WHERE id=1", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!((ra, rf), (None, None), "旧日程没有提醒，迁移后两列都是空");
        let ev: Option<i64> = conn.query_row("SELECT event_id FROM notifications WHERE id=1", [], |r| r.get(0)).unwrap();
        assert_eq!(ev, None, "旧通知不属于任何日程");
    }

    #[test]
    fn repeat_rule_validates_clears_and_requires_due() {
        let db = mem();
        let rep_due = future_due(3);
        let t = todo_create(&db, "无截止", None, None).unwrap();
        let e = rep_err(todo_update_full(&db, t.id, None, None, None, None, None, None, Some(Some("daily"))));
        assert!(e.contains("截止"), "没有截止日不该能设重复：{e}");

        let e = rep_err(todo_update_full(&db, t.id, None, None, Some(Some(rep_due)), None, None, None, Some(Some("hourly"))));
        assert!(e.contains("认不出重复规则"), "非法规则要报错：{e}");
        assert_eq!(todo_get(&db, t.id).unwrap().unwrap().due_at, None, "校验失败时整条更新都不该落库");

        // 合法规则 + 截止日：设上；大小写/空白宽容。
        let got = todo_update_full(&db, t.id, None, None, Some(Some(rep_due)), None, None, None, Some(Some(" Daily "))).unwrap();
        assert_eq!(got.repeat_rule.as_deref(), Some("daily"));
        let origin: Option<i64> = db
            .lock()
            .unwrap()
            .query_row("SELECT repeat_due_origin FROM todos WHERE id=?1", params![t.id], |r| r.get(0))
            .unwrap();
        assert_eq!(origin, Some(rep_due), "设规则时锚就是当前截止");

        // 不传规则 → 保持；传空串 / None → 清掉，锚也清掉。
        let got = todo_update_full(&db, t.id, Some("改个标题"), None, None, None, None, None, None).unwrap();
        assert_eq!(got.repeat_rule.as_deref(), Some("daily"));
        let got = todo_update_full(&db, t.id, None, None, None, None, None, None, Some(Some("   "))).unwrap();
        assert_eq!(got.repeat_rule, None, "空串等于清空");
        let origin: Option<i64> = db
            .lock()
            .unwrap()
            .query_row("SELECT repeat_due_origin FROM todos WHERE id=?1", params![t.id], |r| r.get(0))
            .unwrap();
        assert_eq!(origin, None, "清规则时锚也清空");
        todo_update_full(&db, t.id, None, None, None, None, None, None, Some(Some("weekly"))).unwrap();
        let got = todo_update_full(&db, t.id, None, None, None, None, None, None, Some(None)).unwrap();
        assert_eq!(got.repeat_rule, None, "三态 None(内层) = 清成一次性");
    }

    #[test]
    fn repeating_todo_spawns_next_on_completion_and_keeps_fields() {
        let db = mem();
        let rep_due = future_due(3);
        let t = todo_create(&db, "站会", Some(rep_due), Some(2)).unwrap();
        todo_update(&db, t.id, None, Some("每天同步进度"), None, Some(Some(rep_due - 600_000)), Some(2), Some(true)).unwrap();
        let t = todo_update_full(&db, t.id, None, None, None, None, None, None, Some(Some("daily"))).unwrap();
        assert_eq!(t.repeat_rule.as_deref(), Some("daily"));

        let out = todo_toggle_ex(&db, t.id, Some(true)).unwrap();
        assert!(out.done);
        assert_eq!(out.retracted, None);
        let s = out.spawned.expect("完成后应当生成下一次");
        assert_ne!(s.id, t.id);
        assert_eq!(s.title, "站会");
        assert_eq!(s.note.as_deref(), Some("每天同步进度"));
        assert_eq!(s.priority, 2);
        assert!(s.pinned, "置顶继承");
        assert_eq!(s.repeat_rule.as_deref(), Some("daily"));
        // v0.61：提醒随下一次继承——父条提醒比截止早 10 分钟，下一次的提醒也比下一次截止早 10 分钟。
        assert_eq!(s.remind_at, Some(rep_due + 86_400_000 - 600_000), "提醒随下一次继承（保持同一份提前量）");
        assert!(!s.done);
        assert_eq!(s.created_at, s.updated_at);
        assert!(s.due_at.unwrap() > rep_due, "下一次应在原截止之后");
        // 每天：这里完成时刻早于截止（提前完成），下一次就是 due 的次日同一时刻。
        assert_eq!(s.due_at.unwrap(), rep_due + 86_400_000, "按时/提前完成 → due 的下一格");
        let origin: Option<i64> = db
            .lock()
            .unwrap()
            .query_row("SELECT repeat_due_origin FROM todos WHERE id=?1", params![s.id], |r| r.get(0))
            .unwrap();
        assert_eq!(origin, Some(rep_due), "生成的条目沿用原序列锚");

        // 幂等：已完成再点完成 → 不再生成第二条。
        let again = todo_toggle_ex(&db, t.id, Some(true)).unwrap();
        assert!(again.spawned.is_none(), "重复勾完成不该再生成");
        assert_eq!(todo_list(&db, 100).unwrap().len(), 2);

        // 清规则后完成不再生成。
        let plain = todo_create(&db, "一次性", Some(rep_due + 10_000_000), None).unwrap();
        todo_update_full(&db, plain.id, None, None, None, None, None, None, Some(Some("weekly"))).unwrap();
        todo_update_full(&db, plain.id, None, None, None, None, None, None, Some(None)).unwrap();
        let out = todo_toggle_ex(&db, plain.id, Some(true)).unwrap();
        assert!(out.spawned.is_none());
        assert_eq!(todo_list(&db, 100).unwrap().len(), 3);
    }

    #[test]
    fn repeating_todo_carries_reminder_and_new_child_rearms() {
        let db = mem();
        let rep_due = future_due(3); // 三天后的本地 10:00
        // 每天：提醒在截止前 30 分钟；完成后子条带同样提前量的提醒，且新子条没响过。
        let t = todo_create(&db, "站会提醒", Some(rep_due), None).unwrap();
        todo_update_full(&db, t.id, None, None, None, Some(Some(rep_due - 1_800_000)), None, None, Some(Some("daily"))).unwrap();
        // 父条这一期已经响过（remind_fired_at = 父条 remind_at），不应影响子条。
        todo_mark_reminded(&db, t.id, rep_due - 1_800_000).unwrap();
        let s = todo_toggle_ex(&db, t.id, Some(true)).unwrap().spawned.expect("应生成下一次");
        assert_eq!(s.due_at, Some(rep_due + 86_400_000));
        assert_eq!(s.remind_at, Some(rep_due + 86_400_000 - 1_800_000), "提醒与下一次截止保持 30 分钟提前量");
        let fired: Option<i64> = db
            .lock()
            .unwrap()
            .query_row("SELECT remind_fired_at FROM todos WHERE id=?1", params![s.id], |r| r.get(0))
            .unwrap();
        assert_eq!(fired, None, "新子条没响过，到点要能再响一次");
        // 子条到点进入待提醒队列；父条已完成不进来。
        let due_list = todo_reminders_due(&db, rep_due + 86_400_000).unwrap();
        assert_eq!(due_list.iter().map(|x| x.id).collect::<Vec<_>>(), vec![s.id]);
        assert!(todo_reminders_due(&db, rep_due + 86_400_000 - 1_800_001).unwrap().is_empty(), "没到点不提醒");
        todo_mark_reminded(&db, s.id, s.remind_at.unwrap()).unwrap();
        assert!(todo_reminders_due(&db, rep_due + 86_400_000).unwrap().is_empty(), "响过之后同一时刻不再提醒");
        // 取消父条完成：还没动过的子条（没改过、没完成）连提醒一起撤回；再完成重新生成，提醒一致。
        let undo = todo_toggle_ex(&db, t.id, Some(false)).unwrap();
        assert_eq!(undo.retracted, Some(s.id));
        assert!(todo_get(&db, s.id).unwrap().is_none());
        let again = todo_toggle_ex(&db, t.id, Some(true)).unwrap().spawned.unwrap();
        assert_eq!(again.remind_at, Some(rep_due + 86_400_000 - 1_800_000));
        // 孙条：从子条继承（子条的提醒 → 孙条的提醒仍提前 30 分钟）。
        let g = todo_toggle_ex(&db, again.id, Some(true)).unwrap().spawned.unwrap();
        assert_eq!(g.remind_at, Some(rep_due + 2 * 86_400_000 - 1_800_000));

        // 没有提醒 → 子条也没有。
        let plain = todo_create(&db, "没提醒", Some(rep_due), None).unwrap();
        todo_update_full(&db, plain.id, None, None, None, None, None, None, Some(Some("daily"))).unwrap();
        assert_eq!(todo_toggle_ex(&db, plain.id, Some(true)).unwrap().spawned.unwrap().remind_at, None);

        // 改了子条的提醒 → 照旧与父条脱钩（取消父条完成不再撤回它），新提醒保留。
        let c = &again;
        let new_rem = *c.remind_at.as_ref().unwrap() + 3_600_000;
        let edited = todo_update_full(&db, c.id, None, None, None, Some(Some(new_rem)), None, None, None).unwrap();
        assert_eq!(edited.remind_at, Some(new_rem));
        let undo2 = todo_toggle_ex(&db, t.id, Some(false)).unwrap();
        assert_eq!(undo2.retracted, None, "动过的下一次（含只改了提醒）保留");
        assert_eq!(todo_get(&db, c.id).unwrap().unwrap().remind_at, Some(new_rem));
    }

    #[test]
    fn repeat_reminder_follows_weekly_monthly_and_drops_when_already_past() {
        let db = mem();
        // 每周：周三 14:00 截止，提前一天晚上 20:00 提醒（提前 18 小时）。
        let off = crate::events::local_offset_ms();
        let today = (now_ms() + off).div_euclid(86_400_000);
        // 找一个至少 9 天后的未来周三。1970-01-01 是周四 → weekday_mon0 = (days + 3) mod 7。
        let mut wed = today + 9;
        while (wed + 3).rem_euclid(7) != 2 { wed += 1; }
        let due = wed * 86_400_000 + 14 * 3_600_000 - off;
        let remind = due - 18 * 3_600_000;
        let w = todo_create(&db, "周报", Some(due), None).unwrap();
        todo_update_full(&db, w.id, None, None, None, Some(Some(remind)), None, None, Some(Some("weekly"))).unwrap();
        let s = todo_toggle_ex(&db, w.id, Some(true)).unwrap().spawned.unwrap();
        assert_eq!(s.due_at, Some(due + 7 * 86_400_000));
        assert_eq!(s.remind_at, Some(remind + 7 * 86_400_000), "每周：提醒也顺延一周，在新截止的前一晚 20:00");
        // 工作日：周五 09:00 截止、08:30 提醒 → 下一次周一 09:00 的 08:30 提醒（提前量平移，不落在周末）。
        let mut fri = today + 2;
        while (fri + 3).rem_euclid(7) != 4 { fri += 1; }
        let fd = fri * 86_400_000 + 9 * 3_600_000 - off;
        let fr = fd - 1_800_000;
        let wd = todo_create(&db, "晨会", Some(fd), None).unwrap();
        todo_update_full(&db, wd.id, None, None, None, Some(Some(fr)), None, None, Some(Some("weekdays"))).unwrap();
        let s2 = todo_toggle_ex(&db, wd.id, Some(true)).unwrap().spawned.unwrap();
        assert_eq!(s2.due_at, Some(fd + 3 * 86_400_000), "周五 → 周一");
        assert_eq!(s2.remind_at, Some(fr + 3 * 86_400_000), "提醒跟着到周一早上 08:30");
        // 每月：找一个未来的 31 天月、下月不足 31 天（如 3 月 → 4 月）。
        let (mut y, mut m, _) = civil(today + 1);
        m += 1;
        if m > 12 { m = 1; y += 1; }
        arm_month(&db, y, m);
        /// 每月 31 号 10:00 截止、提前 14 小时（前一天 20:00 提醒）。
        fn arm_month(db: &Db, mut y: i64, mut m: i64) -> (i64, i64) {
            let dim = |yy: i64, mm: i64| -> i64 {
                match mm { 1 | 3 | 5 | 7 | 8 | 10 | 12 => 31, 4 | 6 | 9 | 11 => 30, _ => if (yy % 4 == 0 && yy % 100 != 0) || yy % 400 == 0 { 29 } else { 28 } }
            };
            loop {
                let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
                if dim(y, m) == 31 && dim(ny, nm) < 31 {
                    let d31 = local_at(y, m, 31);
                    let rem = d31 - 14 * 3_600_000;
                    let t = todo_create(db, "月末盘点", Some(d31), None).unwrap();
                    todo_update_full(db, t.id, None, None, None, Some(Some(rem)), None, None, Some(Some("monthly"))).unwrap();
                    let s = todo_toggle_ex(db, t.id, Some(true)).unwrap().spawned.unwrap();
                    let short = local_at(ny, nm, dim(ny, nm));
                    assert_eq!(s.due_at, Some(short), "小月取月末");
                    assert_eq!(s.remind_at, Some(short - 14 * 3_600_000), "提醒仍是新截止的前一天 20:00（夹到小月月末）");
                    return (y, m);
                }
                y = ny; m = nm;
            }
        }
        let _ = arm_month(&db, y, m);

        // 逾期完成、下一次截止就在眼前：提前量算出的提醒已经不晚于此刻 → 这一期不带提醒，别一生成就补响旧提醒。
        let now = now_ms();
        let off = crate::events::local_offset_ms();
        let today = (now + off).div_euclid(86_400_000);
        // 取本地的「今天 23:59:30」还早的话不好构造，改用：昨天 10:00 截止、昨天 09:00 提醒（提前 1 小时）的每天任务。
        // 若此刻已过今天 09:00，则今天 09:00 的提醒已经过去 → 不带；否则今天 09:00 的提醒还在将来 → 保留。
        let yd = (today - 1) * 86_400_000 + 10 * 3_600_000 - off;
        let yrem = yd - 3_600_000;
        let t = todo_create(&db, "吃药", Some(yd), None).unwrap();
        todo_update_full(&db, t.id, None, None, None, Some(Some(yrem)), None, None, Some(Some("daily"))).unwrap();
        let s = todo_toggle_ex(&db, t.id, Some(true)).unwrap().spawned.unwrap();
        let next_due = s.due_at.unwrap();
        // 重新排期后的下一期是「还没到的最早一个 10:00」：此刻在 10:00 前是今天，过了 10:00 就顺延到明天。
        let today_due = today * 86_400_000 + 10 * 3_600_000 - off;
        let want_due = if today_due > now { today_due } else { today_due + 86_400_000 };
        assert_eq!(next_due, want_due, "逾期每天 → 下一次是还没到的最近一个 10:00");
        let expect_rem = want_due - 3_600_000;
        if expect_rem > now {
            assert_eq!(s.remind_at, Some(expect_rem), "下一次截止前一小时的提醒还没到 → 保留提醒");
        } else {
            assert_eq!(s.remind_at, None, "下一次截止前一小时的提醒已过 → 这一期不带提醒");
        }
        // 提前量比离下一次截止的间隔还大：逾期 3 天的每天任务、提前 27 小时提醒 → 下一次（今天 10:00）的提醒落在昨天 07:00，已过去。
        let old_due = (today - 3) * 86_400_000 + 10 * 3_600_000 - off;
        let t2 = todo_create(&db, "交周报", Some(old_due), None).unwrap();
        todo_update_full(&db, t2.id, None, None, None, Some(Some(old_due - 27 * 3_600_000)), None, None, Some(Some("daily"))).unwrap();
        let s2 = todo_toggle_ex(&db, t2.id, Some(true)).unwrap().spawned.unwrap();
        let nd = s2.due_at.unwrap();
        assert!(nd > now, "下一次截止严格晚于现在");
        assert!(nd - 27 * 3_600_000 <= now, "提前 27 小时的提醒已过去");
        assert_eq!(s2.remind_at, None, "已过去的提醒不带进下一次");
        // remind_fired_at 为空：到点能响。
        let fired: Option<i64> = db.lock().unwrap().query_row("SELECT remind_fired_at FROM todos WHERE id=?1", params![s2.id], |r| r.get(0)).unwrap();
        assert_eq!(fired, None);
    }

    #[test]
    fn weekly_and_monthly_repeats_follow_their_calendars() {
        let db = mem();
        let rep_due = future_due(3);
        let w = todo_create(&db, "周报", Some(rep_due), None).unwrap();
        todo_update_full(&db, w.id, None, None, None, None, None, None, Some(Some("weekly"))).unwrap();
        let s = todo_toggle_ex(&db, w.id, Some(true)).unwrap().spawned.unwrap();
        assert_eq!(s.due_at.unwrap(), rep_due + 7 * 86_400_000, "每周 = 下一周同一天同一时刻");

        let d = todo_create(&db, "每天", Some(rep_due), None).unwrap();
        todo_update_full(&db, d.id, None, None, None, None, None, None, Some(Some("daily"))).unwrap();
        let s = todo_toggle_ex(&db, d.id, Some(true)).unwrap().spawned.unwrap();
        assert_eq!(s.due_at.unwrap(), rep_due + 86_400_000, "每天 = 次日同一时刻");
    }

    /// v0.63：每年规则走同一套 todo_toggle_ex —— 截止保留「月-日」与钟点，锚存在 repeat_due_origin；
    /// 2 月 29 日的锚在平年落 28 日、闰年回 29 日；撤销 / 改截止重设锚 / 提醒继承都与其它规则一致。
    #[test]
    fn yearly_repeat_keeps_month_day_and_feb29_anchor() {
        let db = mem();
        let origin = local_at(2096, 2, 29) + (8 * 60 + 30) * 60_000;
        let t = todo_create(&db, "妈妈生日", Some(origin), Some(2)).unwrap();
        let t = todo_update_full(&db, t.id, None, Some("提前买礼物"), None, Some(Some(origin - 10 * 3_600_000)), Some(2), Some(true), Some(Some("yearly"))).unwrap();
        assert_eq!(t.repeat_rule.as_deref(), Some("yearly"));
        let out = todo_toggle_ex(&db, t.id, Some(true)).unwrap();
        let c1 = out.spawned.expect("每年应生成下一次");
        assert_eq!(c1.due_at, Some(local_at(2097, 2, 28) + (8 * 60 + 30) * 60_000), "平年落到 2/28 同钟点");
        assert_eq!(c1.remind_at, Some(local_at(2097, 2, 27) + (22 * 60 + 30) * 60_000), "提前 10 小时 → 2/27 22:30 提醒");
        assert_eq!(c1.title, "妈妈生日");
        assert_eq!(c1.note.as_deref(), Some("提前买礼物"));
        assert_eq!(c1.priority, 2);
        assert!(c1.pinned);
        assert_eq!(c1.repeat_rule.as_deref(), Some("yearly"));
        let origin_in_db: Option<i64> = db.lock().unwrap().query_row("SELECT repeat_due_origin FROM todos WHERE id=?1", params![c1.id], |r| r.get(0)).unwrap();
        assert_eq!(origin_in_db, Some(origin), "锚不随夹取退化：origin 仍是 2096-02-29");
        // 撤销：没动过的下一次被撤回。
        let un = todo_toggle_ex(&db, t.id, Some(false)).unwrap();
        assert_eq!(un.retracted, Some(c1.id));
        assert!(todo_by_id(&db.lock().unwrap(), c1.id).unwrap().is_none());
        // 再完成 → 仍是 2097-02-28 08:30、提前 10 小时提醒。
        let again = todo_toggle_ex(&db, t.id, Some(true)).unwrap().spawned.unwrap();
        assert_eq!(again.due_at, Some(local_at(2097, 2, 28) + (8 * 60 + 30) * 60_000));
        assert_eq!(again.remind_at, Some(local_at(2097, 2, 27) + (22 * 60 + 30) * 60_000));
        // 闰年回到 29 日：直接测纯函数序列（下一个闰年是 2104：2097..2103 平年，2100 不是闰年）。
        let leap_next = crate::repeat::next_todo_due(local_at(2096, 2, 29) + (8 * 60 + 30) * 60_000, "yearly", local_at(2103, 3, 1), crate::events::local_offset_ms(), origin, None).unwrap();
        assert_eq!(leap_next, local_at(2104, 2, 29) + (8 * 60 + 30) * 60_000, "过了 2103 之后的下一格回到 2/29");
        // 改截止 = 重设锚：把子条截止改到 2098-07-04 09:00 → 锚跟着变成 7 月 4 日，提醒提前量仍 −10 小时。
        let moved = todo_update_full(&db, again.id, None, None, Some(Some(local_at(2098, 7, 4) + 9 * 3_600_000)), Some(Some(local_at(2098, 7, 3) + 23 * 3_600_000)), None, None, None).unwrap();
        let c3 = todo_toggle_ex(&db, moved.id, Some(true)).unwrap().spawned.unwrap();
        assert_eq!(c3.due_at, Some(local_at(2099, 7, 4) + 9 * 3_600_000), "新锚 7/4 → 下一年 7/4");
        assert_eq!(c3.remind_at, Some(local_at(2099, 7, 3) + 23 * 3_600_000), "提前 10 小时 → 前一天 23:00");
        // 普通日期：2099-12-31 23:59 每年 → 2100-12-31 23:59。
        let eve = todo_create(&db, "跨年夜", Some(local_at(2099, 12, 31) + (23 * 60 + 59) * 60_000), None).unwrap();
        todo_update_full(&db, eve.id, None, None, None, None, None, None, Some(Some("yearly"))).unwrap();
        let e1 = todo_toggle_ex(&db, eve.id, Some(true)).unwrap().spawned.unwrap();
        assert_eq!(e1.due_at, Some(local_at(2100, 12, 31) + (23 * 60 + 59) * 60_000));
    }

    #[test]
    fn monthly_repeat_after_short_month_remembers_anchor_day() {
        let db = mem();
        // 找一个未来的月：它有 31 号、下个月不足 31 天、再下个月又是 31 天（如 3 月 → 4 月 → 5 月）。
        let off = crate::events::local_offset_ms();
        let (mut y, mut m, _) = civil((now_ms() + off).div_euclid(86_400_000));
        m += 1;
        if m > 12 { m = 1; y += 1; }
        loop {
            let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
            let (ny2, nm2) = if nm == 12 { (ny + 1, 1) } else { (ny, nm + 1) };
            let dim = |yy: i64, mm: i64| -> i64 {
                match mm { 1 | 3 | 5 | 7 | 8 | 10 | 12 => 31, 4 | 6 | 9 | 11 => 30, _ => if (yy % 4 == 0 && yy % 100 != 0) || yy % 400 == 0 { 29 } else { 28 } }
            };
            if dim(y, m) == 31 && dim(ny, nm) < 31 && dim(ny2, nm2) == 31 {
                let d31 = local_at(y, m, 31);
                let short = local_at(ny, nm, dim(ny, nm));
                let back31 = local_at(ny2, nm2, 31);
                let t = todo_create(&db, "月底备份", Some(d31), None).unwrap();
                todo_update_full(&db, t.id, None, None, None, None, None, None, Some(Some("monthly"))).unwrap();
                let s = todo_toggle_ex(&db, t.id, Some(true)).unwrap().spawned.unwrap();
                assert_eq!(s.due_at, Some(short), "{y}-{m} 的 31 号 → 小月取月末、时刻不变");
                let s2 = todo_toggle_ex(&db, s.id, Some(true)).unwrap().spawned.unwrap();
                assert_eq!(s2.due_at, Some(back31), "小月之后回到 31 号：锚定日号不丢（{ny}-{nm} 月末 → {ny2}-{nm2}-31）");
                return;
            }
            y = ny; m = nm;
        }
    }

    #[test]
    fn unchecking_retracts_untouched_spawn_but_keeps_edited_one() {
        let db = mem();
        let rep_due = future_due(3);
        let t = todo_create(&db, "喝水", Some(rep_due), None).unwrap();
        todo_update_full(&db, t.id, None, None, None, None, None, None, Some(Some("daily"))).unwrap();
        let first = todo_toggle_ex(&db, t.id, Some(true)).unwrap().spawned.unwrap();

        // 误点勾选后立刻撤销：生成的那条没动过 → 撤回。
        let undo = todo_toggle_ex(&db, t.id, Some(false)).unwrap();
        assert!(!undo.done);
        assert_eq!(undo.retracted, Some(first.id), "没改过的下一次应被撤回");
        assert!(todo_get(&db, first.id).unwrap().is_none());
        assert_eq!(todo_list(&db, 100).unwrap().len(), 1);
        assert!(!todo_get(&db, t.id).unwrap().unwrap().done);

        // 再勾一次 → 再生成；这次改了它的标题 → 撤销完成时不该删掉用户改过的条目。
        let second = todo_toggle_ex(&db, t.id, Some(true)).unwrap().spawned.unwrap();
        todo_update(&db, second.id, Some("喝水 · 已经改过"), None, None, None, None, None).unwrap();
        let undo = todo_toggle_ex(&db, t.id, Some(false)).unwrap();
        assert_eq!(undo.retracted, None, "改过的条目保留");
        assert!(todo_get(&db, second.id).unwrap().is_some());
        assert_eq!(todo_list(&db, 100).unwrap().len(), 2);

        // 生成的那条被勾完成（已做过）也不撤回。
        let third = todo_toggle_ex(&db, t.id, Some(true)).unwrap().spawned.unwrap();
        todo_toggle_ex(&db, third.id, Some(true)).unwrap();
        let undo = todo_toggle_ex(&db, t.id, Some(false)).unwrap();
        assert_eq!(undo.retracted, None, "已完成的下一次不该撤回");
        assert!(todo_get(&db, third.id).unwrap().is_some());
    }

    #[test]
    fn toggle_missing_id_reports_and_done_none_toggles() {
        let db = mem();
        let rep_due = future_due(3);
        let e = rep_err(todo_toggle_ex(&db, 4242, None));
        assert!(e.contains("4242"), "错误里要带 id：{e}");
        let t = todo_create(&db, "无规则", Some(rep_due), None).unwrap();
        let out = todo_toggle_ex(&db, t.id, None).unwrap();
        assert!(out.done && out.spawned.is_none() && out.retracted.is_none());
        assert!(todo_toggle(&db, t.id, Some(true)).unwrap(), "旧签名保持返回 bool");
        let out = todo_toggle_ex(&db, t.id, None).unwrap();
        assert!(!out.done && out.retracted.is_none());
    }

    #[test]
    fn setting_upsert_and_read() {
        let db = mem();
        assert_eq!(setting_get(&db, "layout").unwrap(), None);
        setting_set(&db, "layout", "{\"version\":1}").unwrap();
        setting_set(&db, "layout", "{\"version\":2}").unwrap();
        assert_eq!(setting_get(&db, "layout").unwrap().as_deref(), Some("{\"version\":2}"));
    }

    #[test]
    fn opens_on_disk_with_wal() {
        let dir = std::env::temp_dir().join(format!("helm-test-{}", now_ms()));
        let db = open_at(&dir, true).expect("落盘打开");
        let mode: String = db
            .lock()
            .unwrap()
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode.to_lowercase(), "wal");
        assert!(db.path.exists());
        assert!(db.portable);
        note_create(&db, "落盘", "写一行").unwrap();
        drop(db);
        std::fs::remove_dir_all(&dir).ok();
    }


    #[test]
    fn note_search_like_matches_cjk_substrings_and_escapes_wildcards() {
        // v0.49：unicode61 把连续中文当一个整词，FTS 搜不到「站会」；列表搜索走子串匹配。
        let db = mem();
        let a = note_create(&db, "站会速记 2026-12-14", "同步：首屏 240ms，ease-out").unwrap();
        let b = note_create(&db, "设计稿", "站会时要看的 100% 完成稿").unwrap();
        note_create(&db, "别的标题", "无关内容").unwrap();
        crate::notes::note_pin(&db, a.id, true).unwrap();

        let ids = |q: &str| -> Vec<i64> { note_search_like(&db, q, 50).unwrap().into_iter().map(|n| n.id).collect() };
        assert_eq!(ids("站会"), vec![a.id, b.id], "标题与正文的子串都命中，置顶优先");
        assert_eq!(ids("速记"), vec![a.id]);
        assert_eq!(ids("EASE"), vec![a.id], "英文不区分大小写");
        assert_eq!(ids("站会 速记"), vec![a.id], "多个词要同时出现");
        assert!(ids("站会 不存在词").is_empty());
        assert!(ids("   ").is_empty(), "空查询不返回任何条目");
        assert_eq!(ids("100%"), vec![b.id], "百分号按字面搜，不能当通配符");
        assert_eq!(ids("要看的 100%"), vec![b.id]);
        assert!(ids("%").len() <= 1);
        assert!(note_search_like(&db, "站会", 1).unwrap().len() == 1, "limit 生效");
        note_trash(&db, a.id).unwrap();
        assert_eq!(ids("站会"), vec![b.id], "回收站里的不返回");
    }
}
