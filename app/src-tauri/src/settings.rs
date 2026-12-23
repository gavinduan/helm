//! 设置页的后端：开机启动、数据统计、导出。
//!
//! 偏好类开关（开机全屏 / 动效）都直接走 settings 表，不需要在这里加命令——
//! 表就是持久化层，多一层封装只会多一个要同步的地方。
//! 这里只放「必须碰系统或文件系统」的三件事。

use std::path::Path;

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::db::{self, Db};

#[derive(Serialize)]
pub struct DataStats {
    pub data_dir: String,
    pub db_path: String,
    pub db_bytes: u64,
    pub icons_bytes: u64,
    pub notes: i64,
    pub todos: i64,
    /// v0.55：长期记忆条数（memory 表全部行：核心 / 归档 / 候选 + 引导固定键）。
    /// 设置页「清空记忆」旁边显示的数字就是这个；与 memory_list 返回的条数一致。
    pub memory: i64,
    pub apps: i64,
    pub clips: i64,
    pub portable: bool,
}

fn dir_size(dir: &Path) -> u64 {
    let mut total = 0;
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_file() {
            total += entry.metadata().map(|m| m.len()).unwrap_or(0);
        } else if p.is_dir() {
            total += dir_size(&p);
        }
    }
    total
}

/// SQLite 在 WAL 模式下，刚写进去的东西全在 app.db-wal 里，主库文件可能一直是 4 KB。
/// 只报主库大小会让人觉得「我的数据呢」，所以把 -wal / -shm 一起算进占用。
fn db_footprint(path: &Path) -> u64 {
    let main = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let wal = std::fs::metadata(format!("{}-wal", path.display()))
        .map(|m| m.len())
        .unwrap_or(0);
    let shm = std::fs::metadata(format!("{}-shm", path.display()))
        .map(|m| m.len())
        .unwrap_or(0);
    main + wal + shm
}

fn count(conn: &rusqlite::Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0)
}

pub fn stats(db: &Db) -> Result<DataStats, String> {
    // 先收数字再放锁：下面要读三个文件的大小，占着写锁去 stat 没必要。
    let (notes, todos, memory, apps, clips) = {
        let conn = db.lock()?;
        (
            count(&conn, "SELECT COUNT(*) FROM notes WHERE deleted_at IS NULL"),
            count(&conn, "SELECT COUNT(*) FROM todos"),
            count(&conn, "SELECT COUNT(*) FROM memory"),
            count(&conn, "SELECT COUNT(*) FROM apps"),
            count(&conn, "SELECT COUNT(*) FROM clips"),
        )
    };
    let data_dir = db
        .path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    Ok(DataStats {
        data_dir: data_dir.display().to_string(),
        db_path: db.path.display().to_string(),
        db_bytes: db_footprint(&db.path),
        icons_bytes: dir_size(&data_dir.join("icons")),
        notes,
        todos,
        memory,
        apps,
        clips,
        portable: db.portable,
    })
}

/// 可读 JSON 导出（v0.56 起覆盖原型说的「全部数据」里适合人读的部分）：
/// 格式头 + 笔记（带文件夹完整路径与标签）/ 待办 / 日历 / 记忆 / 文件夹 / 标签 /
/// 速达 / 布局（解析后的对象）/ 设置（原始 key→value）。不做导入——
/// 完整搬家仍用整目录备份 zip。写完把这份导出的回执记到 `settings.export.last`，
/// 下次打开设置 → 数据仍能看到「上一次导出」。
pub const EXPORT_LAST_KEY: &str = "export.last";
pub const EXPORT_FORMAT: &str = "helm-export";
pub const EXPORT_FORMAT_VERSION: i64 = 1;

/// 一份导出里各类数据的条数（只数真正写进文件的行）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ExportCounts {
    pub notes: i64,
    pub todos: i64,
    pub events: i64,
    pub memory: i64,
    pub folders: i64,
    pub tags: i64,
    pub apps: i64,
    pub settings: i64,
}

/// 一次导出的回执：文件路径、导出时刻（毫秒）、字节数、各类条数。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExportInfo {
    pub path: String,
    pub at: i64,
    pub bytes: u64,
    pub counts: ExportCounts,
}

/// SQLite 值 → JSON 值。BLOB（本库当前没有）落成 null；REAL 保留小数。
fn sql_to_json(v: rusqlite::types::Value) -> serde_json::Value {
    use rusqlite::types::Value;
    use serde_json::Value as J;
    match v {
        Value::Null => J::Null,
        Value::Integer(i) => J::from(i),
        Value::Real(f) => serde_json::Number::from_f64(f).map(J::Number).unwrap_or(J::Null),
        Value::Text(s) => J::String(s),
        Value::Blob(_) => J::Null,
    }
}

/// 按列名把一组 SQL 行读成 JSON 对象数组（列的顺序保持 SELECT 的顺序；
/// serde_json::Map 默认按键排序输出，所以文件里的键是字典序，稳定可比）。
fn read_rows(
    conn: &rusqlite::Connection,
    sql: &str,
    cols: &[&str],
) -> Result<Vec<serde_json::Value>, String> {
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let mut m = serde_json::Map::new();
        for (i, c) in cols.iter().enumerate() {
            let v: rusqlite::types::Value = row.get(i).map_err(|e| e.to_string())?;
            m.insert((*c).to_string(), sql_to_json(v));
        }
        out.push(serde_json::Value::Object(m));
    }
    Ok(out)
}

/// id → 完整路径（`工作 › 项目A`）。父级缺失就停；最多向上 64 层防环。
fn folder_paths(folders: &[(i64, Option<i64>, String)]) -> std::collections::HashMap<i64, String> {
    use std::collections::HashMap;
    let by_id: HashMap<i64, &(i64, Option<i64>, String)> = folders.iter().map(|f| (f.0, f)).collect();
    let mut out = HashMap::new();
    for f in folders {
        let mut names = vec![f.2.clone()];
        let mut cur = f.1;
        let mut guard = 0;
        while let Some(pid) = cur {
            if guard > 64 {
                break;
            }
            let Some(p) = by_id.get(&pid) else { break };
            names.push(p.2.clone());
            cur = p.1;
            guard += 1;
        }
        names.reverse();
        out.insert(f.0, names.join(" › "));
    }
    out
}

