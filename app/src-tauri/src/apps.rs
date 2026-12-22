//! 速达：开始菜单扫描 + 启动。
//!
//! 为什么先做这个而不是先接 AI：首屏上「今天」和「速记」已经能用了，
//! 唯独每天要按几十次的「打开某个应用」还得走任务栏——这是第一屏最短的那块板。
//!
//! 扫描只读开始菜单里的 .lnk，不读注册表 Uninstall 键：
//! 后者混着运行库、驱动、更新程序，噪声比收益大。宁可少一半，不可脏一倍。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::db::{now_ms, Db};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct App {
    pub id: i64,
    pub name: String,
    pub kind: String,
    /// .lnk 或 exe 的完整路径。启动时交给 ShellExecuteW。
    pub target: String,
    pub category: Option<String>,
    pub launch_count: i64,
    pub last_launched_at: Option<i64>,
    /// v0.97 自定义：用户起的显示名（None = 沿用 name）。name 仍是扫描/添加时的原名。
    #[serde(default)]
    pub alias: Option<String>,
    /// v0.97 自定义：置顶（常用/全部里排最前）。
    #[serde(default)]
    pub pinned: bool,
    /// v0.97 自定义：隐藏（不出现在 app_list / app_search / 常用 / dock，行还在，可恢复）。
    #[serde(default)]
    pub hidden: bool,
}

impl App {
    /// 界面上该显示的名字：有自定义显示名就用它，否则用原名。
    pub fn display_name(&self) -> &str {
        self.alias.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or(&self.name)
    }
}

/// v0.60 启动结果：App 的字段原样平铺，另加一条「这次是切前台还是新启动」。
#[derive(Debug, Serialize)]
pub struct LaunchOut {
    #[serde(flatten)]
    pub app: App,
    /// 程序已经在运行，把它的窗口切到了前台（没有新开实例，也不算一次启动）。
    pub switched: bool,
    /// 命中的窗口标题（只有切换成功时有）。
    pub window_title: Option<String>,
}

/// 命中并切到的已运行窗口。字段由 perceive::focus 的结果回填。
#[derive(Debug, Clone, Serialize)]
pub struct WindowHit {
    pub title: String,
    pub pid: u32,
    pub minimized_before: bool,
}

fn row_to_app(row: &rusqlite::Row<'_>) -> rusqlite::Result<App> {
    Ok(App {
        id: row.get(0)?,
        name: row.get(1)?,
        kind: row.get(2)?,
        target: row.get(3)?,
        category: row.get(4)?,
        launch_count: row.get(5)?,
        last_launched_at: row.get(6)?,
        alias: row.get(7)?,
        pinned: row.get::<_, i64>(8)? != 0,
        hidden: row.get::<_, i64>(9)? != 0,
    })
}

/// 开始菜单里这些名字不是「要打开的东西」：卸载、帮助、说明、更新。
/// 列表里混进十条「卸载 XX」，搜索就废了。
fn boring(name: &str) -> bool {
    const BAD: &[&str] = &[
        "uninstall", "卸载", "readme", "read me", "说明", "帮助", "help", "更新", "update",
        "license", "许可", "文档", "documentation", "网址", "website", "官网", "repair", "修复",
        "command prompt", "命令提示符",
    ];
    let n = name.to_lowercase();
    BAD.iter().any(|b| n.contains(b))
}

/// Windows 自带的这些「工具」也出现在开始菜单里，但它们不是用户想点开干活的
/// 应用：管理工具、系统工具、辅助功能、SDK 示例、PowerShell 的四个架构版本……
/// 扫描时给它们打 kind='system'，列表里排在后面，首屏卡片直接不显示。
/// 不删掉是因为「全部应用」里偶尔真的要用 Task Manager / 注册表编辑器。
const SYSTEM_NAMES: &[&str] = &[
    "administrative tools",
    "system tools",
    "windows kits",
    "windows software development kit",
    "application verifier",
    "sample desktop apps",
    "sample uwp apps",
    "tools for desktop apps",
    "tools for uwp apps",
    "character map",
    "component services",
    "computer management",
    "control panel",
    "disk cleanup",
    "event viewer",
    "odbc data sources",
    "performance monitor",
    "recoverydrive",
    "registry editor",
    "resource monitor",
    "run",
    "system configuration",
    "system information",
    "task scheduler",
    "windows defender firewall with advanced security",
    "dfrgui",
    "services",
    "install additional tools for node.js",
    "get started with rtx spark",
];

fn is_system(name: &str, cat: Option<&str>) -> bool {
    let n = name.to_lowercase();
    // ODBC 有 (32-bit)/(64-bit) 后缀，用 starts_with 兜。
    if SYSTEM_NAMES.iter().any(|s| n == *s || n.starts_with(&format!("{s} "))) {
        return true;
    }
    match cat {
        Some(c) => {
            let c = c.to_lowercase();
            SYSTEM_FOLDERS_LIST.contains(&c.as_str()) || c.starts_with("windows powershell")
        }
        None => false,
    }
}

fn start_menu_dirs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    // 逐段 join，不要写 "Microsoft/Windows/..." 这种混合斜杠：
    // SHCreateItemFromParsingName 对正斜杠直接返回 E_INVALIDARG（0x80070057），
    // 取图标就全军覆没，而且这种路径存进库里也很难看。
    let tail = ["Microsoft", "Windows", "Start Menu", "Programs"];
    for key in ["ProgramData", "APPDATA"] {
        if let Ok(p) = std::env::var(key) {
            let mut dir = PathBuf::from(p);
            for seg in tail {
                dir.push(seg);
            }
            out.push(dir);
        }
    }
    out
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<(String, String, Option<String>, String)>) {
    if depth > 4 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, depth + 1, out);
            continue;
        }
        let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
        if ext != "lnk" {
            continue;
        }
        let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else { continue };
        let name = stem.trim();
        if name.is_empty() || boring(name) {
            continue;
        }
        // 分类取「开始菜单里的父文件夹」——那本来就是这个应用在用户脑子里的归类。
        let cat = p
            .parent()
            .and_then(|d| d.file_name())
            .and_then(|s| s.to_str())
            .filter(|s| !s.eq_ignore_ascii_case("Programs"))
            .map(|s| s.to_string());
        let kind = if is_system(name, cat.as_deref()) { "system" } else { "lnk" };
        // 统一成反斜杠再入库：target 是身份键，斜杠风格一变就会长出重复行。
        let target = p.display().to_string().replace('/', "\\");
        out.push((name.to_string(), target, cat, kind.to_string()));
    }
}

/// 扫描并落库。返回这次新增了多少条（UI 用它说「找到 37 个，新增 12」）。
pub fn scan(db: &Db) -> Result<(i64, i64), String> {
    let mut found = Vec::new();
    for d in start_menu_dirs() {
        walk(&d, 0, &mut found);
    }

    // 同名去重：开始菜单里同一个应用常有两个账户/两个位置的快捷方式。
    let mut seen = HashSet::new();
    found.retain(|(name, _, _, _)| seen.insert(name.to_lowercase()));

    let conn = db.lock()?;
    // 早先扫进来的行带正斜杠（旧路径拼接留下的），它们和现在的新路径是同一个应用，
    // 留着只会让列表里出现两份同名项。删掉，下一轮按新格式重建。
    conn.execute("DELETE FROM apps WHERE target LIKE '%/%'", [])
        .map_err(|e| e.to_string())?;
    let mut added = 0i64;
    for (name, target, cat, kind) in &found {
        // target 是主键意义上的身份：同一个 .lnk 反复扫描不该长出新行。
        let existed: Option<i64> = conn
            .query_row("SELECT id FROM apps WHERE target=?1", params![target], |r| r.get(0))
            .ok();
        if existed.is_some() {
            conn.execute(
                "UPDATE apps SET name=?2, category=?3, kind=?4 WHERE target=?1",
                params![target, name, cat, kind],
            )
            .map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "INSERT INTO apps (name, kind, target, category) VALUES (?1, ?2, ?3, ?4)",
                params![name, kind, target, cat],
            )
            .map_err(|e| e.to_string())?;
            added += 1;
        }
    }
    Ok((found.len() as i64, added))
}

