//! IPC 命令。全部返回 `Result<T, String>`——前端 catch 到就直接 toast（§2.3）。
//!
//! 命名规则：`<领域>_<动作>`，全小写下划线。新增命令必须同时在
//! lib.rs 的 generate_handler! 里登记，否则前端 invoke 会报 "not found"。

use tauri::{Emitter, Manager, State};

use crate::db::{self, Db, Note};
use crate::{AppState, Boot};

fn db<'a>(s: &'a State<'_, AppState>) -> &'a Db {
    &s.db
}

/// 前端 mount 完成、首帧已绘制。幂等：第二次调用直接返回。
///
/// fullscreen：设置页里可以关掉「开机全屏」（DESIGN §15.4）。
/// 前端读完偏好再调这个命令，传 null 表示没读到、按默认开。
///
/// v0.82（ARCHITECTURE §3.2）：切全屏前先把窗口摆到上次退出全屏时所在的
/// 显示器与位置（screen::restore_before_fullscreen），这样 set_fullscreen
/// 生效的那块屏就是用户上次用的那块；退出全屏时 tao 会还原到进入前的矩形。
#[tauri::command]
pub fn app_ready(app: tauri::AppHandle, fullscreen: Option<bool>) -> Result<(), String> {
    let boot = app.state::<Boot>();
    let mut ready = boot
        .first_paint
        .lock()
        .map_err(|_| "Boot 锁被污染".to_string())?;
    if !*ready {
        *ready = true;
        drop(ready);
        let db = &app.state::<AppState>().db;
        if let Some(win) = app.get_webview_window("main") {
            // 先摆位置（窗口还不可见，不会闪），再 show + 全屏。
            crate::screen::restore_before_fullscreen(db, &win);
            win.show().map_err(|e| e.to_string())?;
            // 启动即全屏（ARCHITECTURE §3.2）：必须等首帧画完再切，
            // 否则用户会先看到窗口边框再一闪变成全屏。
            // 用 set_fullscreen 而非 maximize——要盖住任务栏。
            if fullscreen.unwrap_or(true) {
                let _ = win.set_fullscreen(true);
                crate::screen::apply_fullscreen(&win, db, true);
                let _ = app.emit("win", true);
            }
        }
    }
    Ok(())
}

/// v0.82：窗口状态（全屏、位置尺寸、所在显示器、落库的 window.last）——
/// 设置页说明与真机验收都用它读真实情况，不靠猜。
#[derive(serde::Serialize)]
pub struct WinInfo {
    pub fullscreen: bool,
    pub minimized: bool,
    pub scale: f64,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub monitor: Option<String>,
    pub saved: Option<crate::screen::LastWindow>,
    pub monitors: Vec<MonitorInfo>,
}
#[derive(serde::Serialize)]
pub struct MonitorInfo {
    pub name: Option<String>,
    pub primary: bool,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub work: crate::screen::Rect,
}
#[tauri::command]
pub fn window_state(app: tauri::AppHandle) -> Result<WinInfo, String> {
    let db = &app.state::<AppState>().db;
    let win = app.get_webview_window("main").ok_or("窗口不存在")?;
    let pos = win.outer_position().unwrap_or(tauri::PhysicalPosition::new(0, 0));
    let size = win.outer_size().unwrap_or(tauri::PhysicalSize::new(0, 0));
    let (monitor, mut monitors) = crate::screen::monitor_info(&win);
    monitors.sort_by(|a, b| (a.x, a.y).cmp(&(b.x, b.y)));
    Ok(WinInfo {
        fullscreen: win.is_fullscreen().unwrap_or(false),
        minimized: win.is_minimized().unwrap_or(false),
        scale: win.scale_factor().unwrap_or(1.0),
        x: pos.x, y: pos.y, w: size.width, h: size.height,
        monitor,
        saved: crate::screen::load(db),
        monitors,
    })
}
/// v0.82：全屏切换的统一入口。Esc / F11 / 标题栏按钮都走这里，后端负责
/// 全屏边沿的状态落库与圆角；返回切换后的全屏值。
#[tauri::command]
pub fn window_set_fullscreen(app: tauri::AppHandle, on: Option<bool>) -> Result<bool, String> {
    let db = &app.state::<AppState>().db;
    let win = app.get_webview_window("main").ok_or("窗口不存在")?;
    let cur = win.is_fullscreen().unwrap_or(false);
    let want = on.unwrap_or(!cur);
    if want != cur {
        win.set_fullscreen(want).map_err(|e| e.to_string())?;
        // 全屏/退全屏的边沿不能等异步的 Resized 事件：立刻按目标态落圆角/标记（和 observe 共用 LAST_FS）。
        crate::screen::apply_fullscreen(&win, db, want);
        let _ = app.emit("win", want);
    }
    Ok(want)
}

/// 应用内界面缩放（设置 · 通用 → 界面大小，或 Ctrl + / -）。
///
/// 为什么要在后端设：WebView2 的 SetZoomFactor 是落在 controller 上的，
/// 换页 / 重载不会丢，而且比给 <html> 改 CSS zoom 稳——CSS zoom 会连带
/// 影响 fixed 定位与 100vh 的对齐。范围与前端 prefs.ts 的 ZOOM_MIN/MAX 对齐。
#[tauri::command(rename_all = "snake_case")]
pub fn ui_set_zoom(app: tauri::AppHandle, scale: f64) -> Result<(), String> {
    if !(0.75..=2.0).contains(&scale) {
        return Err("缩放范围是 75%–200%".to_string());
    }
    if let Some(win) = app.get_webview_window("main") {
        win.set_zoom(scale).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 主题（v0.40）：前端换 <html data-theme> 的同时调这里，把 WebView2 的底色
/// 和窗口的「原生配色」（滚动条、右键菜单、日期选择器）一起切过去。
///
/// 为什么底色要由后端设：CSS 的 var(--bg) 只管页面内容区，WebView2 在
/// 重绘之前、页面滚动回弹时露出的那一层是 controller 的背景色，建窗时写死在
/// tauri.conf.json 里的是深色；不跟着改，亮色主题下拉伸窗口会闪黑边。
/// 亮色取 tokens.css 里的 --bg（#f3f1e9），深色取 #05060a，两边保持一致。
///
/// `follow` 表示「跟随系统」（prefs.theme == "system"）。这一点很关键：
/// `win.set_theme(Some(..))` 在 Windows 上会调 WebView2 的
/// SetPreferredColorScheme，把页面的 `prefers-color-scheme` 钉死在传入值上；
/// 如果「跟随系统」仍传固定值，matchMedia 就会一直报上一次钉住的皮肤，
/// 再也回不到 Windows 的真实设置。所以 follow=true 时传 None（原生层恢复
/// Auto），系统的深浅变化会经 tao → wry 推回 WebView，matchMedia 随之改变。
#[tauri::command(rename_all = "snake_case")]
pub fn ui_set_theme(app: tauri::AppHandle, theme: String, follow: bool) -> Result<(), String> {
    use tauri::window::Color;
    let (rgb, native) = match theme.as_str() {
        "light" => ((0xf3u8, 0xf1u8, 0xe9u8), tauri::Theme::Light),
        "dark" => ((0x05u8, 0x06u8, 0x0au8), tauri::Theme::Dark),
        other => return Err(format!("不认识的主题：{other}")),
    };
    if let Some(win) = app.get_webview_window("main") {
        // 两个都失败也只记日志不抛错：原生配色是锦上添花，颜色已经由 CSS 换掉，
        // 不该因为某个平台不支持就把设置页的切换动作判成失败。
        let (r, g, b) = if follow {
            match win.set_theme(None) {
                Err(e) => {
                    eprintln!("[helm] 恢复窗口原生主题失败：{e}");
                    rgb
                }
                Ok(()) => match win.theme() {
                    Ok(tauri::Theme::Dark) => (0x05u8, 0x06u8, 0x0au8),
                    _ => (0xf3u8, 0xf1u8, 0xe9u8),
                },
            }
        } else {
            if let Err(e) = win.set_theme(Some(native)) {
                eprintln!("[helm] 设置窗口原生主题失败：{e}");
            }
            rgb
        };
        if let Err(e) = win.set_background_color(Some(Color(r, g, b, 255))) {
            eprintln!("[helm] 设置窗口底色失败：{e}");
        }
    }
    Ok(())
}

#[derive(serde::Serialize)]
pub struct AppInfo {
    pub version: String,
    pub data_dir: String,
    pub db_path: String,
    pub portable: bool,
    pub os: String,
    pub arch: String,
}

/// 设置页「关于」与启动日志用。也说清了「我的数据在哪」。 Mark: unchanged below
#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> Result<AppInfo, String> {
    let d = db(&state);
    let data_dir = d
        .path
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        data_dir,
        db_path: d.path.display().to_string(),
        portable: d.portable,
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
    })
}

#[tauri::command]
pub fn note_list(state: State<'_, AppState>, limit: Option<i64>) -> Result<Vec<Note>, String> {
    db::note_list(db(&state), limit.unwrap_or(200).clamp(1, 2000))
}

#[tauri::command]
pub fn note_create(state: State<'_, AppState>, title: String, content: String) -> Result<Note, String> {
    let t = title.trim();
    let c = content.trim();
    if t.is_empty() && c.is_empty() {
        return Err("笔记不能为空".into());
    }
    // 没写标题时用正文首行兜底，列表才不会是「(无标题)」一片。
    let title = if t.is_empty() {
        c.lines().next().unwrap_or("").chars().take(40).collect()
    } else {
        t.to_string()
    };
    db::note_create(db(&state), &title, c)
}

#[tauri::command]
pub fn note_update(
    state: State<'_, AppState>,
    id: i64,
    title: String,
    content: String,
) -> Result<(), String> {
    db::note_update(db(&state), id, &title, &content)
}

#[tauri::command]
pub fn note_trash(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    db::note_trash(db(&state), id)
}