/// 把全部适合人读的数据写成一份格式化 JSON，落在数据目录的 `exports/helm-<at>.json`。
/// 不含剪贴板（大段代码与图片路径）、图标、任务历史、日志与回收站；那些要完整带走请用整目录备份。
/// 返回导出回执（路径 / 时刻 / 字节数 / 各类条数），并把它写进 `settings.export.last`。
pub fn export(db: &Db) -> Result<ExportInfo, String> {
    let data_dir = db
        .path
        .parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| "取不到数据目录".to_string())?;
    let dir = data_dir.join("exports");
    std::fs::create_dir_all(&dir).map_err(|e| format!("建导出目录失败：{e}"))?;

    let at = db::now_ms();
    let conn = db.lock()?;

    // 文件夹先读出来：既原样导出，也拿来给每条速记算「folder」完整路径。
    let folders = read_rows(
        &conn,
        "SELECT id, name, parent_id, sort FROM folders ORDER BY sort, id",
        &["id", "name", "parent_id", "sort"],
    )?;
    let flat: Vec<(i64, Option<i64>, String)> = folders
        .iter()
        .filter_map(|f| {
            Some((
                f.get("id")?.as_i64()?,
                f.get("parent_id").and_then(|v| v.as_i64()),
                f.get("name")?.as_str()?.to_string(),
            ))
        })
        .collect();
    let paths = folder_paths(&flat);

    // 速记挂的标签：note_id → [{name, color}]（按标签名排序）。
    let mut tags_by_note: std::collections::HashMap<i64, Vec<serde_json::Value>> =
        std::collections::HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT nt.note_id, t.name, t.color FROM note_tags nt JOIN tags t ON t.id = nt.tag_id ORDER BY nt.note_id, t.name")
            .map_err(|e| e.to_string())?;
        let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
        while let Some(r) = rows.next().map_err(|e| e.to_string())? {
            let nid: i64 = r.get(0).map_err(|e| e.to_string())?;
            let name: String = r.get(1).map_err(|e| e.to_string())?;
            let color: Option<String> = r.get(2).map_err(|e| e.to_string())?;
            tags_by_note
                .entry(nid)
                .or_default()
                .push(serde_json::json!({ "name": name, "color": color }));
        }
    }

    let mut notes = read_rows(
        &conn,
        "SELECT id, title, content, pinned, folder_id, created_at, updated_at FROM notes WHERE deleted_at IS NULL ORDER BY updated_at DESC, id DESC",
        &["id", "title", "content", "pinned", "folder_id", "created_at", "updated_at"],
    )?;
    for n in notes.iter_mut() {
        let Some(obj) = n.as_object_mut() else { continue };
        let id = obj.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        let path = obj
            .get("folder_id")
            .and_then(|v| v.as_i64())
            .and_then(|fid| paths.get(&fid).cloned())
            .map(serde_json::Value::String)
            .unwrap_or(serde_json::Value::Null);
        obj.insert("folder".to_string(), path);
        obj.insert(
            "tags".to_string(),
            serde_json::Value::Array(tags_by_note.remove(&id).unwrap_or_default()),
        );
    }

    let todos = read_rows(
        &conn,
        // v0.58：带上 repeat_due_origin / done_spawned_todo_id，导入时才能把重复待办的锚与「下一次」链接原样接回。
        "SELECT id, title, note, due_at, remind_at, priority, completed_at, pinned, repeat_rule, repeat_due_origin, done_spawned_todo_id, created_at, updated_at FROM todos ORDER BY id",
        &["id", "title", "note", "due_at", "remind_at", "priority", "completed_at", "pinned", "repeat_rule", "repeat_due_origin", "done_spawned_todo_id", "created_at", "updated_at"],
    )?;
    let events = read_rows(
        &conn,
        // v0.64：带上 remind_at（日程提醒），旧导出没有这一列时导入按不提醒处理。
        "SELECT id, title, start_at, end_at, all_day, category, note, remind_at, created_at, updated_at FROM events ORDER BY start_at, id",
        &["id", "title", "start_at", "end_at", "all_day", "category", "note", "remind_at", "created_at", "updated_at"],
    )?;
    let memory = read_rows(
        &conn,
        "SELECT key, value, source, kind, layer, conf, pinned, hits, created_at, updated_at FROM memory ORDER BY layer, key",
        &["key", "value", "source", "kind", "layer", "conf", "pinned", "hits", "created_at", "updated_at"],
    )?;
    let tags = read_rows(
        &conn,
        "SELECT id, name, color FROM tags ORDER BY id",
        &["id", "name", "color"],
    )?;
    let apps = read_rows(
        &conn,
        "SELECT id, name, kind, target, args, icon_path, category, zone, launch_count, last_launched_at, alias, pinned, hidden, launch_args, launch_dir FROM apps ORDER BY launch_count DESC, id",
        &["id", "name", "kind", "target", "args", "icon_path", "category", "zone", "launch_count", "last_launched_at", "alias", "pinned", "hidden", "launch_args", "launch_dir"],
    )?;
    let settings_rows = read_rows(
        &conn,
        "SELECT key, value FROM settings ORDER BY key",
        &["key", "value"],
    )?;
    let mut settings_map = serde_json::Map::new();
    let mut layout = serde_json::Value::Null;
    for row in &settings_rows {
        let k = row.get("key").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let v = row.get("value").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if k == "layout" {
            layout = serde_json::from_str::<serde_json::Value>(&v)
                .unwrap_or_else(|_| serde_json::Value::String(v.clone()));
        }
        settings_map.insert(k, serde_json::Value::String(v));
    }
    let counts = ExportCounts {
        notes: notes.len() as i64,
        todos: todos.len() as i64,
        events: events.len() as i64,
        memory: memory.len() as i64,
        folders: folders.len() as i64,
        tags: tags.len() as i64,
        apps: apps.len() as i64,
        settings: settings_rows.len() as i64,
    };
    drop(conn);

    // 键按键名排序输出（serde_json 默认 Map），内容与上面的顺序无关；缩进两层，直接可读、可被 JSON.parse。
    let doc = serde_json::json!({
        "format": EXPORT_FORMAT,
        "format_version": EXPORT_FORMAT_VERSION,
        "version": env!("CARGO_PKG_VERSION"),
        "exported_at": at,
        "notes": notes,
        "todos": todos,
        "events": events,
        "memory": memory,
        "folders": folders,
        "tags": tags,
        "apps": apps,
        "layout": layout,
        "settings": serde_json::Value::Object(settings_map),
    });
    let mut out = serde_json::to_string_pretty(&doc).map_err(|e| format!("序列化导出失败：{e}"))?;
    out.push('\n');
    // 同一毫秒里连点两次：文件已存在就往后挪 1 毫秒，绝不覆盖上一份。
    let mut ts = at;
    let mut path = dir.join(format!("helm-{ts}.json"));
    while path.exists() {
        ts += 1;
        path = dir.join(format!("helm-{ts}.json"));
    }
    std::fs::write(&path, out.as_bytes()).map_err(|e| format!("写导出文件失败：{e}"))?;
    let info = ExportInfo {
        path: path.display().to_string(),
        at: ts,
        bytes: out.len() as u64,
        counts,
    };
    let stored = serde_json::to_string(&info).map_err(|e| format!("记录导出回执失败：{e}"))?;
    db::setting_set(db, EXPORT_LAST_KEY, &stored).map_err(|e| format!("记录导出回执失败：{e}"))?;
    Ok(info)
}

/// 上一次成功导出的回执（v0.56）：存在 `settings.export.last`；文件被外部删掉时返回 None，
/// 免得界面显示一个点开不存在的「上一次导出」。
pub fn last_export(db: &Db) -> Result<Option<ExportInfo>, String> {
    let Some(raw) = db::setting_get(db, EXPORT_LAST_KEY)? else {
        return Ok(None);
    };
    let Ok(info) = serde_json::from_str::<ExportInfo>(&raw) else {
        return Ok(None);
    };
    if !Path::new(&info.path).exists() {
        return Ok(None);
    }
    Ok(Some(info))
}

// ---------------- 开机启动 ----------------
// 直接写 HKCU\Software\Microsoft\Windows\CurrentVersion\Run。
// 不引 tauri-plugin-autostart：它多一个插件初始化，而我们只需要一个值的增删。
#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const RUN_NAME: &str = "Helm";

#[cfg(not(windows))]
fn exe_path() -> Result<String, String> {
    let p = std::env::current_exe().map_err(|e| format!("取 exe 路径失败：{e}"))?;
    Ok(p.display().to_string())
}

#[cfg(windows)]
fn exe_path() -> Result<String, String> {
    let p = std::env::current_exe().map_err(|e| format!("取 exe 路径失败：{e}"))?;
    Ok(p.display().to_string())
}

#[cfg(windows)]
pub fn autostart_enabled() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    match hkcu.open_subkey(RUN_KEY) {
        Ok(k) => k.get_value::<String, _>(RUN_NAME).is_ok(),
        Err(_) => false,
    }
}

#[cfg(windows)]
pub fn set_autostart(on: bool) -> Result<bool, String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(RUN_KEY)
        .map_err(|e| format!("打开注册表启动项失败：{e}"))?;
    if on {
        let exe = exe_path()?;
        key.set_value(RUN_NAME, &format!("\"{exe}\""))
            .map_err(|e| format!("写启动项失败：{e}"))?;
    } else {
        match key.delete_value(RUN_NAME) {
            Ok(()) => {}
            // 本来就没有：关掉一个没开的开关不是错误。
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("删启动项失败：{e}")),
        }
    }
    drop(key);
    Ok(autostart_enabled())
}

/// macOS / Linux 的开机启动：写用户自己的自启动条目，不碰系统级配置、不需要管理员权限。
/// - macOS：~/Library/LaunchAgents/app.helm.desktop.plist（launchd 登录时 RunAtLoad）。
/// - Linux：$XDG_CONFIG_HOME/autostart/helm.desktop（XDG Autostart 规范；GNOME/KDE/XFCE 都认）。
#[cfg(target_os = "macos")]
const MAC_LAUNCH_AGENT: &str = "app.helm.desktop.plist";
#[cfg(target_os = "linux")]
const LINUX_AUTOSTART_FILE: &str = "helm.desktop";

#[cfg(not(windows))]
fn autostart_file() -> Result<std::path::PathBuf, String> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var("HOME").map_err(|_| "取不到 HOME，没法定位自启动目录".to_string())?;
        Ok(std::path::PathBuf::from(home).join("Library").join("LaunchAgents").join(MAC_LAUNCH_AGENT))
    }
    #[cfg(target_os = "linux")]
    {
        let base = std::env::var("XDG_CONFIG_HOME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var("HOME").ok().map(|h| std::path::PathBuf::from(h).join(".config")))
            .ok_or_else(|| "取不到 HOME / XDG_CONFIG_HOME，没法定位自启动目录".to_string())?;
        Ok(base.join("autostart").join(LINUX_AUTOSTART_FILE))
    }
    #[cfg(all(not(windows), not(target_os = "macos"), not(target_os = "linux")))]
    {
        Err("开机启动目前只支持 Windows / macOS / Linux".into())
    }
}

#[cfg(not(windows))]
pub fn autostart_enabled() -> bool {
    autostart_file().map(|p| p.exists()).unwrap_or(false)
}

#[cfg(not(windows))]
pub fn set_autostart(on: bool) -> Result<bool, String> {
    let file = autostart_file()?;
    if !on {
        match std::fs::remove_file(&file) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("删启动项失败：{e}")),
        }
        return Ok(autostart_enabled());
    }
    let exe = exe_path()?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("建自启动目录失败：{e}"))?;
    }
    #[cfg(target_os = "macos")]
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n  <key>Label</key><string>app.helm.desktop</string>\n  <key>ProgramArguments</key>\n  <array><string>{}</string></array>\n  <key>RunAtLoad</key><true/>\n  <key>ProcessType</key><string>Interactive</string>\n</dict>\n</plist>\n",
        xml_escape(&exe)
    );
    #[cfg(target_os = "linux")]
    let body = format!(
        "[Desktop Entry]\nType=Application\nName=Helm\nComment=Helm 个人 PC 控制中心\nExec=\"{}\"\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        exe.replace('\\', "\\\\").replace('"', "\\\"")
    );
    #[cfg(all(not(windows), not(target_os = "macos"), not(target_os = "linux")))]
    let body = String::new();
    std::fs::write(&file, body).map_err(|e| format!("写启动项失败：{e}"))?;
    Ok(autostart_enabled())
}

#[cfg(not(windows))]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// 在资源管理器里打开某个路径（数据目录 / 导出的文件）。
pub fn reveal(path: &str) -> Result<(), String> {
    if !Path::new(path).exists() {
        return Err(format!("路径不存在：{path}"));
    }
    crate::apps::shell_open(path)
}

/// 设置页要的一张总表：哪些偏好在库里，值是多少。前端少几轮往返。
pub fn prefs(db: &Db) -> Result<Vec<(String, String)>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare("SELECT key, value FROM settings WHERE key LIKE 'pref.%' ORDER BY key")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

// ---------------- JSON 回写导入（v0.58） ----------------