/// 按 id 取一行。图标命令要遍历一批 id，走这里比拼 SQL 干净。
pub fn by_id(db: &Db, id: i64) -> Result<Option<App>, String> {
    let conn = db.lock()?;
    let r = conn
        .query_row(
            "SELECT id, name, kind, target, category, launch_count, last_launched_at, alias, pinned, hidden FROM apps WHERE id=?1",
            params![id],
            row_to_app,
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(other.to_string()),
        })?;
    Ok(r)
}

/// 开始菜单里这几个文件夹装的是「系统工具」，不是用户每天想点的应用。
/// 新装第一屏按名字排会把 Administrative Tools 顶到最前面——先扫到的
/// 不该是最没用的。用过一次的（launch_count>0）仍然永远排在这条规则之前。
///
/// 标记在扫描时写进 kind（见 is_system），排序只用 kind 一个字段：
/// 应用改名、分类改名都不会让排序失效。
const SYSTEM_FOLDERS_LIST: &[&str] = &[
    "administrative tools",
    "system tools",
    "windows kits",
    "windows software development kit",
    "visual studio tools",
    "windows powershell",
    "windows powershell ise",
    "accessibility",
];

/// 常用在前：按用过几次排，其次按最近一次，然后才是系统工具让位、按名字。
/// 不用 id 排序——id 是扫描顺序，对用户没有意义。
pub fn list(db: &Db, limit: i64) -> Result<Vec<App>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(
            "SELECT id, name, kind, target, category, launch_count, last_launched_at, alias, pinned, hidden FROM apps
             WHERE hidden = 0
             ORDER BY pinned DESC, launch_count DESC, last_launched_at DESC,
                      CASE WHEN kind='system' THEN 1 ELSE 0 END,
                      name ASC
             LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![limit], row_to_app)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

pub fn search(db: &Db, q: &str, limit: i64) -> Result<Vec<App>, String> {
    let conn = db.lock()?;
    let like = format!("%{}%", q.trim());
    let mut stmt = conn
        .prepare(
            "SELECT id, name, kind, target, category, launch_count, last_launched_at, alias, pinned, hidden FROM apps
             WHERE hidden = 0 AND (name LIKE ?1 COLLATE NOCASE OR COALESCE(alias,'') LIKE ?1 COLLATE NOCASE)
             ORDER BY pinned DESC, launch_count DESC, name ASC LIMIT ?2",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![like, limit], row_to_app)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

/// v0.97：被隐藏的条目（按置顶/常用排）。app_list / app_search 默认排除它们，界面的「已隐藏」区用这里取。
pub fn hidden_list(db: &Db) -> Result<Vec<App>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(
            "SELECT id, name, kind, target, category, launch_count, last_launched_at, alias, pinned, hidden FROM apps
             WHERE hidden = 1
             ORDER BY pinned DESC, launch_count DESC, last_launched_at DESC, name ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], row_to_app)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

/// ShellExecuteW：按系统关联打开一个路径或 URL。
/// 单独一个函数是为了让 launch 读起来只有「校验 → 打开 → 记账」三句。
#[cfg(windows)]
pub fn shell_open(target: &str) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let op = wide("open");
    // v0.60 验收中发现：在 Helm（Tauri + WebView2）的工作线程上直接对 .lnk 调 ShellExecuteW，
    // 会一直卡在里面不出来（.exe 34ms 就返回）。所以快捷方式先自己解析成目标 exe + 参数 + 工作目录，
    // 再对 exe 调 ShellExecuteW；解析不出来才退回原来的 .lnk。
    // v0.97：AppX / MSIX 型快捷方式（文件资源管理器、控制面板、运行、WSL…）用 IShellLink 解析出来的
    // 往往不是可执行文件——可能是空串、.ico（WSL 指到 Installer 下的 wsl.ico）、.msc 等；
    // 这时把解析结果直接交给 ShellExecuteW 会拉起图片查看器 / 什么都没发生。
    // 只有确实解析到 .exe/.com/.bat/.cmd 才走 exe 路径，否则退回让 ShellExecuteW 自己打开 .lnk。
    let trim_target = target.trim();
    let resolved = if trim_target.to_lowercase().ends_with(".lnk") { resolve_lnk_full(trim_target) } else { None };
    // v0.97：快捷方式解析出的 exe 不存在（旧版 Windows Media Player 那种带 Desktop\ 前缀的坏
    // 链接），也退回 .lnk 本身交给 ShellExecuteW 自己激活——系统会按快捷方式里的其余信息再试一次。
    let (file_s, params_s, dir_s) = match resolved {
        Some(lt) if is_launchable_exe(&lt.exe) && Path::new(&lt.exe).exists() => (lt.exe, lt.args, lt.dir),
        _ => (trim_target.to_string(), String::new(), String::new()),
    };
    let file = wide(&file_s);
    let dir = wide(&dir_s);
    let params = wide(&params_s);
    // ShellExecuteW 会阻塞——Excel / Word 这类用 DDE 的程序，
    // 从「启动」到「DDE 会话建立」之间能卡十几秒；而这个函数是在
    // 主线程上调的（Tauri 的同步 command 就在主线程跑），一卡就是整个
    // 界面所有 invoke 都不回，表现为「Helm 假死，只能重启」。
    // 所以扔到工作线程上，只等 350ms：正常 exe 三十来毫秒就返回，快捷方式
    // 坏了（返回码 <= 32）也立刻返回，这两种都要等；超过 350ms 的一定是
    // DDE 那种「进程已经起来了、只是回话慢」，再等只会让「点了图标」到
    // 「卡片有反应」之间多出一段无解释的空白。
    let (tx, rx) = std::sync::mpsc::channel::<isize>();
    std::thread::spawn(move || {
        // v0.60 验收中发现：这个新线程默认没有初始化 COM 时就调 ShellExecuteW，
        // 对 .exe 没问题，但 .lnk 快捷方式会「返回成功（>32）却什么都没启动」——
        // 快捷方式要在工作线程上先用 STA 初始化 COM 才能解析出来。
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
        let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let params_ptr = if params_s.is_empty() { PCWSTR::null() } else { PCWSTR(params.as_ptr()) };
        let dir_ptr = if dir.iter().all(|&c| c == 0) { PCWSTR::null() } else { PCWSTR(dir.as_ptr()) };
        let code = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(op.as_ptr()),
                PCWSTR(file.as_ptr()),
                params_ptr,
                dir_ptr,
                SW_SHOWNORMAL,
            )
        };
        if com.is_ok() {
            unsafe { CoUninitialize() };
        }
        let _ = tx.send(code.0 as isize);
    });
    match rx.recv_timeout(std::time::Duration::from_millis(350)) {
        Ok(n) if n > 32 => Ok(()),
        // ShellExecuteW 的返回值 <= 32 才是错误码（文档里那句反直觉的老规矩）。
        Ok(n) => Err(format!(
            "ShellExecute 返回 {n}，快捷方式可能指向已卸载的程序"
        )),
        Err(_) => Ok(()),
    }
}

#[cfg(not(windows))]
pub fn shell_open(_target: &str) -> Result<(), String> {
    Err("速达目前只实现了 Windows".into())
}

