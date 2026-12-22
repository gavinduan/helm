//! 快速粘贴面板（v0.46）：任何应用里按 Ctrl+Shift+V，弹出一块置顶的剪贴板历史小窗。
//!
//! 流程：全局键 → 记住当前前台窗口 hwnd → 把常驻的 paste 窗摆到鼠标所在显示器中央并显示/聚焦
//! → 前端列 clip_list、搜索过滤、↑↓ 选择 → Enter 调 paste_accept(id)：
//! 先藏起面板并把焦点还给原窗口，再把这条写回剪贴板，最后注入一次 Ctrl+V。
//! Esc / 再按一次全局键 / 面板失焦都会把它藏起来，不改剪贴板。
//!
//! 为什么用常驻窗而不是每次新建：建 WebView2 环境要几百毫秒，按下去半天才出来不像「快速」。
//! 窗口 hide 后 WebView 还活着，下次 show 立刻可见；监听、键盘、滚动状态都保留。
use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

/// 面板窗 label。capabilities/default.json 的 windows 里必须有它，否则前端拿不到窗口 API。
pub const LABEL: &str = "paste";
/// 面板尺寸（逻辑像素）。宽一点装得下代码片段，又不至于盖住半个屏幕。
const W: f64 = 560.0;
const H: f64 = 460.0;

#[derive(Default)]
pub struct Paste {
    inner: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// 唤出面板之前的前台窗口。粘贴时要先把焦点还给它。
    target: Option<isize>,
    /// 面板此刻是不是「在等用户挑一条」。Esc 关掉后为 false：迟到的 paste_accept 要被拒。
    open: bool,
    /// 本次唤出时告诉前端的窗口标题（只在菜单里当上下文，可能为空）。
    title: String,
    /// 面板这次是什么时候显示的。用来忽略 show 之后紧随其后的瞬时失焦事件。
    shown_at: Option<std::time::Instant>,
}

/// 前端每次显示时取一次的上下文。
#[derive(Serialize)]
pub struct OpenInfo {
    pub title: String,
    pub supported: bool,
}

/// 唤出面板。已经开始挑一条时再按全局键 = 收起（切换语义）。
pub fn toggle(app: &AppHandle) {
    if let Err(e) = toggle_inner(app) {
        eprintln!("[helm] 快速粘贴面板失败：{e}");
    }
}

fn toggle_inner(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<Paste>();
    let win = app
        .get_webview_window(LABEL)
        .ok_or_else(|| "快速粘贴面板还没建好".to_string())?;
    let mut st = state.inner.lock().map_err(|_| "面板状态锁坏了".to_string())?;
    if st.open {
        st.open = false;
        st.shown_at = None;
        let _ = win.hide();
        return Ok(());
    }
    let target = win::foreground();
    // 前台是面板自己（刚被别的路径藏起来还没失焦）时不当作目标。
    let target = if target.is_some() && target == win_hwnd(&win) { None } else { target };
    st.target = target;
    st.title = target.map(win::title).unwrap_or_default();
    st.open = true;
    st.shown_at = Some(std::time::Instant::now());
    position_at_cursor(&win);
    win.show().map_err(|e| format!("显示面板失败：{e}"))?;
    // 本进程刚收到用户按下的全局键，系统通常允许把前台让给面板；
    // 个别时候前台锁还在，就用 perceive/snip 那套 AttachThreadInput + ALT 的手法再试一次。
    if let Some(h) = win_hwnd(&win) {
        if win::focus(h).is_err() {
            let _ = win.set_focus();
        }
    } else {
        let _ = win.set_focus();
    }
    let _ = app.emit_to(LABEL, "paste-open", st.title.clone());
    Ok(())
}

/// 主窗 / 贴图窗用的是 Tauri 自己的窗口句柄；拿它在 win32 里比较。
fn win_hwnd(win: &tauri::WebviewWindow) -> Option<isize> {
    #[cfg(windows)]
    {
        win.hwnd().ok().map(|h| h.0 as isize)
    }
    #[cfg(not(windows))]
    {
        let _ = win;
        None
    }
}