#[tauri::command]
pub fn note_search(state: State<'_, AppState>, q: String, limit: Option<i64>) -> Result<Vec<Note>, String> {
    let q = q.trim();
    if q.is_empty() {
        return Ok(vec![]);
    }
    // FTS5 语法很挑：用户随手输 "a-b" 会解析失败。整体加引号最稳。
    let escaped = q.replace('"', " ");
    let expr = format!("\"{escaped}\"");
    match db::note_search(db(&state), &expr, limit.unwrap_or(50).clamp(1, 500)) {
        Ok(v) => Ok(v),
        // 用户输入仍然可能让 MATCH 报错，降级成 LIKE，搜得到比搜得准重要。
        Err(_) => db::note_list(db(&state), 200).map(|v| {
            let needle = q.to_lowercase();
            v.into_iter()
                .filter(|n| {
                    n.title.to_lowercase().contains(&needle)
                        || n.content.to_lowercase().contains(&needle)
                })
                .collect()
        }),
    }
}

// ---------------------------------------------------------------- 速记增强（v0.49）：文件夹 / 标签 / 置顶

/// 列表与搜索都带上标签再回前端（folder_id 已在 Note 里）。
fn with_note_tags(state: &State<'_, AppState>, mut notes: Vec<Note>) -> Result<Vec<Note>, String> {
    crate::notes::attach_tags(db(state), &mut notes)?;
    Ok(notes)
}

#[tauri::command]
pub fn notes_list(state: State<'_, AppState>, limit: Option<i64>) -> Result<Vec<Note>, String> {
    let notes = db::note_list(db(&state), limit.unwrap_or(200).clamp(1, 2000))?;
    with_note_tags(&state, notes)
}

/// 速记列表分页（v0.57）：范围 / 标签 / 子串搜索在 SQL 里筛选，返回当页与命中总数。
/// limit 默认 50、夹在 1..=500；offset 负数按 0。
#[tauri::command(rename_all = "snake_case")]
pub fn notes_page(
    state: State<'_, AppState>,
    folder_id: Option<i64>,
    unfiled: Option<bool>,
    tag_id: Option<i64>,
    q: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<crate::notes::NotePage, String> {
    let filter = crate::notes::NoteFilter {
        folder_id,
        unfiled: unfiled.unwrap_or(false),
        tag_id,
        q: q.map(|x| x.trim().to_string()).filter(|x| !x.is_empty()),
    };
    let limit = limit.unwrap_or(50).clamp(1, 500);
    let offset = offset.unwrap_or(0).max(0);
    crate::notes::page(db(&state), &filter, limit, offset)
}

/// 速记双链（v0.65）：正文里 [[当前标题]] 指向它的未删速记（反向链接）。
#[tauri::command]
pub fn notes_links(state: State<'_, AppState>, id: i64) -> Result<Vec<crate::notes::NoteLink>, String> {
    crate::notes::links(db(&state), id)
}

/// 左栏两个准确计数（v0.57）：全部未删速记数、其中未归档的条数。
#[tauri::command]
pub fn notes_counts(state: State<'_, AppState>) -> Result<crate::notes::NoteCounts, String> {
    crate::notes::counts(db(&state))
}

#[tauri::command]
pub fn notes_search(state: State<'_, AppState>, q: String, limit: Option<i64>) -> Result<Vec<Note>, String> {
    // v0.49：速记列表的搜索改走子串匹配（FTS5 的 unicode61 分词不切中文词，
    // 「站会」搜不到「站会速记 2026-12-14」）；全局搜索仍由 search.rs 混合检索。
    let n = limit.unwrap_or(50).clamp(1, 500);
    let notes = crate::db::note_search_like(db(&state), q.trim(), n)?;
    with_note_tags(&state, notes)
}

#[tauri::command(rename_all = "snake_case")]
pub fn note_move(state: State<'_, AppState>, id: i64, folder_id: Option<i64>) -> Result<(), String> {
    crate::notes::note_move(db(&state), id, folder_id)
}

#[tauri::command]
pub fn note_pin(state: State<'_, AppState>, id: i64, pinned: bool) -> Result<(), String> {
    crate::notes::note_pin(db(&state), id, pinned)
}

#[tauri::command(rename_all = "snake_case")]
pub fn note_tags_set(state: State<'_, AppState>, id: i64, tag_ids: Vec<i64>) -> Result<Vec<db::NoteTag>, String> {
    crate::notes::note_tags_set(db(&state), id, &tag_ids)
}

#[tauri::command]
pub fn folder_list(state: State<'_, AppState>) -> Result<Vec<crate::notes::Folder>, String> {
    crate::notes::folder_list(db(&state))
}

#[tauri::command(rename_all = "snake_case")] // v0.54：前端传 parent_id，必须按 snake_case 收参
pub fn folder_create(state: State<'_, AppState>, name: String, parent_id: Option<i64>) -> Result<crate::notes::Folder, String> {
    crate::notes::folder_create(db(&state), &name, parent_id)
}

#[tauri::command]
pub fn folder_rename(state: State<'_, AppState>, id: i64, name: String) -> Result<(), String> {
    crate::notes::folder_rename(db(&state), id, &name)
}

#[tauri::command]
pub fn folder_delete(state: State<'_, AppState>, id: i64) -> Result<usize, String> {
    crate::notes::folder_delete(db(&state), id)
}

#[tauri::command(rename_all = "snake_case")]
pub fn folder_move(state: State<'_, AppState>, id: i64, parent_id: Option<i64>) -> Result<crate::notes::Folder, String> {
    crate::notes::folder_move(db(&state), id, parent_id)
}

#[tauri::command]
pub fn tag_list(state: State<'_, AppState>) -> Result<Vec<crate::notes::Tag>, String> {
    crate::notes::tag_list(db(&state))
}

#[tauri::command]
pub fn tag_create(state: State<'_, AppState>, name: String, color: Option<String>) -> Result<crate::notes::Tag, String> {
    crate::notes::tag_create(db(&state), &name, color.as_deref())
}

#[tauri::command]
pub fn tag_update(state: State<'_, AppState>, id: i64, name: Option<String>, color: Option<String>) -> Result<crate::notes::Tag, String> {
    crate::notes::tag_update(db(&state), id, name.as_deref(), color.as_deref())
}

#[tauri::command]
pub fn tag_delete(state: State<'_, AppState>, id: i64) -> Result<usize, String> {
    crate::notes::tag_delete(db(&state), id)
}

// ---------------------------------------------------------------- 最近删除（v0.51）：列表 / 恢复 / 彻底删除 / 清空

#[tauri::command]
pub fn notes_deleted_list(state: State<'_, AppState>, limit: Option<i64>) -> Result<Vec<crate::notes::TrashNote>, String> {
    crate::notes::deleted_list(db(&state), limit.unwrap_or(100).clamp(1, 500))
}

#[tauri::command]
pub fn note_restore(state: State<'_, AppState>, id: i64) -> Result<Note, String> {
    crate::notes::note_restore(db(&state), id)
}

#[tauri::command]
pub fn note_purge(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    crate::notes::note_purge(db(&state), id)
}

#[tauri::command]
pub fn note_purge_all(state: State<'_, AppState>) -> Result<usize, String> {
    crate::notes::note_purge_all(db(&state))
}

/// 系统读数（CPU / 内存）。前端约每 3 秒拉一次。
/// 不用事件推送：3 秒一次的开销比维护一条推送通道更小，也不会在窗口隐藏时白跑。
#[tauri::command]
pub fn sys_usage(app: tauri::AppHandle) -> Result<crate::sys::SysUsage, String> {
    app.state::<crate::sys::Sys>().read()
}

/// 扫描开始菜单。返回 (找到, 新增)。前端用它说「找到 37 个 · 新增 12」，
/// 而不是默默刷新——用户得知道刚才那一下做了什么。
#[tauri::command]
pub fn app_scan(state: State<'_, AppState>) -> Result<(i64, i64), String> {
    crate::apps::scan(db(&state))
}

#[tauri::command]
pub fn app_list(state: State<'_, AppState>, limit: Option<i64>) -> Result<Vec<crate::apps::App>, String> {
    crate::apps::list(db(&state), limit.unwrap_or(200).clamp(1, 2000))
}

#[tauri::command]
pub fn app_search(
    state: State<'_, AppState>,
    q: String,
    limit: Option<i64>,
) -> Result<Vec<crate::apps::App>, String> {
    crate::apps::search(db(&state), &q, limit.unwrap_or(30).clamp(1, 200))
}

/// 用 async 而不是同步：Tauri 的同步 command 跑在主线程上，而
/// ShellExecuteW 会为了 DDE 程序（Excel / Word）阻塞最多 1.5 秒——
/// 同步的话这 1.5 秒里整个界面（时钟、滚动、动画）都是冻的。
/// async command 走异步 runtime 的线程池，卡住的只是这一次调用。
#[tauri::command]
pub async fn app_launch(state: State<'_, AppState>, id: i64) -> Result<crate::apps::LaunchOut, String> {
    crate::apps::launch(db(&state), id)
}

/// 一批应用的图标（data URL）。卡片一屏 12 个，一次 IPC 拿完，
/// 不要逐个 invoke——12 次跨进程往返在这台机器上要 200ms 以上。
/// 没有图标的返回 null，前端退回首字母色块。
#[tauri::command]
pub fn app_icons(state: State<'_, AppState>, ids: Vec<i64>) -> Result<Vec<Option<String>>, String> {
    let d = db(&state);
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        let app = crate::apps::by_id(d, id)?;
        out.push(app.and_then(|a| crate::icons::data_url(d, &a)));
    }
    Ok(out)
}

/// 速达手动添加（v0.59）：登记一个开始菜单扫不到的绿色软件或快捷方式。
/// 只记路径，不复制文件；name 留空时取文件名（不带扩展名）。
/// v0.100：加可选启动参数 args 与工作目录 work_dir（snake_case，前端按同名传）。
#[tauri::command(rename_all = "snake_case")]
pub fn app_add(
    state: State<'_, AppState>,
    name: Option<String>,
    target: String,
    args: Option<String>,
    work_dir: Option<String>,
) -> Result<crate::apps::App, String> {
    crate::apps::add_manual_with(db(&state), name.as_deref(), &target, args.as_deref(), work_dir.as_deref())
}