/// 不在开始菜单里的系统自带程序。
///
/// 这台机器（以及相当多的机器）把「记事本」「画图」的快捷方式删了，
/// 但 exe 还在 System32 里。只扫开始菜单的代价是：让它「打开记事本」
/// 会因为查不到而一路重试到预算耗尽——用户看到的是「这么简单的事都做不了」。
/// 所以给 handful 个确定存在的自带程序做别名表，ShellExecuteW 自己会去 PATH 里找。
const BUILTINS: &[(&str, &[&str])] = &[
    ("notepad.exe", &["记事本", "notepad", "文本编辑器"]),
    ("mspaint.exe", &["画图", "paint", "mspaint"]),
    ("calc.exe", &["计算器", "计算", "calculator", "calc"]),
    ("cmd.exe", &["命令提示符", "cmd", "命令行"]),
    ("powershell.exe", &["powershell", "PowerShell"]),
    ("explorer.exe", &["资源管理器", "文件管理器", "explorer"]),
];

/// 按名字（或它的英文缩写）找自带程序。返回 (显示名, 启动目标)。
/// 只在开始菜单里确实没有时才用——用户自己装的那个优先。
pub fn builtin(name: &str) -> Option<(&'static str, &'static str)> {
    let n = name.trim().to_lowercase();
    if n.is_empty() {
        return None;
    }
    for (exe, aliases) in BUILTINS {
        for a in *aliases {
            let a_low = a.to_lowercase();
            if n == a_low || a_low.contains(&n) || n.contains(&a_low) {
                let display = match *exe {
                    "notepad.exe" => "记事本",
                    "mspaint.exe" => "画图",
                    "calc.exe" => "计算器",
                    "cmd.exe" => "命令提示符",
                    "powershell.exe" => "PowerShell",
                    _ => "资源管理器",
                };
                return Some((display, exe));
            }
        }
    }
    None
}

/// v0.60：启动一个应用。先看它是不是已经在运行——命中可见窗口就还原最小化并切到前台，
/// 不新开实例、不记启动次数；没命中才走 ShellExecuteW 打开并记账。
pub fn launch(db: &Db, id: i64) -> Result<LaunchOut, String> {
    let app = {
        let conn = db.lock()?;
        conn.query_row(
            "SELECT id, name, kind, target, category, launch_count, last_launched_at, alias, pinned, hidden FROM apps WHERE id=?1",
            params![id],
            row_to_app,
        )
        .map_err(|_| format!("没有 id={id} 的应用"))?
    };

    if !Path::new(&app.target).exists() {
        return Err(format!("找不到「{}」的启动路径", app.display_name()));
    }

    // v0.60：已经在跑就切前台。切窗口不算一次启动：launch_count / last_launched_at 都不动。
    if let Some(hit) = switch_if_running(&app.target)
        .map_err(|e| format!("切到「{}」失败：{e}", app.display_name()))?
    {
        return Ok(LaunchOut { app, switched: true, window_title: Some(hit.title) });
    }

    shell_open(&app.target)
        .map_err(|e| format!("启动「{}」失败：{e}", app.display_name()))?;

    let ts = now_ms();
    {
        let conn = db.lock()?;
        conn.execute(
            "UPDATE apps SET launch_count = launch_count + 1, last_launched_at=?2 WHERE id=?1",
            params![id, ts],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(LaunchOut {
        app: App {
            launch_count: app.launch_count + 1,
            last_launched_at: Some(ts),
            ..app
        },
        switched: false,
        window_title: None,
    })
}

/// v0.97：解析出来的目标是不是 ShellExecuteW 能直接当程序打开的文件。
fn is_launchable_exe(path: &str) -> bool {
    let p = path.trim().trim_matches('"').to_lowercase();
    if p.is_empty() {
        return false;
    }
    p.ends_with(".exe") || p.ends_with(".com") || p.ends_with(".bat") || p.ends_with(".cmd")
}

/// v0.97：AppX / 重定向型 .lnk 的 IShellLink::GetPath 可能返回空串或非 exe（见 shell_open 注释）。
/// 这类快捷方式的原始字节里仍留着真实启动宿主（UTF-16 的 %windir%\explorer.exe 之类）。
/// 只读 .lnk 原始字节，把其中像可执行文件名的提示扫出来；扫不到就返回空。
#[cfg(windows)]
fn scan_lnk_exe_hints(target: &str) -> Vec<String> {
    let Ok(bytes) = std::fs::read(target) else { return Vec::new() };
    let n = bytes.len() / 2;
    let units: Vec<u16> = (0..n).map(|i| u16::from_le_bytes([bytes[i * 2], bytes[i * 2 + 1]])).collect();
    let allowed = |c: u16| -> bool {
        if c >= 128 {
            return false;
        }
        let ch = c as u8 as char;
        ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | ' ' | '\\' | '/' | '%' | '(' | ')' | '+' | '&' | '\'')
    };
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i + 4 <= units.len() {
        let is_exe = units[i] == b'.' as u16 && units[i + 1] == b'e' as u16 && units[i + 2] == b'x' as u16 && units[i + 3] == b'e' as u16;
        if !is_exe {
            i += 1;
            continue;
        }
        let mut s = i;
        while s > 0 && allowed(units[s - 1]) {
            s -= 1;
        }
        let raw: String = units[s..i + 4].iter().map(|&c| c as u8 as char).collect();
        if let Some(key) = exe_key_of(&raw) {
            // unregmp2.exe 是旧版 WMP 的首次运行注册桩，不是主程序。
            if key != "unregmp2.exe" && key.len() > 4 && !out.contains(&key) {
                out.push(key);
            }
        }
        i += 4;
    }
    out
}

#[cfg(not(windows))]
fn scan_lnk_exe_hints(_target: &str) -> Vec<String> {
    Vec::new()
}

/// 把启动目标归一成「进程可执行文件名（小写）」：exe 直接取文件名，
/// .lnk 先用 IShellLinkW 解析出指向的 exe；解析不到/解析出非 exe（AppX 型），
/// 再退到从 .lnk 原始字节里扫出来的宿主 exe（explorer.exe 等）。
#[cfg(windows)]
fn target_exe_keys(target: &str) -> Vec<String> {
    let t = target.trim().trim_matches('"');
    if t.is_empty() {
        return Vec::new();
    }
    if t.to_lowercase().ends_with(".lnk") {
        if let Some(exe) = resolve_lnk(t) {
            if let Some(k) = exe_key_of(&exe) {
                return vec![k];
            }
        }
        return scan_lnk_exe_hints(t);
    }
    exe_key_of(t).into_iter().collect()
}

#[cfg(windows)]
#[allow(dead_code)]
fn target_exe_key(target: &str) -> Option<String> {
    target_exe_keys(target).into_iter().next()
}


#[cfg(not(windows))]
fn target_exe_keys(target: &str) -> Vec<String> {
    exe_key_of(target.trim().trim_matches('"')).into_iter().collect()
}

#[cfg(not(windows))]
#[allow(dead_code)]
fn target_exe_key(target: &str) -> Option<String> {
    target_exe_keys(target).into_iter().next()
}

fn exe_key_of(path: &str) -> Option<String> {
    let p = path.trim();
    // URL（https://…/a.exe 这种）不是本地进程，别拿文件名去碰运气。
    if p.is_empty() || p.contains("://") {
        return None;
    }
    let name = Path::new(p).file_name()?.to_string_lossy().to_lowercase();
    if name.ends_with(".exe") { Some(name) } else { None }
}

/// .lnk 解析出来的完整启动信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LnkTarget {
    pub exe: String,
    pub args: String,
    pub dir: String,
}