/// 把面板摆到鼠标所在显示器的中央偏上一点（视线自然落点）。拿不到鼠标就放主屏中央。
fn position_at_cursor(win: &tauri::WebviewWindow) {
    let Some((mx, my)) = win::cursor_pos() else {
        let _ = win.center();
        return;
    };
    let Some((mx0, my0, mw, mh)) = win::monitor_rect_at(mx, my) else {
        let _ = win.center();
        return;
    };
    let scale = win.scale_factor().unwrap_or(1.0).max(0.25);
    let x = mx0 as f64 + (mw as f64 - W * scale) / 2.0;
    let y = my0 as f64 + (mh as f64 - H * scale) * 0.3;
    let _ = win.set_position(tauri::PhysicalPosition::new(x.round() as i32, y.round() as i32));
}

/// 前端在面板显示后调一次：这次唤出记住了哪个目标窗口。
pub fn info(app: &AppHandle) -> OpenInfo {
    let st = app.state::<Paste>();
    let g = st.inner.lock().unwrap_or_else(|e| e.into_inner());
    // v0.99：Unix 也走系统工具实现快速粘贴（macOS 用 osascript / System Events，Linux 用 xdotool / wtype）。
    // 能不能真的贴进去取决于那些工具与权限；失败时 deliver 会给出原因，剪贴板仍会写回。
    OpenInfo { title: g.title.clone(), supported: cfg!(any(windows, target_os = "macos", target_os = "linux")) }
}

/// 记下用户选了哪条（纯状态转换，单独拎出来给单测；运行时入口是 accept_async，
/// 那里还要一并取出目标窗口，所以不直接走这里）。
#[allow(dead_code)]
pub fn pick(cur: &mut Option<i64>, id: i64, open: bool) -> Result<(), String> {
    if !open {
        return Err("面板已经收起，这条没有粘贴".into());
    }
    if id <= 0 {
        return Err("没选中任何一条".into());
    }
    *cur = Some(id);
    Ok(())
}

/// 面板自己收起（Esc / 失焦 / 再按一次键）：不粘贴、不改剪贴板。
pub fn hide(app: &AppHandle, restore_focus: bool) -> Result<(), String> {
    let state = app.state::<Paste>();
    let mut st = state.inner.lock().map_err(|_| "面板状态锁坏了".to_string())?;
    st.open = false;
    st.shown_at = None;
    if let Some(win) = app.get_webview_window(LABEL) {
        let _ = win.hide();
    }
    if restore_focus {
        if let Some(h) = st.target.take() {
            let _ = win::focus(h);
        }
    }
    Ok(())
}

/// 接受一条（IPC 入口，返回即已收起面板；真正的粘贴在后台线程做完）。
pub fn accept_async(app: &AppHandle, id: i64) -> Result<(), String> {
    // 前置校验与收起都在主线程做，阻塞的注入放后台线程。
    let (hwnd, title) = {
        let state = app.state::<Paste>();
        let mut st = state.inner.lock().map_err(|_| "面板状态锁坏了".to_string())?;
        if !st.open {
            return Err("面板已经收起，这条没有粘贴".into());
        }
        // Windows：没记住目标窗口句柄就没法还焦点，直接拒绝（面板保持打开，可以重来）。
        // Unix：句柄可能本来就拿不到（既没有 xdotool、也没拿到 macOS 的辅助功能权限时 foreground() 是 None），
        // 用 0 表示「没有具体窗口」继续走：仍写回剪贴板并尝试注入按键，按键发给当时的前台窗口。
        #[cfg(windows)]
        let Some(h) = st.target else {
            return Err("没记住要粘贴到哪个窗口（请先点一下目标窗口再按 Ctrl+Shift+V）".into());
        };
        #[cfg(not(windows))]
        let h = st.target.unwrap_or(0);
        st.open = false;
        st.shown_at = None;
        st.target = None;
        (h, st.title.clone())
    };
    if let Some(win) = app.get_webview_window(LABEL) {
        let _ = win.hide();
    }
    let h = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = deliver(&h, hwnd, &title, id) {
            eprintln!("[helm] 快速粘贴失败：{e}");
        }
    });
    Ok(())
}