/// 移除手动添加的应用：只删速达里的登记行，不碰磁盘上的程序文件。
#[tauri::command]
pub fn app_remove(state: State<'_, AppState>, id: i64) -> Result<crate::apps::App, String> {
    crate::apps::remove_manual(db(&state), id)
}

/// 拖拽导入（v0.59）：逐个登记拖进来的文件，加上的与跳过的（带原因）分开返回。
#[tauri::command]
pub fn app_import_paths(state: State<'_, AppState>, paths: Vec<String>) -> Result<crate::apps::ImportOutcome, String> {
    crate::apps::import_paths(db(&state), &paths)
}

/// 编辑手动添加的条目（v0.62）：改名 / 换路径，或两者一起改；没传的字段保持原样。
/// 只改登记，不移动磁盘上的程序文件；扫描出来的条目不能在这里改。
/// v0.100：再加可选的启动参数 args 与工作目录 work_dir（没传的保持原样，空串清空）。
#[tauri::command(rename_all = "snake_case")]
pub fn app_update(
    state: State<'_, AppState>,
    id: i64,
    name: Option<String>,
    target: Option<String>,
    args: Option<String>,
    work_dir: Option<String>,
) -> Result<crate::apps::App, String> {
    crate::apps::update_manual_with(db(&state), id, name.as_deref(), target.as_deref(), args.as_deref(), work_dir.as_deref())
}

/// 速达自定义（v0.97）：改名（alias，空串=回到原名）、置顶（pinned）、隐藏（hidden）。
/// 三个都可选，没传的保持原样；扫描出来的与手动添加的都生效。只改登记，不动磁盘文件。
/// v0.100：再加 args（启动参数）与 work_dir（工作目录）：扫描出来的 exe / .desktop 也能加参数；
/// 空串 = 清掉，没传 = 保持原样。
#[tauri::command(rename_all = "snake_case")]
pub fn app_customize(
    state: State<'_, AppState>,
    id: i64,
    alias: Option<String>,
    pinned: Option<bool>,
    hidden: Option<bool>,
    args: Option<String>,
    work_dir: Option<String>,
) -> Result<crate::apps::App, String> {
    let patch = crate::apps::AppCustomize { alias, pinned, hidden, args, work_dir };
    crate::apps::customize(db(&state), id, &patch)
}

/// 被隐藏的速达条目（「已隐藏」区用）。app_list / app_search 默认不含它们。
#[tauri::command]
pub fn app_hidden_list(state: State<'_, AppState>) -> Result<Vec<crate::apps::App>, String> {
    crate::apps::hidden_list(db(&state))
}


#[tauri::command]
pub fn setting_get(state: State<'_, AppState>, key: String) -> Result<Option<String>, String> {
    db::setting_get(db(&state), &key)
}

#[tauri::command]
pub fn setting_set(state: State<'_, AppState>, key: String, value: String) -> Result<(), String> {
    db::setting_set(db(&state), &key, &value)
}

#[tauri::command]
pub fn todo_list(state: State<'_, AppState>, limit: Option<i64>) -> Result<Vec<db::Todo>, String> {
    db::todo_list(db(&state), limit.unwrap_or(200).clamp(1, 2000))
}

// Tauri 2 的命令参数默认按 camelCase 匹配 JSON 键，而本项目前后端都用 snake_case
// 字段名（和数据库列一致）。不显式声明的话，`due_at` 会被当成 `dueAt` 去找，
// 找不到又不报错——因为它是 Option，静默变成 None。这个坑踩过一次：
// 前端传了 due_at，落库却永远是 null。
#[tauri::command(rename_all = "snake_case")]
pub fn todo_create(
    state: State<'_, AppState>,
    title: String,
    due_at: Option<i64>,
    priority: Option<i64>,
    repeat_rule: Option<String>,
) -> Result<db::Todo, String> {
    let t = title.trim();
    if t.is_empty() {
        return Err("待办不能为空".into());
    }
    // v0.52：重复规则先校验，再落库——规则非法或没有截止日时不能先插一行再把错误丢回去，
    // 否则界面上报“失败”了，库里却多出一条没规则的孤儿待办。
    let want_rule: Option<String> = match repeat_rule.as_deref() {
        Some(raw) if !raw.trim().is_empty() => match crate::repeat::normalize_repeat(raw)? {
            Some(r) => {
                if due_at.is_none() {
                    return Err("重复待办得先有截止日期".into());
                }
                Some(r)
            }
            None => None,
        },
        _ => None,
    };
    let created = db::todo_create(db(&state), t, due_at, priority)?;
    match want_rule {
        Some(r) => match db::todo_update_full(
            db(&state),
            created.id,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(Some(r.as_str())),
        ) {
            Ok(t) => Ok(t),
            Err(e) => {
                // 极端情况下后写规则失败：把刚插入的那行收回去，别留半条。
                let _ = db::todo_delete(db(&state), created.id);
                Err(e)
            }
        },
        None => Ok(created),
    }
}

/// 勾选 / 取消完成。v0.52 起返回对象：`{ done, spawned, retracted }`——
/// 设了重复规则的待办完成时会生成下一条（spawned），撤销完成时可能撤回那条（retracted）。
#[tauri::command]
pub fn todo_toggle(state: State<'_, AppState>, id: i64, done: Option<bool>) -> Result<db::TodoToggleOut, String> {
    db::todo_toggle_ex(db(&state), id, done)
}

/// 把「设一个值 / 清空 / 不动」三态折成 db 层要的 `Option<Option<i64>>`。
///
/// 为什么不用两层 Option 直接当参数类型：Tauri 的 `CommandItem` 对最外层 `Option`
/// 做了特判，payload 里显式写 `"due_at": null` 会连同外层一起变成 `None`（= 不动），
/// 于是「清空截止」在真机后端上是静默失败的（v0.44 验收时发现，浏览器 mock 因为直接读
/// JS 对象里的 null 反而正常）。现在改成：`due_at` 只承接数字，清空走独立的
/// `clear_due` 布尔；两者同时给出时以清空为准。`remind_at` 同理。
fn merge_nullable(value: Option<i64>, clear: Option<bool>) -> Option<Option<i64>> {
    if clear.unwrap_or(false) {
        return Some(None);
    }
    value.map(Some)
}

/// 部分更新。前端只传要改的字段，`None` 的保持原样。
///
/// 要让截止 / 提醒变成「没有」，传 `clear_due: true` / `clear_remind: true`，
/// 不要传 `due_at: null`（见上面 `merge_nullable` 的说明）。
#[tauri::command(rename_all = "snake_case")]
#[allow(clippy::too_many_arguments)]
pub fn todo_update(
    state: State<'_, AppState>,
    id: i64,
    title: Option<String>,
    note: Option<String>,
    due_at: Option<i64>,
    clear_due: Option<bool>,
    remind_at: Option<i64>,
    clear_remind: Option<bool>,
    priority: Option<i64>,
    pinned: Option<bool>,
    repeat_rule: Option<String>,
    clear_repeat: Option<bool>,
) -> Result<db::Todo, String> {
    if let Some(p) = priority {
        if !(0..=2).contains(&p) {
            return Err(format!("优先级只能是 0/1/2，收到 {p}"));
        }
    }
    // 重复规则三态（v0.52）：clear_repeat=true → 清成一次性；repeat_rule 给值 → 校验并设置；都不给 → 不动。
    // 空字符串按清空处理（与 Agent 工具里 repeat: "" 的口径一致）。
    let repeat: Option<Option<&str>> = if clear_repeat.unwrap_or(false) {
        Some(None)
    } else {
        match repeat_rule.as_deref() {
            None => None,
            Some(raw) if raw.trim().is_empty() => Some(None),
            Some(raw) => Some(Some(raw)),
        }
    };
    db::todo_update_full(
        db(&state),
        id,
        title.as_deref(),
        note.as_deref(),
        merge_nullable(due_at, clear_due),
        merge_nullable(remind_at, clear_remind),
        priority,
        pinned,
        repeat,
    )
}

#[tauri::command]
pub fn todo_get(state: State<'_, AppState>, id: i64) -> Result<Option<db::Todo>, String> {
    db::todo_get(db(&state), id)
}

#[tauri::command]
pub fn todo_delete(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    db::todo_delete(db(&state), id)
}

#[tauri::command]
pub fn todo_search(
    state: State<'_, AppState>,
    q: String,
    limit: Option<i64>,
) -> Result<Vec<db::Todo>, String> {
    let q = q.trim();
    if q.is_empty() {
        return Ok(vec![]);
    }
    // 与 note_search 同样的理由：FTS5 语法挑，整体加引号最稳。
    let escaped = q.replace('"', " ");
    let expr = format!("\"{escaped}\"");
    match db::todo_search(db(&state), &expr, limit.unwrap_or(50).clamp(1, 500)) {
        Ok(v) => Ok(v),
        Err(_) => {
            let needle = q.to_lowercase();
            let all = db::todo_list(db(&state), 500)?;
            Ok(all
                .into_iter()
                .filter(|t| {
                    t.title.to_lowercase().contains(&needle)
                        || t.note
                            .as_deref()
                            .unwrap_or("")
                            .to_lowercase()
                            .contains(&needle)
                })
                .collect())
        }
    }
}

// ---------------- 设置 ----------------

#[tauri::command]
pub fn settings_stats(state: State<'_, AppState>) -> Result<crate::settings::DataStats, String> {
    crate::settings::stats(db(&state))
}

/// v0.56：导出全部适合人读的数据，返回导出回执（路径 / 大小 / 各类条数）。
#[tauri::command]
pub fn settings_export(state: State<'_, AppState>) -> Result<crate::settings::ExportInfo, String> {
    crate::settings::export(db(&state))
}

