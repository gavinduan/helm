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
    /// v0.100：用户填写的启动参数（追加在程序自带参数之后；None/空 = 不加）。
    #[serde(default)]
    pub launch_args: Option<String>,
    /// v0.100：工作目录（None = 用程序自己的目录）。只对磁盘上存在的目录有效，由后端校验。
    #[serde(default)]
    pub launch_dir: Option<String>,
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
        launch_args: row.get(10)?,
        launch_dir: row.get(11)?,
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

#[cfg(windows)]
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

/// v0.99：非 Windows 的扫描根目录。
/// macOS：/Applications、/System/Applications、~/Applications（各自的 Utilities 由 walker 按深度找）。
/// Linux：按 XDG_DATA_HOME（缺省 ~/.local/share）与 XDG_DATA_DIRS（缺省 /usr/local/share:/usr/share）取
/// 每个数据目录下的 applications 子目录；去重，不存在的不勉强（walker 读不到就跳过）。
#[cfg(not(windows))]
fn start_menu_dirs() -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let mut out = vec![PathBuf::from("/Applications"), PathBuf::from("/System/Applications")];
        if let Some(home) = std::env::var_os("HOME") {
            if !home.is_empty() {
                out.push(PathBuf::from(home).join("Applications"));
            }
        }
        out
    }
    #[cfg(not(target_os = "macos"))]
    {
        linux_data_dirs().into_iter().map(|d| d.join("applications")).collect()
    }
}

#[cfg(windows)]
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
    #[cfg(windows)]
    for d in start_menu_dirs() {
        walk(&d, 0, &mut found);
    }
    // v0.99：macOS 扫 .app 包；Linux 扫 .desktop 入口（见 collect_mac_apps / collect_desktops 的注释）。
    #[cfg(target_os = "macos")]
    collect_mac_apps(&start_menu_dirs(), &mut found);
    #[cfg(all(not(windows), not(target_os = "macos")))]
    collect_desktops(&start_menu_dirs(), &mut found);

    // 同名去重：开始菜单里同一个应用常有两个账户/两个位置的快捷方式。
    let mut seen = HashSet::new();
    found.retain(|(name, _, _, _)| seen.insert(name.to_lowercase()));

    let conn = db.lock()?;
    // 早先扫进来的行带正斜杠（旧路径拼接留下的），它们和现在的新路径是同一个应用，
    // 留着只会让列表里出现两份同名项。删掉，下一轮按新格式重建。
    // v0.99：这只是 Windows 的历史包袱——Unix 的 target（/Applications/X.app、/usr/share/applications/x.desktop）
    // 本来就含 '/'，无条件删会把它们全部误删；所以只在 Windows 上清。
    #[cfg(windows)]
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
            "SELECT id, name, kind, target, category, launch_count, last_launched_at, alias, pinned, hidden, launch_args, launch_dir FROM apps WHERE id=?1",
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
            "SELECT id, name, kind, target, category, launch_count, last_launched_at, alias, pinned, hidden, launch_args, launch_dir FROM apps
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
            "SELECT id, name, kind, target, category, launch_count, last_launched_at, alias, pinned, hidden, launch_args, launch_dir FROM apps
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
            "SELECT id, name, kind, target, category, launch_count, last_launched_at, alias, pinned, hidden, launch_args, launch_dir FROM apps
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
    shell_open_with(target, None, None)
}

/// v0.100：带「用户填写的启动参数 / 工作目录」的 ShellExecuteW 打开。
/// - extra_args：追加在程序自带参数（.lnk 里解析出来的）之后；None/空白 = 不加。
/// - extra_dir：作为工作目录（lpDirectory）；None/空白 = 用解析出来的目录（直接起 exe 时就是程序自己的目录）。
#[cfg(windows)]
pub fn shell_open_with(target: &str, extra_args: Option<&str>, extra_dir: Option<&str>) -> Result<(), String> {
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
    let (file_s, base_params, base_dir, resolved_direct) = match resolved {
        Some(lt) if is_launchable_exe(&lt.exe) && Path::new(&lt.exe).exists() => (lt.exe, lt.args, lt.dir, true),
        // .lnk 解析不出可用的 exe：退回把 .lnk 本身交给系统激活，工作目录也交回系统。
        Some(_) => (trim_target.to_string(), String::new(), String::new(), false),
        // 根本不是 .lnk：直接就是 .exe / .bat / .cmd（手动添加的绿色软件走这里）。
        None => (trim_target.to_string(), String::new(), String::new(), true),
    };
    // v0.100：用户参数追加在程序自带参数之后；用户工作目录优先于解析出来的目录。
    let params_s = match extra_args.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(e) if base_params.trim().is_empty() => e.to_string(),
        Some(e) => format!("{} {}", base_params.trim(), e),
        None => base_params,
    };
    // v0.100：都没给工作目录时，直接起某个程序（手动添加的绿色软件、解析出的 .lnk 目标）就用
    // 程序自己所在的文件夹——不再沿用 Helm 进程的当前目录；.lnk 退回 ShellExecuteW 时仍交给系统处理。
    let dir_s = if resolved_direct {
        pick_launch_dir(extra_dir, &base_dir, &file_s)
    } else {
        extra_dir.map(|s| s.trim()).filter(|s| !s.is_empty()).unwrap_or("").to_string()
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

// 非 Windows 的 shell_open（macOS: open；Linux: gio launch / xdg-open）定义在文件后部的
// 「非 Windows 支持」区里，与启动信息的纯函数放在一起。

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
            "SELECT id, name, kind, target, category, launch_count, last_launched_at, alias, pinned, hidden, launch_args, launch_dir FROM apps WHERE id=?1",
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

    // v0.100：带用户填写的启动参数 / 工作目录时走 shell_open_with；都没填保持原来的 shell_open。
    let extra_args = app.launch_args.as_deref().filter(|s| !s.trim().is_empty());
    let extra_dir = app.launch_dir.as_deref().filter(|s| !s.trim().is_empty());
    shell_open_with(&app.target, extra_args, extra_dir)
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
/// （非 Windows 的 shell_open 不用它；保留函数定义给 Windows 行为与单测。）
#[allow(dead_code)]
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
    // v0.99：.app / .desktop 先解析出真正的可执行文件，再取文件名（见 unix_target_exe_keys）。
    unix_target_exe_keys(target)
}

#[cfg(not(windows))]
#[allow(dead_code)]
fn target_exe_key(target: &str) -> Option<String> {
    target_exe_keys(target).into_iter().next()
}

#[cfg(windows)]
fn exe_key_of(path: &str) -> Option<String> {
    let p = path.trim();
    // URL（https://…/a.exe 这种）不是本地进程，别拿文件名去碰运气。
    if p.is_empty() || p.contains("://") {
        return None;
    }
    let name = Path::new(p).file_name()?.to_string_lossy().to_lowercase();
    if name.ends_with(".exe") { Some(name) } else { None }
}

/// 非 Windows（macOS / Linux）的「进程可执行文件名（小写）」：不要求 .exe 后缀——
/// 进程 comm 可以是任意名字（code、firefox、python3…），取 file_name 小写即可。
#[cfg(not(windows))]
fn exe_key_of(path: &str) -> Option<String> {
    unix_exe_key(path)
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

/// 非 Windows：resolve_lnk_full 就是 launch_spec（.app 读 Info.plist、.desktop 读 Exec、可执行文件取自身）。
/// Windows 上 .lnk 的 IShellLinkW 完整解析保持不变；名字留着是让 launch_spec 之外的老调用点也能用。
#[cfg(not(windows))]
#[allow(dead_code)]
fn resolve_lnk_full(path: &str) -> Option<LnkTarget> {
    launch_spec(path)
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
/// Windows 的白名单扩展名。Unix 的规则不同（.app 目录 / .desktop / 执行位），见 unix_manual_exts。
#[cfg(windows)]
const MANUAL_EXT: &[&str] = &["exe", "lnk", "bat", "cmd"];
#[cfg(windows)]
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

/// 规范化用户给的路径：去首尾空白与包裹的引号；Windows 上正斜杠统一成反斜杠。
/// 只做格式整理，不改大小写、不解析 ..
/// v0.99：Unix 的路径分隔符本来就是 '/'，不能做反斜杠替换（否则 /Applications/X.app 会被弄坏）。
fn tidy_target(raw: &str) -> String {
    let t = raw.trim();
    let t = t
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(t)
        .trim();
    #[cfg(windows)]
    {
        t.replace('/', "\\")
    }
    #[cfg(not(windows))]
    {
        t.to_string()
    }
}

/// v0.100：启动参数的上限（字符）。一条命令行通常远短于这个数；留足空间又避免把离谱的长文存进去。
pub const MAX_LAUNCH_ARGS: usize = 1000;
/// v0.100：工作目录的上限（字符）。
pub const MAX_LAUNCH_DIR: usize = 500;

/// v0.100：清理启动参数。去首尾空白；空 = None（不存空串）。换行 / 控制字符直接拒（参数串是一行）。
/// 不解析、不拆词：Windows 原样交给 ShellExecuteW 的 lpParameters，Unix 启动时按 shell 规则拆成 argv。
pub fn clean_launch_args(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = raw else { return Ok(None) };
    let t = raw.trim();
    if t.is_empty() {
        return Ok(None);
    }
    if t.chars().any(|c| c.is_control()) {
        return Err("启动参数不能包含换行或控制字符".into());
    }
    if t.chars().count() > MAX_LAUNCH_ARGS {
        return Err(format!("启动参数最多 {MAX_LAUNCH_ARGS} 个字"));
    }
    Ok(Some(t.to_string()))
}

/// v0.100：清理工作目录。去首尾空白、去包裹引号；空 = None（用程序自己的目录）。
/// 给了就必须是磁盘上已经存在的文件夹（写错路径时当场说清楚，而不是等启动才失败）。
pub fn clean_launch_dir(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = raw else { return Ok(None) };
    let t = tidy_target(raw);
    if t.is_empty() {
        return Ok(None);
    }
    if t.chars().any(|c| c.is_control()) {
        return Err("工作目录不能包含换行或控制字符".into());
    }
    if t.chars().count() > MAX_LAUNCH_DIR {
        return Err(format!("工作目录最多 {MAX_LAUNCH_DIR} 个字"));
    }
    let p = Path::new(&t);
    let meta = std::fs::metadata(p).map_err(|_| format!("工作目录不存在：{t}"))?;
    if !meta.is_dir() {
        return Err(format!("工作目录不是文件夹：{t}"));
    }
    Ok(Some(t))
}

/// v0.100：把用户填的参数串按 shell 规则拆成 argv（Unix 启动用；纯函数，Windows 单测也能跑）。
/// 规则：空白分词；双引号内的空白保留，支持 \" \\ 转义；单引号内全部字面量；引号外反斜杠转义下一个字符；
/// 引号没闭合 / 末尾一个孤零零的反斜杠 → Err（说清楚是参数串的问题）。
#[allow(dead_code)]
pub fn split_args(raw: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut has = false; // 当前 token 是否已经开始（区分空串参数 "" 与没有 token）
    let mut quote: Option<char> = None;
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                } else if q == '"' && c == '\\' {
                    match chars.next() {
                        Some(n) if n == '"' || n == '\\' || n == '$' || n == '`' => cur.push(n),
                        Some(n) => { cur.push('\\'); cur.push(n); }
                        None => return Err("启动参数的引号里以反斜杠结尾，后面少了字符".into()),
                    }
                } else {
                    cur.push(c);
                }
            }
            None => {
                if c.is_whitespace() {
                    if has {
                        out.push(std::mem::take(&mut cur));
                        has = false;
                    }
                } else if c == '"' || c == '\'' {
                    quote = Some(c);
                    has = true;
                } else if c == '\\' {
                    match chars.next() {
                        Some(n) => { cur.push(n); has = true; }
                        None => return Err("启动参数以反斜杠结尾，后面少了字符".into()),
                    }
                } else {
                    cur.push(c);
                    has = true;
                }
            }
        }
    }
    if let Some(q) = quote {
        return if q == '"' {
            Err("启动参数里有一个双引号没闭合".into())
        } else {
            Err("启动参数里有一个单引号没闭合".into())
        };
    }
    if has {
        out.push(cur);
    }
    Ok(out)
}

/// 手动登记用的路径校验（Windows）：绝对路径、只收 .exe / .lnk / .bat / .cmd、必须是已存在的文件。
#[cfg(windows)]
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

/// 手动登记用的路径校验（Unix，v0.99）：绝对路径、必须存在；macOS 收 .app 包（目录）与 .sh / 任意可执行位文件，
/// Linux 收 .desktop 与任意可执行位文件；普通目录（macOS 非 .app）与没有执行位的普通文件不收。
/// 规则本体是纯函数 validate_unix_manual_target（Windows 单测也能覆盖）。
#[cfg(not(windows))]
fn validate_manual_target(target: &str) -> Result<(), String> {
    let executable = is_executable_file(Path::new(target));
    validate_unix_manual_target(target, unix_platform(), executable)
}

/// 手动添加（v0.59）：登记一个开始菜单扫不到的绿色软件 / 快捷方式。
/// 只记路径，不复制文件；名字可不填，默认取文件名（不带扩展名）。
pub fn add_manual(db: &Db, name: Option<&str>, target: &str) -> Result<App, String> {
    add_manual_with(db, name, target, None, None)
}

/// 手动添加（v0.100）：在上面基础上可带启动参数与工作目录（都可不填）。
/// args / work_dir 的校验与清理见 clean_launch_args / clean_launch_dir。
pub fn add_manual_with(
    db: &Db,
    name: Option<&str>,
    target: &str,
    args: Option<&str>,
    work_dir: Option<&str>,
) -> Result<App, String> {
    let target = tidy_target(target);
    if target.is_empty() {
        return Err("还没有填程序路径".into());
    }
    validate_manual_target(&target)?;
    let launch_args = clean_launch_args(args)?;
    let launch_dir = clean_launch_dir(work_dir)?;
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
        "INSERT INTO apps (name, kind, target, category, launch_args, launch_dir) VALUES (?1, 'manual', ?2, NULL, ?3, ?4)",
        params![name, target, launch_args, launch_dir],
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
        launch_args,
        launch_dir,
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
    update_manual_with(db, id, name, target, None, None)
}

