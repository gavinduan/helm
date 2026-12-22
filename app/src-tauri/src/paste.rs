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
    OpenInfo { title: g.title.clone(), supported: cfg!(windows) }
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
        let Some(h) = st.target else {
            return Err("没记住要粘贴到哪个窗口（请先点一下目标窗口再按 Ctrl+Shift+V）".into());
        };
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
    if let Err(e) = win::focus(hwnd) {
        return Err(format!("没把焦点还给「{target_title}」：{e}。剪贴板没有改动。"));
    }
    // 给目标窗口一点时间把焦点切回来（有的应用在 WM_ACTIVATE 里重建输入焦点）。
    std::thread::sleep(std::time::Duration::from_millis(90));
    if let Err(e) = crate::clips::copy_back(db, id) {
        return Err(format!("写回剪贴板失败：{e}"));
    }
    // 再等一下：WebView2 / 编辑器粘贴时常先问一次剪贴板格式。
    std::thread::sleep(std::time::Duration::from_millis(100));
    if let Err(e) = win::send_paste() {
        return Err(format!("内容已经放回剪贴板，但模拟 Ctrl+V 失败：{e}。可以手动按一次 Ctrl+V。"));
    }
    Ok(())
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

#[cfg(not(windows))]
mod win {
    pub fn foreground() -> Option<isize> { None }
    pub fn title(_h: isize) -> String { String::new() }
    pub fn cursor_pos() -> Option<(i32, i32)> { None }
    pub fn monitor_rect_at(_px: i32, _py: i32) -> Option<(i32, i32, i32, i32)> { None }
    pub fn focus(_h: isize) -> Result<(), String> { Err("快速粘贴目前只支持 Windows".into()) }
    pub fn send_paste() -> Result<(), String> { Err("快速粘贴目前只支持 Windows".into()) }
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
}