/// v0.56：上一次成功导出的回执；没有导出过或文件已不在时返回 null。
#[tauri::command]
pub fn settings_export_last(state: State<'_, AppState>) -> Result<Option<crate::settings::ExportInfo>, String> {
    crate::settings::last_export(db(&state))
}

/// v0.58：从 helm-export JSON 回写导入（path 给文件，或 json_text 直接给内容）。
/// 事务替换导出的那些表；导入前自动留一份整目录安全快照；成功后 ping 一下让各面板刷新。
#[tauri::command(rename_all = "snake_case")]
pub fn settings_import(app: tauri::AppHandle, state: State<'_, AppState>, path: Option<String>, json_text: Option<String>) -> Result<crate::settings::ImportResult, String> {
    let res = crate::settings::import(db(&state), path.as_deref(), json_text.as_deref())?;
    crate::agent::ping(&app, 0);
    Ok(res)
}

// ---------------- 云同步（v0.88）：E2E 加密快照 ----------------

/// 同步状态：配置的目录、实际目录、云端文件信息、上次同步回执（只读，不解密）。
#[tauri::command]
pub fn sync_state(state: State<'_, AppState>) -> Result<crate::sync::SyncState, String> {
    crate::sync::state(db(&state))
}

/// 保存同步目录（空串 = 回到默认 <数据目录>/sync）。
#[tauri::command(rename_all = "snake_case")]
pub fn sync_set_dir(state: State<'_, AppState>, dir: String) -> Result<crate::sync::SyncState, String> {
    crate::sync::set_dir(db(&state), &dir)
}

/// 上传：导出快照 → 口令加密封进同步目录。口令不落库。
#[tauri::command]
pub fn sync_push(state: State<'_, AppState>, pass: String) -> Result<crate::sync::SyncState, String> {
    crate::sync::push(db(&state), &pass)
}

/// 拉取：解开云端快照 → settings::import 整份替换（先留安全快照）→ ping 各面板刷新。
#[tauri::command]
pub fn sync_pull(app: tauri::AppHandle, state: State<'_, AppState>, pass: String) -> Result<crate::sync::SyncState, String> {
    let st = crate::sync::pull(db(&state), &pass)?;
    crate::agent::ping(&app, 0);
    Ok(st)
}

/// 打开数据目录，或在资源管理器里定位某个文件（导出后的 JSON / 备份 zip）。
#[tauri::command]
pub fn settings_reveal(path: String) -> Result<(), String> {
    crate::settings::reveal(&path)
}

// ---------------- 整目录备份与恢复（v0.47） ----------------

/// 备份列表（新的在前）+ 上一次恢复的回执。
#[tauri::command]
pub fn backup_list(state: State<'_, AppState>) -> crate::backup::BackupList {
    crate::backup::list(db(&state))
}

/// 立刻打一份整目录备份。会压缩几 MB 的图片/图标，扔到阻塞线程池，别占主线程。
#[tauri::command]
pub async fn backup_create(app: tauri::AppHandle) -> Result<crate::backup::BackupItem, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        crate::backup::create(&st.db)
    })
    .await
    .map_err(|e| format!("备份线程挂了：{e}"))?
}

/// 从指定备份恢复：在线阶段校验 + 安全快照 + 暂存，成功后重启应用，在下次启动的开库前完成替换。
#[tauri::command]
pub async fn backup_restore(app: tauri::AppHandle, path: String) -> Result<crate::backup::RestorePlan, String> {
    let h = app.clone();
    let plan = tauri::async_runtime::spawn_blocking(move || {
        let st = h.state::<AppState>();
        crate::backup::stage_restore(&st.db, std::path::Path::new(&path))
    })
    .await
    .map_err(|e| format!("恢复线程挂了：{e}"))??;
    eprintln!("[helm] 恢复已暂存：{}（重启后替换数据目录）", plan.backup_name);
    app.restart();
}

#[tauri::command]
pub fn settings_prefs(state: State<'_, AppState>) -> Result<Vec<(String, String)>, String> {
    crate::settings::prefs(db(&state))
}

#[tauri::command]
pub fn autostart_get() -> Result<bool, String> {
    Ok(crate::settings::autostart_enabled())
}

/// v0.84：设置页与托盘共用同一条写入路径（tray::apply_autostart），
/// 切换后托盘勾选、悬停提示和广播事件同步更新。app 参数在旧签名里没有，前端不用改。
#[tauri::command]
pub fn autostart_set(app: tauri::AppHandle, on: bool) -> Result<bool, String> {
    crate::tray::apply_autostart(&app, on)
}

// ---------------- 托盘与全局快捷键（v0.84） ----------------

/// 托盘现状：图标在不在、悬停提示、菜单项与「开机启动」勾选。真机验收与设置页都读它。
#[tauri::command]
pub fn tray_state(app: tauri::AppHandle) -> Result<crate::tray::TrayInfo, String> {
    crate::tray::info(&app)
}

/// 触发托盘菜单某一项（与真实点击走同一条 tray::menu_action；「quit」会退出进程）。
#[tauri::command]
pub fn tray_menu(app: tauri::AppHandle, id: String) -> Result<(), String> {
    crate::tray::menu_action(&app, &id)
}

/// 全局快捷键真实状态（v0.84）：呼出键是否真的注册上了、偏好开没开、被占用时的原因，
/// 以及截图 / 快速粘贴两把固定键是否就位。
#[tauri::command]
pub fn hotkey_state(app: tauri::AppHandle) -> crate::hotkeys::HotkeyState {
    crate::hotkeys::state(&app)
}

/// 开关「全局呼出 Ctrl+Shift+Space」（v0.84）：写偏好并即时注册 / 取消注册。
/// 打开时被别的程序占用会返回 Err，错误里带原始原因；偏好仍记成开，下次启动继续试。
#[tauri::command]
pub fn hotkey_set_global(app: tauri::AppHandle, on: bool) -> Result<crate::hotkeys::HotkeyState, String> {
    crate::hotkeys::set_global(&app, on)
}

// ---------------- 授权目录与回收站（file.* 工具的面） ----------------

#[tauri::command]
pub fn files_roots(state: State<'_, AppState>) -> Result<Vec<crate::files::RootInfo>, String> {
    crate::files::roots(db(&state))
}

#[tauri::command]
pub fn files_add_root(
    state: State<'_, AppState>,
    path: String,
) -> Result<Vec<crate::files::RootInfo>, String> {
    crate::files::add_root(db(&state), &path)
}

#[tauri::command]
pub fn files_remove_root(
    state: State<'_, AppState>,
    path: String,
) -> Result<Vec<crate::files::RootInfo>, String> {
    crate::files::remove_root(db(&state), &path)
}

#[tauri::command]
pub fn files_suggest_roots() -> Vec<String> {
    crate::files::suggest_roots()
}

#[tauri::command]
pub fn files_trash_list(state: State<'_, AppState>) -> Result<Vec<crate::files::TrashItem>, String> {
    crate::files::trash_list(db(&state))
}

#[tauri::command]
pub fn files_trash_restore(state: State<'_, AppState>, id: i64) -> Result<String, String> {
    crate::files::trash_restore(db(&state), id)
}

#[tauri::command]
pub fn files_trash_delete(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    crate::files::trash_delete(db(&state), id)
}

#[tauri::command]
pub fn files_trash_clear(state: State<'_, AppState>) -> Result<usize, String> {
    crate::files::trash_clear(db(&state))
}


// ---------------- shell 允许列表（shell.* 工具的面） ----------------

#[tauri::command]
pub fn shell_allow_get(state: State<'_, AppState>) -> Result<Vec<crate::shell::AllowInfo>, String> {
    crate::shell::allow_entries(db(&state))
}

#[tauri::command]
pub fn shell_allow_add(
    state: State<'_, AppState>,
    expr: String,
) -> Result<Vec<crate::shell::AllowInfo>, String> {
    crate::shell::add_allow(db(&state), &expr)
}

#[tauri::command]
pub fn shell_allow_remove(
    state: State<'_, AppState>,
    expr: String,
) -> Result<Vec<crate::shell::AllowInfo>, String> {
    crate::shell::remove_allow(db(&state), &expr)
}

// ---------------- 剪贴板 ----------------

#[tauri::command(rename_all = "snake_case")]
pub fn clip_list(
    state: State<'_, AppState>,
    limit: Option<i64>,
    kind: Option<String>,
) -> Result<Vec<crate::clips::Clip>, String> {
    let k = kind.unwrap_or_default();
    crate::clips::list(
        db(&state),
        limit.unwrap_or(200).clamp(1, 1000),
        if k.is_empty() { None } else { Some(k.as_str()) },
    )
}

#[tauri::command(rename_all = "snake_case")]
pub fn clip_search(
    state: State<'_, AppState>,
    q: String,
    limit: Option<i64>,
) -> Result<Vec<crate::clips::Clip>, String> {
    if q.trim().is_empty() {
        return Ok(vec![]);
    }
    crate::clips::search(db(&state), &q, limit.unwrap_or(50).clamp(1, 500))
}

/// on 为 null 表示「翻转」：点一下固定，再点一下取消。
#[tauri::command(rename_all = "snake_case")]
pub fn clip_pin(state: State<'_, AppState>, id: i64, on: Option<bool>) -> Result<bool, String> {
    crate::clips::pin(db(&state), id, on)
}

#[tauri::command(rename_all = "snake_case")]
pub fn clip_delete(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    crate::clips::delete(db(&state), id)
}

#[tauri::command(rename_all = "snake_case")]
pub fn clip_clear(state: State<'_, AppState>) -> Result<i64, String> {
    crate::clips::clear_unpinned(db(&state))
}

/// 批量删除（v0.67「清理建议」）。
#[tauri::command(rename_all = "snake_case")]
pub fn clip_delete_many(state: State<'_, AppState>, ids: Vec<i64>) -> Result<i64, String> {
    crate::clips::delete_many(db(&state), &ids)
}

/// 把历史里的一条放回剪贴板（用户选中的是「再复制一次」，不是「打开」）。
#[tauri::command(rename_all = "snake_case")]
pub fn clip_copy(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    crate::clips::copy_back(db(&state), id)
}