/// 解析 .lnk 指向的目标 exe、参数、工作目录。失败（不是合法快捷方式、MSI 广告式快捷方式拿不到路径、COM 不可用）
/// 都返回 None——调用方当作「不知道它对应哪个进程」，继续走 ShellExecuteW，不会因此启动失败。
#[cfg(windows)]
fn resolve_lnk_full(path: &str) -> Option<LnkTarget> {
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, STGM_READ,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    unsafe {
        // app_launch 可能跑在任意线程上；成对初始化/反初始化（icons.rs 同款姿势）。
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let uninit = hr.is_ok();
        let out = (|| -> Option<LnkTarget> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
            let file: IPersistFile = link.cast().ok()?;
            file.Load(PCWSTR(wide.as_ptr()), STGM_READ).ok()?;
            let mut buf = [0u16; 1024];
            link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            if len == 0 {
                return None;
            }
            let raw = String::from_utf16_lossy(&buf[..len]);
            let exe = expand_env(&raw);
            let mut abuf = [0u16; 1024];
            let args = if link.GetArguments(&mut abuf).is_ok() {
                let n = abuf.iter().position(|&c| c == 0).unwrap_or(abuf.len());
                expand_env(&String::from_utf16_lossy(&abuf[..n]))
            } else {
                String::new()
            };
            let mut dbuf = [0u16; 1024];
            let dir = if link.GetWorkingDirectory(&mut dbuf).is_ok() {
                let n = dbuf.iter().position(|&c| c == 0).unwrap_or(dbuf.len());
                expand_env(&String::from_utf16_lossy(&dbuf[..n]))
            } else {
                String::new()
            };
            Some(LnkTarget { exe, args, dir })
        })();
        if uninit {
            CoUninitialize();
        }
        out
    }
}

/// 快捷方式里的路径可能带 %SystemRoot% 之类的环境变量，展开它。
#[cfg(windows)]
fn expand_env(raw: &str) -> String {
    use windows::core::PCWSTR;
    use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
    let src: Vec<u16> = raw.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let need = ExpandEnvironmentStringsW(PCWSTR(src.as_ptr()), None);
        if need == 0 || need > 4096 {
            return raw.to_string();
        }
        let mut dst = vec![0u16; need as usize];
        let got = ExpandEnvironmentStringsW(PCWSTR(src.as_ptr()), Some(&mut dst));
        if got == 0 || got > need {
            return raw.to_string();
        }
        let n = dst.iter().position(|&c| c == 0).unwrap_or(dst.len());
        String::from_utf16_lossy(&dst[..n])
    }
}

#[cfg(windows)]
fn resolve_lnk(path: &str) -> Option<String> {
    resolve_lnk_full(path).map(|t| t.exe)
}

#[cfg(not(windows))]
fn resolve_lnk_full(_path: &str) -> Option<LnkTarget> {
    None
}


/// 从当前可见窗口里挑出属于 exe_key 的那个：优先没最小化的（EnumWindows 的 Z 序顶部在前），
/// 全都最小化就取第一个。只比进程文件名，大小写不敏感。
fn pick_running<'a>(exe_key: &str, rows: &'a [crate::perceive::Running]) -> Option<&'a crate::perceive::Running> {
    pick_running_any(&[exe_key.to_string()], rows)
}

/// v0.97：一个目标可能对应多个候选进程名（.lnk 字节里扫出多个 exe 提示时取第一个命中的）。
/// 按候选顺序优先；每个候选内部优先没最小化的（枚举顺序即 Z 序，顶部在前），全都最小化就取第一个。
fn pick_running_any<'a>(keys: &[String], rows: &'a [crate::perceive::Running]) -> Option<&'a crate::perceive::Running> {
    for key in keys {
        if let Some(hit) = pick_running_one(key, rows) {
            return Some(hit);
        }
    }
    None
}

fn pick_running_one<'a>(exe_key: &str, rows: &'a [crate::perceive::Running]) -> Option<&'a crate::perceive::Running> {
    let mut minimized: Option<&'a crate::perceive::Running> = None;
    for r in rows {
        if r.app.to_lowercase() != exe_key {
            continue;
        }
        if !r.minimized {
            return Some(r);
        }
        if minimized.is_none() {
            minimized = Some(r);
        }
    }
    minimized
}

/// 目标程序已经有可见窗口在跑 → 把它切到前台（最小化的先还原），不新开实例。
/// Ok(None)：没在跑，或目标不是 exe/.lnk；Err：找到了窗口但 Windows 不让切。
pub fn switch_if_running(target: &str) -> Result<Option<WindowHit>, String> {
    let keys = target_exe_keys(target);
    if keys.is_empty() {
        return Ok(None);
    }
    let rows = crate::perceive::running_windows();
    let Some(hit) = pick_running_any(&keys, &rows) else {
        return Ok(None);
    };
    let hwnd = hit.hwnd;
    let pid = hit.pid;
    let minimized_before = hit.minimized;
    match crate::perceive::focus_running(hwnd) {
        Ok(v) => {
            let title = v.get("title").and_then(|x| x.as_str()).map(String::from).unwrap_or_default();
            Ok(Some(WindowHit { title, pid, minimized_before }))
        }
        Err(e) => Err(e.message),
    }
}


/// v0.95 干跑用：只问「它现在有没有可见窗口在跑」，不切前台、不还原、不写库。
/// 命中时返回窗口标题；没在跑（或目标不是 exe/.lnk）返回 None。
pub fn peek_running(target: &str) -> Option<String> {
    let keys = target_exe_keys(target);
    if keys.is_empty() {
        return None;
    }
    let rows = crate::perceive::running_windows();
    let hit = pick_running_any(&keys, &rows)?;
    Some(hit.title.clone())
}

pub const MAX_APP_NAME: usize = 40;
const MANUAL_EXT: &[&str] = &["exe", "lnk", "bat", "cmd"];
const MANUAL_EXT_HINT: &str = ".exe / .lnk / .bat / .cmd";

fn clean_app_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.chars().any(|c| c.is_control()) {
        return Err("应用名字不能包含换行或控制字符".into());
    }
    if name.chars().count() > MAX_APP_NAME {
        return Err(format!("应用名字最多 {MAX_APP_NAME} 个字"));
    }
    Ok(name.to_string())
}

/// 规范化用户给的路径：去首尾空白与包裹的引号，正斜杠统一成反斜杠。
/// 只做格式整理，不改大小写、不解析 ..
fn tidy_target(raw: &str) -> String {
    let t = raw.trim();
    let t = t
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(t)
        .trim();
    t.replace('/', "\\")
}

/// 手动登记用的路径校验：绝对路径、只收 .exe / .lnk / .bat / .cmd、必须是已存在的文件。
fn validate_manual_target(target: &str) -> Result<(), String> {
    let p = Path::new(target);
    if !p.is_absolute() {
        return Err(format!(
            "要给完整路径，比如 C:\\Tools\\app.exe（现在是「{target}」）"
        ));
    }
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !MANUAL_EXT.contains(&ext.as_str()) {
        return Err(format!(
            "只收 {MANUAL_EXT_HINT} 这类程序文件（现在是「{target}」）"
        ));
    }
    let meta = std::fs::metadata(target).map_err(|_| format!("找不到这个文件：{target}"))?;
    if !meta.is_file() {
        return Err(format!("这不是一个文件：{target}"));
    }
    Ok(())
}