/// 一次 JSON 导入覆盖了哪些表、各写回多少行（与 ExportCounts 同口径）。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ImportCounts {
    pub notes: i64,
    pub todos: i64,
    pub events: i64,
    pub memory: i64,
    pub folders: i64,
    pub tags: i64,
    pub apps: i64,
    pub settings: i64,
}

/// settings_import 的回执：从哪个文件、什么时候导的、来源版本、导入前的自动安全快照。
#[derive(Debug, Clone, Serialize)]
pub struct ImportResult {
    pub path: String,
    pub at: i64,
    pub source_version: String,
    pub exported_at: i64,
    pub safety: crate::backup::BackupItem,
    pub counts: ImportCounts,
}

type JsonMap = serde_json::Map<String, serde_json::Value>;

fn imp_obj<'a>(v: &'a serde_json::Value, what: &str, idx: usize) -> Result<&'a JsonMap, String> {
    v.as_object()
        .ok_or_else(|| format!("导出文件里第 {} 条{what}不是对象", idx + 1))
}

fn imp_arr<'a>(doc: &'a serde_json::Value, key: &str) -> Result<&'a Vec<serde_json::Value>, String> {
    doc.get(key)
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("导出文件缺少 {key} 数组（不是完整导出？）"))
}

fn imp_str(o: &JsonMap, key: &str, what: &str, idx: usize) -> Result<String, String> {
    o.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| format!("第 {} 条{what}缺少文字字段 {key}", idx + 1))
}

fn imp_opt_str(o: &JsonMap, key: &str) -> Option<String> {
    o.get(key).and_then(|v| v.as_str()).map(|s| s.to_string())
}

fn imp_i64(o: &JsonMap, key: &str, what: &str, idx: usize) -> Result<i64, String> {
    o.get(key)
        .and_then(|v| v.as_i64())
        .ok_or_else(|| format!("第 {} 条{what}的 {key} 不是整数", idx + 1))
}

fn imp_opt_i64(o: &JsonMap, key: &str, what: &str, idx: usize) -> Result<Option<i64>, String> {
    match o.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(v) => v
            .as_i64()
            .map(Some)
            .ok_or_else(|| format!("第 {} 条{what}的 {key} 不是整数", idx + 1)),
    }
}

/// 库里布尔列存成 0/1，导出成 JSON 整数；手写的布尔也认。
fn imp_flag(o: &JsonMap, key: &str) -> bool {
    match o.get(key) {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(v) => v.as_i64().map(|n| n != 0).unwrap_or(false),
        None => false,
    }
}

struct ImpFolder { id: i64, name: String, parent_id: Option<i64>, sort: i64 }
struct ImpTag { id: i64, name: String, color: Option<String> }
struct ImpNote { id: i64, title: String, content: String, pinned: bool, folder_id: Option<i64>, created_at: i64, updated_at: i64, tags: Vec<String> }
struct ImpTodo { id: i64, title: String, note: Option<String>, due_at: Option<i64>, remind_at: Option<i64>, priority: i64, completed_at: Option<i64>, pinned: bool, repeat_rule: Option<String>, repeat_due_origin: Option<i64>, done_spawned_todo_id: Option<i64>, created_at: i64, updated_at: i64 }
struct ImpEvent { id: i64, title: String, start_at: i64, end_at: i64, all_day: bool, category: String, note: Option<String>, remind_at: Option<i64>, created_at: i64, updated_at: i64 }
struct ImpMemory { key: String, value: String, source: String, kind: String, layer: String, conf: f64, pinned: bool, hits: i64, created_at: i64, updated_at: i64 }
struct ImpApp { id: i64, name: String, kind: String, target: String, args: Option<String>, icon_path: Option<String>, category: Option<String>, zone: Option<String>, launch_count: i64, last_launched_at: Option<i64>, alias: Option<String>, pinned: bool, hidden: bool, launch_args: Option<String>, launch_dir: Option<String> }