#[tauri::command(rename_all = "snake_case")]
pub fn clip_image(state: State<'_, AppState>, id: i64) -> Result<Option<String>, String> {
    crate::clips::image_data_url(db(&state), id)
}

#[tauri::command(rename_all = "snake_case")]
pub fn clip_paused(state: State<'_, AppState>) -> Result<bool, String> {
    Ok(!crate::clips::recording(db(&state)))
}

#[tauri::command(rename_all = "snake_case")]
pub fn clip_set_paused(state: State<'_, AppState>, paused: bool) -> Result<bool, String> {
    crate::clips::set_paused(db(&state), paused)
}


// ---------------- 快速粘贴面板（v0.46） ----------------

/// 面板显示后取一次这次的上下文（记住的目标窗口标题）。
#[tauri::command]
pub fn paste_info(app: tauri::AppHandle) -> crate::paste::OpenInfo {
    crate::paste::info(&app)
}

/// 选中一条并粘贴：收起面板、把焦点还给原窗口、写回剪贴板、发 Ctrl+V。
#[tauri::command(rename_all = "snake_case")]
pub fn paste_accept(app: tauri::AppHandle, id: i64) -> Result<(), String> {
    crate::paste::accept_async(&app, id)
}

/// 面板自己收起（Esc）；restore 为真时把焦点还给原窗口。
#[tauri::command(rename_all = "snake_case")]
pub fn paste_hide(app: tauri::AppHandle, restore: Option<bool>) -> Result<(), String> {
    crate::paste::hide(&app, restore.unwrap_or(false))
}

// ---------------- 截图与贴图（v0.42） ----------------

/// 开始一次全屏框选截图：抓当前显示器冻结帧、把主窗切到全屏覆盖层。
#[tauri::command]
pub fn snip_start(app: tauri::AppHandle) -> Result<(), String> {
    crate::snip::start(&app)
}

/// 取冻结帧（整屏 PNG data URL）。前端收到 snip 事件后调它。
#[tauri::command]
pub fn snip_frame(state: State<'_, crate::snip::Snip>) -> Result<crate::snip::SnipFrame, String> {
    crate::snip::frame(&state)
}

/// 结束框选：action = copy | pin | save | cancel；x/y/w/h 是相对画面左上角的物理像素。
///
/// 必须是 async：选「贴到桌面」时 finish 会在命令里创建贴图 WebView 窗，
/// 而 Windows 上同步命令跑在主线程里，WebviewWindowBuilder::build 会等主线程而卡死
/// （Tauri 文档的 known issue）。async 命令跑在后台线程池，主线程能继续转事件循环。
#[tauri::command(rename_all = "snake_case")]
pub async fn snip_finish(
    app: tauri::AppHandle,
    action: String,
    x: Option<i64>,
    y: Option<i64>,
    w: Option<i64>,
    h: Option<i64>,
) -> Result<crate::snip::SnipDone, String> {
    crate::snip::finish(&app, &action, x, y, w, h)
}

/// 贴图窗启动后读自己的图（每张贴图一个独立 WebView，不共享主窗内存）。
#[tauri::command(rename_all = "snake_case")]
pub fn sticker_view(
    app: tauri::AppHandle,
    id: i64,
) -> Result<crate::snip::StickerView, String> {
    crate::snip::sticker_view(&app, id)
}

/// 贴图把图片画完后叫一声：后端这才把透明窗显示出来，避免先闪一块空白。
#[tauri::command(rename_all = "snake_case")]
pub fn sticker_ready(app: tauri::AppHandle, id: i64) -> Result<(), String> {
    crate::snip::sticker_ready(&app, id)
}

/// 拖动结束（防抖后）保存位置：后端读窗口真实物理位置再换算逻辑坐标落表。
#[tauri::command(rename_all = "snake_case")]
pub fn sticker_move(app: tauri::AppHandle, id: i64) -> Result<(), String> {
    crate::snip::sticker_move(&app, id)
}

#[tauri::command(rename_all = "snake_case")]
pub fn sticker_copy(app: tauri::AppHandle, id: i64) -> Result<(), String> {
    crate::snip::sticker_copy(&app, id)
}

/// 关掉一张贴图：删记录与 PNG，再销毁窗口。
#[tauri::command(rename_all = "snake_case")]
pub fn sticker_close(app: tauri::AppHandle, id: i64) -> Result<(), String> {
    crate::snip::sticker_close(&app, id)
}

// ---------------- 日历 ----------------

#[tauri::command(rename_all = "snake_case")]
pub fn event_list(
    state: State<'_, AppState>,
    from: i64,
    to: i64,
) -> Result<Vec<crate::events::Event>, String> {
    crate::events::list(db(&state), from, to)
}

/// 本周事件。base 不传就按此刻算——前端只在「今天」这一格上用得到。
#[tauri::command(rename_all = "snake_case")]
pub fn event_week(
    state: State<'_, AppState>,
    base: Option<i64>,
) -> Result<Vec<crate::events::Event>, String> {
    crate::events::week(db(&state), base.unwrap_or_else(db::now_ms))
}

#[tauri::command(rename_all = "snake_case")]
pub fn event_create(
    state: State<'_, AppState>,
    title: String,
    start_at: i64,
    end_at: i64,
    all_day: Option<bool>,
    category: Option<String>,
    note: Option<String>,
    remind_at: Option<i64>,
) -> Result<crate::events::Event, String> {
    crate::events::create_with_remind(
        db(&state),
        &title,
        start_at,
        end_at,
        all_day.unwrap_or(false),
        &category.unwrap_or_else(|| "work".into()),
        note.as_deref(),
        remind_at,
    )
}

/// 改日程（v0.64 起带提醒）。提醒三态与 todo_update 的 clear_remind 同一套协议：
/// 都不传 = 没明说（若起止变了，已有的提醒按原提前量跟着开始时间平移）；
/// clear_remind=true = 清掉；remind_at=毫秒 = 设成这个时刻（必须早于结束）。
#[tauri::command(rename_all = "snake_case")]
pub fn event_update(
    state: State<'_, AppState>,
    id: i64,
    title: Option<String>,
    start_at: Option<i64>,
    end_at: Option<i64>,
    all_day: Option<bool>,
    category: Option<String>,
    note: Option<String>,
    remind_at: Option<i64>,
    clear_remind: Option<bool>,
) -> Result<crate::events::Event, String> {
    let remind: Option<Option<i64>> = if clear_remind.unwrap_or(false) {
        Some(None)
    } else {
        remind_at.map(Some)
    };
    crate::events::update_with_remind(
        db(&state),
        id,
        title.as_deref(),
        start_at,
        end_at,
        all_day,
        category.as_deref(),
        note.as_deref(),
        remind,
    )
}

#[tauri::command(rename_all = "snake_case")]
pub fn event_delete(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    crate::events::delete(db(&state), id)
}


// ── 模型配置（ARCHITECTURE §17.2）──────────────────────────────────
// 四个命令都带 snake_case：前端一直用 snake_case，不显式声明会静默丢参数
// （todo_create 的 due_at 就栽在这上面过）。

#[tauri::command]
pub fn model_get(state: State<'_, AppState>) -> Result<crate::model::ModelState, String> {
    Ok(crate::model::get(db(&state)))
}

#[tauri::command(rename_all = "snake_case")]
pub fn model_set(
    state: State<'_, AppState>,
    provider: String,
    base_url: String,
    model: String,
    api_key: Option<String>,
) -> Result<crate::model::ModelState, String> {
    crate::model::set(db(&state), &provider, &base_url, &model, api_key)
}

/// 设置模型能不能看图：auto（按模型名猜）/ on / off。
#[tauri::command(rename_all = "snake_case")]
pub fn model_set_vision(
    state: State<'_, AppState>,
    mode: String,
) -> Result<crate::model::ModelState, String> {
    crate::model::set_vision(db(&state), &mode)
}

/// 把一次测试结果落库。真正发请求在前端（WebView 直连，见 model.ts 的注释），
/// 这里只负责「记住结果」——这样换台机器、清缓存都不用重测。
#[tauri::command(rename_all = "snake_case")]
pub fn model_record_test(
    state: State<'_, AppState>,
    ok: bool,
    ms: i64,
) -> Result<crate::model::ModelState, String> {
    crate::model::record_test(db(&state), ok, ms)
}

/// 取 Key 明文给前端发请求用。这是全应用唯一把 Key 交给 WebView 的地方：
/// 它在内存里待几十毫秒，用完不留。
#[tauri::command]
pub fn model_key() -> Result<String, String> {
    crate::model::key()
}


// ── 核心记忆（引导第 3 步 / 设置 · Agent）─────────────────────────────

#[tauri::command]
pub fn memory_list(state: State<'_, AppState>) -> Result<Vec<crate::memory::Memory>, String> {
    crate::memory::list(db(&state))
}

#[tauri::command(rename_all = "snake_case")]
pub fn memory_put(
    state: State<'_, AppState>,
    key: String,
    value: String,
    source: Option<String>,
) -> Result<Vec<crate::memory::Memory>, String> {
    crate::memory::put(db(&state), &key, &value, &source.unwrap_or_else(|| "user".into()))?;
    crate::memory::list(db(&state))
}

/// 引导第 3 步一次写三条。传数组而不是三个 Optional 参数：
/// 将来加第四个问题不用改签名。
#[tauri::command(rename_all = "snake_case")]
pub fn memory_put_core(
    state: State<'_, AppState>,
    pairs: Vec<(String, String)>,
    source: Option<String>,
) -> Result<Vec<crate::memory::Memory>, String> {
    crate::memory::put_core(
        db(&state),
        &pairs,
        &source.unwrap_or_else(|| "onboarding".into()),
    )
}