/// v0.100：编辑手动条目的完整版——名字、路径、启动参数、工作目录都可改；没传（None）的保持原样，
/// 参数 / 工作目录传空串表示清掉。使用记录（launch_count / last_launched_at）保留。
pub fn update_manual_with(
    db: &Db,
    id: i64,
    name: Option<&str>,
    target: Option<&str>,
    args: Option<&str>,
    work_dir: Option<&str>,
) -> Result<App, String> {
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
    let new_args = match args {
        Some(raw) => clean_launch_args(Some(raw))?,
        None => old.launch_args.clone(),
    };
    let new_dir = match work_dir {
        Some(raw) => clean_launch_dir(Some(raw))?,
        None => old.launch_dir.clone(),
    };
    let path_changed = new_target != old.target;
    {
        let conn = db.lock()?;
        conn.execute(
            "UPDATE apps SET name=?2, target=?3, launch_args=?4, launch_dir=?5 WHERE id=?1",
            params![id, new_name, new_target, new_args, new_dir],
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
/// v0.100：再加 args（启动参数，空串 = 清掉）与 work_dir（工作目录，空串 = 清掉，回到程序自己的目录），
/// 扫描出来的 exe / .desktop 条目也能加启动参数。
#[derive(Debug, Default, Clone, Deserialize)]
pub struct AppCustomize {
    #[serde(default)]
    pub alias: Option<String>,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub hidden: Option<bool>,
    #[serde(default)]
    pub args: Option<String>,
    #[serde(default)]
    pub work_dir: Option<String>,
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
    let new_args: Option<String> = match &patch.args {
        Some(raw) => clean_launch_args(Some(raw))?,
        None => old.launch_args.clone(),
    };
    let new_dir: Option<String> = match &patch.work_dir {
        Some(raw) => clean_launch_dir(Some(raw))?,
        None => old.launch_dir.clone(),
    };
    let changed = new_alias != old.alias
        || new_pinned != old.pinned
        || new_hidden != old.hidden
        || new_args != old.launch_args
        || new_dir != old.launch_dir;
    if changed {
        let conn = db.lock()?;
        conn.execute(
            "UPDATE apps SET alias=?2, pinned=?3, hidden=?4, launch_args=?5, launch_dir=?6 WHERE id=?1",
            params![id, new_alias, new_pinned as i64, new_hidden as i64, new_args, new_dir],
        )
        .map_err(|e| e.to_string())?;
    }
    by_id(db, id)?.ok_or_else(|| format!("没有 id={id} 的应用"))
}

/// 隐藏 / 恢复的简写。
pub fn set_hidden(db: &Db, id: i64, hidden: bool) -> Result<App, String> {
    customize(db, id, &AppCustomize { alias: None, pinned: None, hidden: Some(hidden), ..Default::default() })
}

/// 置顶 / 取消置顶的简写。
pub fn set_pinned(db: &Db, id: i64, pinned: bool) -> Result<App, String> {
    customize(db, id, &AppCustomize { alias: None, pinned: Some(pinned), hidden: None, ..Default::default() })
}


// -------------------------------------------------------------------------------------------
// 非 Windows（macOS / Linux）的速达支持：扫描 .app / .desktop、解析启动信息、进程名归一。
//
// 下面的纯函数（解析 .desktop、读 Info.plist 文本、拼 .app 的启动信息、候选路径）一律不按平台 cfg 掉：
// Windows 上的 `cargo test --lib apps::` 也能用临时目录造假的 .app / .desktop 验证它们。
// 只有「调哪个系统程序」（open / xdg-open / sips / rsvg-convert）才按 cfg 分支。
// -------------------------------------------------------------------------------------------

/// 扫出来的一条：名字、启动目标（.lnk / .app / .desktop 的绝对路径）、分类、kind。
#[allow(dead_code)]
type FoundApp = (String, String, Option<String>, String);

/// macOS：/System/Applications 与 /System/Library 下的是系统自带应用，kind 记 system 排在后面；
/// 其余（/Applications、~/Applications 里用户装的）记 lnk。
/// 用词法规整后再比（消掉 ".."、多余斜杠），判定本身不依赖磁盘；Windows 单测传入 /System/... 写法也同样成立。
#[allow(dead_code)]
fn mac_app_is_system(app_path: &Path) -> bool {
    normalize_lexical_path(app_path).starts_with("/System/")
}

/// macOS 扫描（纯逻辑，读给定的 roots）：找 *.app 包（目录），取 stem 为名，target 是 .app 的绝对路径。
/// 最多往下钻 3 层目录；遇到 .app 就当应用包，不再往里钻。
/// category 取父目录名，但父目录是 Applications 时不分类（None）。
#[allow(dead_code)]
fn collect_mac_apps(roots: &[PathBuf], out: &mut Vec<FoundApp>) {
    fn visit(dir: &Path, depth: usize, out: &mut Vec<FoundApp>) {
        if depth > 3 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort(); // 顺序稳定：同名去重时先扫到的优先
        for p in entries {
            if !p.is_dir() {
                continue;
            }
            let is_app = p
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("app"));
            if is_app {
                let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else { continue };
                let name = stem.trim();
                if name.is_empty() || boring(name) {
                    continue;
                }
                let cat = p
                    .parent()
                    .and_then(|d| d.file_name())
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.eq_ignore_ascii_case("Applications"))
                    .map(|s| s.to_string());
                let kind = if mac_app_is_system(&p) { "system" } else { "lnk" };
                out.push((name.to_string(), p.display().to_string(), cat, kind.to_string()));
                continue;
            }
            // 普通目录（示例：/Applications/Utilities、/Applications/某厂商目录）：继续往下找，但深度封顶。
            if depth < 3 {
                visit(&p, depth + 1, out);
            }
        }
    }
    for r in roots {
        visit(r, 0, out);
    }
}

/// Linux 的 kind 简化判据：target 在 /usr/share 或 /usr/local/share 下，
/// 或 Categories 里有 Utility / System / Settings → system（排后面）；其余（~/.local、/opt 等）→ lnk。
/// 分发包装的 .desktop 几乎都在 /usr/share/applications 下，所以主体会落到 system 组；排序只影响
/// 「常用/置顶/用过次数」之后的首次展示顺序。
fn linux_entry_is_system(desktop_path: &Path, categories: &[String]) -> bool {
    let s = normalize_lexical_path(desktop_path);
    let under_system_share = s.starts_with("/usr/share/") || s.starts_with("/usr/local/share/");
    let system_category = categories
        .iter()
        .any(|c| matches!(c.as_str(), "Utility" | "System" | "Settings"));
    under_system_share || system_category
}

/// 纯函数：按词法把路径里的 "." 与 ".." 消掉（不碰文件系统、不解析符号链接）。
/// 只用于「在不在某个系统目录下」的前缀判断：/usr/share/applications/../home/a.desktop 归一成 /usr/share/home/a.desktop 再判。
/// Windows 上以 / 开头的写法照常处理（分隔符同时认 / 与 \）。结果用 / 连接。
#[allow(dead_code)]
fn normalize_lexical_path(p: &Path) -> String {
    let raw = p.to_string_lossy();
    let absolute = raw.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in raw.split(|c| c == '/' || c == '\\') {
        match seg {
            "" | "." => {}
            ".." => {
                // 绝对路径的 .. 顶到根就停；相对路径的 .. 保留（不能凭空消掉）。
                if matches!(parts.last(), Some(&last) if last != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            s => parts.push(s),
        }
    }
    let body = parts.join("/");
    if absolute {
        format!("/{body}")
    } else if body.is_empty() {
        ".".to_string()
    } else {
        body
    }
}

/// Linux 扫描（纯逻辑，读给定的 roots）：找 *.desktop（子目录最多递归 2 层）。
/// target 是 .desktop 文件的绝对路径（身份键）；名字、跳过规则都走 parse_desktop_entry。
/// category 取 Categories 的第一项，没有则 None。
#[allow(dead_code)]
fn collect_desktops(roots: &[PathBuf], out: &mut Vec<FoundApp>) {
    fn visit(dir: &Path, depth: usize, out: &mut Vec<FoundApp>) {
        if depth > 2 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                if depth < 2 {
                    visit(&p, depth + 1, out);
                }
                continue;
            }
            let is_desktop = p
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("desktop"));
            if !is_desktop {
                continue;
            }
            let Some(entry) = desktop_entry_at(&p) else { continue };
            let name = entry.name.trim();
            // 名字过滤与 Windows 扫描同一套 boring 规则；名字为空或命中则跳过。
            if name.is_empty() || boring(name) {
                continue;
            }
            let cat = entry.categories.first().cloned();
            let kind = if linux_entry_is_system(&p, &entry.categories) { "system" } else { "lnk" };
            out.push((name.to_string(), p.display().to_string(), cat, kind.to_string()));
        }
    }
    for r in roots {
        visit(r, 0, out);
    }
}

/// 非 Windows 的完整启动信息。比 LnkTarget 多带 argv 向量和 Terminal 标记：
/// Linux 的 .desktop 靠它们决定怎么起进程（Terminal=true 要在终端里跑）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchInfo {
    /// argv[0]：macOS = .app/Contents/MacOS/<CFBundleExecutable>；Linux = Exec 的程序（裸命令名已按 PATH 解析）；
    /// 手动添加的普通可执行文件 / 脚本就是它自己的绝对路径。
    pub program: String,
    /// argv[1..]：已去掉 %f %F %u %U %i %c %k 等字段码。
    pub args: Vec<String>,
    /// 工作目录：Linux 取 .desktop 的 Path=（没有就是空串）；macOS 取 Contents/MacOS。
    pub dir: String,
    /// Linux .desktop 的 Terminal=true（macOS 恒为 false）。
    pub terminal: bool,
    /// 图标信息：Linux 是 .desktop 的 Icon= 原值；macOS 是实际存在的 .icns 路径（没有则 None）。
    pub icon: Option<String>,
}

/// .desktop 的 [Desktop Entry] 段解析结果（纯数据）。
/// 只有在 Hidden / NoDisplay / Type / Exec / Name 都合格时 parse_desktop_entry 才会给出值。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DesktopEntry {
    /// 显示名：Name[zh_CN] 优先，其次 Name。
    pub(crate) name: String,
    /// Exec 拆好的 argv：argv[0] 是程序（可能仍是裸命令名），其余是参数（字段码已去）。
    pub(crate) argv: Vec<String>,
    /// Icon= 原值（可能是主题图标名，也可能是绝对路径）。
    pub(crate) icon: Option<String>,
    /// Path= 工作目录（没有则空串）。
    pub(crate) dir: String,
    pub(crate) terminal: bool,
    /// Categories= 按 ';' 拆出的非空项，保持原顺序。
    pub(crate) categories: Vec<String>,
}

/// .desktop 字符串值的转义：\s 空格、\n 换行、\t 制表、\r 回车、\\ 反斜杠。
fn unescape_desktop(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// 去掉 Exec 参数里的字段码：%f %F %u %U %i %c %k %d %D %n %N %v %m %V %o 都直接删；%% 还原成字面 %。
/// （%i 在规范里会展开成两个参数；这里按「去占位符」的简化口径直接去掉。）
fn strip_field_codes(arg: &str) -> String {
    let mut out = String::with_capacity(arg.len());
    let mut chars = arg.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.peek().copied() {
            Some('%') => {
                chars.next();
                out.push('%');
            }
            Some(n) if n.is_ascii_alphabetic() => {
                chars.next();
            }
            _ => out.push('%'),
        }
    }
    out
}

/// 按 .desktop 的 Exec 规则拆 argv：支持单/双引号、引号外与双引号内的反斜杠转义；
/// 拆完再去掉字段码并丢弃空参数。
fn split_exec_args(exec: &str) -> Vec<String> {
    let mut raw: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut has_token = false;
    let mut quote: Option<char> = None;
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                } else if c == '\\' && q == '"' {
                    // 双引号内只把 \" \` \$ \\ 当转义；其余反斜杠原样保留。
                    match chars.peek().copied() {
                        Some(n @ ('"' | '`' | '$' | '\\')) => {
                            cur.push(n);
                            chars.next();
                        }
                        _ => cur.push('\\'),
                    }
                } else {
                    cur.push(c);
                }
            }
            None => {
                if c == '\\' {
                    if let Some(n) = chars.next() {
                        cur.push(n);
                        has_token = true;
                    }
                } else if c == '\'' || c == '"' {
                    quote = Some(c);
                    has_token = true;
                } else if c.is_whitespace() {
                    if has_token {
                        raw.push(std::mem::take(&mut cur));
                        has_token = false;
                    }
                } else {
                    cur.push(c);
                    has_token = true;
                }
            }
        }
    }
    if has_token {
        raw.push(cur);
    }
    raw.iter()
        .map(|a| strip_field_codes(a))
        .filter(|a| !a.is_empty())
        .collect()
}

/// 去掉 `Exec=env VAR=x /usr/bin/app` 这种前缀（Ubuntu 的桌面集成常用它套一层环境变量）。
/// 先删掉 env 本身，再删掉紧随其后的 KEY=VALUE（以及 -i / --）。
fn strip_env_wrapper(mut argv: Vec<String>) -> Vec<String> {
    loop {
        let Some(first) = argv.first() else { break };
        if first != "env" && !first.ends_with("/env") {
            break;
        }
        argv.remove(0);
        while let Some(next) = argv.first() {
            let is_assignment = next.split_once('=').is_some_and(|(k, _)| {
                !k.is_empty()
                    && !k.chars().next().unwrap().is_ascii_digit()
                    && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            });
            if is_assignment || next == "-i" || next == "--" {
                argv.remove(0);
            } else {
                break;
            }
        }
    }
    argv
}

/// 解析 .desktop 文本里的 [Desktop Entry] 段（纯函数）。跳过规则：
/// Hidden=true / NoDisplay=true / Type!=Application / 没有 Exec / 名字为空。
/// Name 优先 Name[zh_CN]，没有或为空时退到 Name。
/// 其它段（[Desktop Action xxx] 右键菜单动作）里的键不参与主入口解析。
#[allow(dead_code)]
pub(crate) fn parse_desktop_entry(text: &str) -> Option<DesktopEntry> {
    let mut in_entry = false;
    let mut name: Option<String> = None;
    let mut name_zh: Option<String> = None;
    let mut exec: Option<String> = None;
    let mut icon: Option<String> = None;
    let mut workdir: Option<String> = None;
    let mut terminal = false;
    let mut hidden = false;
    let mut no_display = false;
    let mut entry_type = String::new();
    let mut categories: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim();
        let value = value.trim();
        match key {
            "Name" => name = Some(unescape_desktop(value)),
            "Name[zh_CN]" => name_zh = Some(unescape_desktop(value)),
            // Exec 的引号与反斜杠交给 split_exec_args，这里不做字符串转义。
            "Exec" => exec = Some(value.to_string()),
            "Icon" => icon = Some(unescape_desktop(value)),
            "Path" => workdir = Some(unescape_desktop(value)),
            "Terminal" => terminal = value.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = value.eq_ignore_ascii_case("true"),
            "NoDisplay" => no_display = value.eq_ignore_ascii_case("true"),
            "Type" => entry_type = value.to_string(),
            "Categories" => {
                categories = value
                    .split(';')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            _ => {}
        }
    }
    if hidden || no_display || entry_type != "Application" {
        return None;
    }
    let argv = strip_env_wrapper(split_exec_args(exec.as_deref()?));
    if argv.is_empty() {
        return None;
    }
    let display = match name_zh {
        Some(s) if !s.trim().is_empty() => s.trim().to_string(),
        _ => name.unwrap_or_default().trim().to_string(),
    };
    if display.is_empty() {
        return None;
    }
    Some(DesktopEntry {
        name: display,
        argv,
        icon: icon.filter(|s| !s.trim().is_empty()),
        dir: workdir.unwrap_or_default(),
        terminal,
        categories,
    })
}