/// 焦点还回去 → 写剪贴板 → Ctrl+V。阻塞约 200ms，整段在后台线程里跑，不卡面板主线程。
///
/// 为什么先切焦点再写剪贴板：目标窗口要先「醒过来」（有的编辑器在 WM_ACTIVATE
/// 里重建输入焦点、清掉旧选区），写完再等它真正成为前台，最后才发 Ctrl+V。
/// 写剪贴板用 clips::copy_back，与「点一下放回剪贴板」同一条路径（带 SUPPRESS，
/// 监听不会把这条顶到最上面，也不会多产生一条历史）。
fn deliver(app: &AppHandle, hwnd: isize, target_title: &str, id: i64) -> Result<(), String> {
    let db = &app.state::<crate::AppState>().db;
    #[cfg(windows)]
    {
        if let Err(e) = win::focus(hwnd) {
            return Err(format!("没把焦点还给「{target_title}」：{e}。剪贴板没有改动。"));
        }
    }
    // Unix 下切焦点常常做不到（Wayland 里 xdotool 基本管不到原生窗口，macOS 可能要辅助功能权限）。
    // 做不到不等于这次粘贴没戏：面板已经藏起，按键会发给此刻的前台窗口；
    // 所以只记一笔日志，仍写回剪贴板并尝试注入按键。
    #[cfg(not(windows))]
    {
        if let Err(e) = win::focus(hwnd) {
            eprintln!("[helm] 快速粘贴：没能把焦点还给「{target_title}」（{e}），继续写回剪贴板并尝试粘贴");
        }
    }
    // 给目标窗口一点时间把焦点切回来（有的应用在 WM_ACTIVATE 里重建输入焦点）。
    std::thread::sleep(std::time::Duration::from_millis(90));
    if let Err(e) = crate::clips::copy_back(db, id) {
        return Err(format!("写回剪贴板失败：{e}"));
    }
    // 再等一下：WebView2 / 编辑器粘贴时常先问一次剪贴板格式。
    std::thread::sleep(std::time::Duration::from_millis(100));
    if let Err(e) = win::send_paste() {
        return Err(format!(
            "内容已经放回剪贴板，但模拟 {} 失败：{e}。可以手动按一次 {}。",
            mod_key(),
            mod_key()
        ));
    }
    Ok(())
}

/// 模拟粘贴用的组合键在界面提示里的写法：macOS 是 ⌘V，其余是 Ctrl+V。
fn mod_key() -> &'static str {
    if cfg!(target_os = "macos") { "⌘V" } else { "Ctrl+V" }
}