/// 显式记一条（memory.save）。layer 默认 core：用户说「记住」就是核心。
#[tauri::command(rename_all = "snake_case")]
pub fn memory_save(
    state: State<'_, AppState>,
    text: String,
    kind: Option<String>,
    source: Option<String>,
) -> Result<Vec<crate::memory::Memory>, String> {
    crate::memory::remember(
        db(&state),
        &text,
        &kind.unwrap_or_else(|| "fact".into()),
        &source.unwrap_or_else(|| "你说".into()),
        1.0,
    )?;
    crate::memory::list(db(&state))
}

#[tauri::command(rename_all = "snake_case")]
pub fn memory_update(
    state: State<'_, AppState>,
    key: String,
    value: String,
    by_user: Option<bool>,
) -> Result<Vec<crate::memory::Memory>, String> {
    crate::memory::update(db(&state), &key, &value, by_user.unwrap_or(true))
}

#[tauri::command(rename_all = "snake_case")]
pub fn memory_layer(
    state: State<'_, AppState>,
    key: String,
    layer: String,
) -> Result<Vec<crate::memory::Memory>, String> {
    if layer != "core" && layer != "archival" && layer != "cand" {
        return Err(format!("不认识的层：{layer}"));
    }
    crate::memory::set_layer(db(&state), &key, &layer)
}

#[tauri::command(rename_all = "snake_case")]
pub fn memory_pin(
    state: State<'_, AppState>,
    key: String,
    pinned: bool,
) -> Result<Vec<crate::memory::Memory>, String> {
    crate::memory::set_pinned(db(&state), &key, pinned)
}

/// 核心区用量。单独一条而不是塞进 memory_list：容量条每敲一个字都要能重算，
/// 而重算不该顺带把 40 条正文再传一遍。
#[tauri::command]
pub fn memory_usage(state: State<'_, AppState>) -> Result<(usize, i64), String> {
    crate::memory::usage(db(&state))
}

#[tauri::command]
pub fn memory_history(state: State<'_, AppState>, limit: Option<i64>) -> Result<Vec<crate::memory::Hist>, String> {
    crate::memory::history(db(&state), limit.unwrap_or(20).clamp(1, 200))
}

#[tauri::command(rename_all = "snake_case")]
pub fn memory_delete(state: State<'_, AppState>, key: String) -> Result<Vec<crate::memory::Memory>, String> {
    crate::memory::del(db(&state), &key)?;
    crate::memory::list(db(&state))
}

/// v0.55：清空全部长期记忆（核心 / 归档 / 候选 + 引导写下的固定键），返回删掉的条数。
/// 只删 memory 一张表，速记、待办、日历、任务历史都不动；硬删除，不可撤销。
/// 删完推一次 "agent" 事件：记忆面板、侧栏候选角标、抽屉里的记忆摘要都靠它重读，
/// 否则清空后角标还挂着旧数字。事件不带载荷（与 agent::ping 同一约定：只喊「变了」）。
#[tauri::command]
pub fn memory_clear(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<i64, String> {
    let n = crate::memory::clear(db(&state))?;
    crate::agent::ping(&app, 0);
    Ok(n)
}


// ---------------------------------------------------------------- MCP（v0.39）

/// 列出全部 MCP 服务器：启用的会连上并列工具（带缓存），禁用的只回显配置。
///
/// async + 后台线程：首次连接可能要起子进程或走 HTTP 握手，最多等 10 秒，
/// 同步 command 跑在主线程上会把整个设置窗（甚至首帧）冻住。
#[tauri::command]
pub async fn mcp_list(app: tauri::AppHandle) -> Vec<crate::mcp::ServerView> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        crate::mcp::list_servers(db(&state))
    })
    .await
    .unwrap_or_default()
}

/// 新建或更新一个 MCP 服务器（按 name 覆盖）。返回保存后的名字。
#[tauri::command]
pub fn mcp_save(state: State<'_, AppState>, cfg: serde_json::Value) -> Result<String, String> {
    crate::mcp::save(db(&state), &cfg)
}

/// 删除一个 MCP 服务器：配置、权限覆盖、连接与缓存一起清掉。
#[tauri::command(rename_all = "snake_case")]
pub fn mcp_remove(state: State<'_, AppState>, name: String) -> Result<(), String> {
    crate::mcp::remove(db(&state), &name)
}

/// 强制重测一个服务器（丢缓存、重连、重新列工具）。
#[tauri::command(rename_all = "snake_case")]
pub async fn mcp_test(app: tauri::AppHandle, name: String) -> Result<crate::mcp::ServerView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        crate::mcp::test_server(db(&state), &name)
    })
    .await
    .map_err(|e| format!("测试线程挂了：{e}"))?
}

/// 设置服务器级权限：auto / ask / deny；空串 = 回到默认（只读自动、其余询问）。
#[tauri::command(rename_all = "snake_case")]
pub fn mcp_set_perm(state: State<'_, AppState>, name: String, perm: String) -> Result<(), String> {
    crate::mcp::set_perm(db(&state), &name, &perm)
}


/// 测一次连接。Key 从凭据管理器现取（前端不用把 Key 传上来），
/// 结果落库——「测过但失败」与「从没测过」在界面上是两种状态。
#[tauri::command(rename_all = "snake_case")]
pub fn model_test(state: State<'_, AppState>) -> Result<crate::modeltest::TestResult, String> {
    let cfg = crate::model::get(db(&state));
    let key = crate::model::key().unwrap_or_default();
    if key.is_empty() {
        return Err("还没有填 API Key。先粘一条，再测。".into());
    }
    let r = crate::modeltest::test(&cfg.cfg.base_url, &cfg.cfg.model, &key);
    crate::model::record_test(db(&state), r.ok, r.latency_ms)?;
    Ok(r)
}


// ---------------------------------------------------------------- Agent

/// 起一轮对话。立刻返回任务（界面先画出「规划中」），进度靠 "agent" 事件推。
/// 定时日程的下次时间。抽屉里那三行用它，不在前端硬编码 08:30。
#[tauri::command]
pub fn sched_info(state: State<'_, AppState>) -> Result<Vec<crate::sched::Info>, String> {
    crate::sched::info(db(&state))
}

/// 改日程时间。抽屉与设置页共用，改完下一次 sched_info 就是新时间。
#[tauri::command(rename_all = "snake_case")]
pub fn sched_set(state: State<'_, AppState>, key: String, at: String) -> Result<(), String> {
    crate::sched::set_at(db(&state), &key, &at)
}

#[tauri::command(rename_all = "snake_case")]
pub fn agent_start(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    goal: String,
    trigger: Option<String>,
) -> Result<crate::agent::SubmitOut, String> {
    let agent = app.state::<crate::agent::Agent>();
    crate::agent::start(&app, db(&state), &agent, &goal, &trigger.unwrap_or_else(|| "manual".into()))
}

/// ---------------------------------------------------------------- 通知

/// 今天的通知全量（含被挡下的）。面板打开时读它，两三条的规模不需要分页。
#[tauri::command]
pub fn notify_list(state: State<'_, AppState>) -> Result<Vec<crate::notify::Nt>, String> {
    crate::notify::list(db(&state))
}

/// 铃铛徽标要的三个数：用掉几次、还剩几次、未读几条，外加下一次固定日程。
#[tauri::command]
pub fn notify_state(state: State<'_, AppState>) -> Result<crate::notify::State, String> {
    crate::notify::state(db(&state))
}

#[tauri::command]
pub fn notify_read(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    crate::notify::read(db(&state), id)
}

#[tauri::command(rename_all = "snake_case")]
pub fn notify_read_all(state: State<'_, AppState>) -> Result<(), String> {
    crate::notify::read_all(db(&state))
}

/// 静音到 HH:MM（今天的，已过就顺延明天）；不传按 18:00。
#[tauri::command]
pub fn notify_mute(state: State<'_, AppState>, until: Option<String>) -> Result<i64, String> {
    crate::notify::mute(db(&state), until.as_deref())
}

#[tauri::command]
pub fn notify_unmute(state: State<'_, AppState>) -> Result<(), String> {
    crate::notify::unmute(db(&state))
}

/// 手动记一条通知。给「跑一次技能」这种没有后台触发源的地方用；
/// 也可以从命令行/脚本里推一条进来（ARCHITECTURE §19 的 notify.send 走同一条路）。
#[tauri::command(rename_all = "snake_case")]
pub fn notify_push(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    title: String,
    body: Option<String>,
    skill: Option<String>,
    ritual: Option<bool>,
    task_id: Option<i64>,
) -> Result<crate::notify::Nt, String> {
    let out = crate::notify::push(
        db(&state),
        task_id,
        skill.as_deref(),
        &title,
        body.as_deref(),
        ritual.unwrap_or(false),
    )?;
    // v0.73：推完立刻 ping 一下，App.vue 收到后会 refreshNotify()——铃铛徽标与开着的通知面板才能马上反映新来的 / 被挡下的这一条（以前只有 sched 自己 ping）。
    crate::agent::ping(&app, out.task_id.unwrap_or(0));
    Ok(out)
}

/// 改静默时段（v0.73）：from/to 都是 HH:MM；from == to 等于关掉静默。返回改完后的状态。
#[tauri::command(rename_all = "snake_case")]
pub fn notify_quiet_set(state: State<'_, AppState>, from: String, to: String) -> Result<crate::notify::State, String> {
    crate::notify::set_quiet(db(&state), &from, &to)
}

// ---------------------------------------------------------------- 技能

/// 全部技能 + 启用状态 + 最近几次。面板一次取全：技能是文件，
/// 每张卡都要自己的「最近」，分成 N 个命令只会多 N 次往返。
#[tauri::command]
pub fn skill_list(state: State<'_ , AppState>) -> Result<Vec<crate::skills::Skill>, String> {
    crate::skills::list(db(&state))
}

#[tauri::command]
pub fn skill_toggle(state: State<'_ , AppState>, name: String, on: bool) -> Result<(), String> {
    crate::skills::toggle(db(&state), &name, on)
}

#[tauri::command]
pub fn skill_save(state: State<'_ , AppState>, name: String, source: String) -> Result<(), String> {
    crate::skills::save(db(&state), &name, &source)
}