/// 读一个 .desktop 文件并解析（不是 UTF-8 的字节按替换字符处理，不 panic）。
#[allow(dead_code)]
fn desktop_entry_at(path: &Path) -> Option<DesktopEntry> {
    let bytes = std::fs::read(path).ok()?;
    parse_desktop_entry(&String::from_utf8_lossy(&bytes))
}

/// 给 icons 模块用：读 .desktop 的 Icon= 原值（只读 [Desktop Entry] 段）。
#[allow(dead_code)]
pub(crate) fn desktop_icon_value(path: &Path) -> Option<String> {
    desktop_entry_at(path)?.icon
}

/// 解 XML 实体：&amp; &lt; &gt; &quot; &apos; 以及数字引用 &#65; / &#x41;。认不出的实体原样保留。
fn decode_xml_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let tail = &rest[amp + 1..];
        let decoded = tail.find(';').and_then(|semi| {
            let ent = &tail[..semi];
            let ch = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                    u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
                }
                _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            ch.map(|ch| (ch, semi))
        });
        match decoded {
            Some((ch, semi)) => {
                out.push(ch);
                rest = &tail[semi + 1..];
            }
            None => {
                out.push('&');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

/// 从 XML plist 文本里取某个字符串键（<key>K</key> 后跟 <string>V</string>）。
/// 只认字符串型值；二进制 plist 或值不是字符串时返回 None，由调用方回退。
fn plist_string(text: &str, key: &str) -> Option<String> {
    let mut rest = text;
    let mut pending: Option<&str> = None;
    while let Some(lt) = rest.find('<') {
        let after = &rest[lt..];
        if let Some(c) = after.strip_prefix("<!--") {
            // 注释：整段跳过
            let e = c.find("-->")?;
            rest = &c[e + 3..];
            continue;
        }
        let gt = after.find('>')?;
        let tag = &after[1..gt];
        let tail = &after[gt + 1..];
        if tag == "key" {
            let e = tail.find("</key>")?;
            pending = Some(tail[..e].trim());
            rest = &tail[e + 6..];
        } else if tag == "string" {
            let e = tail.find("</string>")?;
            if pending == Some(key) {
                return Some(decode_xml_entities(tail[..e].trim()));
            }
            pending = None;
            rest = &tail[e + 9..];
        } else {
            // 其它类型（true/false/integer/dict/array/data…）：上一个键的值不是字符串。
            // 声明（<?…?>）与 DOCTYPE（<!…>）不改 pending。
            if !tag.starts_with('!') && !tag.starts_with('?') {
                pending = None;
            }
            rest = tail;
        }
    }
    None
}

/// Info.plist 文本 → Contents/Resources 下的图标文件名。
/// CFBundleIconFile 缺省或为空用 AppIcon；没带 .icns 后缀时补上；只取文件名部分（防 ../ 之类）。
fn macos_icon_filename(plist_text: &str) -> String {
    let raw = plist_string(plist_text, "CFBundleIconFile").unwrap_or_default();
    let raw = raw.trim().trim_matches('"');
    let base = raw.rsplit('/').next().unwrap_or("").trim();
    let base = if base.is_empty() || base == "." || base == ".." { "AppIcon" } else { base };
    if base.to_lowercase().ends_with(".icns") {
        base.to_string()
    } else {
        format!("{base}.icns")
    }
}

/// .app 的图标候选：Contents/Resources/<CFBundleIconFile>.icns（缺省 AppIcon.icns）排第一，
/// 其后是 Resources 里其余 *.icns（按名字排序，保证稳定）。存在与否由调用方判断。
#[allow(dead_code)]
fn macos_icon_candidates_for(app_dir: &Path) -> Vec<PathBuf> {
    let resources = app_dir.join("Contents").join("Resources");
    let plist = std::fs::read(app_dir.join("Contents").join("Info.plist"))
        .map(|b| String::from_utf8_lossy(&b).to_string())
        .unwrap_or_default();
    let mut out: Vec<PathBuf> = vec![resources.join(macos_icon_filename(&plist))];
    if let Ok(rd) = std::fs::read_dir(&resources) {
        let mut extra: Vec<String> = rd
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.to_lowercase().ends_with(".icns"))
            .collect();
        extra.sort();
        for n in extra {
            let p = resources.join(n);
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// 给 icons 模块用：与启动信息共用同一份图标候选顺序，不在两处各写一遍。
#[allow(dead_code)]
pub(crate) fn macos_app_icon_candidates(app_dir: &Path) -> Vec<PathBuf> {
    macos_icon_candidates_for(app_dir)
}

/// 回退猜主程序：恰好只有一个可执行候选才用它；没有可执行位但恰好只有一个普通文件时也用它；
/// 其余（0 个或多个）不猜，返回 None。
#[allow(dead_code)]
fn pick_sole_executable(execs: &[String], files: &[String]) -> Option<String> {
    if execs.len() == 1 {
        return Some(execs[0].clone());
    }
    if execs.is_empty() && files.len() == 1 {
        return Some(files[0].clone());
    }
    None
}

/// 列出 Contents/MacOS 里的普通文件，挑出可执行位（Unix）的那些，交给 pick_sole_executable。
#[allow(dead_code)]
fn macos_exec_fallback(macos_dir: &Path) -> Option<String> {
    let rd = std::fs::read_dir(macos_dir).ok()?;
    let mut names: Vec<String> = Vec::new();
    let mut execs: Vec<String> = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        let Ok(meta) = std::fs::metadata(&p) else { continue };
        if !meta.is_file() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        if is_executable_file(&p) {
            execs.push(name.clone());
        }
        names.push(name);
    }
    pick_sole_executable(&execs, &names)
}

/// 给定 .app 包：先读 Contents/Info.plist 的 CFBundleExecutable（且 Contents/MacOS/<它> 确实存在）；
/// 读不到（二进制 plist / 缺键 / 文件不在）才退到 Contents/MacOS 的唯一可执行候选。
/// 返回的是 MacOS 目录下的可执行文件名（不是完整路径）。
#[allow(dead_code)]
fn macos_bundle_executable(app_dir: &Path) -> Option<String> {
    let contents = app_dir.join("Contents");
    let macos = contents.join("MacOS");
    if let Ok(bytes) = std::fs::read(contents.join("Info.plist")) {
        let text = String::from_utf8_lossy(&bytes);
        if let Some(name) = plist_string(&text, "CFBundleExecutable") {
            let name = name.trim();
            if !name.is_empty()
                && !name.contains('/')
                && name != "."
                && name != ".."
                && macos.join(name).is_file()
            {
                return Some(name.to_string());
            }
        }
    }
    macos_exec_fallback(&macos)
}

/// 读一个 .app 包，算出它的主可执行文件 / 工作目录 / 图标。只读这个目录本身，不依赖真实 macOS，
/// 所以 Windows 上的单测也能用临时目录造一个假 .app 来验证。
#[allow(dead_code)]
fn macos_app_launch_info(app_dir: &Path) -> Option<LaunchInfo> {
    let contents = app_dir.join("Contents");
    let exe_name = macos_bundle_executable(app_dir)?;
    let macos = contents.join("MacOS");
    let exe = macos.join(exe_name);
    if !exe.is_file() {
        return None;
    }
    let icon = macos_icon_candidates_for(app_dir).into_iter().find(|p| p.is_file());
    Some(LaunchInfo {
        program: exe.display().to_string(),
        args: Vec::new(),
        dir: macos.display().to_string(),
        terminal: false,
        icon: icon.map(|p| p.display().to_string()),
    })
}

/// 可执行的普通文件：存在、是文件；Unix 上还要求权限位有执行位（0o111 任一）。
/// 非 Unix 上只给 Windows 测试用（没有执行位概念，是普通文件即算）。
fn is_executable_file(p: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(p) else { return false };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// 在给定的 PATH 值里按目录顺序找裸命令名（与 which 的朴素做法一致：只认可执行普通文件）。
/// 命令名带路径分隔符（含 '/' 或 '\\'）或为空时不找，返回 None。
#[allow(dead_code)]
fn find_in_path_in(cmd: &str, path_var: &std::ffi::OsStr) -> Option<PathBuf> {
    if cmd.is_empty() || cmd.contains('/') || cmd.contains('\\') {
        return None;
    }
    for dir in std::env::split_paths(path_var) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let cand = dir.join(cmd);
        if is_executable_file(&cand) {
            return Some(cand);
        }
    }
    None
}

/// which：裸命令名在当前 PATH 里找；已经带路径的（含 '/' 或 '\\'）原样保留；
/// 找不到时保留裸命令名（进程名仍然可以拿它去匹配）。
#[allow(dead_code)]
fn resolve_program_in(program: &str, path_var: Option<&std::ffi::OsStr>) -> String {
    if program.contains('/') || program.contains('\\') {
        return program.to_string();
    }
    let Some(pv) = path_var else { return program.to_string() };
    match find_in_path_in(program, pv) {
        Some(p) => p.display().to_string(),
        None => program.to_string(),
    }
}

/// 同 resolve_program_in，PATH 取当前进程环境。只在真正读 .desktop 的 Unix 运行期用到。
#[allow(dead_code)]
fn resolve_program(program: &str) -> String {
    let pv = std::env::var_os("PATH");
    resolve_program_in(program, pv.as_deref())
}

/// 把 argv[1..] 拼回一条可读的参数串：含空白 / 引号 / 反斜杠的参数用双引号包起来并转义。
/// （Windows 的 LnkTarget.args 就是一条字符串；Unix 要精确 argv 时请用 LaunchInfo。）
fn join_exec_args(args: &[String]) -> String {
    args.iter()
        .map(|a| {
            if a.is_empty() || a.chars().any(|c| c.is_whitespace() || c == '"' || c == '\'' || c == '\\') {
                let mut s = String::with_capacity(a.len() + 2);
                s.push('"');
                for ch in a.chars() {
                    if ch == '"' || ch == '\\' {
                        s.push('\\');
                    }
                    s.push(ch);
                }
                s.push('"');
                s
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// 读一个 .desktop：Exec 的程序按 PATH 解析（裸命令名 → 绝对路径，找不到保留原名），
/// 参数向量、工作目录（Path=）、Terminal、Icon 一并带上。解析失败 / 被隐藏返回 None。
#[allow(dead_code)]
fn linux_desktop_launch_info(desktop_path: &Path) -> Option<LaunchInfo> {
    let entry = desktop_entry_at(desktop_path)?;
    let (program, rest) = entry.argv.split_first()?;
    Some(LaunchInfo {
        program: resolve_program(program),
        args: rest.to_vec(),
        dir: entry.dir.clone(),
        terminal: entry.terminal,
        icon: entry.icon.clone(),
    })
}

/// 非 Windows 的启动信息（不按编译平台 cfg 掉：Windows 上的单测也走同一条纯逻辑）。
/// .app → Info.plist / Contents/MacOS；.desktop → Exec；普通可执行文件 / 脚本 → 它自己。
#[allow(dead_code)]
fn unix_launch_info(target: &str) -> Option<LaunchInfo> {
    let t = target.trim();
    if t.is_empty() {
        return None;
    }
    let p = Path::new(t);
    let lower = t.to_lowercase();
    if lower.ends_with(".app") {
        return macos_app_launch_info(p);
    }
    if lower.ends_with(".desktop") {
        return linux_desktop_launch_info(p);
    }
    if p.is_file() {
        return Some(LaunchInfo {
            program: t.to_string(),
            args: Vec::new(),
            dir: p.parent().map(|d| d.display().to_string()).unwrap_or_default(),
            terminal: false,
            icon: None,
        });
    }
    None
}

/// Unix 口径的进程名：取 file_name 小写（任何名字都收：app、desktop 解析出的可执行名、脚本名……）。
/// URL 不是本地进程（与 Windows 的 exe_key_of 同规则），空串 / 以 / 结尾没有文件名 → None。
#[allow(dead_code)]
fn unix_exe_key(path: &str) -> Option<String> {
    let p = path.trim().trim_matches('"');
    if p.is_empty() || p.contains("://") {
        return None;
    }
    let name = Path::new(p).file_name()?.to_string_lossy().to_lowercase();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// 非 Windows 的「目标 → 进程名候选」：.app / .desktop 先经启动信息解析拿到真正的可执行文件，
/// 再取它的 file_name 小写；其余目标（可执行文件、.sh）直接取 file_name 小写。
/// 解析不出来时退回目标自身的文件名（一般不会命中任何进程名，不误伤正在运行的其它程序）。
#[allow(dead_code)]
fn unix_target_exe_keys(target: &str) -> Vec<String> {
    let t = target.trim().trim_matches('"');
    if t.is_empty() {
        return Vec::new();
    }
    let lower = t.to_lowercase();
    if lower.ends_with(".app") || lower.ends_with(".desktop") {
        if let Some(info) = unix_launch_info(t) {
            if let Some(k) = unix_exe_key(&info.program) {
                return vec![k];
            }
        }
    }
    unix_exe_key(t).into_iter().collect()
}

/// 非 Windows 的完整启动信息（macOS / Linux 通用）：调用方要拿参数向量、Terminal、图标值时用它。
/// 返回 None = 路径不存在或解析不出来。
#[allow(dead_code)]
pub fn launch_info(target: &str) -> Option<LaunchInfo> {
    unix_launch_info(target)
}

/// 用 argv 直接起程序（不经过 open / xdg-open）的命令构造（纯函数）：
/// - 普通程序 / 脚本：argv 原样；
/// - Terminal=true（Linux .desktop）：x-terminal-emulator -e <argv...>；
///   有些终端（gnome-terminal、konsole、xfce4-terminal）的 -e 只收一个字符串，所以再做一次 shell 转义拼成单参数。
///   找不到 x-terminal-emulator 时退 $TERMINAL，再退 xterm。
#[allow(dead_code)]
fn terminal_argv(program: &str, args: &[String], terminal: bool) -> Vec<String> {
    let mut argv = Vec::with_capacity(args.len() + 1);
    argv.push(program.to_string());
    argv.extend(args.iter().cloned());
    if !terminal {
        return argv;
    }
    let term = ["x-terminal-emulator", "xterm"]
        .iter()
        .find(|t| find_on_path(t))
        .map(|t| t.to_string())
        .or_else(|| std::env::var("TERMINAL").ok().filter(|t| !t.trim().is_empty()))
        .unwrap_or_else(|| "xterm".to_string());
    let mut out = vec![term, "-e".to_string()];
    out.push(join_exec_args(&argv));
    out
}

/// 精确 argv 的拉起（不经过 desktop 的 .desktop，不经 open/xdg-open）：macOS 直接起 .app 内的可执行文件，
/// 并把它放在正确的工作目录；Linux 起 Exec 的程序（Terminal=true 套终端）。
/// launch() 在没填启动参数 / 工作目录时走 shell_open（open / gio launch / xdg-open）；
/// 填了就走 unix_launch_info_spawn（本函数的展开版），这个函数留给调用方需要精确参数时用。
#[allow(dead_code)]
pub fn launch_info_spawn(info: &LaunchInfo) -> Result<(), String> {
    if info.program.trim().is_empty() {
        return Err("没有可执行的程序路径".into());
    }
    let dir = if info.dir.is_empty() { None } else { Some(info.dir.as_str()) };
    if info.terminal {
        let argv = terminal_argv(&info.program, &info.args, true);
        let (prog, rest) = argv.split_first().ok_or_else(|| "没有可执行的程序路径".to_string())?;
        return spawn_detached(prog, rest, dir);
    }
    spawn_detached(&info.program, &info.args, dir)
}

/// 启动信息解析（与 Windows 的 resolve_lnk_full 同一形状）：
/// Windows：.lnk 走 IShellLinkW；其余本地目标（exe 等）直接当可执行文件、参数为空。
/// macOS：.app → Contents/MacOS/<CFBundleExecutable>；Linux：.desktop → Exec 的程序（裸命令名经 PATH 解析）。
/// Unix 的 args 是带引号转义的参数串；需要精确 argv / Terminal 请用 launch_info。
#[allow(dead_code)]
pub fn launch_spec(target: &str) -> Option<LnkTarget> {
    #[cfg(windows)]
    {
        let t = target.trim().trim_matches('"');
        if t.is_empty() {
            return None;
        }
        if t.to_lowercase().ends_with(".lnk") {
            return resolve_lnk_full(t);
        }
        Some(LnkTarget { exe: t.to_string(), args: String::new(), dir: String::new() })
    }
    #[cfg(not(windows))]
    {
        let info = unix_launch_info(target)?;
        Some(LnkTarget { exe: info.program, args: join_exec_args(&info.args), dir: info.dir })
    }
}


/// 在 PATH 里找裸命令名（只要布尔值：Linux 判断有没有 gio 用）。纯函数 find_in_path_in 做实际查找。
#[allow(dead_code)]
fn find_on_path(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|pv| find_in_path_in(cmd, &pv).is_some())
}

#[allow(dead_code)]
/// 不阻塞地起一个外部程序：stdin/stdout/stderr 全接空，不等它结束。
/// 只做 spawn（拿不到退出码是预期：open / xdg-open / gio launch 会把请求转交给桌面会话后立刻返回）。
/// spawn 成功就往返回 Ok；spawn 失败（命令不在 PATH、没有权限、工作目录不存在）给中文 Err。
fn spawn_detached(program: &str, args: &[String], dir: Option<&str>) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(d) = dir {
        if !d.is_empty() {
            cmd.current_dir(d);
        }
    }
    cmd.spawn().map(|_| ()).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("找不到系统程序 {program}（请确认它已安装并在 PATH 里）")
        } else {
            format!("运行 {program} 失败：{e}")
        }
    })
}

/// 决定用哪个系统程序打开目标（纯决策，不真正起进程；Windows 单测也能覆盖 macOS / Linux 两条规则）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum OpenPlatform {
    Macos,
    Linux,
}

/// 返回 (程序, 参数, 工作目录)。
/// - 手动添加的可执行文件 / .sh 脚本（有可执行位的普通文件，且不是 .app / .desktop）：直接执行它自己——
///   `open` / `xdg-open` 会把脚本交给编辑器打开，不是「启动」。
/// - macOS：`open -- <path>`，.app 包与普通文件 / 目录都走它。`--` 防止以 - 开头的名字被当成选项。
/// - Linux：.desktop 用 `gio launch <path>`（按桌面规范解析 Exec / Path / Terminal，真正启动该应用；
///   xdg-open 对 .desktop 在不少桌面环境只是文本打开）——没有 gio 才退 `xdg-open`；
///   其它（目录、文件）`xdg-open <path>`。
#[allow(dead_code)]
fn open_command_for(platform: OpenPlatform, target: &str, has_gio: bool) -> Result<(String, Vec<String>, Option<String>), String> {
    let executable = is_executable_file(Path::new(target.trim()));
    open_command_decide(platform, target, has_gio, executable)
}

/// open_command_for 的纯决策部分：要不要「直接执行它自己」由调用方按执行位算好传进来（executable）。
/// 这样判定规则不依赖宿主文件系统（Windows 单测没有 Unix 执行位，也能验证两条平台的全部选择）。
#[allow(dead_code)]
fn open_command_decide(platform: OpenPlatform, target: &str, has_gio: bool, executable: bool) -> Result<(String, Vec<String>, Option<String>), String> {
    let t = target.trim();
    if t.is_empty() {
        return Err("没有可打开的路径".into());
    }
    let lower = t.to_lowercase();
    // .desktop / .app 的目录包本身不是「直接执行的二进制」；普通可执行文件 / 脚本（有执行位）才直接起自己。
    // macOS 上手动登记的可执行文件 / .sh 也走这一条：open 会把脚本交给编辑器打开，不是「启动」。
    if executable {
        let dir = Path::new(t).parent().map(|d| d.display().to_string()).unwrap_or_default();
        return Ok((t.to_string(), Vec::new(), Some(dir)));
    }
    match platform {
        OpenPlatform::Macos => Ok(("open".to_string(), vec!["--".to_string(), t.to_string()], None)),
        OpenPlatform::Linux => {
            if lower.ends_with(".desktop") && has_gio {
                return Ok(("gio".to_string(), vec!["launch".to_string(), t.to_string()], None));
            }
            Ok(("xdg-open".to_string(), vec![t.to_string()], None))
        }
    }
}

/// macOS 的速达拉起：`open` 接手 .app 与文件；手动登记的可执行文件 / 脚本直接起自己。
#[cfg(target_os = "macos")]
pub fn shell_open(target: &str) -> Result<(), String> {
    shell_open_with(target, None, None)
}

/// v0.100：带启动参数 / 工作目录的 Unix 拉起（macOS 与 Linux 共用同一份实现）。
/// - 都没填：走原来的 shell_open 规则（.app 用 open、.desktop 用 gio launch / xdg-open、可执行文件直接起）。
/// - 填了任意一个：按 unix_launch_info 的精确 argv 拉起（.app → Contents/MacOS/<exe>、.desktop → Exec、
///   可执行文件 → 它自己），用户参数经 split_args 拆成 argv 追加在自带参数之后，工作目录优先用用户填的。
#[cfg(target_os = "macos")]
pub fn shell_open_with(target: &str, extra_args: Option<&str>, extra_dir: Option<&str>) -> Result<(), String> {
    let extra_args = extra_args.map(|s| s.trim()).filter(|s| !s.is_empty());
    let extra_dir = extra_dir.map(|s| s.trim()).filter(|s| !s.is_empty());
    if extra_args.is_none() && extra_dir.is_none() {
        let (program, args, dir) = open_command_for(OpenPlatform::Macos, target, false)?;
        return spawn_detached(&program, &args, dir.as_deref());
    }
    unix_launch_info_spawn(target, extra_args, extra_dir)
}

/// v0.100：决定实际使用的工作目录。优先级：用户填的 > 程序自带 / 解析出的目录（非空）> 程序自己所在的文件夹。
/// 绿色软件（往往带一堆同级数据文件）不填工作目录时就在自己目录里跑，不再沿用 Helm 的当前目录。
#[allow(dead_code)]
fn pick_launch_dir(extra_dir: Option<&str>, base_dir: &str, program: &str) -> String {
    if let Some(d) = extra_dir.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        return d.to_string();
    }
    if !base_dir.trim().is_empty() {
        return base_dir.to_string();
    }
    Path::new(program.trim_matches('"'))
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

/// v0.100：把「目标 + 用户参数 + 工作目录」变成一次精确 argv 拉起（纯逻辑：只读文件系统，不按平台 cfg 掉，Windows 单测也能跑）。
/// 规则见 shell_open_with（macOS）。
#[allow(dead_code)]
fn unix_launch_info_spawn(target: &str, extra_args: Option<&str>, extra_dir: Option<&str>) -> Result<(), String> {
    let info = unix_launch_info(target).ok_or_else(|| format!("找不到可启动的程序：{}", target.trim()))?;
    let mut args = info.args.clone();
    if let Some(raw) = extra_args {
        args.extend(split_args(raw)?);
    }
    // v0.100：工作目录优先级 —— 用户填的 > 程序自带（.desktop 的 Path= / .app 的 MacOS 目录）> 程序自己所在的文件夹。
    let dir = pick_launch_dir(extra_dir, &info.dir, &info.program);
    let dir = if dir.is_empty() { None } else { Some(dir.as_str()) };
    if info.terminal {
        let argv = terminal_argv(&info.program, &args, true);
        let (prog, rest) = argv.split_first().ok_or_else(|| "没有可执行的程序路径".to_string())?;
        return spawn_detached(prog, rest, dir);
    }
    spawn_detached(&info.program, &args, dir)
}

/// Linux（以及其它 Unix）的速达拉起：见 open_command_for。
/// gio 存在但 `gio launch` 起不来（比如 PATH 里是个坏 shim）时，退 xdg-open 再试一次。
#[cfg(all(not(windows), not(target_os = "macos")))]
pub fn shell_open(target: &str) -> Result<(), String> {
    shell_open_with(target, None, None)
}

/// v0.100：带启动参数 / 工作目录的 Linux 拉起。都没填走原来的 gio launch / xdg-open / 直接执行规则；
/// 填了任意一个 → 精确 argv（.desktop 的 Exec 参数 + 用户参数；AppImage / 可执行文件直接起自己）。
#[cfg(all(not(windows), not(target_os = "macos")))]
pub fn shell_open_with(target: &str, extra_args: Option<&str>, extra_dir: Option<&str>) -> Result<(), String> {
    let extra_args = extra_args.map(|s| s.trim()).filter(|s| !s.is_empty());
    let extra_dir = extra_dir.map(|s| s.trim()).filter(|s| !s.is_empty());
    if extra_args.is_none() && extra_dir.is_none() {
        let has_gio = find_on_path("gio");
        let (program, args, dir) = open_command_for(OpenPlatform::Linux, target, has_gio)?;
        return match spawn_detached(&program, &args, dir.as_deref()) {
            Ok(()) => Ok(()),
            Err(e) if program == "gio" => {
                let t = target.trim().to_string();
                spawn_detached("xdg-open", &[t], None).map_err(|e2| format!("{e}；xdg-open 也失败：{e2}"))
            }
            Err(e) => Err(e),
        };
    }
    unix_launch_info_spawn(target, extra_args, extra_dir)
}

/// Unix 的 XDG 数据目录列表（纯函数，给定环境值）：用户目录在前，去重、只留绝对路径。
/// XDG_DATA_HOME（缺省 ~/.local/share）→ XDG_DATA_DIRS（缺省 /usr/local/share:/usr/share）。
/// 速达扫描用它的 <share>/applications；图标查找用它的 <share>/icons 与 <share>/pixmaps。
#[allow(dead_code)]
pub(crate) fn linux_data_dirs_from(
    data_dirs: Option<&str>,
    home: Option<&std::ffi::OsStr>,
    data_home: Option<&std::ffi::OsStr>,
) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    // 注意：XDG 的值按 Unix 语义判断「以 / 开头」，不能用 Path::is_absolute——
    // 在 Windows 上（单测也跑在那里）PathBuf("/home/u/.local/share").is_absolute() 是 false（缺盘符）。
    let mut add = |p: PathBuf| {
        let s = p.to_string_lossy();
        let rooted = s.starts_with('/') || p.is_absolute();
        if rooted && !s.is_empty() && !out.contains(&p) {
            out.push(p);
        }
    };
    let user = data_home
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.filter(|h| !h.is_empty()).map(|h| PathBuf::from(h).join(".local").join("share")));
    if let Some(u) = user {
        add(u);
    }
    let dirs = data_dirs
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("/usr/local/share:/usr/share");
    for d in dirs.split(':').map(str::trim).filter(|s| !s.is_empty()) {
        add(PathBuf::from(d));
    }
    out
}