/// 建常驻面板窗（应用启动时调一次）。隐藏、无边框、置顶、不占任务栏、不进 Alt+Tab。
pub fn create(app: &AppHandle) -> Result<(), String> {
    if app.get_webview_window(LABEL).is_some() {
        return Ok(());
    }
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html?paste=1".into()))
        .title("Helm 快速粘贴")
        .inner_size(W, H)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .visible(false)
        .focused(false)
        .background_color(tauri::window::Color(0, 0, 0, 0));
    let mut builder = builder;
    // WebView2：动态创建的环境，浏览器参数必须和主窗完全一致，否则 0x8007139F（同 snip.rs）。
    if let Some(args) = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "main")
        .and_then(|w| w.additional_browser_args.clone())
    {
        builder = builder.additional_browser_args(&args);
    }
    let app_for_event = app.clone();
    let win = builder.build().map_err(|e| format!("创建快速粘贴面板失败：{e}"))?;
    let h = app_for_event;
    win.on_window_event(move |e| {
        // 点到别处 / Alt+Tab 走了：当成收起。焦点已经不在面板上，不需要再还回去。
        //
        // 真机踩到的坑：刚 show 出来时 Windows 会先送一个「瞬时失焦」事件（那时焦点还在原窗口，
        // 紧接着 focus() 才把它切到面板）；若把它当成用户走开，面板会刚出来就自己藏回去，
        // 第一下热键像是没反应。所以只有「已经显示超过一小会儿，并且此刻前台确实不是面板」
        // 才收起；仍在显示宽限期内或前台就是面板自己的事件一律忽略。
        if let WindowEvent::Focused(false) = e {
            let state = h.state::<Paste>();
            let mut st = state.inner.lock().unwrap_or_else(|e| e.into_inner());
            if st.open {
                let settled = st
                    .shown_at
                    .map(|t| t.elapsed() >= std::time::Duration::from_millis(300))
                    .unwrap_or(true);
                let mine = h.get_webview_window(LABEL).and_then(|w| win_hwnd(&w));
                let still_mine = mine.is_some() && win::foreground() == mine;
                if settled && !still_mine {
                    st.open = false;
                    st.shown_at = None;
                    if let Some(w) = h.get_webview_window(LABEL) {
                        let _ = w.hide();
                    }
                }
            }
        }
    });
    Ok(())
}

// ---------------------------------------------------------------- Win32

#[cfg(windows)]
mod win {
    use std::mem::size_of;