/// 新建。工具有效性在这里校验：写一个不存在的工具名，等到起跑时才发现就晚了。
#[tauri::command]
pub fn skill_create(
    state: State<'_ , AppState>,
    name: String,
    title: Option<String>,
    when: Option<String>,
    tools: Option<Vec<String>>,
    steps: Option<Vec<String>>,
) -> Result<(), String> {
    crate::skills::create(
        db(&state),
        &name,
        title.as_deref().unwrap_or(""),
        when.as_deref().unwrap_or(""),
        &tools.unwrap_or_default(),
        &steps.unwrap_or_default(),
    )
}

/// 按技能起跑：关面板、开抽屉、以技能名起跑（DESIGN §18.5）。
/// 走的就是 agent_start 那条链，技能只是多带一个白名单——
/// 让它落到同一套规划/审批流里，而不是另开一条暗道。
#[tauri::command]
pub fn skill_run(
    app: tauri::AppHandle,
    state: State<'_ , AppState>,
    name: String,
    input: Option<String>,
) -> Result<crate::agent::SubmitOut, String> {
    let sk = crate::skills::by_name(db(&state), &name)
        .ok_or_else(|| format!("没有叫「{name}」的技能"))?;
    if !sk.enabled {
        return Err(format!("「{}」现在是停用的，先在面板里启用", sk.title));
    }
    let goal = match input.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        Some(s) => s,
        None => sk.title.clone(),
    };
    let agent = app.state::<crate::agent::Agent>();
    crate::agent::start_in(
        &app,
        db(&state),
        &agent,
        &goal,
        &format!("skill.{name}"),
        Some(&name),
    )
}

/// 技能目录，供「打开文件夹」用。
#[tauri::command]
pub fn skill_dir(state: State<'_ , AppState>) -> String {
    crate::skills::dir_of(db(&state)).to_string_lossy().to_string()
}

/// 扩展（v0.91）：全部扩展 + 启用状态 + 正文。
#[tauri::command]
pub fn ext_list(state: State<'_ , AppState>) -> Result<Vec<crate::extensions::Extension>, String> {
    crate::extensions::list(db(&state))
}

#[tauri::command]
pub fn ext_toggle(state: State<'_ , AppState>, name: String, on: bool) -> Result<(), String> {
    crate::extensions::toggle(db(&state), &name, on)
}

#[tauri::command]
pub fn ext_save(state: State<'_ , AppState>, name: String, source: String) -> Result<(), String> {
    crate::extensions::save(db(&state), &name, &source)
}

/// 新建扩展：返回归一化后真正落盘的 slug。
#[tauri::command]
pub fn ext_create(
    state: State<'_ , AppState>,
    name: String,
    title: Option<String>,
    when: Option<String>,
    body: String,
) -> Result<String, String> {
    crate::extensions::create(
        db(&state),
        &name,
        title.as_deref().unwrap_or(""),
        when.as_deref().unwrap_or(""),
        &body,
    )
}

#[tauri::command]
pub fn ext_remove(state: State<'_ , AppState>, name: String) -> Result<(), String> {
    crate::extensions::remove(db(&state), &name)
}

/// 扩展目录，供「打开文件夹」用。
#[tauri::command]
pub fn ext_dir(state: State<'_ , AppState>) -> String {
    crate::extensions::dir_of(db(&state)).to_string_lossy().to_string()
}

/// 一次取全：任务 + 事件流。卡片要重绘时只发一个 IPC。
/// 一次取全：任务 + 事件流 + 正在流式回话的进度（v0.86）。卡片要重绘时只发一个 IPC。
#[tauri::command(rename_all = "snake_case")]
pub fn agent_detail(state: State<'_, AppState>, agent: State<'_, crate::agent::Agent>, id: i64) -> Result<crate::agent::Detail, String> {
    let mut d = crate::agent::detail(db(&state), id)?;
    d.live = agent.live(id);
    Ok(d)
}

/// 最近的任务，新的在前。界面启动时用它接上「上次说到哪」。
#[tauri::command(rename_all = "snake_case")]
pub fn agent_recent(state: State<'_, AppState>, limit: Option<i64>) -> Result<Vec<crate::agent::Task>, String> {
    crate::agent::list(db(&state), limit.unwrap_or(8).clamp(1, 50))
}

/// 最近任务：收尾超过 24 小时、沉出卡片与抽屉的那一批（AGENT §20.7）。
#[tauri::command(rename_all = "snake_case")]
pub fn agent_archive(state: State<'_, AppState>, limit: Option<i64>) -> Result<Vec<crate::agent::Archived>, String> {
    crate::agent::archive(db(&state), limit.unwrap_or(60).clamp(1, 300))
}

/// 当前有没有任务在跑（含「停下来等你点头」）。卡片挂载时问一次，
/// 避免刷新之后以为自己在待命。
#[tauri::command(rename_all = "snake_case")]
pub fn agent_running(state: State<'_, AppState>) -> Option<i64> {
    crate::agent::busy(db(&state))
}

/// 审批：allow / always / skip；带打字确认的审批（memory.forget）要把确认词带上。
#[tauri::command(rename_all = "snake_case")]
pub fn agent_approve(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: i64,
    call_id: String,
    action: String,
    confirm_text: Option<String>,
) -> Result<(), String> {
    crate::agent::approve(&app, db(&state), id, &call_id, &action, confirm_text.as_deref())
}


/// 本会话已放行的工具（v0.69）：进程内存里的「本会话总是允许」名单，排序后返回。
/// 只读不写库，退出即失效；设置页权限页的「本会话已放行」看的就是它。
#[tauri::command(rename_all = "snake_case")]
pub fn agent_session_allows(agent: State<'_, crate::agent::Agent>) -> Vec<String> {
    agent.session_allows()
}


/// 撤销本会话放行：name 给了撤一条，没给就清空全部。返回这次撤掉了几个（幂等）。
#[tauri::command(rename_all = "snake_case")]
pub fn agent_session_revoke(agent: State<'_, crate::agent::Agent>, name: Option<String>) -> usize {
    match name {
        Some(n) => usize::from(agent.revoke(&n)),
        None => agent.revoke_all(),
    }
}


/// 始终允许（v0.79）：审批卡上点过「始终允许」的工具名单，落库在 pref.v1.always，跨重启有效。
#[tauri::command(rename_all = "snake_case")]
pub fn agent_always_list(db: State<'_, crate::AppState>) -> Vec<String> {
    crate::agent::always_list(&db.db)
}

/// 删掉始终允许：name 给了删一条，没给就清空全部。返回这次删掉了几个（幂等）。
#[tauri::command(rename_all = "snake_case")]
pub fn agent_always_revoke(db: State<'_, crate::AppState>, name: Option<String>) -> Result<usize, String> {
    crate::agent::always_revoke(&db.db, name.as_deref())
}

/// 「再等等」（v0.72）：把正在等模型回话的这一步的截止时刻往后延 15 秒（最多等到开始后 60 秒）。
/// 返回从此刻起还能等多少毫秒；任务不在等（已回话 / 超时 / 已中断）时返回 0。
#[tauri::command(rename_all = "snake_case")]
pub fn agent_wait_more(agent: State<'_, crate::agent::Agent>, id: i64) -> i64 {
    agent.wait_more(id)
}

/// 回答问题（TOOLS §21）：action = submit / guess / later。
#[tauri::command(rename_all = "snake_case")]
pub fn agent_answer(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: i64,
    answers: Option<Vec<crate::agent::AskAnswer>>,
    action: String,
) -> Result<(), String> {
    crate::agent::answer(&app, db(&state), id, &answers.unwrap_or_default(), &action)
}

/// ---- 定位（天气用） ----

/// 问一次系统定位。异步：它可能在等 WiFi 扫描结果，不该占着主线程。
/// 前端拿到失败是常态（定位服务关了），所以失败要说清原因，让人知道该去开什么。
#[tauri::command]
pub async fn geo_locate(timeout_ms: Option<u64>) -> Result<crate::geo::Geo, String> {
    let ms = timeout_ms.unwrap_or(6000).clamp(1000, 15000);
    tauri::async_runtime::spawn_blocking(move || crate::geo::locate(ms))
        .await
        .map_err(|e| format!("定位线程挂了：{e}"))?
}

// ---------------------------------------------------------------- 队列（DESIGN §23）

/// 队列全貌：几条在等、前台是不是占着、上限是多少。
/// 卡片和抽屉都读这一个——两个地方各读一部分，数字迟早对不上。
#[derive(serde::Serialize)]
pub struct QueueState {
    pub items: Vec<crate::queue::Item>,
    /// 前台有没有事在做（含「停下等你点头」）。
    pub running: bool,
    pub running_id: Option<i64>,
    pub limit: i64,
}

#[tauri::command]
pub fn queue_state(state: State<'_, AppState>) -> Result<QueueState, String> {
    let d = db(&state);
    let busy_id = crate::agent::busy(d);
    Ok(QueueState {
        items: crate::queue::list(d)?,
        running: busy_id.is_some(),
        running_id: busy_id,
        limit: crate::queue::LIMIT,
    })
}

/// 取消一条排队。返回被取消的那条，好让界面说清取消的是什么。
#[tauri::command(rename_all = "snake_case")]
pub fn queue_cancel(app: tauri::AppHandle, state: State<'_, AppState>, id: i64) -> Result<crate::queue::Item, String> {
    let item = crate::queue::cancel(db(&state), id)?;
    crate::agent::ping(&app, 0);
    Ok(item)
}

/// 插队。返回 false 表示它已经在最前面了——界面据此说「它已经在最前面了」而不是假装动了一下。
#[tauri::command(rename_all = "snake_case")]
pub fn queue_jump(app: tauri::AppHandle, state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    let moved = crate::queue::jump(db(&state), id)?;
    crate::agent::ping(&app, 0);
    Ok(moved)
}