/// 手动添加（v0.59）：登记一个开始菜单扫不到的绿色软件 / 快捷方式。
/// 只记路径，不复制文件；名字可不填，默认取文件名（不带扩展名）。
pub fn add_manual(db: &Db, name: Option<&str>, target: &str) -> Result<App, String> {
    let target = tidy_target(target);
    if target.is_empty() {
        return Err("还没有填程序路径".into());
    }
    validate_manual_target(&target)?;
    let p = Path::new(&target);
    let derived = p
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let raw_name = match name.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(s) => s.to_string(),
        None => derived,
    };
    let name = clean_app_name(&raw_name)?;
    if name.is_empty() {
        return Err("算不出应用名字——请手填一个名字".into());
    }
    let conn = db.lock()?;
    let existing: Option<String> = conn
        .query_row(
            "SELECT name FROM apps WHERE target = ?1 COLLATE NOCASE",
            params![target],
            |r| r.get(0),
        )
        .ok();
    if let Some(old) = existing {
        return Err(format!("已经在速达里了：「{old}」"));
    }
    conn.execute(
        "INSERT INTO apps (name, kind, target, category) VALUES (?1, 'manual', ?2, NULL)",
        params![name, target],
    )
    .map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    Ok(App {
        id,
        name,
        kind: "manual".into(),
        target,
        category: None,
        launch_count: 0,
        last_launched_at: None,
        alias: None,
        pinned: false,
        hidden: false,
    })
}

/// 移除手动添加的应用（只删速达里的登记行，不碰磁盘上的程序文件）。
/// 开始菜单扫描出来的行不给从这里删——下次扫描还会回来，要藏应该等「移除扫描项」。
pub fn remove_manual(db: &Db, id: i64) -> Result<App, String> {
    let app = by_id(db, id)?.ok_or_else(|| format!("没有 id={id} 的应用"))?;
    if app.kind != "manual" {
        return Err(format!(
            "「{}」是扫描出来的，不是手动添加的——不能从这里移除",
            app.name
        ));
    }
    {
        let conn = db.lock()?;
        conn.execute("DELETE FROM apps WHERE id=?1", params![id])
            .map_err(|e| e.to_string())?;
    }
    let _ = std::fs::remove_file(crate::icons::cached_path(db, &app.target));
    Ok(app)
}

/// 编辑手动添加的条目（v0.62）：改名、换路径，或两者一起改；没传的那个字段保持原样。
/// 文件不复制也不移动，只改登记；launch_count / last_launched_at 这些使用记录保留。
/// 名字留空是错误（手动条目必须有个显示名），路径留空则是「没有填程序路径」。
pub fn update_manual(db: &Db, id: i64, name: Option<&str>, target: Option<&str>) -> Result<App, String> {
    let old = by_id(db, id)?.ok_or_else(|| format!("没有 id={id} 的应用"))?;
    if old.kind != "manual" {
        return Err(format!(
            "「{}」是扫描出来的，不是手动添加的——不能在这里改名或换路径",
            old.name
        ));
    }
    let new_name = match name {
        Some(raw) => {
            let n = clean_app_name(raw)?;
            if n.is_empty() {
                return Err("应用名字不能为空".into());
            }
            n
        }
        None => old.name.clone(),
    };
    let new_target = match target {
        Some(raw) => {
            let t = tidy_target(raw);
            if t.is_empty() {
                return Err("还没有填程序路径".into());
            }
            validate_manual_target(&t)?;
            t
        }
        None => old.target.clone(),
    };
    // 换到别的文件上要检查冲突；只是改自己的大小写不算冲突。
    if !new_target.eq_ignore_ascii_case(&old.target) {
        let conn = db.lock()?;
        let existing: Option<String> = conn
            .query_row(
                "SELECT name FROM apps WHERE id != ?1 AND target = ?2 COLLATE NOCASE",
                params![id, new_target],
                |r| r.get(0),
            )
            .ok();
        if let Some(other) = existing {
            return Err(format!("这个路径已经在速达里了：「{other}」"));
        }
    }
    let path_changed = new_target != old.target;
    {
        let conn = db.lock()?;
        conn.execute(
            "UPDATE apps SET name=?2, target=?3 WHERE id=?1",
            params![id, new_name, new_target],
        )
        .map_err(|e| e.to_string())?;
    }
    // 换了路径：旧目标的图标缓存文件删掉；新目标的缓存键变了，下次取图标会重新取。
    if path_changed {
        let _ = std::fs::remove_file(crate::icons::cached_path(db, &old.target));
    }
    let updated = by_id(db, id)?.ok_or_else(|| format!("没有 id={id} 的应用"))?;
    Ok(updated)
}

/// 拖拽导入时没加上的一个文件。
#[derive(Debug, Serialize)]
pub struct AddSkip {
    pub path: String,
    pub reason: String,
}

/// 一次拖拽导入的结果：加上的和跳过的（以及为什么）。
#[derive(Debug, Serialize)]
pub struct ImportOutcome {
    pub added: Vec<App>,
    pub skipped: Vec<AddSkip>,
}

/// 拖拽导入（v0.59）：把拖进来的文件逐个按「手动添加」登记。
/// 单个文件不合格不影响其它文件——写进 skipped 由界面汇总成一句提示。
pub fn import_paths(db: &Db, paths: &[String]) -> Result<ImportOutcome, String> {
    if paths.is_empty() {
        return Err("没有收到文件".into());
    }
    let mut added = Vec::new();
    let mut skipped = Vec::new();
    for raw in paths {
        match add_manual(db, None, raw) {
            Ok(a) => added.push(a),
            Err(reason) => skipped.push(AddSkip {
                path: raw.clone(),
                reason,
            }),
        }
    }
    Ok(ImportOutcome { added, skipped })
}

/// v0.97：速达自定义的输入。三个字段都可选：没传的那个保持原样。
/// - alias：改显示名字。去首尾空白；空串 = 清掉自定义、回到原名。最长 40 字、不能有控制字符。
/// - pinned：置顶（常用/全部里排最前）。
/// - hidden：隐藏（从 app_list / app_search / 常用 / dock 里收起；行还在，「已隐藏」区可恢复）。
/// 对扫描出来的与手动添加的条目都生效；只改速达的登记，不动磁盘上的程序文件，也不影响扫描（scan 只更新 name/category/kind）。
#[derive(Debug, Default, Clone, Deserialize)]
pub struct AppCustomize {
    #[serde(default)]
    pub alias: Option<String>,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub hidden: Option<bool>,
}

pub fn customize(db: &Db, id: i64, patch: &AppCustomize) -> Result<App, String> {
    let old = by_id(db, id)?.ok_or_else(|| format!("没有 id={id} 的应用"))?;
    let new_alias: Option<String> = match &patch.alias {
        Some(raw) => {
            let cleaned = clean_app_name(raw)?;
            if cleaned.is_empty() {
                None
            } else {
                // 与原名一字不差：不需要自定义，存 NULL 更干净。
                if cleaned == old.name { None } else { Some(cleaned) }
            }
        }
        None => old.alias.clone(),
    };
    let new_pinned = patch.pinned.unwrap_or(old.pinned);
    let new_hidden = patch.hidden.unwrap_or(old.hidden);
    let changed = new_alias != old.alias || new_pinned != old.pinned || new_hidden != old.hidden;
    if changed {
        let conn = db.lock()?;
        conn.execute(
            "UPDATE apps SET alias=?2, pinned=?3, hidden=?4 WHERE id=?1",
            params![id, new_alias, new_pinned as i64, new_hidden as i64],
        )
        .map_err(|e| e.to_string())?;
    }
    by_id(db, id)?.ok_or_else(|| format!("没有 id={id} 的应用"))
}

/// 隐藏 / 恢复的简写。
pub fn set_hidden(db: &Db, id: i64, hidden: bool) -> Result<App, String> {
    customize(db, id, &AppCustomize { alias: None, pinned: None, hidden: Some(hidden) })
}