/// 手动登记在 Unix 上的平台规则（纯枚举，便于单测同时覆盖 macOS 与 Linux；实际平台见 unix_platform）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum UnixPlatform {
    Macos,
    Linux,
}

/// 当前编译目标在手动登记 / 打开规则里的归类：macOS → Macos，其余 Unix（Linux、BSD…）→ Linux。
/// 不按平台 cfg 掉本函数，Windows 单测也能调用（Windows 上返回 Linux，只用于纯函数测试）。
#[allow(dead_code)]
fn unix_platform() -> UnixPlatform {
    if cfg!(target_os = "macos") {
        UnixPlatform::Macos
    } else {
        UnixPlatform::Linux
    }
}

/// 扩展名白名单（Unix）：macOS 收 .app（目录包）与 .sh；Linux 收 .desktop。
/// 其余可执行程序（AppImage、无后缀二进制、+x 的 .sh …）不靠扩展名，靠执行位。
#[allow(dead_code)]
fn unix_manual_exts(platform: UnixPlatform) -> &'static [&'static str] {
    match platform {
        UnixPlatform::Macos => &["app", "sh"],
        UnixPlatform::Linux => &["desktop"],
    }
}

/// Unix 手动登记的错误文案里的「只收什么」提示。
#[allow(dead_code)]
fn unix_manual_hint(platform: UnixPlatform) -> &'static str {
    match platform {
        UnixPlatform::Macos => ".app / .sh / 可执行文件",
        UnixPlatform::Linux => ".desktop / 可执行文件（任何有执行位的程序或脚本）",
    }
}

/// Unix 的手动登记校验（纯逻辑，executable 由调用方用 is_executable_file 算好，便于 Windows 单测覆盖）：
/// - 必须是绝对路径、必须存在（否则「要给完整路径」/「找不到这个文件」，与 Windows 同款文案）。
/// - 目录：只有 macOS 的 .app 包算合法目标；其余目录一律「这不是一个文件：…（只收 …）」。
/// - 文件：扩展名在该平台的列表里（macOS .app/.sh；Linux .desktop），或者有可执行位（任何名字）。
///   既不是白名单扩展名、又没有执行位 → 「只收 … 这类程序文件」。
#[allow(dead_code)]
fn validate_unix_manual_target(target: &str, platform: UnixPlatform, executable: bool) -> Result<(), String> {
    let p = Path::new(target);
    if !p.is_absolute() {
        return Err(format!(
            "要给完整路径，比如 /Applications/Demo.app（现在是「{target}」）"
        ));
    }
    let meta = std::fs::metadata(target).map_err(|_| format!("找不到这个文件：{target}"))?;
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if meta.is_dir() {
        if platform == UnixPlatform::Macos && ext == "app" {
            return Ok(());
        }
        return Err(format!(
            "这不是一个文件：{target}（只收 {}）",
            unix_manual_hint(platform)
        ));
    }
    if !meta.is_file() {
        return Err(format!("这不是一个文件：{target}"));
    }
    let allowed_ext = unix_manual_exts(platform).contains(&ext.as_str());
    // executable 由调用方用真实权限算好（纯函数测试也直接传）；这里不再读盘重查，
    // 否则传入 executable=true 在权限不同/跨平台的测试里会被 is_executable_file 再否一次。
    if allowed_ext || executable {
        return Ok(());
    }
    Err(format!(
        "只收 {} 这类程序文件（现在是「{target}」）",
        unix_manual_hint(platform)
    ))
}