/// 「去处理」：降级的回到正常排队，并试着立刻接上（前台这时可能已经空了）。
#[tauri::command(rename_all = "snake_case")]
pub fn queue_handle(app: tauri::AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let d = db(&state);
    crate::queue::unhold(d, id)?;
    let agent = app.state::<crate::agent::Agent>();
    crate::agent::pump(&app, d, &agent);
    Ok(())
}

/// 「先放着」：留在降级块里，理由改成「24 小时内可继续」。
#[tauri::command(rename_all = "snake_case")]
pub fn queue_park(app: tauri::AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    crate::queue::park(db(&state), id)?;
    crate::agent::ping(&app, 0);
    Ok(())
}

#[tauri::command(rename_all = "snake_case")]
pub fn agent_stop(app: tauri::AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    crate::agent::stop(&app, db(&state), id)
}

/// 接着做（DESIGN §20.5）：把停下的那一轮点起来，已经做完的步骤不重跑。
#[tauri::command(rename_all = "snake_case")]
pub fn agent_resume(app: tauri::AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    crate::agent::resume(&app, db(&state), id)
}

/// 换个做法（v0.70）：带着一条新指示从停下的地方接着做，已完成的步不重跑；只换路径，写操作仍走审批。
#[tauri::command(rename_all = "snake_case")]
pub fn agent_resume_alt(app: tauri::AppHandle, state: State<'_, AppState>, id: i64, note: Option<String>) -> Result<(), String> {
    crate::agent::resume_alt(&app, db(&state), id, note)
}

// ---------------------------------------------------------------- 变更面板

/// 变更列表（DESIGN §16.2）。filter：all / today / undo / no。
#[tauri::command(rename_all = "snake_case")]
pub fn change_list(
    state: State<'_, AppState>,
    filter: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<crate::changes::Change>, String> {
    crate::changes::list(
        db(&state),
        filter.as_deref().unwrap_or("all"),
        limit.unwrap_or(400).clamp(1, 2000),
    )
}

/// 回滚一处。回滚过的行不消失（留痕），所以返回整行让界面打删除线。
#[tauri::command(rename_all = "snake_case")]
pub fn change_undo(app: tauri::AppHandle, state: State<'_, AppState>, id: i64) -> Result<crate::changes::Change, String> {
    let ch = crate::changes::undo(db(&state), id)?;
    // v0.83：回滚之后侧栏/抽屉的「还站着几处」要跟着减——它们都只听 agent 这个事件。
    let _ = app.emit("agent", serde_json::json!({}));
    Ok(ch)
}

/// 整组撤销：一轮任务里还站着的都退回去。
#[tauri::command(rename_all = "snake_case")]
pub fn change_undo_task(app: tauri::AppHandle, state: State<'_, AppState>, task_id: i64) -> Result<i64, String> {
    let n = crate::changes::undo_task(db(&state), task_id)?;
    let _ = app.emit("agent", serde_json::json!({}));
    Ok(n)
}

/// 侧栏角标用：还有多少处站着。
#[tauri::command(rename_all = "snake_case")]
pub fn change_pending(state: State<'_, AppState>) -> Result<i64, String> {
    crate::changes::pending(db(&state))
}


// ---------------------------------------------------------------- 走开与回来（§24）

/// 回来块要的三组数字。`window_visible` 是「窗口可见」还是「收起来了」——
/// 后者不看 5 分钟阈值（用户把窗口收起来，就是在说他不用了）。
#[tauri::command(rename_all = "snake_case")]
pub fn away_state(
    state: State<'_, AppState>,
    window_visible: Option<bool>,
) -> Result<crate::away::AwayState, String> {
    crate::away::state(db(&state), window_visible.unwrap_or(true), db::now_ms())
}

/// 前端节流上报「人还在」。返回真正落库的那个时间戳，前端拿它当基准。
#[tauri::command(rename_all = "snake_case")]
pub fn away_touch(state: State<'_, AppState>, at: Option<i64>) -> Result<i64, String> {
    crate::away::touch(db(&state), at.unwrap_or_else(db::now_ms))
}

/// 收起。kind：continue / mark_all_read / auto。
///
/// 三种都写游标（否则下次进来又弹一遍），但只有前两种写事件——
/// 自动收起是「什么都没发生」，往时间线里记一笔只会让人以为有东西。
#[tauri::command(rename_all = "snake_case")]
pub fn away_dismiss(
    state: State<'_, AppState>,
    kind: Option<String>,
    seen: Option<i64>,
) -> Result<(), String> {
    let kind = kind.unwrap_or_else(|| "continue".into());
    let d = db(&state);
    let now = db::now_ms();
    let keep = matches!(kind.as_str(), "mark_all_read" | "mark_all");
    crate::away::dismiss(d, now, keep)?;
    // 回来块自己就是一次「刚看过」：游标之外还要把 last_active 往前推，
    // 否则收起之后下次 ping 之前仍会被判成「还在走开」。
    crate::away::touch(d, now)?;
    if kind != "auto" {
        let label = if keep { "MarkAllRead" } else { "Continue" };
        crate::away::note_dismissed(d, label, seen.unwrap_or(0).max(0) as usize)?;
    }
    Ok(())
}

/// 抽屉里点开一条「挡下」（TOOLS §22.3）：看 ≠ 处理。只投一条记忆候选，
/// 不标通知已读、不动任务状态——回来块里的那一行仍然留在列表里。
#[tauri::command(rename_all = "snake_case")]
pub fn away_held_seen(
    state: State<'_, AppState>,
    id: i64,
) -> Result<crate::memory::Memory, String> {
    crate::away::held_seen(db(&state), id)
}

/// 全局搜索（v0.41）：命令面板的 `all` 档直接调这一个命令，六个来源一次返回，
/// 高亮分段在后端算好（见 search.rs）。limit 默认 40，夹在 1..=200。
/// v0.48：`offset` 翻页（默认 0），`kind` 只取某一类来源（空 / all = 六类都要）；
/// 排序在分页之前做，所以连续翻页不重不漏，单类档位也不再由前端多取 200 条再过滤。
#[tauri::command(rename_all = "snake_case")]
pub fn search_all(
    state: State<'_, AppState>,
    q: String,
    limit: Option<i64>,
    offset: Option<i64>,
    kind: Option<String>,
) -> Result<Vec<crate::search::Hit>, String> {
    crate::search::search_all_page(
        db(&state),
        &q,
        kind.as_deref(),
        offset.unwrap_or(0).max(0),
        limit.unwrap_or(40).clamp(1, 200),
    )
}

/// 命令面板预览（v0.48）：Ctrl+Enter 取一条结果的完整内容（笔记全文 / 待办备注 / …）。
/// `key` 只需给记忆（去掉 memory- 前缀的键）；其余五类用 `id`。
#[tauri::command(rename_all = "snake_case")]
pub fn search_peek(
    state: State<'_, AppState>,
    kind: String,
    id: Option<i64>,
    key: Option<String>,
) -> Result<crate::peek::Peek, String> {
    crate::peek::peek(db(&state), &kind, id.unwrap_or(0), key.as_deref().unwrap_or(""))
}

// ---------------- 自动更新（v0.85） ----------------

/// 当前版本与清单地址（不联网）：设置页打开时先显示这个。
#[tauri::command]
pub fn update_state(state: State<'_, AppState>) -> Result<crate::updates::UpdateState, String> {
    Ok(crate::updates::state(db(&state)))
}

/// 保存清单地址（本地路径 / file:// / http(s)）；空串 = 清掉。
#[tauri::command(rename_all = "snake_case")]
pub fn update_set_feed(state: State<'_, AppState>, feed: String) -> Result<String, String> {
    crate::updates::feed_set(db(&state), &feed)
}

/// 检查更新：拉清单 → 验签 → 比版本 → 有新版就下载安装包并复核 SHA-256。
#[tauri::command]
pub fn update_check(state: State<'_, AppState>) -> Result<crate::updates::UpdateState, String> {
    crate::updates::run(db(&state))
}


// ---------------- 手机看板（v0.92）：局域网只读快照 ----------------

/// 手机看板当前状态（开关、端口、口令、扫码地址）。只读，不启停。
#[tauri::command]
pub fn mobile_state(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<crate::mobile::MobileState, String> {
    let mob = app.state::<crate::mobile::Mobile>();
    Ok(crate::mobile::state(db(&state), &mob))
}

/// 开 / 关手机看板；port 给了就顺手改端口（1024–65535）。
#[tauri::command(rename_all = "snake_case")]
pub fn mobile_set(app: tauri::AppHandle, state: State<'_, AppState>, on: bool, port: Option<u16>) -> Result<crate::mobile::MobileState, String> {
    let mob = app.state::<crate::mobile::Mobile>();
    crate::mobile::set(db(&state), &mob, on, port)
}

/// 换一个随机口令（开着就立刻用新口令重启监听，旧二维码失效）。
#[tauri::command]
pub fn mobile_rotate(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<crate::mobile::MobileState, String> {
    let mob = app.state::<crate::mobile::Mobile>();
    crate::mobile::rotate(db(&state), &mob)
}

#[cfg(test)]
mod tests {
    use super::merge_nullable;

    /// v0.44 真机踩到的坑：Tauri 会把 payload 里显式的 null 当成最外层 Option 的 None，
    /// 所以清空截止只能走独立的 clear_due 布尔。这里守住三种组合的折叠结果。
    #[test]
    fn merge_nullable_three_states() {
        // 只传值：改成一个具体时刻。
        assert_eq!(merge_nullable(Some(1_700_000_000_000), None), Some(Some(1_700_000_000_000)));
        assert_eq!(merge_nullable(Some(1_700_000_000_000), Some(false)), Some(Some(1_700_000_000_000)));
        // 只传 clear_due: true：清空（内层 None）。
        assert_eq!(merge_nullable(None, Some(true)), Some(None));
        // 两个都给了：以清空为准，不留下一个自相矛盾的结果。
        assert_eq!(merge_nullable(Some(42), Some(true)), Some(None));
        // 什么都不给：这次不改（外层 None）。
        assert_eq!(merge_nullable(None, None), None);
        assert_eq!(merge_nullable(None, Some(false)), None);
    }
}