/// 从一份 `helm-export` v1 JSON 回写导入（v0.58）。
///
/// 语义是「整份替换」：速记（含文件夹 / 标签 / 关联）、待办（含重复锚点与下一次链接）、日历、
/// 记忆、速达、设置会先清空再按文件里的 id 写回；剪贴板、任务历史、通知、回收站与变更账本不动。
/// 事务前先自动打一份 kind=safety 的整目录备份，失败时原数据不动。
/// `json_text` 优先于 `path`（界面用文件选择器读成文字传进来）；返回导入回执。
pub fn import(db: &Db, path: Option<&str>, json_text: Option<&str>) -> Result<ImportResult, String> {
    use std::collections::{HashMap, HashSet};
    let (label, text) = if let Some(t) = json_text {
        (path.unwrap_or("导入的 JSON").to_string(), t.to_string())
    } else if let Some(p) = path {
        let raw = std::fs::read(p).map_err(|e| format!("读不了导出文件：{e}"))?;
        let s = String::from_utf8(raw).map_err(|_| "导出文件不是 UTF-8 文字".to_string())?;
        (p.to_string(), s)
    } else {
        return Err("没给要导入的文件路径或 JSON 内容".into());
    };
    let text = text.trim_start_matches('\u{feff}');
    let doc: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("不是合法的 JSON：{e}"))?;
    let obj = doc.as_object().ok_or_else(|| "导出文件的最外层不是一个对象".to_string())?;
    match obj.get("format").and_then(|v| v.as_str()) {
        Some(EXPORT_FORMAT) => {}
        Some(other) => return Err(format!("这不是 Helm 导出的文件（format 是「{other}」）")),
        None => return Err("这不是 Helm 导出的文件（缺少 format）".into()),
    }
    let fv = obj.get("format_version").and_then(|v| v.as_i64()).unwrap_or(0);
    if fv != EXPORT_FORMAT_VERSION {
        return Err(format!("不支持的导出格式版本 {fv}——这一版只认 {EXPORT_FORMAT_VERSION}"));
    }
    let now = db::now_ms();
    let exported_at = obj.get("exported_at").and_then(|v| v.as_i64()).unwrap_or(now);
    let source_version = obj.get("version").and_then(|v| v.as_str()).unwrap_or("未知").to_string();

    // ---- 解析 + 校验（都在事务之前，坏文件不会碰库，也不会先留一份没用的快照） ----
    let mut folder_ids: HashSet<i64> = HashSet::new();
    let mut folders: Vec<ImpFolder> = Vec::new();
    for (i, v) in imp_arr(&doc, "folders")?.iter().enumerate() {
        let o = imp_obj(v, "文件夹", i)?;
        let id = imp_i64(o, "id", "文件夹", i)?;
        if !folder_ids.insert(id) {
            return Err(format!("导出文件里文件夹 id={id} 重复"));
        }
        let name = imp_str(o, "name", "文件夹", i)?;
        if name.trim().is_empty() {
            return Err(format!("第 {} 个文件夹的名字是空的", i + 1));
        }
        folders.push(ImpFolder {
            id,
            name,
            parent_id: imp_opt_i64(o, "parent_id", "文件夹", i)?,
            sort: imp_opt_i64(o, "sort", "文件夹", i)?.unwrap_or(0),
        });
    }
    for f in &folders {
        if let Some(pid) = f.parent_id {
            if !folder_ids.contains(&pid) {
                return Err(format!("文件夹「{}」的父文件夹 id={pid} 不在导出文件里", f.name));
            }
        }
    }

    let mut tag_ids: HashSet<i64> = HashSet::new();
    let mut tag_names: HashMap<String, i64> = HashMap::new();
    let mut tags: Vec<ImpTag> = Vec::new();
    for (i, v) in imp_arr(&doc, "tags")?.iter().enumerate() {
        let o = imp_obj(v, "标签", i)?;
        let id = imp_i64(o, "id", "标签", i)?;
        if !tag_ids.insert(id) {
            return Err(format!("导出文件里标签 id={id} 重复"));
        }
        let name = imp_str(o, "name", "标签", i)?;
        if name.trim().is_empty() {
            return Err(format!("第 {} 个标签的名字是空的", i + 1));
        }
        if tag_names.contains_key(&name) {
            return Err(format!("导出文件里标签「{name}」重名"));
        }
        tag_names.insert(name.clone(), id);
        let color = imp_opt_str(o, "color").filter(|c| !c.is_empty());
        tags.push(ImpTag { id, name, color });
    }

    let mut note_ids: HashSet<i64> = HashSet::new();
    let mut notes: Vec<ImpNote> = Vec::new();
    for (i, v) in imp_arr(&doc, "notes")?.iter().enumerate() {
        let o = imp_obj(v, "速记", i)?;
        let id = imp_i64(o, "id", "速记", i)?;
        if !note_ids.insert(id) {
            return Err(format!("导出文件里速记 id={id} 重复"));
        }
        let title = imp_str(o, "title", "速记", i)?;
        let content = imp_str(o, "content", "速记", i)?;
        let folder_id = imp_opt_i64(o, "folder_id", "速记", i)?;
        if let Some(fid) = folder_id {
            if !folder_ids.contains(&fid) {
                return Err(format!("速记「{title}」的文件夹 id={fid} 不在导出文件里"));
            }
        }
        let mut nts: Vec<String> = Vec::new();
        match o.get("tags") {
            None | Some(serde_json::Value::Null) => {}
            Some(serde_json::Value::Array(list)) => {
                for (j, t) in list.iter().enumerate() {
                    let name = t
                        .as_str()
                        .or_else(|| t.get("name").and_then(|x| x.as_str()))
                        .ok_or_else(|| format!("速记「{title}」的第 {} 个标签缺少 name", j + 1))?;
                    if !tag_names.contains_key(name) {
                        return Err(format!("速记「{title}」贴了导出文件里没有的标签「{name}」"));
                    }
                    nts.push(name.to_string());
                }
            }
            Some(_) => return Err(format!("速记「{title}」的 tags 不是数组")),
        }
        notes.push(ImpNote {
            id,
            title,
            content,
            pinned: imp_flag(o, "pinned"),
            folder_id,
            created_at: imp_opt_i64(o, "created_at", "速记", i)?.unwrap_or(exported_at),
            updated_at: imp_opt_i64(o, "updated_at", "速记", i)?.unwrap_or(exported_at),
            tags: nts,
        });
    }

    let mut todo_ids: HashSet<i64> = HashSet::new();
    let mut todos: Vec<ImpTodo> = Vec::new();
    for (i, v) in imp_arr(&doc, "todos")?.iter().enumerate() {
        let o = imp_obj(v, "待办", i)?;
        let id = imp_i64(o, "id", "待办", i)?;
        if !todo_ids.insert(id) {
            return Err(format!("导出文件里待办 id={id} 重复"));
        }
        let title = imp_str(o, "title", "待办", i)?;
        let repeat_rule = match imp_opt_str(o, "repeat_rule") {
            Some(r) => crate::repeat::normalize_repeat(&r).map_err(|e| format!("第 {} 条待办：{e}", i + 1))?,
            None => None,
        };
        todos.push(ImpTodo {
            id,
            title,
            note: imp_opt_str(o, "note"),
            due_at: imp_opt_i64(o, "due_at", "待办", i)?,
            remind_at: imp_opt_i64(o, "remind_at", "待办", i)?,
            priority: imp_opt_i64(o, "priority", "待办", i)?.unwrap_or(1),
            completed_at: imp_opt_i64(o, "completed_at", "待办", i)?,
            pinned: imp_flag(o, "pinned"),
            repeat_rule,
            // 旧版导出（v0.56 / v0.57 之前不含这两列）没有就按 null 接回，仍能导入。
            repeat_due_origin: imp_opt_i64(o, "repeat_due_origin", "待办", i)?,
            done_spawned_todo_id: imp_opt_i64(o, "done_spawned_todo_id", "待办", i)?,
            created_at: imp_opt_i64(o, "created_at", "待办", i)?.unwrap_or(exported_at),
            updated_at: imp_opt_i64(o, "updated_at", "待办", i)?.unwrap_or(exported_at),
        });
    }

    let mut event_ids: HashSet<i64> = HashSet::new();
    let mut events: Vec<ImpEvent> = Vec::new();
    for (i, v) in imp_arr(&doc, "events")?.iter().enumerate() {
        let o = imp_obj(v, "日程", i)?;
        let id = imp_i64(o, "id", "日程", i)?;
        if !event_ids.insert(id) {
            return Err(format!("导出文件里日程 id={id} 重复"));
        }
        let title = imp_str(o, "title", "日程", i)?;
        let category = match imp_opt_str(o, "category").as_deref() {
            Some("personal") => "personal",
            Some("reminder") => "reminder",
            _ => "work",
        };
        events.push(ImpEvent {
            id,
            title,
            start_at: imp_i64(o, "start_at", "日程", i)?,
            end_at: imp_i64(o, "end_at", "日程", i)?,
            all_day: imp_flag(o, "all_day"),
            category: category.to_string(),
            note: imp_opt_str(o, "note"),
            remind_at: imp_opt_i64(o, "remind_at", "日程", i)?,
            created_at: imp_opt_i64(o, "created_at", "日程", i)?.unwrap_or(exported_at),
            updated_at: imp_opt_i64(o, "updated_at", "日程", i)?.unwrap_or(exported_at),
        });
    }

    let mut mem_keys: HashSet<String> = HashSet::new();
    let mut memories: Vec<ImpMemory> = Vec::new();
    for (i, v) in imp_arr(&doc, "memory")?.iter().enumerate() {
        let o = imp_obj(v, "记忆", i)?;
        let key = imp_str(o, "key", "记忆", i)?;
        if key.trim().is_empty() {
            return Err(format!("第 {} 条记忆的键是空的", i + 1));
        }
        if !mem_keys.insert(key.clone()) {
            return Err(format!("导出文件里记忆键「{key}」重复"));
        }
        let layer = imp_opt_str(o, "layer").unwrap_or_else(|| "core".to_string());
        if !["core", "archival", "cand"].contains(&layer.as_str()) {
            return Err(format!("记忆「{key}」的层级「{layer}」不认识（只认 core / archival / cand）"));
        }
        memories.push(ImpMemory {
            key,
            value: imp_str(o, "value", "记忆", i)?,
            source: imp_opt_str(o, "source").unwrap_or_else(|| "user".to_string()),
            kind: imp_opt_str(o, "kind").unwrap_or_else(|| "fact".to_string()),
            layer,
            conf: o.get("conf").and_then(|x| x.as_f64()).unwrap_or(1.0),
            pinned: imp_flag(o, "pinned"),
            hits: imp_opt_i64(o, "hits", "记忆", i)?.unwrap_or(0),
            created_at: imp_opt_i64(o, "created_at", "记忆", i)?.unwrap_or(exported_at),
            updated_at: imp_opt_i64(o, "updated_at", "记忆", i)?.unwrap_or(exported_at),
        });
    }

    let mut app_ids: HashSet<i64> = HashSet::new();
    let mut apps: Vec<ImpApp> = Vec::new();
    for (i, v) in imp_arr(&doc, "apps")?.iter().enumerate() {
        let o = imp_obj(v, "速达", i)?;
        let id = imp_i64(o, "id", "速达", i)?;
        if !app_ids.insert(id) {
            return Err(format!("导出文件里速达 id={id} 重复"));
        }
        apps.push(ImpApp {
            id,
            name: imp_str(o, "name", "速达", i)?,
            kind: imp_str(o, "kind", "速达", i)?,
            target: imp_str(o, "target", "速达", i)?,
            args: imp_opt_str(o, "args"),
            icon_path: imp_opt_str(o, "icon_path"),
            category: imp_opt_str(o, "category"),
            zone: imp_opt_str(o, "zone"),
            launch_count: imp_opt_i64(o, "launch_count", "速达", i)?.unwrap_or(0),
            last_launched_at: imp_opt_i64(o, "last_launched_at", "速达", i)?,
            // v0.97 自定义字段：旧版导出里没有，缺省 = 没自定义过。
            alias: imp_opt_str(o, "alias"),
            pinned: imp_flag(o, "pinned"),
            hidden: imp_flag(o, "hidden"),
            // v0.100 启动参数 / 工作目录：旧版导出里没有，缺省 = 没设过（按原样启动）。
            launch_args: imp_opt_str(o, "launch_args"),
            launch_dir: imp_opt_str(o, "launch_dir"),
        });
    }

    let set_obj = doc
        .get("settings")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "导出文件缺少 settings 对象".to_string())?;
    let mut settings_rows: Vec<(String, String)> = Vec::new();
    for (k, v) in set_obj {
        let s = v
            .as_str()
            .map(|s| s.to_string())
            .ok_or_else(|| format!("设置项 {k} 的值不是文字"))?;
        settings_rows.push((k.clone(), s));
    }
    // 手写的文件可能只给了顶层 layout 对象、没在 settings 里放字符串：补回 settings.layout。
    if !set_obj.contains_key("layout") {
        if let Some(l) = doc.get("layout") {
            if !l.is_null() {
                let s = match l.as_str() {
                    Some(s) => s.to_string(),
                    None => l.to_string(),
                };
                settings_rows.push(("layout".to_string(), s));
            }
        }
    }

    // ---- 导入前自动安全快照（整目录 zip；失败就不动数据） ----
    let safety = crate::backup::create_safety(db).map_err(|e| format!("导入前自动备份失败：{e}"))?;

    let conn = db.lock()?;
    let before_receipt: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key=?1",
            params![EXPORT_LAST_KEY],
            |r| r.get(0),
        )
        .ok();
    let tx = conn.unchecked_transaction().map_err(|e| format!("开始导入事务失败：{e}"))?;
    for sql in [
        "DELETE FROM note_tags",
        "DELETE FROM todo_tags",
        "DELETE FROM notes",
        "DELETE FROM todos",
        "DELETE FROM events",
        "DELETE FROM memory",
        "DELETE FROM folders",
        "DELETE FROM tags",
        "DELETE FROM apps",
        "DELETE FROM settings",
    ] {
        tx.execute(sql, []).map_err(|e| format!("清空旧数据失败（{sql}）：{e}"))?;
    }
    for (i, f) in folders.iter().enumerate() {
        tx.execute(
            "INSERT INTO folders(id,name,parent_id,sort) VALUES (?1,?2,?3,?4)",
            params![f.id, f.name, f.parent_id, f.sort],
        )
        .map_err(|e| format!("写回第 {} 个文件夹失败：{e}", i + 1))?;
    }
    for (i, t) in tags.iter().enumerate() {
        tx.execute(
            "INSERT INTO tags(id,name,color) VALUES (?1,?2,?3)",
            params![t.id, t.name, t.color],
        )
        .map_err(|e| format!("写回第 {} 个标签失败：{e}", i + 1))?;
    }
    for (i, n) in notes.iter().enumerate() {
        tx.execute(
            "INSERT INTO notes(id,title,content,folder_id,pinned,created_at,updated_at,deleted_at) VALUES (?1,?2,?3,?4,?5,?6,?7,NULL)",
            params![n.id, n.title, n.content, n.folder_id, n.pinned as i64, n.created_at, n.updated_at],
        )
        .map_err(|e| format!("写回第 {} 条速记失败：{e}", i + 1))?;
        for name in &n.tags {
            let tid = tag_names[name];
            tx.execute(
                "INSERT OR IGNORE INTO note_tags(note_id,tag_id) VALUES (?1,?2)",
                params![n.id, tid],
            )
            .map_err(|e| format!("写回速记「{}」的标签失败：{e}", n.title))?;
        }
    }
    for (i, t) in todos.iter().enumerate() {
        tx.execute(
            "INSERT INTO todos(id,title,note,due_at,remind_at,priority,completed_at,pinned,repeat_rule,repeat_due_origin,done_spawned_todo_id,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            params![t.id, t.title, t.note, t.due_at, t.remind_at, t.priority, t.completed_at, t.pinned as i64, t.repeat_rule, t.repeat_due_origin, t.done_spawned_todo_id, t.created_at, t.updated_at],
        )
        .map_err(|e| format!("写回第 {} 条待办失败：{e}", i + 1))?;
    }
    for (i, e) in events.iter().enumerate() {
        tx.execute(
            "INSERT INTO events(id,title,start_at,end_at,all_day,category,note,remind_at,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![e.id, e.title, e.start_at, e.end_at, e.all_day as i64, e.category, e.note, e.remind_at, e.created_at, e.updated_at],
        )
        .map_err(|e2| format!("写回第 {} 条日程失败：{e2}", i + 1))?;
    }
    for (i, m) in memories.iter().enumerate() {
        tx.execute(
            "INSERT INTO memory(key,value,source,kind,layer,conf,pinned,hits,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![m.key, m.value, m.source, m.kind, m.layer, m.conf, m.pinned as i64, m.hits, m.created_at, m.updated_at],
        )
        .map_err(|e| format!("写回第 {} 条记忆失败：{e}", i + 1))?;
    }
    for (i, a) in apps.iter().enumerate() {
        tx.execute(
            "INSERT INTO apps(id,name,kind,target,args,icon_path,category,zone,launch_count,last_launched_at,alias,pinned,hidden,launch_args,launch_dir) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
            params![a.id, a.name, a.kind, a.target, a.args, a.icon_path, a.category, a.zone, a.launch_count, a.last_launched_at, a.alias, a.pinned as i64, a.hidden as i64, a.launch_args, a.launch_dir],
        )
        .map_err(|e| format!("写回第 {} 条速达失败：{e}", i + 1))?;
    }
    let mut settings_written: i64 = 0;
    for (k, v) in &settings_rows {
        tx.execute(
            "INSERT OR REPLACE INTO settings(key,value) VALUES (?1,?2)",
            params![k, v],
        )
        .map_err(|e| format!("写回设置项 {k} 失败：{e}"))?;
        settings_written += 1;
    }
    // 导出时的 settings 快照里没有本次回执（它是写完文件后才记的）；本机「上一次导出」保留。
    if let Some(receipt) = before_receipt {
        tx.execute(
            "INSERT OR REPLACE INTO settings(key,value) VALUES (?1,?2)",
            params![EXPORT_LAST_KEY, receipt],
        )
        .map_err(|e| format!("保留导出回执失败：{e}"))?;
    }
    tx.commit().map_err(|e| format!("提交导入失败：{e}"))?;
    drop(conn);

    Ok(ImportResult {
        path: label,
        at: now,
        source_version,
        exported_at,
        safety,
        counts: ImportCounts {
            notes: notes.len() as i64,
            todos: todos.len() as i64,
            events: events.len() as i64,
            memory: memories.len() as i64,
            folders: folders.len() as i64,
            tags: tags.len() as i64,
            apps: apps.len() as i64,
            settings: settings_written,
        },
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    // sql_to_json 取代了旧的 json_value 手拼转义；转义正确性由 export_writes_full_readable_json 用 serde_json 解析回来验证。

    #[test]
    fn stats_counts_rows() {
        let dir = std::env::temp_dir().join(format!("helm-settings-{}", db::now_ms()));
        let db = db::open_at(&dir, false).unwrap();
        db::note_create(&db, "标题", "正文").unwrap();
        db::todo_create(&db, "一件事", None, None).unwrap();
        let s = stats(&db).unwrap();
        assert_eq!(s.notes, 1);
        assert_eq!(s.todos, 1);
        assert_eq!(s.memory, 0, "新库里还没有记忆");
        assert!(s.db_bytes > 0);

        // v0.55：记忆条数 = memory 表全部行（核心 + 归档 + 候选 + 引导固定键），清空后归零。
        crate::memory::put(&db, "deep_hours", "上午", "onboarding").unwrap();
        crate::memory::remember(&db, "写周报先列结论", "pref", "user", 1.0).unwrap();
        crate::memory::remember(&db, "周五别排硬活", "pref", "agent", 0.4).unwrap();
        assert_eq!(stats(&db).unwrap().memory, 3);
        assert_eq!(crate::memory::list(&db).unwrap().len(), 3, "与记忆面板看到的条数一致");
        assert_eq!(crate::memory::clear(&db).unwrap(), 3);
        let s = stats(&db).unwrap();
        assert_eq!(s.memory, 0);
        assert_eq!(s.notes, 1, "清空记忆不动速记");
        assert_eq!(s.todos, 1, "清空记忆不动待办");
        std::fs::remove_dir_all(&dir).ok();
    }

    fn export_dir_of(db: &Db) -> std::path::PathBuf {
        db.path.parent().unwrap().join("exports")
    }

    #[test]
    fn export_writes_full_readable_json() {
        use serde_json::Value as J;
        let dir = std::env::temp_dir().join(format!("helm-export-{}", db::now_ms()));
        let db = db::open_at(&dir, false).unwrap();
        // 文件夹树：工作 › 项目A；标签两个；速记一条挂子文件夹并贴两个标签，另一条软删。
        let root = crate::notes::folder_create(&db, "工作", None).unwrap();
        let child = crate::notes::folder_create(&db, "项目A", Some(root.id)).unwrap();
        let t_meet = crate::notes::tag_create(&db, "会议", Some("cyan")).unwrap();
        let t_dev = crate::notes::tag_create(&db, "开发", Some("violet")).unwrap();
        let n = db::note_create(&db, "导出我", "带 \"引号\" 与\n换行\\反斜杠").unwrap();
        crate::notes::note_move(&db, n.id, Some(child.id)).unwrap();
        crate::notes::note_tags_set(&db, n.id, &[t_dev.id, t_meet.id]).unwrap();
        let gone = db::note_create(&db, "回收站里的", "软删笔记不进导出").unwrap();
        db::note_trash(&db, gone.id).unwrap();
        // 待办（带备注、截止、每周重复）/ 日历 / 记忆 / 布局。
        let start = 1_797_520_000_000i64;
        let t = db::todo_create(&db, "交设计稿", Some(start), Some(2)).unwrap();
        db::todo_update_full(&db, t.id, None, Some("先给结论"), None, None, None, None, Some(Some("weekly"))).unwrap();
        crate::events::create(&db, "设计评审", start, start + 3_600_000, false, "work", Some("带资料")).unwrap();
        crate::memory::put(&db, "deep_hours", "上午", "onboarding").unwrap();
        crate::memory::remember(&db, "写周报先列结论", "pref", "user", 1.0).unwrap();
        let layout = "{\"version\":1,\"cards\":[\"clock\",\"today\"]}";
        db::setting_set(&db, "layout", layout).unwrap();
        let before_notes = db::note_list(&db, 100).unwrap().len();

        let info = export(&db).unwrap();
        assert_eq!(before_notes, 1);
        assert!(Path::new(&info.path).exists());
        assert_eq!(Path::new(&info.path).parent().unwrap(), export_dir_of(&db));
        let name = Path::new(&info.path).file_name().unwrap().to_string_lossy().to_string();
        assert_eq!(name, format!("helm-{}.json", info.at));
        let bytes = std::fs::read(&info.path).unwrap();
        assert_eq!(info.bytes as usize, bytes.len());
        let doc: J = serde_json::from_slice(&bytes).expect("导出必须是合法 JSON");

        // 格式头与版本。
        assert_eq!(doc["format"], EXPORT_FORMAT);
        assert_eq!(doc["format_version"], 1);
        assert_eq!(doc["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(doc["exported_at"], info.at);

        // 笔记：只有未删的，带 folder_id / 完整路径 / 按名排序的标签；引号换行原样往返。
        let notes = doc["notes"].as_array().unwrap();
        assert_eq!(notes.len(), 1);
        let n0 = &notes[0];
        assert_eq!(n0["title"], "导出我");
        assert_eq!(n0["content"], "带 \"引号\" 与\n换行\\反斜杠");
        assert_eq!(n0["folder_id"], child.id);
        assert_eq!(n0["folder"], "工作 › 项目A");
        // 按标签名的码点排序：会（U+4F1A）在 开（U+5F00）前面。
        assert_eq!(n0["tags"], serde_json::json!([{"color":"cyan","name":"会议"},{"color":"violet","name":"开发"}]));
        let raw = std::fs::read_to_string(&info.path).unwrap();
        assert!(raw.contains("\\\"引号\\\""), "引号必须被转义");
        assert!(!raw.contains("回收站里的"), "软删笔记不导出");

        // 待办 / 日历 / 记忆 / 文件夹 / 标签 / 布局 / 设置。
        let todos = doc["todos"].as_array().unwrap();
        assert_eq!(todos.len(), 1);
        assert_eq!(todos[0]["title"], "交设计稿");
        assert_eq!(todos[0]["note"], "先给结论");
        assert_eq!(todos[0]["priority"], 2);
        assert_eq!(todos[0]["repeat_rule"], "weekly");
        assert_eq!(todos[0]["due_at"], start);
        let events = doc["events"].as_array().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["title"], "设计评审");
        assert_eq!(events[0]["start_at"], start);
        assert_eq!(events[0]["note"], "带资料");
        let memory = doc["memory"].as_array().unwrap();
        assert_eq!(memory.len(), 2);
        assert!(memory.iter().any(|m| m["key"] == "deep_hours" && m["value"] == "上午" && m["layer"] == "core"));
        assert!(memory.iter().any(|m| m["value"] == "写周报先列结论" && m["kind"] == "pref"));
        assert_eq!(doc["folders"].as_array().unwrap().len(), 2);
        assert!(doc["folders"].as_array().unwrap().iter().any(|f| f["name"] == "项目A" && f["parent_id"] == root.id));
        let tags = doc["tags"].as_array().unwrap();
        assert_eq!(tags.len(), 2);
        assert!(tags.iter().any(|t| t["name"] == "开发" && t["color"] == "violet"));
        assert_eq!(doc["layout"], serde_json::json!({"version":1,"cards":["clock","today"]}), "布局解析成对象，不是一串字符串");
        assert_eq!(doc["settings"]["layout"], layout, "settings 里仍保留原始字符串");
        let set_len = doc["settings"].as_object().unwrap().len() as i64;
        // 文件里的 settings 快照是导出那一刻的（那时只有 layout）；回执 export.last 是导出完成后才写回的。
        assert_eq!(set_len, 1);
        assert_eq!(doc["settings"].as_object().unwrap().keys().collect::<Vec<_>>(), vec!["layout"]);
        // 不适合人读的大表不进这份导出（要走完整搬家请用整目录备份）。
        assert!(doc.get("clips").is_none());
        assert!(doc.get("trash").is_none());

        // 回执与 settings.export.last 一致。
        assert_eq!(
            info.counts,
            ExportCounts { notes: 1, todos: 1, events: 1, memory: 2, folders: 2, tags: 2, apps: 0, settings: set_len }
        );
        let stored = db::setting_get(&db, EXPORT_LAST_KEY).unwrap().unwrap();
        let parsed: ExportInfo = serde_json::from_str(&stored).unwrap();
        assert_eq!(parsed, info);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn export_keeps_each_copy_and_last_export_forgets_missing_files() {
        let dir = std::env::temp_dir().join(format!("helm-export-last-{}", db::now_ms()));
        let db = db::open_at(&dir, false).unwrap();
        assert_eq!(last_export(&db).unwrap(), None, "新库还没导出过");

        let first = export(&db).unwrap();
        assert_eq!(last_export(&db).unwrap(), Some(first.clone()));
        // 立刻再导一次：不能覆盖上一份。
        let second = export(&db).unwrap();
        assert_ne!(first.path, second.path);
        assert!(Path::new(&first.path).exists(), "第一份仍在");
        assert!(Path::new(&second.path).exists());
        assert!(second.at >= first.at);
        assert_eq!(last_export(&db).unwrap(), Some(second.clone()));

        // 文件被外部删掉：回执残留也不再冒充「上一次导出」。
        std::fs::remove_file(&second.path).unwrap();
        assert_eq!(last_export(&db).unwrap(), None);
        // 记录损坏也当没有，不报错。
        db::setting_set(&db, EXPORT_LAST_KEY, "not json").unwrap();
        assert_eq!(last_export(&db).unwrap(), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn export_empty_db_is_still_valid_and_folder_paths_survive_odd_shapes() {
        let dir = std::env::temp_dir().join(format!("helm-export-empty-{}", db::now_ms()));
        let db = db::open_at(&dir, false).unwrap();
        let info = export(&db).unwrap();
        let doc: serde_json::Value = serde_json::from_slice(&std::fs::read(&info.path).unwrap()).unwrap();
        for k in ["notes", "todos", "events", "memory", "folders", "tags", "apps"] {
            assert_eq!(doc[k].as_array().unwrap().len(), 0, "{k} 应为空数组");
        }
        assert_eq!(info.counts, ExportCounts { notes: 0, todos: 0, events: 0, memory: 0, folders: 0, tags: 0, apps: 0, settings: doc["settings"].as_object().unwrap().len() as i64 });
        // 坏掉的 layout 字符串不炸：原样留在 settings，顶层 layout 退回字符串。
        db::setting_set(&db, "layout", "{broken").unwrap();
        let info2 = export(&db).unwrap();
        let doc2: serde_json::Value = serde_json::from_slice(&std::fs::read(&info2.path).unwrap()).unwrap();
        assert_eq!(doc2["layout"], "{broken");

        // folder_paths：父级缺失只给自己；成环也能停下；深层正常拼完整路径。
        let paths = folder_paths(&[(1, Some(2), "A".into()), (2, Some(1), "B".into()), (3, Some(999), "孤儿".into())]);
        assert_eq!(paths.get(&3).unwrap(), "孤儿");
        assert!(paths.get(&1).unwrap().contains('A') && paths.get(&1).unwrap().contains('B'));
        let deep = folder_paths(&[(10, None, "L1".into()), (11, Some(10), "L2".into()), (12, Some(11), "L3".into())]);
        assert_eq!(deep.get(&12).unwrap(), "L1 › L2 › L3");
        std::fs::remove_dir_all(&dir).ok();
    }

    fn imp_dir(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("helm-import-{tag}-{}", db::now_ms()))
    }

    /// 往库里摆一份「有结构」的数据：文件夹树 / 标签关联 / 置顶与软删速记 / 重复待办与其下一次 / 日程 / 记忆分层 / 速达 / 设置 / 剪贴板（不该被动）。
    fn seed_rich(db: &Db) {
        let root = crate::notes::folder_create(db, "工作", None).unwrap();
        let child = crate::notes::folder_create(db, "项目A", Some(root.id)).unwrap();
        let t_meet = crate::notes::tag_create(db, "会议", Some("cyan")).unwrap();
        let t_dev = crate::notes::tag_create(db, "开发", Some("violet")).unwrap();
        let n1 = db::note_create(db, "导出我", "带 \"引号\" 与\n换行\\反斜杠 \u{1F600}").unwrap();
        crate::notes::note_move(db, n1.id, Some(child.id)).unwrap();
        crate::notes::note_tags_set(db, n1.id, &[t_dev.id, t_meet.id]).unwrap();
        let n2 = db::note_create(db, "置顶的", "第二条").unwrap();
        crate::notes::note_pin(db, n2.id, true).unwrap();
        let gone = db::note_create(db, "回收站里的", "软删不进导出").unwrap();
        db::note_trash(db, gone.id).unwrap();
        let start = 1_797_520_000_000i64;
        let t = db::todo_create(db, "交设计稿", Some(start), Some(2)).unwrap();
        db::todo_update_full(db, t.id, None, Some("先给结论"), None, None, None, None, Some(Some("weekly"))).unwrap();
        let done = db::todo_toggle_ex(db, t.id, Some(true)).unwrap();
        assert!(done.spawned.is_some());
        let t2 = db::todo_create(db, "吃药", Some(start + 86_400_000), None).unwrap();
        db::todo_update_full(db, t2.id, None, None, None, None, None, None, Some(Some("daily"))).unwrap();
        // v0.64：第一条带提前 15 分钟的提醒，第二条不带。
        crate::events::create_with_remind(db, "设计评审", start, start + 3_600_000, false, "work", Some("带资料"), Some(start - 900_000)).unwrap();
        crate::events::create_with_remind(db, "版本冻结", start + 86_400_000, start + 2 * 86_400_000, true, "reminder", None, None).unwrap();
        crate::memory::put(db, "deep_hours", "上午", "onboarding").unwrap();
        crate::memory::put_item(db, "fact:abc123", "归档里的一条", "推断", "fact", "archival", 0.88, false).unwrap();
        crate::memory::put_item(db, "pref:pin1", "置顶的偏好", "你改的", "pref", "core", 1.0, true).unwrap();
        let conn = db.lock().unwrap();
        conn.execute("INSERT INTO apps(name,kind,target,args,icon_path,category,zone,launch_count,last_launched_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)", params!["记事本", "exe", "C:\\Windows\\notepad.exe", "", "a.png", "工具", "", 7i64, 1_797_520_000_000i64]).unwrap();
        conn.execute("INSERT INTO apps(name,kind,target,args,icon_path,category,zone,launch_count,last_launched_at) VALUES (?1,?2,?3,NULL,NULL,NULL,NULL,?4,NULL)", params!["终端", "exe", "cmd.exe", 3i64]).unwrap();
        // v0.97：导出 / 导入要带上速达自定义（别名、置顶、隐藏）；旧导出没这三列时回默认。
        conn.execute("UPDATE apps SET alias=?1, pinned=1, hidden=1 WHERE name=?2", params!["记事本（改）", "记事本"]).unwrap();
        // v0.100：启动参数与工作目录也随导出 / 导入回来（终端那条带参数与工作目录）。
        conn.execute("UPDATE apps SET launch_args=?1, launch_dir=?2 WHERE name=?3", params!["/k chcp 65001 -- \"带空格 的参数\"", "C:\\Windows", "终端"]).unwrap();
        conn.execute("INSERT INTO clips(kind,content,image_path,hash,created_at,pinned) VALUES ('text','剪贴板正文',NULL,'hash-a',123,0)", []).unwrap();
        drop(conn);
        db::setting_set(db, "layout", "{\"version\":1,\"cards\":[\"clock\",\"today\"]}").unwrap();
        db::setting_set(db, "pref.zoom", "125").unwrap();
        db::setting_set(db, "weather.place.v1", "上海").unwrap();
    }

    #[test]
    fn import_replaces_exported_tables_roundtrips_repeat_links_and_keeps_others() {
        use serde_json::Value as J;
        let dir_a = imp_dir("a");
        let dir_b = imp_dir("b");
        let a = db::open_at(&dir_a, false).unwrap();
        let b = db::open_at(&dir_b, false).unwrap();
        seed_rich(&a);
        let info = export(&a).unwrap();
        let src: J = serde_json::from_slice(&std::fs::read(&info.path).unwrap()).unwrap();
        let done_id = src["todos"].as_array().unwrap().iter().find(|t| t["title"] == "交设计稿").unwrap()["id"].as_i64().unwrap();
        assert!(src["todos"].as_array().unwrap().iter().any(|t| t["repeat_due_origin"].as_i64() == Some(1_797_520_000_000)));
        assert!(src["todos"].as_array().unwrap().iter().any(|t| t["done_spawned_todo_id"].is_i64()), "导出必须带上「下一次」链接");

        // B：先有一份自己的数据（会被替换）与回执、剪贴板（不该动）。
        seed_rich(&b);
        let junk_folder = crate::notes::folder_create(&b, "将被替换的文件夹", None).unwrap();
        let junk_note = db::note_create(&b, "旧的 B 速记", "导入后不该还在").unwrap();
        crate::notes::note_move(&b, junk_note.id, Some(junk_folder.id)).unwrap();
        let junk_tag = crate::notes::tag_create(&b, "旧标签", Some("red")).unwrap();
        crate::notes::note_tags_set(&b, junk_note.id, &[junk_tag.id]).unwrap();
        db::todo_create(&b, "旧的 B 待办", None, None).unwrap();
        crate::events::create(&b, "旧的 B 日程", 1_700_000_000_000, 1_700_000_100_000, false, "personal", None).unwrap();
        crate::memory::put(&b, "project", "旧的 B 项目", "onboarding").unwrap();
        db::setting_set(&b, "pref.zoom", "90").unwrap();
        db::setting_set(&b, "old.b.key", "v").unwrap();
        // 记下 B 导入前自己的导出回执（export() 写完文件才把回执写库，再读一次才是最终的）。
        let _b_receipt = export(&b).unwrap();
        let receipt_before = db::setting_get(&b, EXPORT_LAST_KEY).unwrap();
        assert!(receipt_before.as_deref().unwrap().contains("helm-"));
        let backups_before = crate::backup::list(&b).items.len();

        let res = import(&b, Some(&info.path), None).unwrap();
        assert_eq!(res.path, info.path);
        assert_eq!(res.source_version, env!("CARGO_PKG_VERSION"));
        assert_eq!(res.exported_at, info.at);
        assert_eq!(res.counts.notes, info.counts.notes);
        assert_eq!(res.counts.todos, info.counts.todos);
        assert_eq!(res.counts.events, info.counts.events);
        assert_eq!(res.counts.memory, info.counts.memory);
        assert_eq!(res.counts.folders, info.counts.folders);
        assert_eq!(res.counts.tags, info.counts.tags);
        assert_eq!(res.counts.apps, info.counts.apps);
        assert_eq!(res.counts.settings, info.counts.settings);
        assert!(Path::new(&res.safety.path).exists(), "导入前应自动留一份整目录安全快照");
        assert_eq!(res.safety.kind, "safety");
        let listed = crate::backup::list(&b);
        assert_eq!(listed.items.len(), backups_before + 1);
        assert!(listed.items.iter().any(|it| it.name == res.safety.name && it.kind == "safety" && it.valid));

        // 导出一份 B 现在的数据，与 A 的导出一表一表对照。
        let after = export(&b).unwrap();
        let got: J = serde_json::from_slice(&std::fs::read(&after.path).unwrap()).unwrap();
        for key in ["notes", "todos", "events", "memory", "folders", "tags", "apps", "layout"] {
            assert_eq!(got[key], src[key], "{key} 应原样回来");
        }
        // settings：A 的那份全回来，B 的旧键没了；B 自己的导出回执保留。
        let gs = got["settings"].as_object().unwrap();
        for (k, v) in src["settings"].as_object().unwrap() {
            assert_eq!(&got["settings"][k], v, "设置项 {k}");
        }
        assert!(gs.get("old.b.key").is_none(), "B 的旧设置被整份替换");
        assert_eq!(gs.get("pref.zoom").unwrap(), "125");
        // 导入不动本机的「上一次导出」回执（上面那次 export 才把它更新成新回执）。
        let kept: ExportInfo = serde_json::from_str(&db::setting_get(&b, EXPORT_LAST_KEY).unwrap().unwrap()).unwrap();
        assert_eq!(kept, after, "导入后 export.last 应是本次导出写的回执");
        assert_ne!(kept, receipt_before.clone().map(|s| serde_json::from_str::<ExportInfo>(&s).unwrap()).unwrap());
        assert!(src["settings"].as_object().unwrap().get(EXPORT_LAST_KEY).is_none());

        // 旧数据彻底走了；软删的那个仍在回收站里（不在导出、也不该复活到列表）。
        let notes = crate::notes::page(&b, &crate::notes::NoteFilter::default(), 100, 0).unwrap();
        assert_eq!(notes.total, info.counts.notes);
        assert!(notes.items.iter().all(|n| n.title != "旧的 B 速记"));
        let n1 = notes.items.iter().find(|n| n.title == "导出我").unwrap();
        assert_eq!(n1.content, "带 \"引号\" 与\n换行\\反斜杠 \u{1F600}");
        assert!(n1.pinned == false);
        let mut names: Vec<&str> = n1.tags.iter().map(|t| t.name.as_str()).collect();
        names.sort();
        assert_eq!(names, vec!["会议", "开发"]);
        assert_eq!(n1.tags.iter().find(|t| t.name == "会议").unwrap().color.as_deref(), Some("cyan"));
        let pinned = notes.items.iter().find(|n| n.title == "置顶的").unwrap();
        assert!(pinned.pinned);
        // 文件夹树与计数：工作 › 项目A，A 里有一条。
        let fs = crate::notes::folder_list(&b).unwrap();
        let work = fs.iter().find(|f| f.name == "工作").unwrap();
        let pa = fs.iter().find(|f| f.name == "项目A").unwrap();
        assert_eq!(pa.parent_id, Some(work.id));
        assert_eq!(pa.count, 1);
        assert_eq!(work.count, 0);
        assert!(fs.iter().all(|f| f.name != "将被替换的文件夹"));
        // 全文搜索对写回的速记有效（FTS 触发器），旧词搜不到。
        assert!(crate::notes::page(&b, &crate::notes::NoteFilter { q: Some("引号".into()), ..Default::default() }, 50, 0).unwrap().total == 1);
        assert!(crate::notes::page(&b, &crate::notes::NoteFilter { q: Some("旧的".into()), ..Default::default() }, 50, 0).unwrap().total == 0);
        // 事件与重复锚点。
        let evs = crate::events::list(&b, 0, i64::MAX).unwrap();
        assert_eq!(evs.len(), 2);
        assert!(evs.iter().any(|e| e.title == "版本冻结" && e.all_day && e.category == "reminder" && e.remind_at.is_none()));
        // v0.64：提醒随导出 / 导入原样回来（设计评审提前 15 分钟），且是「未响过」的。
        let rz = evs.iter().find(|e| e.title == "设计评审").unwrap();
        assert_eq!(rz.remind_at, Some(1_797_520_000_000i64 - 900_000), "日程提醒应随导入回来");
        {
            let conn = b.lock().unwrap();
            let fired: Option<i64> = conn.query_row("SELECT remind_fired_at FROM events WHERE id=?1", params![rz.id], |r| r.get(0)).unwrap();
            assert!(fired.is_none(), "导入后的提醒从「未响过」开始");
        }
        let todos = db::todo_list(&b, 100).unwrap();
        assert_eq!(todos.len(), 3);
        let parent = todos.iter().find(|t| t.id == done_id).unwrap();
        let child_id = src["todos"].as_array().unwrap().iter().find(|t| t["id"].as_i64() == Some(done_id)).unwrap()["done_spawned_todo_id"].as_i64().unwrap();
        let child = todos.iter().find(|t| t.id == child_id).unwrap();
        assert!(parent.done);
        assert!(!child.done);
        assert_eq!(child.repeat_rule.as_deref(), Some("weekly"));
        // 链接真的接回去了：取消完成父条会撤回忆未动的子条；再完成又生成下一条。
        let undo = db::todo_toggle_ex(&b, done_id, Some(false)).unwrap();
        assert_eq!(undo.retracted, Some(child_id));
        assert!(db::todo_list(&b, 100).unwrap().iter().all(|t| t.id != child_id));
        let redo = db::todo_toggle_ex(&b, done_id, Some(true)).unwrap();
        let again = redo.spawned.expect("完成后应再生成下一次");
        assert_eq!(again.due_at, child.due_at);
        assert_eq!(again.repeat_rule.as_deref(), Some("weekly"));
        // 记忆：三层与置顶标记都在。
        let mem = crate::memory::list(&b).unwrap();
        assert_eq!(mem.len() as i64, info.counts.memory);
        let arch = mem.iter().find(|m| m.key == "fact:abc123").unwrap();
        assert_eq!(arch.layer, "archival");
        assert!((arch.conf - 0.88).abs() < 1e-9);
        let pinm = mem.iter().find(|m| m.key == "pref:pin1").unwrap();
        assert!(pinm.pinned);
        assert!(mem.iter().any(|m| m.value == "上午"));
        // 速达原样，剪贴板没被动。
        let conn = b.lock().unwrap();
        let app_n: i64 = conn.query_row("SELECT COUNT(*) FROM apps", [], |r| r.get(0)).unwrap();
        assert_eq!(app_n, info.counts.apps);
        let clip_n: i64 = conn.query_row("SELECT COUNT(*) FROM clips", [], |r| r.get(0)).unwrap();
        assert_eq!(clip_n, 1);
        let clip_text: String = conn.query_row("SELECT content FROM clips WHERE hash='hash-a'", [], |r| r.get(0)).unwrap();
        assert_eq!(clip_text, "剪贴板正文");
        drop(conn);
        std::fs::remove_dir_all(&dir_a).ok();
        std::fs::remove_dir_all(&dir_b).ok();
    }

    fn minimal_doc() -> serde_json::Value {
        serde_json::json!({
            "format": EXPORT_FORMAT, "format_version": 1, "version": "0.57.0", "exported_at": 1_797_520_000_000i64,
            "notes": [], "todos": [], "events": [], "memory": [], "folders": [], "tags": [], "apps": [],
            "layout": null, "settings": {}
        })
    }

    #[test]
    fn import_accepts_json_text_legacy_exports_and_empty_files() {
        let dir = imp_dir("text");
        let db = db::open_at(&dir, false).unwrap();
        seed_rich(&db);
        // 旧版（v0.57 及更早）的导出没有 repeat_due_origin / done_spawned_todo_id，也没有 folder 字段；照样能导入。
        let legacy = serde_json::json!({
            "format": EXPORT_FORMAT, "format_version": 1, "version": "0.57.0", "exported_at": 111,
            "notes": [{"id": 5, "title": "旧速记", "content": "旧正文", "pinned": 1, "folder_id": 2, "created_at": 10, "updated_at": 20}],
            "todos": [{"id": 9, "title": "旧待办", "note": null, "due_at": 123456, "remind_at": null, "priority": 1, "completed_at": null, "pinned": 0, "repeat_rule": "daily", "repeat_due_origin": 123456, "created_at": 30, "updated_at": 40}, {"id": 10, "title": "更旧的没有锚点", "note": null, "due_at": 654321, "remind_at": null, "priority": 1, "completed_at": null, "pinned": 0, "repeat_rule": "daily", "created_at": 31, "updated_at": 41}],
            "events": [{"id": 3, "title": "旧日程", "start_at": 100, "end_at": 200, "all_day": 1, "category": "personal", "note": null, "created_at": 50, "updated_at": 60}],
            "memory": [{"key": "k1", "value": "v1", "source": "user", "kind": "fact", "layer": "core", "conf": 1.0, "pinned": 0, "hits": 0, "created_at": 70, "updated_at": 80}],
            "folders": [{"id": 2, "name": "旧文件夹", "parent_id": null, "sort": 1}],
            "tags": [{"id": 4, "name": "旧标签", "color": null}],
            "apps": [{"id": 1, "name": "旧应用", "kind": "exe", "target": "a.exe", "launch_count": 2, "last_launched_at": null}],
            "layout": {"version": 1, "cards": []},
            "settings": {"pref.zoom": "110"}
        });
        let text = format!("\u{feff}{}", legacy.to_string());
        let res = import(&db, Some("手写的旧 JSON"), Some(&text)).unwrap();
        assert_eq!(res.path, "手写的旧 JSON");
        assert_eq!(res.source_version, "0.57.0");
        assert_eq!(res.exported_at, 111);
        assert_eq!(res.counts.notes, 1);
        assert_eq!(res.counts.todos, 2);
        let notes = db::note_list(&db, 50).unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].id, 5);
        assert_eq!(notes[0].folder_id, Some(2));
        assert!(notes[0].pinned);
        assert_eq!(crate::notes::folder_list(&db).unwrap()[0].count, 1);
        let todos = db::todo_list(&db, 50).unwrap();
        assert_eq!(todos.len(), 2);
        assert_eq!(todos.iter().find(|t| t.id == 9).unwrap().repeat_rule.as_deref(), Some("daily"));
        // 带锚点的重复照常生成下一次。
        let out = db::todo_toggle_ex(&db, 9, Some(true)).unwrap();
        assert!(out.spawned.is_some(), "带锚点的重复完成后要生成下一次");
        // 极旧的文件（没有锚点列）按 null 接回：规则还在，但完成时不生成下一次（与 v0.52 前落库的同形）。
        let lay: serde_json::Value = serde_json::from_str(&db::setting_get(&db, "layout").unwrap().unwrap()).unwrap();
        assert_eq!(lay, serde_json::json!({"version": 1, "cards": []}), "顶层 layout 补回 settings.layout");
        assert_eq!(db::setting_get(&db, "pref.zoom").unwrap().as_deref(), Some("110"));
        assert_eq!(db::setting_get(&db, "deep_hours").unwrap(), None, "旧设置被整份替换");
        assert_eq!(crate::events::list(&db, 0, 1000).unwrap()[0].category, "personal");

        // 一份合法但全空的导出：把业务表清空，仍算成功。
        let empty = minimal_doc().to_string();
        let res2 = import(&db, Some("empty.json"), Some(&empty)).unwrap();
        assert_eq!(res2.counts.notes + res2.counts.todos + res2.counts.events + res2.counts.memory + res2.counts.apps, 0);
        assert!(db::note_list(&db, 50).unwrap().is_empty());
        assert!(db::todo_list(&db, 50).unwrap().is_empty());
        assert!(crate::memory::list(&db).unwrap().is_empty());
        assert!(db::setting_get(&db, "layout").unwrap().is_none(), "layout 为 null 且 settings 为空时不硬塞");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn import_rejects_bad_files_without_touching_data_or_making_snapshots() {
        let dir = imp_dir("bad");
        let db = db::open_at(&dir, false).unwrap();
        seed_rich(&db);
        let before_notes = db::note_list(&db, 50).unwrap().len();
        let before_todos = db::todo_list(&db, 50).unwrap().len();
        let before_folders = crate::notes::folder_list(&db).unwrap().len();
        let before_backups = crate::backup::list(&db).items.len();
        let before_layout = db::setting_get(&db, "layout").unwrap();
        let check_err = |text: &str, want: &str| {
            let e = import(&db, None, Some(text)).err().expect("应被拒绝");
            assert!(e.contains(want), "错误串应含「{want}」，实际：{e}");
        };
        check_err("{not json", "不是合法的 JSON");
        check_err("[]", "最外层不是一个对象");
        check_err("{\"format_version\":1}", "缺少 format");
        check_err("{\"format\":\"other-app\",\"format_version\":1}", "不是 Helm 导出的文件");
        let mut d = minimal_doc();
        d["format_version"] = serde_json::json!(2);
        check_err(&d.to_string(), "不支持的导出格式版本 2");
        let mut d = minimal_doc();
        d.as_object_mut().unwrap().remove("notes");
        check_err(&d.to_string(), "缺少 notes 数组");
        let mut d = minimal_doc();
        d["folders"] = serde_json::json!([{"id": 1, "name": "子", "parent_id": 99}]);
        check_err(&d.to_string(), "父文件夹 id=99");
        let mut d = minimal_doc();
        d["folders"] = serde_json::json!([{"id": 1, "name": "根", "parent_id": null}]);
        d["folders"].as_array_mut().unwrap().push(serde_json::json!({"id": 1, "name": "重", "parent_id": null}));
        check_err(&d.to_string(), "文件夹 id=1 重复");
        let mut d = minimal_doc();
        d["notes"] = serde_json::json!([{"id": 1, "title": "t", "content": "c", "folder_id": 7}]);
        check_err(&d.to_string(), "文件夹 id=7 不在导出文件里");
        let mut d = minimal_doc();
        d["notes"] = serde_json::json!([{"id": 1, "title": "t", "content": "c", "tags": ["没有这个标签"]}]);
        check_err(&d.to_string(), "没有的标签「没有这个标签」");
        let mut d = minimal_doc();
        d["notes"] = serde_json::json!([{"id": 1, "title": "t"}]);
        check_err(&d.to_string(), "缺少文字字段 content");
        let mut d = minimal_doc();
        d["notes"] = serde_json::json!([{"id": 1, "title": "t", "content": "c", "folder_id": "x"}]);
        check_err(&d.to_string(), "folder_id 不是整数");
        let mut d = minimal_doc();
        d["todos"] = serde_json::json!([{"id": 1, "title": "重复", "due_at": 5, "repeat_rule": "annually"}]);
        check_err(&d.to_string(), "认不出重复规则");
        let mut d = minimal_doc();
        d["memory"] = serde_json::json!([{"key": "k", "value": "v", "layer": "limbo"}]);
        check_err(&d.to_string(), "层级「limbo」不认识");
        let mut d = minimal_doc();
        d["memory"] = serde_json::json!([{"key": "k"}]);
        check_err(&d.to_string(), "缺少文字字段 value");
        let mut d = minimal_doc();
        d["events"] = serde_json::json!([{"id": 1, "title": "e", "start_at": "明天", "end_at": 2}]);
        check_err(&d.to_string(), "start_at 不是整数");
        let mut d = minimal_doc();
        d["settings"] = serde_json::json!({"layout": {"version": 1}});
        check_err(&d.to_string(), "设置项 layout 的值不是文字");
        let mut d = minimal_doc();
        d.as_object_mut().unwrap().remove("settings");
        check_err(&d.to_string(), "缺少 settings 对象");
        check_err("  \n{}", "缺少 format");
        let e = import(&db, None, None).err().unwrap();
        assert!(e.contains("没给要导入的文件路径或 JSON 内容"), "{e}");
        let e = import(&db, Some("Z:\\没有这个文件\\x.json"), None).err().unwrap();
        assert!(e.contains("读不了导出文件"), "{e}");
        // 以上全失败：数据、设置、备份列表一个都没动。
        assert_eq!(db::note_list(&db, 50).unwrap().len(), before_notes);
        assert_eq!(db::todo_list(&db, 50).unwrap().len(), before_todos);
        assert_eq!(crate::notes::folder_list(&db).unwrap().len(), before_folders);
        assert_eq!(db::setting_get(&db, "layout").unwrap(), before_layout);
        assert_eq!(crate::backup::list(&db).items.len(), before_backups, "校验失败不该先打快照");
        std::fs::remove_dir_all(&dir).ok();
    }
}