/// 当前进程环境下的 XDG 数据目录（扫描用：XDG_DATA_HOME/XDG_DATA_DIRS；用户目录在前）。
#[allow(dead_code)]
pub(crate) fn linux_data_dirs() -> Vec<PathBuf> {
    let data_dirs = std::env::var("XDG_DATA_DIRS").ok();
    let home = std::env::var_os("HOME");
    let data_home = std::env::var_os("XDG_DATA_HOME");
    linux_data_dirs_from(data_dirs.as_deref(), home.as_deref(), data_home.as_deref())
}

/// 图标主题搜索用的数据目录：XDG 那套之外永远补上系统标准的 /usr/local/share 与 /usr/share
/// （即使 XDG_DATA_DIRS 被改过，/usr/share/pixmaps、/usr/share/icons 也还该找）。
#[allow(dead_code)]
pub(crate) fn linux_icon_data_dirs() -> Vec<PathBuf> {
    let mut dirs = linux_data_dirs();
    for std_dir in ["/usr/local/share", "/usr/share"] {
        let p = PathBuf::from(std_dir);
        if !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    dirs
}


#[cfg(test)]
mod tests {
    use super::*;

    /// 手动登记校验的「只收 …」提示，按平台取（测试断言用）。
    fn ext_hint() -> &'static str {
        #[cfg(windows)]
        {
            ".exe / .lnk / .bat / .cmd"
        }
        #[cfg(target_os = "macos")]
        {
            ".app / .sh / 可执行文件"
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            ".desktop / 可执行文件"
        }
    }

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
        make_exec(&exe);
        let raw = exe.display().to_string();
        // 大小写不同也算同一个文件（Unix 大小写敏感的文件系统上先造出大写路径的副本，才能走到去重那一步）。
        // 只把文件名大写（目录路径保持原样，/tmp 的上级目录未必存在大写形式）。
        let upper_raw = dir.join("MY TOOL.EXE").display().to_string();
        if upper_raw != raw && !Path::new(&upper_raw).exists() {
            std::fs::write(&upper_raw, b"MZ").unwrap();
            make_exec(Path::new(&upper_raw));
        }

        // 名字留空：取文件名（不带扩展名）。
        let a = add_manual(&db, None, &format!("  \"{}\"  ", raw.replace('\\', "/"))).unwrap();
        assert_eq!(a.name, "My Tool");
        assert_eq!(a.kind, "manual");
        #[cfg(windows)]
        assert_eq!(a.target, raw.replace('/', "\\"));
        #[cfg(not(windows))]
        assert_eq!(a.target, raw);
        assert_eq!(a.category, None);
        assert_eq!((a.launch_count, a.last_launched_at), (0, None));

        // 同一个文件（大小写不敏感）不能再加，名字照旧。
        let named = add_manual(&db, Some("  自定义名  "), &upper_raw).unwrap_err();
        assert!(named.contains("已经在速达里了：「My Tool」"), "{named}");

        // 不同文件 + 自定义名字：名字去空格后入库。
        let bat = dir.join("run.bat");
        std::fs::write(&bat, b"echo hi").unwrap();
        make_exec(&bat);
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
        assert!(e(add_manual(&db, None, &txt.display().to_string())).contains(&format!("只收 {}", ext_hint())));
        assert!(e(add_manual(&db, None, &dir.display().to_string())).contains("只收"));
        let folder = dir.join("sub.exe");
        std::fs::create_dir_all(&folder).unwrap();
        assert!(e(add_manual(&db, None, &folder.display().to_string())).contains("这不是一个文件"));
        assert!(e(add_manual(&db, None, &dir.join("gone.exe").display().to_string())).contains("找不到这个文件"));
        let long = dir.join("long.exe");
        std::fs::write(&long, b"MZ").unwrap();
        make_exec(&long);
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
        make_exec(&exe);
        let lnk = dir.join("shortcut.LNK");
        std::fs::write(&lnk, b"L").unwrap();
        make_exec(&lnk);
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
        // Windows：必须 .exe；macOS / Linux：进程名是任意可执行文件名，取 file_name 小写即可（v0.99）。
        #[cfg(windows)]
        {
            assert_eq!(exe_key_of("C:\\Windows\\System32\\notepad.exe").as_deref(), Some("notepad.exe"));
            assert_eq!(target_exe_key("  \"C:\\Apps\\TRAE CN.EXE\"  ").as_deref(), Some("trae cn.exe"));
            assert_eq!(exe_key_of("notepad.EXE").as_deref(), Some("notepad.exe"));
            assert_eq!(exe_key_of("C:\\Apps\\notes.txt"), None);
            assert_eq!(exe_key_of("C:\\Apps\\run.bat"), None);
            assert_eq!(target_exe_key("C:\\Windows\\System32\\notepad.exe").as_deref(), Some("notepad.exe"));
            assert_eq!(target_exe_key("C:\\Apps\\readme.pdf"), None);
        }
        #[cfg(not(windows))]
        {
            assert_eq!(exe_key_of("/Applications/Notepad.app").as_deref(), Some("notepad.app"));
            assert_eq!(exe_key_of("/usr/bin/trae cn").as_deref(), Some("trae cn"));
            assert_eq!(exe_key_of("/usr/bin/notes.txt").as_deref(), Some("notes.txt"), "Unix 进程名可以任意后缀");
            assert_eq!(target_exe_key("/usr/bin/firefox").as_deref(), Some("firefox"));
            assert_eq!(target_exe_key("/usr/share/demo/readme.pdf").as_deref(), Some("readme.pdf"));
        }
        assert_eq!(exe_key_of("https://example.com/a.exe"), None, "URL 不当 exe");
        assert_eq!(exe_key_of(""), None);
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
        make_exec(&exe);
        make_exec(&exe2);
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
        assert!(update_manual(&db, a.id, None, Some(&p(&txt))).unwrap_err().contains(&format!("只收 {}", ext_hint())));
        assert!(update_manual(&db, a.id, None, Some(&p(&dir.join("nope.exe")))).unwrap_err().contains("找不到这个文件"));
        let subdir = dir.join("folder.exe");
        std::fs::create_dir_all(&subdir).unwrap();
        assert!(update_manual(&db, a.id, None, Some(&p(&subdir))).unwrap_err().contains("这不是一个文件"));
        // 失败的编辑不改库。
        let same = by_id(&db, a.id).unwrap().unwrap();
        assert_eq!((same.name.as_str(), same.target.as_str()), ("另一个", p(&exe).as_str()));
        // 只改自己路径的大小写允许（同一目标不算冲突）。
        let upper = format!("{}", p(&exe).to_uppercase());
        if upper != p(&exe) && Path::new(&upper).exists() {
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
        make_exec(&exe);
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
        let r = customize(&db, a.id, &AppCustomize { alias: Some("  我的工具  ".into()), pinned: None, hidden: None, ..Default::default() }).unwrap();
        assert_eq!(r.name, "老名字");
        assert_eq!(r.alias.as_deref(), Some("我的工具"));
        assert_eq!(r.display_name(), "我的工具");
        assert_eq!(search(&db, "我的工具", 10).unwrap().len(), 1);
        assert_eq!(search(&db, "老名字", 10).unwrap().len(), 1, "原名仍能搜到");
        // 别名与原名相同 → 不存 alias；空串 → 清掉自定义。
        let r = customize(&db, a.id, &AppCustomize { alias: Some("老名字".into()), pinned: None, hidden: None, ..Default::default() }).unwrap();
        assert_eq!(r.alias, None);
        let r = customize(&db, a.id, &AppCustomize { alias: Some("新显示名".into()), pinned: None, hidden: None, ..Default::default() }).unwrap();
        assert_eq!(r.alias.as_deref(), Some("新显示名"));
        let r = customize(&db, a.id, &AppCustomize { alias: Some("   ".into()), pinned: None, hidden: None, ..Default::default() }).unwrap();
        assert_eq!(r.alias, None);
        assert_eq!(r.display_name(), "老名字");
        // 校验：控制字符 / 超 40 字；失败不改库。
        assert!(customize(&db, a.id, &AppCustomize { alias: Some("坏\n名".into()), pinned: None, hidden: None, ..Default::default() }).unwrap_err().contains("控制字符"));
        assert!(customize(&db, a.id, &AppCustomize { alias: Some("名".repeat(41)), pinned: None, hidden: None, ..Default::default() }).unwrap_err().contains("最多 40 个字"));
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
        let r = customize(&db, scanned.id, &AppCustomize { alias: Some("扫描应用".into()), pinned: None, hidden: None, ..Default::default() }).unwrap();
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

    // ================= 非 Windows 支持（.app / .desktop / plist）的纯函数测试：Windows 上也跑 =================

    /// 在临时目录里造一个目录树。dirs 里的目录会被创建。
    fn tmp_app_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("helm-apps-{tag}-{}-{}", std::process::id(), now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 给测试文件加执行位（Unix）；Windows 上没有执行位概念，什么也不做。
    fn make_exec(p: &Path) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut m = std::fs::metadata(p).unwrap().permissions();
            m.set_mode(0o755);
            std::fs::set_permissions(p, m).unwrap();
        }
        #[cfg(not(unix))]
        {
            let _ = p;
        }
    }

    #[test]
    fn desktop_parse_prefers_zh_name_and_strips_field_codes() {
        let text = "[Desktop Entry]\n\
            Type=Application\n\
            Name=Visual Studio Code\n\
            Name[zh_CN]=代码编辑器\n\
            GenericName=Text Editor\n\
            Comment=Hello;World\n\
            Exec=\"/opt/My Apps/code\" --new-window --enable-features=A\\,B %F %u\n\
            Icon=vscode\n\
            Terminal=false\n\
            Categories=Development;IDE;TextEditor;\n";
        let e = parse_desktop_entry(text).expect("合法的 .desktop");
        assert_eq!(e.name, "代码编辑器");
        assert_eq!(e.argv, vec!["/opt/My Apps/code", "--new-window", "--enable-features=A,B"]);
        assert_eq!(e.icon.as_deref(), Some("vscode"));
        assert!(!e.terminal);
        assert_eq!(e.categories, vec!["Development", "IDE", "TextEditor"]);
        // 没有 Name[zh_CN] 时退到 Name；没有 Categories / Icon 时为 None / 空。
        let e = parse_desktop_entry("[Desktop Entry]\nType=Application\nName=Firefox\nExec=firefox %U\n").unwrap();
        assert_eq!(e.name, "Firefox");
        assert_eq!(e.argv, vec!["firefox"]);
        assert_eq!(e.icon, None);
        assert!(e.categories.is_empty());
        assert_eq!(e.dir, "");
        // Name[zh_CN] 是空串：仍用 Name。
        let e = parse_desktop_entry("[Desktop Entry]\nType=Application\nName=GIMP\nName[zh_CN]=\nExec=gimp\n").unwrap();
        assert_eq!(e.name, "GIMP");
    }

    #[test]
    fn desktop_parse_strips_placeholders_and_handles_quotes_escapes_env() {
        // 字段码：%f %F %u %U %i %c %k %d %D %n %N %v %m 全去掉；%% 还原为 %。
        let e = parse_desktop_entry(
            "[Desktop Entry]\nType=Application\nName=Tool\nExec=/usr/bin/tool %f %F %u %U %i %c %k --pct=100%% --note=%n\n",
        )
        .unwrap();
        assert_eq!(e.argv, vec!["/usr/bin/tool", "--pct=100%", "--note="]);
        // 单引号、双引号内空格；双引号内 \" 与 \\ 的转义；引号外 \s 是 Exec 的分词转义（不是字符串转义）。
        let e = parse_desktop_entry(
            "[Desktop Entry]\nType=Application\nName=Q\nExec='My Tool' \"C:\\\\Program Files\\\\x\" --title=\"a b\" \"say \\\"hi\\\"\" %U\n",
        )
        .unwrap();
        assert_eq!(e.argv[0], "My Tool");
        assert_eq!(e.argv[1], "C:\\Program Files\\x");
        assert_eq!(e.argv[2], "--title=a b");
        assert_eq!(e.argv[3], "say \"hi\"");
        assert_eq!(e.argv.len(), 4);
        // env 前缀：env VAR=val /usr/bin/app --flag  → /usr/bin/app --flag。
        let e = parse_desktop_entry(
            "[Desktop Entry]\nType=Application\nName=E\nExec=env FOO=bar LANG=C.UTF-8 /usr/bin/app --flag %F\n",
        )
        .unwrap();
        assert_eq!(e.argv, vec!["/usr/bin/app", "--flag"]);
        let e = parse_desktop_entry("[Desktop Entry]\nType=Application\nName=E\nExec=/usr/bin/env FOO=bar /opt/x\n").unwrap();
        assert_eq!(e.argv, vec!["/opt/x"]);
        // Path= / Terminal=true / Icon= 绝对路径。
        let e = parse_desktop_entry(
            "[Desktop Entry]\nType=Application\nName=T\nExec=/usr/bin/term --hold\nIcon=/opt/t/icon.png\nPath=/home/u/work\nTerminal=true\n",
        )
        .unwrap();
        assert!(e.terminal);
        assert_eq!(e.dir, "/home/u/work");
        assert_eq!(e.icon.as_deref(), Some("/opt/t/icon.png"));
    }

    #[test]
    fn desktop_parse_skips_hidden_nodisplay_non_application_and_missing_exec() {
        let base = |extra: &str| format!("[Desktop Entry]\nType=Application\nName=Demo\nExec=/usr/bin/demo\n{extra}");
        assert!(parse_desktop_entry(&base("")).is_some());
        assert!(parse_desktop_entry(&base("NoDisplay=true\n")).is_none());
        assert!(parse_desktop_entry(&base("Hidden=true\n")).is_none());
        // 大小写不敏感的 true 也算；false 不算。
        assert!(parse_desktop_entry(&base("Hidden=True\n")).is_none());
        assert!(parse_desktop_entry(&base("Hidden=false\nNoDisplay=false\n")).is_some());
        // Type 不是 Application：Link / Directory / 缺失 / 大小写不对。
        assert!(parse_desktop_entry("[Desktop Entry]\nType=Link\nName=Demo\nExec=/usr/bin/demo\n").is_none());
        assert!(parse_desktop_entry("[Desktop Entry]\nType=Directory\nName=Demo\nExec=/usr/bin/demo\n").is_none());
        assert!(parse_desktop_entry("[Desktop Entry]\nName=Demo\nExec=/usr/bin/demo\n").is_none());
        assert!(parse_desktop_entry("[Desktop Entry]\nType=application\nName=Demo\nExec=/usr/bin/demo\n").is_none());
        // 无 Exec / 空 Exec / 纯占位符 Exec / 无 Name / 空 Name。
        assert!(parse_desktop_entry("[Desktop Entry]\nType=Application\nName=Demo\n").is_none());
        assert!(parse_desktop_entry("[Desktop Entry]\nType=Application\nName=Demo\nExec=\n").is_none());
        assert!(parse_desktop_entry("[Desktop Entry]\nType=Application\nName=Demo\nExec=%F %U\n").is_none());
        assert!(parse_desktop_entry("[Desktop Entry]\nType=Application\nExec=/usr/bin/demo\n").is_none());
        assert!(parse_desktop_entry("[Desktop Entry]\nType=Application\nName=\nExec=/usr/bin/demo\n").is_none());
        // 注释 / 空行 / 别的段（Desktop Action 的 Name / Exec 不顶替主入口）。
        let text = "# comment\n\n[Desktop Entry]\nType=Application\nName=Main\nExec=/usr/bin/main\nIcon=main\n\n[Desktop Action new]\nName=New Window\nExec=/usr/bin/main --new\nIcon=other\n";
        let e = parse_desktop_entry(text).unwrap();
        assert_eq!(e.name, "Main");
        assert_eq!(e.argv, vec!["/usr/bin/main"]);
        assert_eq!(e.icon.as_deref(), Some("main"));
        // [Desktop Entry] 后面出现内联注释行不影响；[Desktop Entry] 之前段里的键被忽略。
        let text = "[Other]\nName=Wrong\n[Desktop Entry]\nType=Application\nName=Right\nExec=/usr/bin/right\n";
        let e = parse_desktop_entry(text).unwrap();
        assert_eq!(e.name, "Right");
        // 值里的 \\s 等字符串转义。
        let e = parse_desktop_entry("[Desktop Entry]\nType=Application\nName=My\\sTool\nExec=/usr/bin/x\n").unwrap();
        assert_eq!(e.name, "My Tool");
    }

    #[test]
    fn plist_text_parsing_reads_string_keys_and_ignores_comments_and_other_types() {
        let text = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
    <!-- <key>CFBundleExecutable</key><string>Wrong</string> -->
    <key>CFBundleIdentifier</key><string>com.example.demo</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>CFBundleExecutable</key><string>DemoMain</string>
    <key>CFBundleIconFile</key><string>DemoIcon</string>
    <key>CFBundleName</key><string>Demo &amp; Co &#65;</string>
</dict></plist>"#;
        assert_eq!(plist_string(text, "CFBundleExecutable").as_deref(), Some("DemoMain"));
        assert_eq!(plist_string(text, "CFBundleIconFile").as_deref(), Some("DemoIcon"));
        assert_eq!(plist_string(text, "CFBundleIdentifier").as_deref(), Some("com.example.demo"));
        assert_eq!(plist_string(text, "CFBundleName").as_deref(), Some("Demo & Co A"));
        assert_eq!(plist_string(text, "Missing"), None);
        // 非字符串值不返回；后面的同名键仍能命中。
        assert_eq!(plist_string("<key>K</key><true/><key>K</key><string>ok</string>", "K").as_deref(), Some("ok"));
        assert_eq!(plist_string("<key>K</key><integer>3</integer>", "K"), None);
        // 不是 XML（二进制 plist 的魔数 bplist00 等）→ None，不 panic。
        assert_eq!(plist_string("bplist00\u{1}\u{2}CFBundleExecutable", "CFBundleExecutable"), None);
        assert_eq!(plist_string("", "K"), None);
    }

    #[test]
    fn macos_icon_filename_defaults_extends_and_keeps_suffix() {
        let icns = |v: &str| format!("<key>CFBundleIconFile</key><string>{v}</string>");
        assert_eq!(macos_icon_filename("<dict></dict>"), "AppIcon.icns", "缺键默认 AppIcon");
        assert_eq!(macos_icon_filename(&icns("AppIcon")), "AppIcon.icns");
        assert_eq!(macos_icon_filename(&icns("MyIcon.icns")), "MyIcon.icns");
        assert_eq!(macos_icon_filename(&icns("")), "AppIcon.icns");
        assert_eq!(macos_icon_filename(&icns("  Brand  ")), "Brand.icns");
        assert_eq!(macos_icon_filename(&icns("Sub/Brand")), "Brand.icns");
        assert_eq!(macos_icon_filename(&icns("../../etc/passwd")), "passwd.icns", "只取文件名部分");
        assert_eq!(macos_icon_filename(&icns("..")), "AppIcon.icns");
    }

    #[test]
    fn macos_fake_app_bundle_resolves_executable_dir_and_icon() {
        let root = tmp_app_dir("macapp");
        let app = root.join("Demo.app");
        let contents = app.join("Contents");
        let macos = contents.join("MacOS");
        let resources = contents.join("Resources");
        std::fs::create_dir_all(&macos).unwrap();
        std::fs::create_dir_all(&resources).unwrap();
        std::fs::write(macos.join("DemoBin"), b"#!/bin/sh\n").unwrap();
        std::fs::write(contents.join("Info.plist"), "<plist><dict><key>CFBundleExecutable</key><string>DemoBin</string><key>CFBundleIconFile</key><string>BrandIcon</string></dict></plist>").unwrap();
        std::fs::write(resources.join("AppIcon.icns"), b"fake-icns").unwrap();
        std::fs::write(resources.join("BrandIcon.icns"), b"fake-brand").unwrap();
        let info = macos_app_launch_info(&app).expect("能解析假的 .app");
        assert_eq!(info.program, macos.join("DemoBin").display().to_string());
        assert_eq!(info.dir, macos.display().to_string());
        assert!(info.args.is_empty() && !info.terminal);
        assert_eq!(info.icon, Some(resources.join("BrandIcon.icns").display().to_string()), "应优先用 CFBundleIconFile 指定的图标");
        // 解析出的程序名（小写）是进程匹配键——没有 .exe 后缀也可以。
        assert_eq!(unix_target_exe_keys(&app.display().to_string()), vec!["demobin".to_string()]);
        // exe_key_of 的 Unix 分支是 unix_exe_key；Windows 上 exe_key_of 只认 .exe（Windows 进程名）所以这里直接测 unix_exe_key。
        assert_eq!(unix_exe_key(&info.program).as_deref(), Some("demobin"));
        assert!(unix_target_exe_keys(&info.program).contains(&"demobin".to_string()));
        // 没有 CFBundleIconFile：图标名默认 AppIcon.icns。
        std::fs::write(contents.join("Info.plist"), "<plist><dict><key>CFBundleExecutable</key><string>DemoBin</string></dict></plist>").unwrap();
        let info = macos_app_launch_info(&app).unwrap();
        assert_eq!(info.icon, Some(resources.join("AppIcon.icns").display().to_string()));
        // CFBundleIconFile 常见等价写法：<string>AppIcon</string> 与 <string>AppIcon.icns</string> 等价。
        std::fs::write(contents.join("Info.plist"), "<plist><dict><key>CFBundleExecutable</key><string>DemoBin</string><key>CFBundleIconFile</key><string>AppIcon.icns</string></dict></plist>").unwrap();
        let first_icon = macos_icon_candidates_for(&app)[0].clone();
        assert_eq!(first_icon, resources.join("AppIcon.icns"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn macos_bundle_falls_back_to_sole_executable_when_plist_missing_or_binary() {
        let root = tmp_app_dir("macfallback");
        let app = root.join("Fallback.app");
        let contents = app.join("Contents");
        let macos = contents.join("MacOS");
        std::fs::create_dir_all(&macos).unwrap();
        // 没有 Info.plist：Contents/MacOS 里只有一个可执行候选（另一个是不可执行的说明文件）→ 用它。
        // 说明文件 readme.txt 只在 Unix 上造：Windows 没有执行位概念（is_executable_file 对普通文件一律 true），
        // 两个文件会被当成两个可执行候选。Unix 上它没有执行位，不应参与「唯一可执行」的判断。
        std::fs::write(macos.join("OnlyBin"), b"x").unwrap();
        make_exec(&macos.join("OnlyBin"));
        #[cfg(unix)]
        std::fs::write(macos.join("readme.txt"), b"x").unwrap();
        let info = macos_app_launch_info(&app).expect("缺 plist 时应回退到唯一候选");
        assert_eq!(info.program, macos.join("OnlyBin").display().to_string());
        // 二进制 plist（bplist00 + 垃圾字节）：文本解析读不出，同样回退。
        std::fs::write(contents.join("Info.plist"), [b'b', b'p', b'l', b'i', b's', b't', b'0', b'0', 0xff, 0x00, 0x01]).unwrap();
        assert_eq!(unix_launch_info(&app.display().to_string()).unwrap().program, macos.join("OnlyBin").display().to_string());
        // plist 里写的 CFBundleExecutable 在 MacOS 里不存在 → 也回退。
        std::fs::write(contents.join("Info.plist"), "<key>CFBundleExecutable</key><string>Ghost</string>").unwrap();
        assert_eq!(macos_bundle_executable(&app).as_deref(), Some("OnlyBin"));
        // 存在两个可执行候选且没有 plist：不猜。先把 plist 挪走（下面会重新写）。
        let macos2 = contents.join("MacOS");
        std::fs::write(macos2.join("SecondBin"), b"x").unwrap();
        make_exec(&macos2.join("SecondBin"));
        make_exec(&macos2.join("OnlyBin"));
        std::fs::remove_file(contents.join("Info.plist")).unwrap();
        assert_eq!(macos_exec_fallback(&macos2), None, "两个可执行候选不猜");
        assert!(macos_app_launch_info(&app).is_none());
        // 有 plist 时即使有多个候选也以 plist 为准。
        std::fs::write(contents.join("Info.plist"), "<key>CFBundleExecutable</key><string>SecondBin</string>").unwrap();
        assert_eq!(macos_bundle_executable(&app).as_deref(), Some("SecondBin"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn pick_sole_executable_only_accepts_a_single_candidate() {
        let v = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(pick_sole_executable(&v(&["a"]), &v(&["a", "b"])), Some("a".into()));
        assert_eq!(pick_sole_executable(&v(&["a", "b"]), &v(&["a", "b"])), None);
        assert_eq!(pick_sole_executable(&v(&[]), &v(&["a"])), Some("a".into()), "没有可执行位但只有一个文件");
        assert_eq!(pick_sole_executable(&v(&[]), &v(&["a", "b"])), None);
        assert_eq!(pick_sole_executable(&v(&[]), &v(&[])), None);
    }

    #[test]
    fn collect_mac_apps_walks_roots_to_depth_three_and_skips_boring_names() {
        let root = tmp_app_dir("macscan");
        let mk = |rel: &str| { let p = root.join(rel); std::fs::create_dir_all(&p).unwrap(); p };
        mk("Applications/Safari.app");
        mk("Applications/Utilities/Terminal.app");
        mk("Applications/Vendor/Product/Nested.app");
        mk("Applications/Vendor/Product/Tool/Deeper/TooDeep.app"); // Tool 已在深度 3，不再下钻到 Deeper（深度封顶）
        mk("Applications/Uninstall Safari.app"); // boring 名字跳过
        mk("Applications/Utilities/Calculator.app"); // 放在 Applications 树下：判定只看路径是否 /System/，临时目录不可能在 /System 下
        // （真实的 /System/Applications/Utilities 由下面 mac_app_is_system 的直接断言覆盖）。
        std::fs::write(root.join("Applications/NotAnApp.txt"), "x").unwrap();
        let mut out: Vec<FoundApp> = Vec::new();
        collect_mac_apps(&[root.join("Applications"), root.join("System Applications")], &mut out);
        let names: Vec<&str> = out.iter().map(|(n, _, _, _)| n.as_str()).collect();
        assert!(names.contains(&"Safari"), "{names:?}");
        assert!(names.contains(&"Terminal"));
        assert!(names.contains(&"Nested"));
        assert!(!names.contains(&"TooDeep"), "深度 > 3 的不扫：{names:?}");
        assert!(!names.contains(&"Uninstall Safari"), "boring 过滤：{names:?}");
        assert!(names.contains(&"Calculator"));
        assert!(!names.contains(&"NotAnApp"));
        let get = |n: &str| out.iter().find(|(name, _, _, _)| name == n).unwrap().clone();
        let safari = get("Safari");
        assert_eq!(safari.1, root.join("Applications").join("Safari.app").display().to_string(), "target 是 .app 的绝对路径");
        assert_eq!(safari.2, None, "父目录是 Applications → 不分类");
        assert_eq!(safari.3, "lnk");
        let terminal = get("Terminal");
        assert_eq!(terminal.2.as_deref(), Some("Utilities"), "分类取父目录名");
        assert_eq!(terminal.3, "lnk");
        let nested = get("Nested");
        assert_eq!(nested.2.as_deref(), Some("Product"));
        let calc = get("Calculator");
        assert_eq!(calc.2.as_deref(), Some("Utilities"));
        assert_eq!(calc.3, "lnk", "临时目录里的应用（不在 /System/ 下）记 lnk");
        // 真实 macOS 系统目录判定（纯字符串，不碰磁盘）：/System/Applications 与 /System/Library 下记 system，其余 lnk。
        assert!(mac_app_is_system(Path::new("/System/Applications/Safari.app")));
        assert!(mac_app_is_system(Path::new("/System/Applications/Utilities/Terminal.app")));
        assert!(mac_app_is_system(Path::new("/System/Library/CoreServices/Finder.app")));
        assert!(!mac_app_is_system(Path::new("/Applications/Safari.app")));
        assert!(!mac_app_is_system(Path::new("/SystemX/Fake.app")), "前缀要按目录边界比");
        assert!(!mac_app_is_system(Path::new("/Applications/../Applications/Fake.app")), "词法 .. 消掉后仍在 /Applications 下");
        assert!(mac_app_is_system(Path::new("/Applications/../System/Applications/Real.app")), "消掉 .. 后确实是 /System/Applications");
        assert!(!mac_app_is_system(Path::new("/Applications/Game/../Fake.app")));
        // 不存在的根目录不报错。
        let mut none = Vec::new();
        collect_mac_apps(&[root.join("Nope")], &mut none);
        assert!(none.is_empty());
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn macos_iife_and_target_exe_keys() {
        // target_exe_keys 非 Windows 分支按平台分；这里直接测纯逻辑 unix_target_exe_keys：
        assert_eq!(unix_target_exe_keys("/Applications/Nope.app"), vec!["nope.app".to_string()], "解析不了的 .app 退回目标自身文件名");
        assert_eq!(unix_target_exe_keys("  \"/opt/Tools/My Runner\"  "), vec!["my runner".to_string()]);
        assert_eq!(unix_target_exe_keys("/usr/bin/code"), vec!["code".to_string()]);
        assert_eq!(unix_target_exe_keys("code"), vec!["code".to_string()]);
        assert!(unix_target_exe_keys("   ").is_empty());
        assert_eq!(unix_exe_key("https://example.com/<script>"), None, "Decode 之外的目标不参与");
    }

    #[test]
    fn collect_desktops_scans_two_levels_and_skips_by_filename_metadata() {
        let root = tmp_app_dir("linuxscan");
        let apps = root.join("applications");
        std::fs::create_dir_all(apps.join("sub")).unwrap();
        std::fs::create_dir_all(apps.join("a/b/c")).unwrap();
        let w = |p: &Path, s: &str| std::fs::write(p, s).unwrap();
        w(&apps.join("code.desktop"), "[Desktop Entry]\nType=Application\nName=Code\nName[zh_CN]=代码\nExec=/usr/share/code/code %F\nIcon=vscode\nCategories=Development;IDE;\n");
        w(&apps.join("sub/notes.desktop"), "[Desktop Entry]\nType=Application\nName=Notes\nExec=notes %U\nCategories=Utility;\n");
        w(&apps.join("top.desktop"), "[Desktop Entry]\nType=Application\nName=Top\nExec=top\nCategories=System;Monitor;\n");
        w(&apps.join("settings.desktop"), "[Desktop Entry]\nType=Application\nName=Settings\nExec=settings\nCategories=Settings;DesktopSettings;\n");
        w(&apps.join("game.desktop"), "[Desktop Entry]\nType=Application\nName=Game\nExec=game\nCategories=Game;\n");
        w(&apps.join("hidden.desktop"), "[Desktop Entry]\nType=Application\nName=Hidden\nExec=hidden\nHidden=true\n");
        w(&apps.join("nodisplay.desktop"), "[Desktop Entry]\nType=Application\nName=NoDisplay\nExec=x\nNoDisplay=true\n");
        w(&apps.join("link.desktop"), "[Desktop Entry]\nType=Link\nName=Web Link\nURL=https://example.com\n");
        w(&apps.join("noexec.desktop"), "[Desktop Entry]\nType=Application\nName=No Exec\n");
        w(&apps.join("uninstall.desktop"), "[Desktop Entry]\nType=Application\nName=Uninstall Game\nExec=uninstall\n");
        w(&apps.join("readme.txt"), "not a desktop file");
        w(&apps.join("a/b/c/deep.desktop"), "[Desktop Entry]\nType=Application\nName=Deep\nExec=deep\n");
        let mut out: Vec<FoundApp> = Vec::new();
        collect_desktops(&[apps.clone()], &mut out);
        let names: Vec<&str> = out.iter().map(|(n, _, _, _)| n.as_str()).collect();
        assert!(names.contains(&"代码"), "Name[zh_CN] 优先：{names:?}");
        assert!(!names.contains(&"Code"));
        assert!(names.contains(&"Notes"), "子目录（深度 1）要扫");
        let notes = out.iter().find(|(n, _, _, _)| n == "Notes").unwrap();
        // 不论临时目录在哪，Categories 含 Utility 都记 system。
        assert_eq!(notes.3, "system", "Categories 含 Utility 记 system");
        assert_eq!(notes.2.as_deref(), Some("Utility"), "category 取 Categories 第一项");
        assert!(out.iter().find(|(n, _, _, _)| n == "Top").unwrap().3 == "system");
        assert!(out.iter().find(|(n, _, _, _)| n == "Settings").unwrap().3 == "system");
        assert!(names.contains(&"Game"));
        assert!(names.contains(&"Settings"));
        assert!(!names.contains(&"Hidden") && !names.contains(&"NoDisplay"));
        assert!(!names.contains(&"Web Link") && !names.contains(&"No Exec"));
        assert!(!names.contains(&"Uninstall Game"), "boring 过滤");
        assert!(!names.contains(&"Deep"), "深度 > 2 的不扫");
        let code = out.iter().find(|(n, _, _, _)| n == "代码").unwrap();
        assert_eq!(code.1, apps.join("code.desktop").display().to_string(), "target 是 .desktop 绝对路径");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn linux_system_kind_rule() {
        let none: &[String] = &[];
        assert!(linux_entry_is_system(Path::new("/usr/share/applications/a.desktop"), none));
        assert!(linux_entry_is_system(Path::new("/usr/local/share/applications/a.desktop"), none));
        assert!(!linux_entry_is_system(Path::new("/home/u/.local/share/applications/a.desktop"), none));
        assert!(!linux_entry_is_system(Path::new("/opt/app/a.desktop"), none));
        assert!(linux_entry_is_system(Path::new("/usr/share/applications/../share/a.desktop"), &["Game".to_string()]), ".. 归一后仍在 /usr/share 下");
        assert!(!linux_entry_is_system(Path::new("/usr/share/../home/u/.local/share/applications/a.desktop"), &["Game".to_string()]), ".. 归一后不在 /usr/share 下");
        assert!(!linux_entry_is_system(Path::new("/usr/shareX/applications/a.desktop"), none), "前缀要带 / 边界");
        assert_eq!(normalize_lexical_path(Path::new("/usr/local/share/applications/./a/../b.desktop")), "/usr/local/share/applications/b.desktop");
        assert_eq!(normalize_lexical_path(Path::new("relative/../x")), "x");
        assert_eq!(normalize_lexical_path(Path::new("../x")), "../x");
        assert!(!linux_entry_is_system(Path::new("/opt/x.desktop"), &["Development".to_string()]));
        for c in ["Utility", "System", "Settings"] {
            assert!(linux_entry_is_system(Path::new("/opt/x.desktop"), &[c.to_string()]));
        }
    }

    #[test]
    fn linux_data_dirs_default_to_xdg_and_put_user_first() {
        use std::ffi::OsStr;
        let home = OsStr::new("/home/u");
        let d = linux_data_dirs_from(None, Some(home), None);
        assert_eq!(d, vec![PathBuf::from("/home/u/.local/share"), PathBuf::from("/usr/local/share"), PathBuf::from("/usr/share")]);
        let d = linux_data_dirs_from(Some("/opt/share:/home/u/.local/share:/usr/share"), Some(home), None);
        assert_eq!(d, vec![PathBuf::from("/home/u/.local/share"), PathBuf::from("/opt/share"), PathBuf::from("/usr/share")], "用户目录在前 + 去重");
        let d = linux_data_dirs_from(Some(""), Some(home), Some(OsStr::new("/custom/data")));
        assert_eq!(d[0], PathBuf::from("/custom/data"), "XDG_DATA_HOME 优先");
        assert!(d.contains(&PathBuf::from("/usr/share")));
        let d = linux_data_dirs_from(Some("relative:/usr/share"), None, None);
        assert_eq!(d, vec![PathBuf::from("/usr/share")], "没有 HOME、相对路径被忽略");
    }

    #[test]
    fn linux_desktop_launch_info_reads_exec_path_terminal_and_icon() {
        let root = tmp_app_dir("linuxlaunch");
        let desk = root.join("term.desktop");
        std::fs::write(&desk, "[Desktop Entry]\nType=Application\nName=Term\nExec=/usr/bin/term --hold -x %F\nIcon=org.example.Term\nPath=/tmp\nTerminal=true\n").unwrap();
        let info = linux_desktop_launch_info(&desk).expect("解析 .desktop");
        assert_eq!(info.program, "/usr/bin/term");
        assert_eq!(info.args, vec!["--hold", "-x"]);
        assert_eq!(info.dir, "/tmp");
        assert!(info.terminal);
        assert_eq!(info.icon.as_deref(), Some("org.example.Term"));
        let target = desk.display().to_string();
        assert_eq!(unix_target_exe_keys(&target), vec!["term".to_string()], "进程名取 Exec 程序的文件名，不是 .desktop 文件名");
        let spec = launch_spec_unix_only_for_test(&target);
        assert_eq!(spec.program, "/usr/bin/term");
        // 被隐藏 / 非 Application 的 .desktop：没有启动信息。
        let hidden = root.join("h.desktop");
        std::fs::write(&hidden, "[Desktop Entry]\nType=Application\nName=H\nExec=/usr/bin/h\nNoDisplay=true\n").unwrap();
        assert!(unix_launch_info(&hidden.display().to_string()).is_none());
        assert!(unix_launch_info(&root.join("missing.desktop").display().to_string()).is_none());
        // 普通文件（手动添加的可执行文件 / 脚本）：启动信息就是它自己。
        let script = root.join("run.sh");
        std::fs::write(&script, "#!/bin/sh\necho hi\n").unwrap();
        let info = unix_launch_info(&script.display().to_string()).unwrap();
        assert_eq!(info.program, script.display().to_string());
        assert!(info.args.is_empty());
        assert_eq!(info.dir, root.display().to_string());
        assert_eq!(unix_target_exe_keys(&script.display().to_string()), vec!["run.sh".to_string()]);
        assert!(unix_launch_info(&root.display().to_string()).is_none(), "普通目录不是可启动目标");
        assert!(launch_spec_unix_only_for_test("/definitely/missing/xyz.desktop").program.is_empty());
        std::fs::remove_dir_all(&root).ok();
    }

    /// 非 Windows 的 launch_spec 与 Linux 版形状一致；这里在任意平台上直接验 unix_launch_info + join_exec_args。
    struct SpecProbe { program: String }
    fn launch_spec_unix_only_for_test(target: &str) -> SpecProbe {
        SpecProbe { program: unix_launch_info(target).map(|i| i.program).unwrap_or_default() }
    }

    #[test]
    fn join_exec_args_quotes_only_when_needed() {
        let v = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(join_exec_args(&v(&[])), "");
        assert_eq!(join_exec_args(&v(&["--hold", "-x"])), "--hold -x");
        assert_eq!(join_exec_args(&v(&["--title", "My File.txt"])), "--title \"My File.txt\"");
        assert_eq!(join_exec_args(&v(&["say \"hi\"", "C:\\x"])), "\"say \\\"hi\\\"\" \"C:\\\\x\"");
        assert_eq!(join_exec_args(&v(&[""])), "\"\"");
    }

    #[test]
    fn find_in_path_in_resolves_bare_commands_only() {
        let root = tmp_app_dir("pathfind");
        let bin1 = root.join("bin1");
        let bin2 = root.join("bin2");
        std::fs::create_dir_all(&bin1).unwrap();
        std::fs::create_dir_all(&bin2).unwrap();
        let tool = bin2.join("my-tool");
        std::fs::write(&tool, "x").unwrap();
        make_exec(&tool);
        // 目录在 PATH 里的先后顺序决定命中谁：bin1 没有 → 找到 bin2 的。
        let pv = std::env::join_paths([&bin1, &bin2]).unwrap();
        assert_eq!(find_in_path_in("my-tool", &pv), Some(tool.clone()));
        // bin1 里也放一个同名的 → 先命中 bin1。
        let first = bin1.join("my-tool");
        std::fs::write(&first, "x").unwrap();
        make_exec(&first);
        assert_eq!(find_in_path_in("my-tool", &pv), Some(first.clone()));
        // 不存在 / 空命令 / 带斜杠的命令名都不在 PATH 里找。
        assert_eq!(find_in_path_in("not-there", &pv), None);
        assert_eq!(find_in_path_in("", &pv), None);
        assert_eq!(find_in_path_in("/bin/sh", &pv), None);
        // 解析器：带路径分隔符的原样保留；找不到的裸命令保留原名。
        assert_eq!(resolve_program_in("/opt/x/tool", Some(&pv)), "/opt/x/tool");
        assert_eq!(resolve_program_in("my-tool", Some(&pv)), first.display().to_string());
        assert_eq!(resolve_program_in("missing-tool", Some(&pv)), "missing-tool");
        assert_eq!(resolve_program_in("my-tool", None), "my-tool");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // 没有执行位的同名文件不算找到（模拟非可执行文件）。
            let plain = bin1.join("plain-file");
            std::fs::write(&plain, "x").unwrap();
            std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert_eq!(find_in_path_in("plain-file", &pv), None);
        }
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn open_command_decisions_for_macos_and_linux() {
        let root = tmp_app_dir("opencmd");
        let tail = |c: &(String, Vec<String>, Option<String>)| (c.0.clone(), c.1.clone());
        let app = root.join("Demo.app");
        std::fs::create_dir_all(&app).unwrap();
        let app_s = app.display().to_string();
        // 决策规则用显式 executable 标志测（Windows 没有执行位，is_executable_file 对所有普通文件都为真）。
        // 这里传的 executable 就是 open_command_for 对「无执行位的普通文件」算出的值。
        // macOS：.app 交给 open -- <路径>。
        assert_eq!(tail(&open_command_decide(OpenPlatform::Macos, &app_s, false, false).unwrap()), ("open".into(), vec!["--".into(), app_s.clone()]));
        // macOS：普通文件 / 目录也交给 open（不直接执行）。
        let doc = root.join("note.txt");
        std::fs::write(&doc, "x").unwrap();
        let doc_s = doc.display().to_string();
        assert_eq!(tail(&open_command_decide(OpenPlatform::Macos, &doc_s, false, false).unwrap()), ("open".into(), vec!["--".into(), doc_s.clone()]));
        assert_eq!(open_command_decide(OpenPlatform::Macos, &root.display().to_string(), false, false).unwrap().0, "open");
        // Linux：.desktop 有 gio → gio launch；没有 gio → xdg-open。
        let desk = root.join("demo.desktop");
        std::fs::write(&desk, "[Desktop Entry]\nType=Application\nName=Demo\nExec=/usr/bin/demo\n").unwrap();
        let desk_s = desk.display().to_string();
        assert_eq!(tail(&open_command_decide(OpenPlatform::Linux, &desk_s, true, false).unwrap()), ("gio".into(), vec!["launch".into(), desk_s.clone()]));
        assert_eq!(tail(&open_command_decide(OpenPlatform::Linux, &desk_s, false, false).unwrap()), ("xdg-open".into(), vec![desk_s.clone()]));
        assert_eq!(tail(&open_command_decide(OpenPlatform::Linux, &doc_s, true, false).unwrap()), ("xdg-open".into(), vec![doc_s.clone()]));
        // Linux：macOS 风格的 .app 也按普通目录走 xdg-open。
        assert_eq!(tail(&open_command_decide(OpenPlatform::Linux, &app_s, true, false).unwrap()), ("xdg-open".into(), vec![app_s.clone()]));
        // 空目标 → 中文 Err。
        assert!(open_command_for(OpenPlatform::Linux, "  ", true).is_err());
        assert!(open_command_for(OpenPlatform::Macos, "", false).is_err());
        // 可执行的普通文件（不是 .app / .desktop）：直接执行它自己，工作目录取它所在目录。
        let script = root.join("run.sh");
        std::fs::write(&script, "#!/bin/sh\n").unwrap();
        make_exec(&script);
        let (prog, args, dir) = open_command_decide(OpenPlatform::Linux, &script.display().to_string(), true, true).unwrap();
        assert_eq!(prog, script.display().to_string());
        assert!(args.is_empty());
        assert_eq!(dir.as_deref(), Some(root.display().to_string().as_str()));
        let (prog, _, _) = open_command_decide(OpenPlatform::Macos, &script.display().to_string(), false, true).unwrap();
        assert_eq!(prog, script.display().to_string());
        // 真实文件系统这条路在 Unix 上再走一遍：目录 / 无执行位 .desktop 交给系统打开器，可执行 .sh 直接起自己。
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(tail(&open_command_for(OpenPlatform::Macos, &app_s, false).unwrap()), ("open".into(), vec!["--".into(), app_s.clone()]));
            std::fs::set_permissions(&desk, std::fs::Permissions::from_mode(0o644)).unwrap();
            std::fs::set_permissions(&doc, std::fs::Permissions::from_mode(0o644)).unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(tail(&open_command_for(OpenPlatform::Macos, &doc_s, false).unwrap()), ("open".into(), vec!["--".into(), doc_s.clone()]));
            assert_eq!(tail(&open_command_for(OpenPlatform::Linux, &desk_s, true).unwrap()), ("gio".into(), vec!["launch".into(), desk_s.clone()]));
            assert_eq!(tail(&open_command_for(OpenPlatform::Linux, &desk_s, false).unwrap()), ("xdg-open".into(), vec![desk_s.clone()]));
            assert_eq!(tail(&open_command_for(OpenPlatform::Linux, &doc_s, true).unwrap()), ("xdg-open".into(), vec![doc_s.clone()]));
            assert_eq!(tail(&open_command_for(OpenPlatform::Linux, &app_s, true).unwrap()), ("xdg-open".into(), vec![app_s.clone()]));
            let (prog, args, dir) = open_command_for(OpenPlatform::Linux, &script.display().to_string(), true).unwrap();
            assert_eq!(prog, script.display().to_string());
            assert!(args.is_empty());
            assert_eq!(dir.as_deref(), Some(root.display().to_string().as_str()));
            let (prog, _, _) = open_command_for(OpenPlatform::Macos, &script.display().to_string(), false).unwrap();
            assert_eq!(prog, script.display().to_string());
        }
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn unix_manual_target_validation_rules() {
        let root = tmp_app_dir("unixmanual");
        let app = root.join("Demo.app");
        std::fs::create_dir_all(&app).unwrap();
        let dir_s = root.join("plain.dir");
        std::fs::create_dir_all(&dir_s).unwrap();
        let script = root.join("run.sh");
        std::fs::write(&script, "#!/bin/sh\n").unwrap();
        let desk = root.join("demo.desktop");
        std::fs::write(&desk, "[Desktop Entry]\nType=Application\nName=Demo\nExec=/usr/bin/demo\n").unwrap();
        let txt = root.join("notes.txt");
        std::fs::write(&txt, "x").unwrap();
        let s = |p: &Path| p.display().to_string();
        // macOS：收 .app 目录 / .sh / 可执行文件；普通目录、非可执行 .txt 不收。
        assert!(validate_unix_manual_target(&s(&app), UnixPlatform::Macos, false).is_ok());
        assert!(validate_unix_manual_target(&s(&script), UnixPlatform::Macos, false).is_ok());
        assert!(validate_unix_manual_target(&s(&txt), UnixPlatform::Macos, true).is_ok(), "有执行位就收");
        assert!(validate_unix_manual_target(&s(&txt), UnixPlatform::Macos, false).is_err());
        assert!(validate_unix_manual_target(&s(&dir_s), UnixPlatform::Macos, true).unwrap_err().contains("这不是一个文件"));
        // Linux：收 .desktop / 可执行文件；.app 目录、.sh 无执行位、普通目录都不收。
        assert!(validate_unix_manual_target(&s(&desk), UnixPlatform::Linux, false).is_ok());
        assert!(validate_unix_manual_target(&s(&txt), UnixPlatform::Linux, true).is_ok());
        assert!(validate_unix_manual_target(&s(&script), UnixPlatform::Linux, false).is_err());
        assert!(validate_unix_manual_target(&s(&txt), UnixPlatform::Linux, false).is_err());
        assert!(validate_unix_manual_target(&s(&app), UnixPlatform::Linux, false).unwrap_err().contains("只收"));
        assert!(validate_unix_manual_target(&s(&dir_s), UnixPlatform::Linux, true).unwrap_err().contains("这不是一个文件"));
        // 两条平台共有：相对路径 / 不存在 → 中文 Err。
        for plat in [UnixPlatform::Macos, UnixPlatform::Linux] {
            assert!(validate_unix_manual_target("relative/app", plat, true).unwrap_err().contains("要给完整路径"));
            assert!(validate_unix_manual_target(&s(&root.join("gone.app")), plat, false).unwrap_err().contains("找不到这个文件"));
            assert!(validate_unix_manual_target(&s(&txt), plat, false).unwrap_err().contains("只收"));
        }
        // .app 目录名以 .app 结尾但其实是普通文件：macOS 也收（按可执行 / 扩展名规则）。
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn split_args_splits_quotes_escapes_and_reports_unterminated() {
        assert!(split_args("").unwrap().is_empty());
        assert!(split_args("   ").unwrap().is_empty());
        assert_eq!(split_args("--portable").unwrap(), vec!["--portable"]);
        assert_eq!(split_args("  --title  \"我的 文档\"  --n 3 ").unwrap(), vec!["--title", "我的 文档", "--n", "3"]);
        assert_eq!(split_args("'a b' ''").unwrap(), vec!["a b", ""]);
        assert_eq!(split_args("\"\" x").unwrap(), vec!["", "x"]);
        assert_eq!(split_args("a\\ b").unwrap(), vec!["a b"], "反斜杠转义空格");
        assert_eq!(split_args("\"q\\\"x\"").unwrap(), vec!["q\"x"], "双引号内的转义引号");
        assert_eq!(split_args("\"c:\\tools\\app.exe\"").unwrap(), vec!["c:\\tools\\app.exe"], "双引号里的反斜杠只对 \" \\ $ ` 生效，其余保留");
        // 引号外的反斜杠转义下一个字符（\T → T）；要保留 Windows 路径里的反斜杠得用双引号包起来（或写 \\）。
        assert_eq!(split_args(r"--dir=C:\Tools\app").unwrap(), vec!["--dir=C:Toolsapp"]);
        assert_eq!(split_args(r#"--dir="C:\Tools\app""#).unwrap(), vec![r"--dir=C:\Tools\app"]);
        assert_eq!(split_args("--x=\"hello\"").unwrap(), vec!["--x=hello"]);
        assert_eq!(split_args("\"😀 中文\" --k=v").unwrap(), vec!["😀 中文", "--k=v"]);
        assert_eq!(split_args("\"a\\$b\\`c\\\"d\\e\"").unwrap(), vec!["a$b`c\"d\\e"]);
        assert!(split_args("\"没闭合").unwrap_err().contains("双引号没闭合"));
        assert!(split_args("'没闭合").unwrap_err().contains("单引号没闭合"));
        assert!(split_args("abc \\").unwrap_err().contains("以反斜杠结尾"));
        assert!(split_args("\"abc\\").unwrap_err().contains("后面少了字符"));
    }

    #[test]
    fn clean_launch_args_and_dir_validate_and_trim() {
        assert_eq!(clean_launch_args(None).unwrap(), None);
        assert_eq!(clean_launch_args(Some("   ")).unwrap(), None);
        assert_eq!(clean_launch_args(Some("  --portable  ")).unwrap().as_deref(), Some("--portable"));
        assert!(clean_launch_args(Some("--a\n--b")).unwrap_err().contains("控制字符"));
        let max = "a".repeat(MAX_LAUNCH_ARGS);
        assert_eq!(clean_launch_args(Some(&max)).unwrap().unwrap().len(), MAX_LAUNCH_ARGS);
        assert!(clean_launch_args(Some(&format!("{max}b"))).unwrap_err().contains("最多 1000 个字"));
        let dir = tmp_app_dir("launchdir");
        let d = dir.display().to_string();
        assert_eq!(clean_launch_dir(None).unwrap(), None);
        assert_eq!(clean_launch_dir(Some("  ")).unwrap(), None);
        assert_eq!(clean_launch_dir(Some(&format!("  \"{d}\"  "))).unwrap().as_deref(), Some(d.as_str()));
        let file = dir.join("a.txt");
        std::fs::write(&file, "x").unwrap();
        assert!(clean_launch_dir(Some(&file.display().to_string())).unwrap_err().contains("不是文件夹"));
        assert!(clean_launch_dir(Some(&dir.join("gone").display().to_string())).unwrap_err().contains("工作目录不存在"));
        assert!(clean_launch_dir(Some("a\nb")).unwrap_err().contains("控制字符"));
        assert!(clean_launch_dir(Some(&"长".repeat(MAX_LAUNCH_DIR + 1))).unwrap_err().contains("最多 500 个字"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn manual_entries_keep_launch_args_and_dir_across_add_update_and_customize() {
        let dir = tmp_app_dir("launchmanual");
        let db = crate::db::open_at(&dir.join("data"), true).expect("开库");
        let work = dir.join("work dir");
        std::fs::create_dir_all(&work).unwrap();
        let exe = dir.join("green.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        make_exec(&exe);
        let ws = work.display().to_string();
        // 添加时带参数与工作目录；名字留空取文件名。
        let a = add_manual_with(&db, None, &exe.display().to_string(), Some("  --portable  "), Some(&ws)).unwrap();
        assert_eq!(a.name, "green");
        assert_eq!(a.launch_args.as_deref(), Some("--portable"));
        assert_eq!(a.launch_dir.as_deref(), Some(ws.as_str()));
        let again = by_id(&db, a.id).unwrap().unwrap();
        assert_eq!((again.launch_args.as_deref(), again.launch_dir.as_deref()), (Some("--portable"), Some(ws.as_str())));
        // 参数里的控制字符 / 不存在的工作目录当场拒，且不留下半条记录。
        let other = dir.join("other.exe");
        std::fs::write(&other, b"MZ").unwrap();
        make_exec(&other);
        assert!(add_manual_with(&db, None, &other.display().to_string(), Some("坏\n参数"), None).unwrap_err().contains("控制字符"));
        assert!(add_manual_with(&db, None, &other.display().to_string(), None, Some(&dir.join("gone").display().to_string())).unwrap_err().contains("工作目录不存在"));
        assert_eq!(list(&db, 50).unwrap().len(), 1, "失败的那两次不建行");
        // 旧的三参包装仍可用：不带参数 = 没设过。
        let b = add_manual(&db, Some("绿"), &other.display().to_string()).unwrap();
        assert_eq!((b.launch_args.as_deref(), b.launch_dir.as_deref()), (None, None));
        // 更新：None 保持原样；Some("") 清空；Some(新值) 替换。
        let kept = update_manual(&db, a.id, Some("改名绿"), None).unwrap();
        assert_eq!((kept.name.as_str(), kept.launch_args.as_deref(), kept.launch_dir.as_deref()), ("改名绿", Some("--portable"), Some(ws.as_str())));
        let changed = update_manual_with(&db, a.id, None, None, Some("--portable --debug"), None).unwrap();
        assert_eq!((changed.launch_args.as_deref(), changed.launch_dir.as_deref()), (Some("--portable --debug"), Some(ws.as_str())));
        let cleared = update_manual_with(&db, a.id, None, None, Some(""), Some("")).unwrap();
        assert_eq!((cleared.launch_args.as_deref(), cleared.launch_dir.as_deref()), (None, None));
        // 扫描出来的条目也能用 app_customize 设参数 / 目录，并能清掉；别名、置顶、隐藏不受影响。
        {
            let conn = db.lock().unwrap();
            conn.execute("INSERT INTO apps (name, kind, target, category) VALUES ('扫出来的', 'lnk', 'C:\\x.lnk', '工具')", []).unwrap();
        }
        let scanned = list(&db, 50).unwrap().into_iter().find(|x| x.name == "扫出来的").unwrap();
        let c = customize(&db, scanned.id, &AppCustomize { alias: Some("扫的".into()), args: Some("--flag".into()), work_dir: Some(ws.clone()), ..Default::default() }).unwrap();
        assert_eq!((c.alias.as_deref(), c.launch_args.as_deref(), c.launch_dir.as_deref()), (Some("扫的"), Some("--flag"), Some(ws.as_str())));
        let c2 = customize(&db, scanned.id, &AppCustomize { args: Some("".into()), ..Default::default() }).unwrap();
        assert_eq!((c2.alias.as_deref(), c2.launch_args.as_deref(), c2.launch_dir.as_deref()), (Some("扫的"), None, Some(ws.as_str())));
        let c3 = customize(&db, scanned.id, &AppCustomize { work_dir: Some("".into()), ..Default::default() }).unwrap();
        assert_eq!(c3.launch_dir.as_deref(), None);
        assert!(customize(&db, scanned.id, &AppCustomize { args: Some("坏\n参数".into()), ..Default::default() }).unwrap_err().contains("控制字符"));
        // 工作目录不是文件夹：经 customize 也拒。
        let file = dir.join("f.txt");
        std::fs::write(&file, "x").unwrap();
        assert!(customize(&db, scanned.id, &AppCustomize { work_dir: Some(file.display().to_string()), ..Default::default() }).unwrap_err().contains("不是文件夹"));
        drop(db);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn manual_app_fields_serialize_with_snake_case_keys_for_frontend_and_export() {
        let a = App { id: 1, name: "绿".into(), kind: "manual".into(), target: "/x/green".into(), category: None, launch_count: 0, last_launched_at: None, alias: None, pinned: false, hidden: false, launch_args: Some("--portable".into()), launch_dir: Some("/tmp".into()) };
        let v = serde_json::to_value(&a).unwrap();
        assert_eq!(v["launch_args"], "--portable");
        assert_eq!(v["launch_dir"], "/tmp");
        let no = App { launch_args: None, launch_dir: None, ..a };
        let v2 = serde_json::to_value(&no).unwrap();
        assert!(v2["launch_args"].is_null() && v2["launch_dir"].is_null());
    }

    /// v0.100：工作目录优先级 —— 用户填的 > 程序自带目录 > 程序所在文件夹。
    #[test]
    fn pick_launch_dir_prefers_user_then_program_dir_then_its_folder() {
        // 用户填了就用用户的，哪怕是相对写的（校验在后端 clean_launch_dir 已保证是存在的目录）。
        assert_eq!(pick_launch_dir(Some(" /data/work "), "/app/dir", "/app/bin/tool.exe"), "/data/work");
        // 没填用户目录：有程序自带目录（.lnk 工作目录 / .desktop 的 Path= / .app 的 MacOS 目录）就用它。
        assert_eq!(pick_launch_dir(None, "/app/dir", "/app/bin/tool.exe"), "/app/dir");
        assert_eq!(pick_launch_dir(Some("   "), "/app/dir", "/app/bin/tool.exe"), "/app/dir");
        // 都没有：退回程序所在的文件夹（绿色软件默认在自己目录里跑）。
        assert_eq!(pick_launch_dir(None, "", "/app/bin/tool.exe"), "/app/bin");
        assert_eq!(pick_launch_dir(None, "  ", "/app/bin/tool"), "/app/bin");
        // 没有父目录（裸命令名 / 空串）：给空串，等于不加工作目录。
        assert_eq!(pick_launch_dir(None, "", "tool"), "");
        assert_eq!(pick_launch_dir(None, "", ""), "");
        // Windows 反斜杠路径同样取父目录（反斜杠只在 Windows 上是分隔符）。
        #[cfg(windows)]
        assert_eq!(pick_launch_dir(None, "", r"C:\Tools\Green\app.exe"), r"C:\Tools\Green");
    }
}