/// 置顶 / 取消置顶的简写。
pub fn set_pinned(db: &Db, id: i64, pinned: bool) -> Result<App, String> {
    customize(db, id, &AppCustomize { alias: None, pinned: Some(pinned), hidden: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boring_filters_uninstall_and_help() {
        assert!(boring("卸载 微信"));
        assert!(boring("Uninstall VS Code"));
        assert!(boring("Readme"));
        assert!(!boring("微信"));
        assert!(!boring("Visual Studio Code"));
    }

    #[test]
    fn builtin_matches_colloquial_names() {
        assert_eq!(builtin("记事本").map(|b| b.1), Some("notepad.exe"));
        assert_eq!(builtin("Notepad").map(|b| b.1), Some("notepad.exe"));
        assert_eq!(builtin("打开记事本").map(|b| b.1), Some("notepad.exe"));
        assert_eq!(builtin("画图").map(|b| b.1), Some("mspaint.exe"));
        assert_eq!(builtin("计算器").map(|b| b.1), Some("calc.exe"));
        assert!(builtin("Excel").is_none(), "装的应用不该走内置表");
        assert!(builtin("").is_none());
    }

    #[test]
    fn scan_is_idempotent_on_target() {
        let dir = std::env::temp_dir().join(format!("helm-apps-{}", now_ms()));
        let db = crate::db::open_at(&dir, true).expect("开库");
        // 直接插两遍同样的 target，模拟两次扫描。
        for _ in 0..2 {
            let conn = db.lock().unwrap();
            let n: i64 = conn
                .query_row("SELECT COUNT(*) FROM apps WHERE target='C:/x.lnk'", [], |r| r.get(0))
                .unwrap();
            if n == 0 {
                conn.execute(
                    "INSERT INTO apps (name, kind, target) VALUES ('X', 'lnk', 'C:/x.lnk')",
                    [],
                )
                .unwrap();
            }
        }
        let conn = db.lock().unwrap();
        let n: i64 = conn.query_row("SELECT COUNT(*) FROM apps", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1, "同一个 target 不该重复建行");
        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn add_manual_validates_dedupes_and_remove_only_touches_manual_rows() {
        let dir = std::env::temp_dir().join(format!("helm-apps-manual-{}", now_ms()));
        let db = crate::db::open_at(&dir, true).expect("开库");
        let exe = dir.join("My Tool.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        let raw = exe.display().to_string();

        // 名字留空：取文件名（不带扩展名）。
        let a = add_manual(&db, None, &format!("  \"{}\"  ", raw.replace('\\', "/"))).unwrap();
        assert_eq!(a.name, "My Tool");
        assert_eq!(a.kind, "manual");
        assert_eq!(a.target, raw.replace('/', "\\"));
        assert_eq!(a.category, None);
        assert_eq!((a.launch_count, a.last_launched_at), (0, None));

        // 同一个文件（大小写不敏感）不能再加，名字照旧。
        let named = add_manual(&db, Some("  自定义名  "), &format!("{}", raw.to_uppercase())).unwrap_err();
        assert!(named.contains("已经在速达里了：「My Tool」"), "{named}");

        // 不同文件 + 自定义名字：名字去空格后入库。
        let bat = dir.join("run.bat");
        std::fs::write(&bat, b"echo hi").unwrap();
        let b = add_manual(&db, Some("  起服务  "), &bat.display().to_string()).unwrap();
        assert_eq!(b.name, "起服务");
        assert_eq!(b.kind, "manual");

        // 各种不合格的输入。
        let e = |r: Result<App, String>| r.unwrap_err();
        assert_eq!(e(add_manual(&db, None, "   ")), "还没有填程序路径");
        assert!(e(add_manual(&db, None, "notepad.exe")).contains("要给完整路径"), "相对路径");
        assert!(e(add_manual(&db, None, &format!("{}", raw))).contains("已经在速达里了"));
        let txt = dir.join("readme.txt");
        std::fs::write(&txt, b"x").unwrap();
        assert!(e(add_manual(&db, None, &txt.display().to_string())).contains("只收 .exe / .lnk / .bat / .cmd"));
        assert!(e(add_manual(&db, None, &dir.display().to_string())).contains("只收"));
        let folder = dir.join("sub.exe");
        std::fs::create_dir_all(&folder).unwrap();
        assert!(e(add_manual(&db, None, &folder.display().to_string())).contains("这不是一个文件"));
        assert!(e(add_manual(&db, None, &dir.join("gone.exe").display().to_string())).contains("找不到这个文件"));
        let long = dir.join("long.exe");
        std::fs::write(&long, b"MZ").unwrap();
        assert!(e(add_manual(&db, Some(&"长".repeat(41)), &long.display().to_string())).contains("最多 40 个字"));
        assert!(e(add_manual(&db, Some("坏\n名"), &long.display().to_string())).contains("控制字符"));
        assert_eq!(add_manual(&db, Some("   "), &long.display().to_string()).unwrap().name, "long");

        // 移除：只删 manual 行，不碰文件；扫描出来的行不给删。
        {
            let conn = db.lock().unwrap();
            conn.execute("INSERT INTO apps (name, kind, target, category) VALUES ('扫出来的', 'lnk', 'C:\\x.lnk', '工具')", []).unwrap();
        }
        let lnk = list(&db, 50).unwrap().into_iter().find(|x| x.name == "扫出来的").unwrap();
        assert!(remove_manual(&db, lnk.id).unwrap_err().contains("是扫描出来的"));
        assert_eq!(list(&db, 50).unwrap().len(), 4, "My Tool / 起服务 / long / 扫出来的");
        let removed = remove_manual(&db, b.id).unwrap();
        assert_eq!(removed.name, "起服务");
        assert!(exe.exists() && bat.exists(), "只删登记行，不删程序");
        assert_eq!(list(&db, 50).unwrap().len(), 3);
        assert!(list(&db, 50).unwrap().iter().all(|x| x.id != b.id));
        assert_eq!(remove_manual(&db, 9999).unwrap_err(), "没有 id=9999 的应用");
        drop(db);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn import_paths_adds_programs_and_reports_the_rest() {
        let dir = std::env::temp_dir().join(format!("helm-apps-import-{}", now_ms()));
        let db = crate::db::open_at(&dir, true).expect("开库");
        let exe = dir.join("绿色工具.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        let lnk = dir.join("shortcut.LNK");
        std::fs::write(&lnk, b"L").unwrap();
        let txt = dir.join("notes.txt");
        std::fs::write(&txt, b"t").unwrap();
        let p = |f: &Path| f.display().to_string();

        let out = import_paths(&db, &[p(&exe), p(&lnk), p(&txt), p(&exe), p(&dir.join("nope.exe"))]).unwrap();
        assert_eq!(out.added.len(), 2);
        assert_eq!(out.added[0].name, "绿色工具");
        assert_eq!(out.added[1].name, "shortcut");
        assert_eq!(out.added[1].target, p(&lnk), "扩展名大小写保留，kind 统一 manual");
        assert_eq!(out.skipped.len(), 3);
        assert!(out.skipped[0].reason.contains("只收"), "{}", out.skipped[0].reason);
        assert!(out.skipped[1].reason.contains("已经在速达里了"));
        assert!(out.skipped[2].reason.contains("找不到这个文件"));
        assert_eq!(list(&db, 50).unwrap().len(), 2);

        // 加上的能按名字搜到，launch 计数仍是 0。
        assert_eq!(search(&db, "绿色", 10).unwrap().len(), 1);
        assert!(import_paths(&db, &[]).unwrap_err().contains("没有收到文件"));
        drop(db);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn running_check_only_matches_executables_by_exe_name() {
        assert_eq!(exe_key_of("C:\\Windows\\System32\\notepad.exe").as_deref(), Some("notepad.exe"));
        assert_eq!(target_exe_key("  \"C:\\Apps\\TRAE CN.EXE\"  ").as_deref(), Some("trae cn.exe"));
        assert_eq!(exe_key_of("notepad.EXE").as_deref(), Some("notepad.exe"));
        assert_eq!(exe_key_of("C:\\Apps\\notes.txt"), None);
        assert_eq!(exe_key_of("C:\\Apps\\run.bat"), None);
        assert_eq!(exe_key_of("https://example.com/a.exe"), None, "URL 不当 exe");
        assert_eq!(exe_key_of(""), None);
        // 非 .lnk 的 exe 目标直接取文件名（不碰 COM）
        assert_eq!(target_exe_key("C:\\Windows\\System32\\notepad.exe").as_deref(), Some("notepad.exe"));
        assert_eq!(target_exe_key("C:\\Apps\\readme.pdf"), None);
        assert!(switch_if_running("https://example.com/").unwrap().is_none());
        assert!(switch_if_running("C:\\definitely-not-running-helm\\ghost.exe").unwrap().is_none());
    }

    #[test]
    fn pick_running_prefers_visible_non_minimized_window_in_z_order() {
        let row = |hwnd: i64, app: &str, minimized: bool| crate::perceive::Running {
            hwnd, title: format!("win-{hwnd}"), pid: hwnd as u32 * 10, app: app.to_string(), minimized,
        };
        let rows = vec![
            row(1, "Weixin.exe", true),
            row(2, "msedge.exe", false),
            row(3, "WEIXIN.EXE", false),
            row(4, "weixin.exe", false),
            row(5, "Weixin.exe", true),
        ];
        let hit = pick_running("weixin.exe", &rows).unwrap();
        assert_eq!(hit.hwnd, 3, "跳过最小化的，取 Z 序第一个没最小化的");
        assert_eq!(pick_running("msedge.exe", &rows).unwrap().hwnd, 2);
        assert!(pick_running("chrome.exe", &rows).is_none());
        // 全都最小化：取第一个最小化的（待还原）
        let only_min = vec![row(7, "Notepad.exe", true), row(8, "notepad.exe", true)];
        assert_eq!(pick_running("notepad.exe", &only_min).unwrap().hwnd, 7);
        // 进程名只按全等比，不做包含匹配
        let near = vec![row(9, "msedgewebview2.exe", false)];
        assert!(pick_running("msedge.exe", &near).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn lnk_resolves_to_target_exe_for_running_check() {
        use windows::core::{Interface, PCWSTR};
        use windows::Win32::Foundation::BOOL;
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        };
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        let dir = std::env::temp_dir().join(format!("helm-apps-lnk-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("Target App.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        let lnk = dir.join("shortcut.lnk");
        let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
        unsafe {
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            let x = wide(&exe.display().to_string());
            link.SetPath(PCWSTR(x.as_ptr())).unwrap();
            let file: IPersistFile = link.cast().unwrap();
            let l = wide(&lnk.display().to_string());
            file.Save(PCWSTR(l.as_ptr()), BOOL(1)).unwrap();
            if hr.is_ok() {
                CoUninitialize();
            }
        }
        assert!(lnk.exists());
        assert_eq!(
            target_exe_key(&lnk.display().to_string()).as_deref(),
            Some("target app.exe"),
            ".lnk 要解析到它指向的 exe"
        );
        // 不存在的快捷方式：返回 None，不 panic
        assert_eq!(target_exe_key(&dir.join("missing.lnk").display().to_string()), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn launch_reports_unknown_app_id() {
        let dir = std::env::temp_dir().join(format!("helm-apps-launch-{}", now_ms()));
        let db = crate::db::open_at(&dir, true).expect("开库");
        let err = launch(&db, 9999).unwrap_err();
        assert!(err.contains("没有 id=9999 的应用"), "{err}");
        drop(db);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn update_manual_renames_repaths_and_keeps_usage_history() {
        let dir = std::env::temp_dir().join(format!("helm-apps-edit-{}", now_ms()));
        let db = crate::db::open_at(&dir, true).expect("开库");
        let exe = dir.join("old-tool.exe");
        let exe2 = dir.join("new-tool.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        std::fs::write(&exe2, b"MZ").unwrap();
        let p = |f: &Path| f.display().to_string();
        let a = add_manual(&db, Some("旧名字"), &p(&exe)).unwrap();
        assert_eq!(a.kind, "manual");
        // 记一点使用记录：改条目不该把它清零。
        {
            let conn = db.lock().unwrap();
            conn.execute("UPDATE apps SET launch_count=7, last_launched_at=123456 WHERE id=?1", params![a.id]).unwrap();
        }
        // 只改名。
        let r = update_manual(&db, a.id, Some("  新名字  "), None).unwrap();
        assert_eq!(r.name, "新名字");
        assert_eq!(r.target, a.target);
        assert_eq!((r.launch_count, r.last_launched_at), (7, Some(123456)));
        assert_eq!((r.kind.as_str(), r.category.as_deref()), ("manual", None));
        // 只换路径（正斜杠 + 包裹引号也整理成入库风格）；名字不变。
        let quoted = format!(" \"{}\" ", p(&exe2).replace('\\', "/"));
        let r = update_manual(&db, a.id, None, Some(&quoted)).unwrap();
        assert_eq!(r.name, "新名字");
        assert_eq!(r.target, p(&exe2));
        assert_eq!(by_id(&db, a.id).unwrap().unwrap().target, p(&exe2));
        // 两者一起改。
        let r = update_manual(&db, a.id, Some("另一个"), Some(&p(&exe))).unwrap();
        assert_eq!((r.name.as_str(), r.target.as_str()), ("另一个", p(&exe).as_str()));
        // 名字不能留空、不能控制字符、不能超 40 字；路径要存在、扩展名要对、必须是文件。
        assert_eq!(update_manual(&db, a.id, Some("   "), None).unwrap_err(), "应用名字不能为空");
        assert!(update_manual(&db, a.id, Some(&"名".repeat(41)), None).unwrap_err().contains("最多 40 个字"));
        assert!(update_manual(&db, a.id, Some("坏\n名"), None).unwrap_err().contains("控制字符"));
        assert_eq!(update_manual(&db, a.id, None, Some("  ")).unwrap_err(), "还没有填程序路径");
        assert!(update_manual(&db, a.id, None, Some("gone.exe")).unwrap_err().contains("要给完整路径"));
        let txt = dir.join("readme.txt");
        std::fs::write(&txt, b"x").unwrap();
        assert!(update_manual(&db, a.id, None, Some(&p(&txt))).unwrap_err().contains("只收 .exe / .lnk / .bat / .cmd"));
        assert!(update_manual(&db, a.id, None, Some(&p(&dir.join("nope.exe")))).unwrap_err().contains("找不到这个文件"));
        let subdir = dir.join("folder.exe");
        std::fs::create_dir_all(&subdir).unwrap();
        assert!(update_manual(&db, a.id, None, Some(&p(&subdir))).unwrap_err().contains("这不是一个文件"));
        // 失败的编辑不改库。
        let same = by_id(&db, a.id).unwrap().unwrap();
        assert_eq!((same.name.as_str(), same.target.as_str()), ("另一个", p(&exe).as_str()));
        // 只改自己路径的大小写允许（同一目标不算冲突）。
        let upper = format!("{}", p(&exe).to_uppercase());
        if upper != p(&exe) {
            let r = update_manual(&db, a.id, None, Some(&upper)).unwrap();
            assert_eq!(r.target, upper);
            let _ = update_manual(&db, a.id, None, Some(&p(&exe))).unwrap();
        }
        // 换到别的应用已在用的路径：拒绝，并点名占用的那条。
        let other = add_manual(&db, Some("另一个工具"), &p(&exe2)).unwrap();
        let dup = update_manual(&db, other.id, None, Some(&p(&exe))).unwrap_err();
        assert!(dup.contains("这个路径已经在速达里了：「另一个」"), "{dup}");
        assert_eq!(by_id(&db, other.id).unwrap().unwrap().target, p(&exe2), "冲突时原条目不变");
        // 扫描出来的行不能在这里改名 / 换路径；未知 id 也要报清楚。
        {
            let conn = db.lock().unwrap();
            conn.execute("INSERT INTO apps (name, kind, target, category) VALUES ('扫出来的', 'lnk', 'C:\\x.lnk', '工具')", []).unwrap();
        }
        let lnk = list(&db, 50).unwrap().into_iter().find(|x| x.name == "扫出来的").unwrap();
        assert!(update_manual(&db, lnk.id, Some("改名"), None).unwrap_err().contains("是扫描出来的"));
        assert!(update_manual(&db, lnk.id, None, Some(&p(&exe2))).unwrap_err().contains("是扫描出来的"));
        assert_eq!(by_id(&db, lnk.id).unwrap().unwrap().name, "扫出来的");
        assert_eq!(update_manual(&db, 9999, Some("x"), None).unwrap_err(), "没有 id=9999 的应用");
        // 原文件都还在：只改登记，不复制、不移动、不删磁盘上的文件。
        assert!(exe.exists() && exe2.exists());
        drop(db);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn customize_aliases_pins_hides_and_restores_any_kind() {
        let dir = std::env::temp_dir().join(format!("helm-apps-custom-{}", now_ms()));
        let db = crate::db::open_at(&dir, true).expect("开库");
        let exe = dir.join("tool.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        let p = exe.display().to_string();
        let a = add_manual(&db, Some("老名字"), &p).unwrap();
        assert_eq!((a.alias.clone(), a.pinned, a.hidden), (None, false, false));
        assert_eq!(a.display_name(), "老名字");
        // 另外插一条扫描出来的与一条更常用的，验证排序与隐藏。
        {
            let conn = db.lock().unwrap();
            conn.execute("INSERT INTO apps (name, kind, target, category, launch_count) VALUES ('扫出来的', 'lnk', 'C:\\x.lnk', '工具', 9)", []).unwrap();
        }
        // 别名：改显示名，原 name 不变；搜索也能按别名命中。
        let r = customize(&db, a.id, &AppCustomize { alias: Some("  我的工具  ".into()), pinned: None, hidden: None }).unwrap();
        assert_eq!(r.name, "老名字");
        assert_eq!(r.alias.as_deref(), Some("我的工具"));
        assert_eq!(r.display_name(), "我的工具");
        assert_eq!(search(&db, "我的工具", 10).unwrap().len(), 1);
        assert_eq!(search(&db, "老名字", 10).unwrap().len(), 1, "原名仍能搜到");
        // 别名与原名相同 → 不存 alias；空串 → 清掉自定义。
        let r = customize(&db, a.id, &AppCustomize { alias: Some("老名字".into()), pinned: None, hidden: None }).unwrap();
        assert_eq!(r.alias, None);
        let r = customize(&db, a.id, &AppCustomize { alias: Some("新显示名".into()), pinned: None, hidden: None }).unwrap();
        assert_eq!(r.alias.as_deref(), Some("新显示名"));
        let r = customize(&db, a.id, &AppCustomize { alias: Some("   ".into()), pinned: None, hidden: None }).unwrap();
        assert_eq!(r.alias, None);
        assert_eq!(r.display_name(), "老名字");
        // 校验：控制字符 / 超 40 字；失败不改库。
        assert!(customize(&db, a.id, &AppCustomize { alias: Some("坏\n名".into()), pinned: None, hidden: None }).unwrap_err().contains("控制字符"));
        assert!(customize(&db, a.id, &AppCustomize { alias: Some("名".repeat(41)), pinned: None, hidden: None }).unwrap_err().contains("最多 40 个字"));
        assert_eq!(by_id(&db, a.id).unwrap().unwrap().alias, None);
        // 置顶：排到最前（哪怕扫出来的那条用了 9 次）。
        let before = list(&db, 50).unwrap();
        assert_eq!(before[0].name, "扫出来的");
        let r = set_pinned(&db, a.id, true).unwrap();
        assert!(r.pinned);
        let after = list(&db, 50).unwrap();
        assert_eq!(after[0].id, a.id, "置顶排最前");
        // 隐藏：从 list/search 消失，但 by_id 仍在、hidden_list 能取到，且可恢复。
        let r = set_hidden(&db, a.id, true).unwrap();
        assert!(r.hidden);
        assert!(list(&db, 50).unwrap().iter().all(|x| x.id != a.id));
        assert!(search(&db, "扫", 10).unwrap().iter().all(|x| x.id != a.id));
        assert!(by_id(&db, a.id).unwrap().is_some());
        let hid = hidden_list(&db).unwrap();
        assert_eq!(hid.len(), 1);
        assert_eq!(hid[0].id, a.id);
        // 隐藏保留置顶与别名；恢复后回来仍置顶。
        let r = set_hidden(&db, a.id, false).unwrap();
        assert!(!r.hidden);
        assert!(r.pinned);
        assert!(hidden_list(&db).unwrap().is_empty());
        assert_eq!(list(&db, 50).unwrap()[0].id, a.id);
        // 没传的字段保持原样；改 scanned 行的别名不影响 kind/name/launch_count。
        let scanned = list(&db, 50).unwrap().into_iter().find(|x| x.name == "扫出来的").unwrap();
        let r = customize(&db, scanned.id, &AppCustomize { alias: Some("扫描应用".into()), pinned: None, hidden: None }).unwrap();
        assert_eq!((r.kind.as_str(), r.name.as_str(), r.alias.as_deref(), r.launch_count), ("lnk", "扫出来的", Some("扫描应用"), 9));
        assert_eq!(scanned.display_name(), "扫出来的");
        // 未知 id。
        assert_eq!(customize(&db, 9999, &AppCustomize::default()).unwrap_err(), "没有 id=9999 的应用");
        drop(db);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[cfg(windows)]
    #[test]
    fn lnk_hints_fall_back_to_host_exe_for_appx_shortcuts() {
        let dir = std::env::temp_dir().join(format!("helm-apps-hint-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let lnk = dir.join("explorer-like.lnk");
        // 假的 AppX 型 .lnk：只有 UTF-16 的 %windir%\\explorer.exe 字样，没有标准 LinkInfo。
        let mut bytes: Vec<u8> = vec![0x4c, 0x00, 0x00, 0x00];
        for c in "%windir%\\explorer.exe".encode_utf16() {
            bytes.extend_from_slice(&c.to_le_bytes());
        }
        bytes.extend_from_slice(&[0x00, 0x00, 0x2e, 0x00, 0x65, 0x00]);
        std::fs::write(&lnk, &bytes).unwrap();
        let p = lnk.display().to_string();
        let hints = scan_lnk_exe_hints(&p);
        assert_eq!(hints, vec!["explorer.exe".to_string()]);
        assert!(target_exe_keys(&p).contains(&"explorer.exe".to_string()));
        // 不存在的快捷方式与无提示的字节：返回空，不 panic。
        assert!(target_exe_keys(&dir.join("missing.lnk").display().to_string()).is_empty());
        std::fs::write(dir.join("plain.lnk"), b"not a link").unwrap();
        assert!(target_exe_keys(&dir.join("plain.lnk").display().to_string()).is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn launchable_exe_check() {
        assert!(is_launchable_exe("C:\\Windows\\explorer.exe"));
        assert!(is_launchable_exe("  \"C:\\x.EXE\" "));
        assert!(is_launchable_exe("C:\\x\\run.bat"));
        assert!(!is_launchable_exe("C:\\Windows\\Installer\\{x}\\wsl.ico"));
        assert!(!is_launchable_exe(""));
        assert!(!is_launchable_exe("C:\\Windows\\system32\\services.msc"));
    }
}