    use windows::Win32::Foundation::{BOOL, HWND, POINT};
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        keybd_event, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_CONTROL, VK_MENU, VK_V,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetCursorPos, GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindow, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };

    pub fn foreground() -> Option<isize> {
        unsafe {
            let h = GetForegroundWindow();
            if h.0 == 0 { None } else { Some(h.0 as isize) }
        }
    }

    pub fn title(h: isize) -> String {
        unsafe {
            let hwnd = HWND(h);
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return String::new();
            }
            let mut buf = vec![0u16; len as usize + 1];
            let n = GetWindowTextW(hwnd, &mut buf);
            String::from_utf16_lossy(&buf[..n.max(0) as usize]).trim().to_string()
        }
    }

    pub fn cursor_pos() -> Option<(i32, i32)> {
        unsafe {
            let mut p = POINT::default();
            if GetCursorPos(&mut p).is_ok() { Some((p.x, p.y)) } else { None }
        }
    }

    /// 复制 snip.rs 的 monitor_rect_at：包含 (px, py) 的显示器物理像素矩形。
    pub fn monitor_rect_at(px: i32, py: i32) -> Option<(i32, i32, i32, i32)> {
        use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
        unsafe {
            let hm = MonitorFromPoint(POINT { x: px, y: py }, MONITOR_DEFAULTTONEAREST);
            if hm.0 == 0 {
                return None;
            }
            let mut mi = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hm, &mut mi).as_bool() {
                let r = mi.rcMonitor;
                let w = r.right - r.left;
                let h = r.bottom - r.top;
                if w > 0 && h > 0 {
                    return Some((r.left, r.top, w, h));
                }
            }
            None
        }
    }

    /// 把焦点还给目标窗口：和 perceive.rs 的 focus 同一手法（还原最小化、AttachThreadInput + ALT 敲一下）。
    pub fn focus(h: isize) -> Result<(), String> {
        unsafe {
            let target = HWND(h);
            if !IsWindow(target).as_bool() {
                return Err("目标窗口已经关掉了".into());
            }
            let prev = GetForegroundWindow();
            let minimized = IsIconic(target).as_bool();
            if minimized {
                let _ = ShowWindow(target, SW_RESTORE);
            } else {
                let _ = ShowWindow(target, SW_SHOW);
            }
            let fg_tid = if prev.0 != 0 { GetWindowThreadProcessId(prev, None) } else { 0 };
            let target_tid = GetWindowThreadProcessId(target, None);
            let cur_tid = GetCurrentThreadId();
            let attached_fg = fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, BOOL(1)).as_bool();
            let attached_t = target_tid != 0 && target_tid != cur_tid && AttachThreadInput(cur_tid, target_tid, BOOL(1)).as_bool();
            let _ = keybd_event(VK_MENU.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
            let _ = keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
            let _ = BringWindowToTop(target);
            let _ = SetForegroundWindow(target);
            if attached_t {
                let _ = AttachThreadInput(cur_tid, target_tid, BOOL(0));
            }
            if attached_fg {
                let _ = AttachThreadInput(cur_tid, fg_tid, BOOL(0));
            }
            // 等系统把前台切过去（一般 1 帧就够，最多给 400ms）。
            for _ in 0..40 {
                if GetForegroundWindow().0 == target.0 {
                    return Ok(());
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err("Windows 没允许把焦点切回去".into())
        }
    }

    /// 模拟一次 Ctrl+V。抬起顺序与按下相反，避免 Ctrl 卡在按下状态。
    ///
    /// 四个事件之间各留十几毫秒：真机验收时赶上目标窗口正忙（WinForms 定时器在写盘），
    /// 四次调用挤在一条消息里偶尔会被对方漏掉那次 V，剪贴板写对了却没贴进去。
    pub fn send_paste() -> Result<(), String> {
        let gap = std::time::Duration::from_millis(15);
        unsafe {
            keybd_event(VK_CONTROL.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
            std::thread::sleep(gap);
            keybd_event(VK_V.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
            std::thread::sleep(gap * 2);
            keybd_event(VK_V.0 as u8, 0, KEYEVENTF_KEYUP, 0);
            std::thread::sleep(gap);
            keybd_event(VK_CONTROL.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        }
        Ok(())
    }
}

/// 解析 xdotool getmouselocation 的输出，取出鼠标坐标：
/// 带 --shell 是「X=880 Y=443 SCREEN=0 WINDOW=…」；不带是「x:880 y:443 screen:0 window:…」。两种都认。
/// 纯函数放在跨平台位置（Linux 的 cursor_pos 用它；Windows / macOS 单测也能跑它）。
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_mouse_location(out: &str) -> Option<(i32, i32)> {
    fn pick(out: &str, key: &str) -> Option<i32> {
        out.split_whitespace().find_map(|tok| tok.strip_prefix(key)?.parse::<i32>().ok())
    }
    if let (Some(x), Some(y)) = (pick(out, "X="), pick(out, "Y=")) {
        return Some((x, y));
    }
    match (pick(out, "x:"), pick(out, "y:")) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    }
}

// ---------------------------------------------------------------- macOS / Linux（系统命令行工具，v0.99）

/// Unix 没有 Win32 的窗口句柄 / 键盘事件：这里全部借系统自带的命令行工具完成
/// （macOS：osascript；Linux：xdotool、wtype）。不新增 crate 依赖，缺工具 / 没权限时返回中文原因。
///
/// 与 Windows 的差别只在「能拿到多少上下文」：
/// - macOS 拿前台应用名 / 鼠标位置都要额外权限，这里 foreground() 固定 None、面板居中；
/// - Linux（X11）用 xdotool 拿前台窗口、标题、鼠标位置，X11 下体验和 Windows 接近；
///   Wayland 原生窗口 xdotool 看不到，foreground() 为 None，面板居中，粘贴交给 wtype。
/// deliver 在 Unix 上容忍 focus 失败：照样写回剪贴板并尝试粘贴。
#[cfg(not(windows))]
mod win {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    use std::process::{Command, Stdio};
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    use std::time::{Duration, Instant};

    /// 跑一个短命令：stdin 关掉、stdout / stderr 收回来，最多等 timeout，超时杀掉。
    /// 退出码 0 返回 stdout 文本；失败返回 stderr 首行（没有就给退出码）或「启动失败：…」。
    /// osascript 首次申请权限、xdotool --sync 等窗口激活都可能慢，所以每个调用点都给了上限，
    /// 不至于把 deliver 的后台线程永久卡住。
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn run(mut cmd: Command, timeout: Duration) -> Result<String, String> {
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| format!("启动失败：{e}"))?;
        let started = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break st,
                Ok(None) => {
                    if started.elapsed() >= timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err("等待超时".into());
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => return Err(e.to_string()),
            }
        };
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
            if msg.is_empty() {
                Err(format!("退出码 {}", status.code().unwrap_or(-1)))
            } else {
                Err(msg.lines().next().unwrap_or_default().to_string())
            }
        }
    }

    // ------------------------------------------------------------ macOS

    /// macOS：不区分具体窗口，统一没有句柄（面板居中，不显示「记住了哪个窗口」）。
    #[cfg(target_os = "macos")]
    pub fn foreground() -> Option<isize> { None }
    #[cfg(target_os = "macos")]
    pub fn title(_h: isize) -> String { String::new() }
    #[cfg(target_os = "macos")]
    pub fn cursor_pos() -> Option<(i32, i32)> { None }
    #[cfg(target_os = "macos")]
    pub fn monitor_rect_at(_px: i32, _py: i32) -> Option<(i32, i32, i32, i32)> { None }

    /// 没有记住具体窗口，也就没有焦点可还：面板藏起后按键发给当前前台应用（通常就是唤起面板前的那个）。
    #[cfg(target_os = "macos")]
    pub fn focus(_h: isize) -> Result<(), String> { Ok(()) }

    /// 用 System Events 注入一次 ⌘V。
    /// 需要「系统设置 → 隐私与安全性 → 辅助功能」里放行 Helm（或承载它的终端 / osascript）；
    /// 没放行时 osascript 会非 0 退出（或弹一次系统授权框），这里把原因带回去。
    #[cfg(target_os = "macos")]
    pub fn send_paste() -> Result<(), String> {
        let mut cmd = Command::new("osascript");
        cmd.args(["-e", r#"tell application "System Events" to keystroke "v" using command down"#]);
        run(cmd, Duration::from_secs(5)).map(|_| ()).map_err(|e| {
            format!("osascript 模拟 ⌘V 失败（首次使用请在「系统设置 → 隐私与安全性 → 辅助功能」里允许 Helm / osascript）：{e}")
        })
    }

    // ------------------------------------------------------------ Linux

    #[cfg(target_os = "linux")]
    fn wayland() -> bool {
        std::env::var("WAYLAND_DISPLAY").map(|v| !v.is_empty()).unwrap_or(false)
    }

    /// 在 PATH 里找可执行文件（等价 command -v，不必为探测起 shell）。
    #[cfg(target_os = "linux")]
    fn which(tool: &str) -> bool {
        use std::os::unix::fs::PermissionsExt;
        let Some(path) = std::env::var_os("PATH") else { return false };
        std::env::split_paths(&path).any(|dir| {
            let p = dir.join(tool);
            match std::fs::metadata(&p) {
                Ok(m) => m.is_file() && (m.permissions().mode() & 0o111 != 0),
                Err(_) => false,
            }
        })
    }

    /// 记下唤起面板之前的前台窗口（X11 窗口 id）。靠 xdotool：先 getactivewindow，
    /// 个别窗口管理器不给 _NET_ACTIVE_WINDOW 时退到 getwindowfocus（输入焦点所在窗口）。
    /// 没装 xdotool 或纯 Wayland 原生窗口 → None（面板居中，粘贴仍会尝试）。
    #[cfg(target_os = "linux")]
    pub fn foreground() -> Option<isize> {
        if !which("xdotool") {
            return None;
        }
        for sub in ["getactivewindow", "getwindowfocus"] {
            let mut cmd = Command::new("xdotool");
            cmd.arg(sub);
            let Ok(out) = run(cmd, Duration::from_millis(700)) else { continue };
            let s = out.trim();
            // 一般是十进制窗口 id；个别版本 / 包装脚本会给 0x 十六进制，都认。
            let id = if let Some(hex) = s.strip_prefix("0x") {
                isize::from_str_radix(hex, 16).ok()
            } else {
                s.parse::<isize>().ok()
            };
            if let Some(id) = id {
                if id > 0 {
                    return Some(id);
                }
            }
        }
        None
    }

    /// 目标窗口标题（只给面板当上下文提示）。拿不到就空串，不报错。
    #[cfg(target_os = "linux")]
    pub fn title(h: isize) -> String {
        if h <= 0 || !which("xdotool") {
            return String::new();
        }
        let mut cmd = Command::new("xdotool");
        cmd.args(["getwindowname", &h.to_string()]);
        match run(cmd, Duration::from_millis(700)) {
            Ok(s) => s.trim().to_string(),
            Err(_) => String::new(),
        }
    }

    /// 鼠标当前位置（物理像素；X11 的根窗口坐标）。拿不到返回 None，由 position_at_cursor 退回居中。
    #[cfg(target_os = "linux")]
    pub fn cursor_pos() -> Option<(i32, i32)> {
        if !which("xdotool") {
            return None;
        }
        let mut cmd = Command::new("xdotool");
        cmd.args(["getmouselocation", "--shell"]);
        let out = run(cmd, Duration::from_millis(700)).ok()?;
        super::parse_mouse_location(&out)
    }

    /// 显示器矩形在 Unix 上不做探测（Wayland 下没有统一办法）：返回 None，面板放到主屏中央。
    #[cfg(target_os = "linux")]
    pub fn monitor_rect_at(_px: i32, _py: i32) -> Option<(i32, i32, i32, i32)> { None }

    /// 把焦点还给目标窗口：xdotool windowactivate --sync <id>。
    /// h <= 0 表示唤起时就没记到窗口（Wayland 原生 / 没装 xdotool）：没有可还的焦点，直接 Ok，
    /// 面板已经藏起，接下来的按键会发给此刻的前台窗口。
    /// 有 id 但 xdotool 不在、或 windowactivate 失败（Wayland 下很常见）时返回 Err；
    /// deliver 在 Unix 上会记日志后继续写回 + 尝试粘贴，不中止。
    #[cfg(target_os = "linux")]
    pub fn focus(h: isize) -> Result<(), String> {
        if h <= 0 {
            return Ok(());
        }
        if !which("xdotool") {
            return Err("快速粘贴在 Linux 上需要 xdotool（X11）".into());
        }
        let mut cmd = Command::new("xdotool");
        cmd.args(["windowactivate", "--sync", &h.to_string()]);
        run(cmd, Duration::from_millis(900))
            .map(|_| ())
            .map_err(|e| format!("xdotool windowactivate 没成功（Wayland 下通常管不到 X11 以外的窗口）：{e}"))
    }

    /// 注入一次 Ctrl+V。两条路：
    /// - wtype：走 wlroots 系的 virtual-keyboard 协议，能贴进 Wayland 原生窗口（Sway / Hyprland 等）；
    /// - xdotool：走 X11 XTEST，对 X11 应用与 XWayland 窗口有效。
    /// Wayland 会话（WAYLAND_DISPLAY 有值）先试 wtype；否则先试 xdotool。第一条失败会再试另一条。
    #[cfg(target_os = "linux")]
    pub fn send_paste() -> Result<(), String> {
        let has_x = which("xdotool");
        let has_w = which("wtype");
        if !has_x && !has_w {
            return Err("快速粘贴在 Linux 上需要 xdotool（X11）或 wtype（Wayland），当前两个都没找到".into());
        }
        let mut order: Vec<&str> = Vec::new();
        if wayland() {
            if has_w { order.push("wtype"); }
            if has_x { order.push("xdotool"); }
        } else {
            if has_x { order.push("xdotool"); }
            if has_w { order.push("wtype"); }
        }
        let mut errors: Vec<String> = Vec::new();
        for tool in order {
            let mut cmd = Command::new(tool);
            if tool == "wtype" {
                // -M ctrl 按下 Ctrl → 敲 v → -m ctrl 松开；修饰键由 wtype 自己补齐按下 / 抬起。
                cmd.args(["-M", "ctrl", "v", "-m", "ctrl"]);
            } else {
                cmd.args(["key", "--clearmodifiers", "ctrl+v"]);
            }
            match run(cmd, Duration::from_millis(900)) {
                Ok(_) => return Ok(()),
                Err(e) => errors.push(format!("{tool}：{e}")),
            }
        }
        Err(format!("模拟 Ctrl+V 失败（{}）", errors.join("；")))
    }

    // ------------------------------------------------------------ 其它非 Windows 系统

    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    pub fn foreground() -> Option<isize> { None }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    pub fn title(_h: isize) -> String { String::new() }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    pub fn cursor_pos() -> Option<(i32, i32)> { None }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    pub fn monitor_rect_at(_px: i32, _py: i32) -> Option<(i32, i32, i32, i32)> { None }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    pub fn focus(_h: isize) -> Result<(), String> { Err("快速粘贴目前只支持 Windows、macOS 与 Linux".into()) }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    pub fn send_paste() -> Result<(), String> { Err("快速粘贴目前只支持 Windows、macOS 与 Linux".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_requires_an_open_palette() {
        let mut cur = None;
        assert!(pick(&mut cur, 7, false).is_err());
        assert_eq!(cur, None);
        pick(&mut cur, 7, true).unwrap();
        assert_eq!(cur, Some(7));
        // 同一会话里改选另一条：后一次的接受生效。
        pick(&mut cur, 9, true).unwrap();
        assert_eq!(cur, Some(9));
    }

    #[test]
    fn pick_without_an_id_is_rejected() {
        let mut cur = None;
        assert!(pick(&mut cur, 0, true).is_err());
        assert_eq!(cur, None);
    }

    #[test]
    fn xdotool_mouse_location_is_parsed_in_both_formats() {
        // --shell 格式（Linux 的 cursor_pos 固定加 --shell）。
        assert_eq!(
            parse_mouse_location("X=880\nY=443\nSCREEN=0\nWINDOW=16777250\n"),
            Some((880, 443))
        );
        // 新版 xdotool 把 --shell 输出写成一行一项，带不带换行 / 顺序变了都要认。
        assert_eq!(parse_mouse_location("Y=443 X=880 SCREEN=0 WINDOW=16777250"), Some((880, 443)));
        // 不带 --shell 的人类可读格式也认（xdotool getmouselocation 的默认输出）。
        assert_eq!(
            parse_mouse_location("x:1920 y:12 screen:0 window:16777250"),
            Some((1920, 12))
        );
        // 多显示器副屏常见的负坐标（主屏左边 / 上边的屏幕）。
        assert_eq!(parse_mouse_location("X=-1920 Y=-5 SCREEN=1 WINDOW=1"), Some((-1920, -5)));
        // 缺一个轴 / 非数字 / 空输出都当拿不到（面板退回居中）。
        assert_eq!(parse_mouse_location("X=880 SCREEN=0"), None);
        assert_eq!(parse_mouse_location("X=abc Y=443"), None);
        assert_eq!(parse_mouse_location(""), None);
    }

    #[test]
    fn key_hint_follows_platform() {
        // 失败提示里告诉用户「手动按一次什么」：Windows / Linux 是 Ctrl+V，macOS 是 ⌘V。
        #[cfg(target_os = "macos")]
        assert_eq!(mod_key(), "⌘V");
        #[cfg(not(target_os = "macos"))]
        assert_eq!(mod_key(), "Ctrl+V");
    }
}
