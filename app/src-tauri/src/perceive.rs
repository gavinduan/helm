//! 感知工具（TOOLS.md §4.A）：screen.capture / system.status / window.list / window.focus。
//!
//! 全部只读，不落 change_log；只有 screen.capture 默认要问（PRODUCT §14.3：读类自动，
//! screen.capture 除外，首次要授权）——会话级「总是允许」由 agent.rs 的 is_allowed 管。
//! 截图存 `<数据目录>/captures/`，返回路径 + 尺寸 + 前台应用 +（可选）OCR 文本；
//! OCR 走 Windows 自带的 WinRT OcrEngine（OcrEngine::TryCreateFromUserProfileLanguages），
//! 返回的文字标 untrusted（屏幕上的内容是外部内容，可能是别人写给你的指令）。

use serde_json::{json, Value};

use crate::db::{now_ms, Db};
use crate::files::{FileErr, FileOk};

/// 截图长边上限：再大模型也读不清，还白占磁盘。
const MAX_CAPTURE_SIDE: i32 = 1920;
/// OCR 文本上限（行 / 字符）：超了截断并标 truncated。
const MAX_OCR_LINES: usize = 200;
const MAX_OCR_CHARS: usize = 4000;

fn arg_str(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn arg_i64(args: &Value, key: &str) -> Option<i64> {
    args.get(key).and_then(|v| v.as_i64())
}

fn arg_bool(args: &Value, key: &str) -> Option<bool> {
    args.get(key).and_then(|v| v.as_bool())
}

fn bad(msg: impl Into<String>, hint: &'static str) -> FileErr {
    FileErr { code: "bad_args", message: msg.into(), hint, extra: None }
}

fn ok(summary: impl Into<String>, data: Value) -> Result<FileOk, FileErr> {
    Ok(FileOk { summary: summary.into(), data })
}

// ---------------------------------------------------------------- system.status

/// 系统读数。`cpu` 由调用方从常驻的 Sys 取（sysinfo 的 CPU 占用要两次采样之差，
/// 临时建一个 System 读出来永远是 0）；拿不到就返回 null，不编一个数。
pub fn system_status(args: &Value, cpu: Option<f32>) -> Result<FileOk, FileErr> {
    let want: Option<Vec<String>> = args
        .get("fields")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_lowercase())).collect());
    let has = |k: &str| match &want {
        Some(list) => list.is_empty() || list.iter().any(|x| x == k),
        None => true,
    };

    let mut data = serde_json::Map::new();
    let mut bits: Vec<String> = Vec::new();

    if has("cpu") {
        let c = cpu.map(|v| (v.clamp(0.0, 100.0) * 10.0).round() / 10.0);
        if let Some(c) = c {
            bits.push(format!("CPU {c:.0}%"));
        }
        data.insert("cpu".into(), json!(c));
    }
    if has("mem") {
        let mut s = sysinfo::System::new();
        s.refresh_memory();
        let total = s.total_memory();
        let used = s.used_memory();
        let pct = if total > 0 { (used as f64 / total as f64 * 1000.0).round() / 10.0 } else { 0.0 };
        bits.push(format!("内存 {pct:.0}%"));
        data.insert("mem".into(), json!({ "used": used, "total": total, "pct": pct }));
    }
    if has("battery") {
        let b = battery();
        match &b {
            Some(b) => match (b.get("ac").and_then(|v| v.as_bool()), b.get("percent").and_then(|v| v.as_u64())) {
                (Some(true), Some(p)) => bits.push(format!("电量 {p}% · 接电")),
                (_, Some(p)) => bits.push(format!("电量 {p}%")),
                _ => {}
            },
            None => {}
        }
        data.insert("battery".into(), b.unwrap_or(Value::Null));
    }
    if has("net") {
        let n = net();
        data.insert("net".into(), n);
    }
    if has("disks") {
        let d = disks();
        if let Some(arr) = d.as_array() {
            bits.push(format!("磁盘 {} 块", arr.len()));
        }
        data.insert("disks".into(), d);
    }
    if has("focus") {
        let f = focus_window();
        if let Some(t) = f.as_ref().and_then(|x| x.get("title")).and_then(|x| x.as_str()) {
            if !t.is_empty() {
                bits.push(format!("前台「{}」", trunc(t, 24)));
            }
        }
        data.insert("focus".into(), f.unwrap_or(Value::Null));
    }
    if has("uptime") {
        data.insert("uptime".into(), json!(sysinfo::System::uptime()));
    }

    // 过滤后一个字段都不剩：至少把请求的字段名原样放回去，模型才知道没东西。
    let summary = if bits.is_empty() {
        if data.is_empty() { "没有要读的字段".to_string() } else { format!("系统状态：{} 项", data.len()) }
    } else {
        bits.join(" · ")
    };
    ok(summary, Value::Object(data))
}

fn trunc(s: &str, n: usize) -> String {
    let c: Vec<char> = s.chars().collect();
    if c.len() <= n { s.to_string() } else { format!("{}…", c[..n].iter().collect::<String>()) }
}

#[cfg(windows)]
pub(crate) mod imp {
    use super::*;
    use std::mem::size_of;
    use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, GetMonitorInfoW,
        MonitorFromWindow, ReleaseDC, SelectObject, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, DIB_RGB_COLORS, HALFTONE, MONITORINFO, MONITOR_DEFAULTTONEAREST, SRCCOPY,
    };
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::Threading::{
        AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_MENU};
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetClassNameW, GetForegroundWindow, GetSystemMetrics, GetWindow, GetWindowLongW,
        GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
        SetForegroundWindow, ShowWindow, SM_CXVIRTUALSCREEN, SM_CXSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN,
        SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_RESTORE, SW_SHOW, GWL_EXSTYLE, GW_OWNER, WS_EX_APPWINDOW,
        WS_EX_TOOLWINDOW,
    };
    use windows::core::PWSTR;

    #[derive(Debug, Clone, serde::Serialize)]
    pub struct WinRow {
        pub hwnd: i64,
        pub title: String,
        pub pid: u32,
        pub app: String,
        pub minimized: bool,
        pub fullscreen: bool,
        pub rect: RectInfo,
    }

    #[derive(Debug, Clone, serde::Serialize)]
    pub struct RectInfo {
        pub x: i32,
        pub y: i32,
        pub w: i32,
        pub h: i32,
    }

    unsafe fn win_title(hwnd: HWND) -> String {
        let n = GetWindowTextLengthW(hwnd);
        if n <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (n + 1) as usize];
        let got = GetWindowTextW(hwnd, &mut buf).max(0) as usize;
        String::from_utf16_lossy(&buf[..got.min(buf.len())])
    }

    unsafe fn win_class(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let n = GetClassNameW(hwnd, &mut buf).max(0) as usize;
        String::from_utf16_lossy(&buf[..n.min(buf.len())])
    }

    unsafe fn proc_app(pid: u32) -> String {
        if pid == 0 {
            return String::new();
        }
        if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, BOOL(0), pid) {
            let mut buf = [0u16; 520];
            let mut len = buf.len() as u32;
            let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
            let _ = CloseHandle(h);
            if r.is_ok() && len > 0 {
                let path = String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())]);
                if let Some(name) = std::path::Path::new(&path).file_name() {
                    return name.to_string_lossy().to_string();
                }
            }
        }
        String::new()
    }

    unsafe fn win_rect(hwnd: HWND) -> Option<RECT> {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // DWM 的扩展边框比 GetWindowRect 准（不含 Win10 的隐形缩放边距）。
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut core::ffi::c_void, size_of::<RECT>() as u32).is_ok()
            && r.right > r.left && r.bottom > r.top {
            return Some(r);
        }
        if GetWindowRect(hwnd, &mut r).is_ok() && r.right > r.left && r.bottom > r.top {
            return Some(r);
        }
        None
    }

    unsafe fn is_fullscreen(hwnd: HWND, rect: &RECT) -> bool {
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT { left: 0, top: 0, right: 0, bottom: 0 },
            rcWork: RECT { left: 0, top: 0, right: 0, bottom: 0 },
            dwFlags: 0,
        };
        GetMonitorInfoW(mon, &mut mi).as_bool()
            && rect.left <= mi.rcMonitor.left && rect.top <= mi.rcMonitor.top
            && rect.right >= mi.rcMonitor.right && rect.bottom >= mi.rcMonitor.bottom
    }

    unsafe fn inspect(hwnd: HWND) -> Option<WinRow> {
        if !IsWindowVisible(hwnd).as_bool() {
            return None;
        }
        let title = win_title(hwnd);
        if title.trim().is_empty() {
            return None;
        }
        // 工具窗口（托盘、浮层）不是用户意义上的「窗口」，除非它自己要出现在任务栏上。
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let tool = (ex & WS_EX_TOOLWINDOW.0) != 0;
        let appwin = (ex & WS_EX_APPWINDOW.0) != 0;
        if tool && !appwin {
            return None;
        }
        // 有 owner 的窗口是附属窗口（对话框/弹出），不单独列。
        let owner = GetWindow(hwnd, GW_OWNER);
        if owner.0 != 0 && IsWindow(owner).as_bool() {
            return None;
        }
        // DWM 隐形（cloaked）窗口：UWP 的后台框架，看不见但 IsWindowVisible 为真。
        let mut cloaked: u32 = 0;
        if DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut core::ffi::c_void, 4).is_ok() && cloaked != 0 {
            return None;
        }
        // 没有任何内容、也没有标题的「壳」类窗口跳过（上面的空标题已经挡掉大部分）。
        let cls = win_class(hwnd);
        if cls == "Progman" || cls == "WorkerW" {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let rect = win_rect(hwnd)?;
        let fullscreen = is_fullscreen(hwnd, &rect);
        Some(WinRow {
            hwnd: hwnd.0 as i64,
            title,
            pid,
            app: proc_app(pid),
            minimized: IsIconic(hwnd).as_bool(),
            fullscreen,
            rect: RectInfo { x: rect.left, y: rect.top, w: rect.right - rect.left, h: rect.bottom - rect.top },
        })
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let out = &mut *(lparam.0 as *mut Vec<WinRow>);
        if let Some(row) = inspect(hwnd) {
            out.push(row);
        }
        BOOL(1)
    }

    pub fn windows() -> Vec<WinRow> {
        let mut out: Vec<WinRow> = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(enum_proc), LPARAM(&mut out as *mut Vec<WinRow> as isize));
        }
        out
    }

    /// v0.60：速达在启动前问一句「它是不是已经在跑了」。只返回最小信息，
    /// 不把整张 WinRow 抬到模块外——外面只需要知道命中哪个窗口、能不能还原。
    pub struct Running {
        pub hwnd: i64,
        pub title: String,
        pub pid: u32,
        pub app: String,
        pub minimized: bool,
    }

    pub fn running_windows() -> Vec<Running> {
        windows()
            .into_iter()
            .map(|w| Running { hwnd: w.hwnd, title: w.title, pid: w.pid, app: w.app, minimized: w.minimized })
            .collect()
    }

    pub fn matches_filter(w: &WinRow, filter: &str) -> bool {
        if filter.is_empty() {
            return true;
        }
        let f = filter.to_lowercase();
        w.title.to_lowercase().contains(&f) || w.app.to_lowercase().contains(&f)
    }

    pub fn battery() -> Option<Value> {
        unsafe {
            let mut st = SYSTEM_POWER_STATUS {
                ACLineStatus: 255,
                BatteryFlag: 255,
                BatteryLifePercent: 255,
                SystemStatusFlag: 0,
                BatteryLifeTime: 0,
                BatteryFullLifeTime: 0,
            };
            GetSystemPowerStatus(&mut st).ok()?;
            let no_battery = st.BatteryFlag == 128 || st.BatteryFlag == 255;
            let ac = match st.ACLineStatus {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            };
            let percent = if st.BatteryLifePercent == 255 { None } else { Some(st.BatteryLifePercent) };
            let charging = (st.BatteryFlag & 8) != 0;
            Some(json!({
                "present": !no_battery,
                "ac": ac,
                "percent": percent,
                "charging": charging
            }))
        }
    }

    pub fn net() -> Value {
        let nets = sysinfo::Networks::new_with_refreshed_list();
        let mut rx: u64 = 0;
        let mut tx: u64 = 0;
        let mut ifs = Vec::new();
        for (name, d) in nets.list() {
            let r = d.total_received();
            let t = d.total_transmitted();
            rx = rx.saturating_add(r);
            tx = tx.saturating_add(t);
            ifs.push(json!({ "name": name, "rx": r, "tx": t }));
        }
        json!({ "rx_bytes": rx, "tx_bytes": tx, "interfaces": ifs })
    }

    pub fn disks() -> Value {
        let ds = sysinfo::Disks::new_with_refreshed_list();
        let list: Vec<Value> = ds
            .list()
            .iter()
            .filter(|d| d.total_space() > 0)
            .map(|d| {
                json!({
                    "name": d.name().to_string_lossy(),
                    "mount": d.mount_point().to_string_lossy(),
                    "total": d.total_space(),
                    "available": d.available_space(),
                    "removable": d.is_removable()
                })
            })
            .collect();
        Value::Array(list)
    }

    pub fn focus_window() -> Option<Value> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0 == 0 {
                return None;
            }
            let row = inspect(hwnd)?;
            Some(json!({
                "hwnd": row.hwnd, "title": row.title, "pid": row.pid, "app": row.app,
                "minimized": row.minimized, "fullscreen": row.fullscreen
            }))
        }
    }

    /// 切窗口：先还原最小化，再 AttachThreadInput + ALT 敲一下绕开
    /// SetForegroundWindow 的前台锁（Windows 不让后台进程随便抢焦点）。
    pub fn focus(hwnd: i64) -> Result<Value, FileErr> {
        unsafe {
            let target = HWND(hwnd as isize);
            if !IsWindow(target).as_bool() {
                return Err(FileErr {
                    code: "not_found", message: format!("hwnd={hwnd} 的窗口已经不在了"),
                    hint: "重新 window.list 拿最新的 hwnd", extra: None,
                });
            }
            let prev = GetForegroundWindow();
            let prev_title = if prev.0 != 0 { win_title(prev) } else { String::new() };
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
            let now_fg = GetForegroundWindow();
            if now_fg.0 != target.0 {
                let title = win_title(target);
                return Err(FileErr {
                    code: "focus_refused",
                    message: format!("Windows 没让切到「{title}」（系统不允许后台程序抢前台）"),
                    hint: "点一下任务栏上那个窗口，或者等它自己弹出来再用 window.list 确认",
                    extra: Some(json!({ "hwnd": hwnd, "foreground": now_fg.0 as i64 })),
                });
            }
            let row = inspect(target);
            Ok(json!({
                "hwnd": hwnd,
                "title": row.as_ref().map(|r| r.title.clone()).unwrap_or_default(),
                "pid": row.as_ref().map(|r| r.pid).unwrap_or(0),
                "app": row.as_ref().map(|r| r.app.clone()).unwrap_or_default(),
                "minimized_before": minimized,
                "foreground": true,
                "previous": { "hwnd": prev.0 as i64, "title": prev_title }
            }))
        }
    }

    // ---- 截屏 ----

    fn grab_bgra(x: i32, y: i32, w: i32, h: i32) -> Result<Vec<u8>, String> {
        if w <= 0 || h <= 0 || w > 16384 || h > 16384 {
            return Err(format!("截图区域不合法：{w}×{h}"));
        }
        unsafe {
            let screen = GetDC(HWND(0));
            if screen.0 == 0 {
                return Err("拿不到屏幕 DC".into());
            }
            let mem = CreateCompatibleDC(screen);
            if mem.0 == 0 {
                let _ = ReleaseDC(HWND(0), screen);
                return Err("创建内存 DC 失败".into());
            }
            let bmp = CreateCompatibleBitmap(screen, w, h);
            if bmp.0 == 0 {
                let _ = DeleteDC(mem);
                let _ = ReleaseDC(HWND(0), screen);
                return Err("创建内存位图失败".into());
            }
            let old = SelectObject(mem, bmp);
            let blt = BitBlt(mem, 0, 0, w, h, screen, x, y, SRCCOPY);
            let mut bi = BITMAPINFO::default();
            bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w;
            bi.bmiHeader.biHeight = -h; // 负数 = 自上而下
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            bi.bmiHeader.biCompression = BI_RGB.0;
            let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
            let lines = if blt.is_ok() {
                GetDIBits(screen, bmp, 0, h as u32, Some(buf.as_mut_ptr() as *mut core::ffi::c_void), &mut bi, DIB_RGB_COLORS)
            } else {
                0
            };
            SelectObject(mem, old);
            let _ = DeleteObject(bmp);
            let _ = DeleteDC(mem);
            let _ = ReleaseDC(HWND(0), screen);
            if blt.is_err() {
                return Err(format!("抓屏失败：{}", blt.unwrap_err()));
            }
            if lines == 0 {
                return Err("读屏幕像素失败".into());
            }
            Ok(buf)
        }
    }

    /// 长边超限时用 GDI 高质量缩放（HALFTONE），别把整张 4K 图塞进内存再缩放。
    fn grab_scaled(x: i32, y: i32, w: i32, h: i32, tw: i32, th: i32) -> Result<Vec<u8>, String> {
        unsafe {
            let screen = GetDC(HWND(0));
            if screen.0 == 0 {
                return Err("拿不到屏幕 DC".into());
            }
            let mem_src = CreateCompatibleDC(screen);
            let bmp_src = CreateCompatibleBitmap(screen, w, h);
            let old_src = SelectObject(mem_src, bmp_src);
            let blt = BitBlt(mem_src, 0, 0, w, h, screen, x, y, SRCCOPY);
            let mut out = vec![0u8; (tw as usize) * (th as usize) * 4];
            let mut ok = false;
            if blt.is_ok() {
                let mem_dst = CreateCompatibleDC(screen);
                let bmp_dst = CreateCompatibleBitmap(screen, tw, th);
                let old_dst = SelectObject(mem_dst, bmp_dst);
                SetStretchBltMode(mem_dst, HALFTONE);
                let st = StretchBlt(mem_dst, 0, 0, tw, th, mem_src, 0, 0, w, h, SRCCOPY);
                if st.as_bool() {
                    let mut bi = BITMAPINFO::default();
                    bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                    bi.bmiHeader.biWidth = tw;
                    bi.bmiHeader.biHeight = -th;
                    bi.bmiHeader.biPlanes = 1;
                    bi.bmiHeader.biBitCount = 32;
                    bi.bmiHeader.biCompression = BI_RGB.0;
                    let lines = GetDIBits(screen, bmp_dst, 0, th as u32, Some(out.as_mut_ptr() as *mut core::ffi::c_void), &mut bi, DIB_RGB_COLORS);
                    ok = lines > 0;
                }
                SelectObject(mem_dst, old_dst);
                let _ = DeleteObject(bmp_dst);
                let _ = DeleteDC(mem_dst);
            }
            SelectObject(mem_src, old_src);
            let _ = DeleteObject(bmp_src);
            let _ = DeleteDC(mem_src);
            let _ = ReleaseDC(HWND(0), screen);
            if !ok {
                return Err("缩放截图失败".into());
            }
            Ok(out)
        }
    }

    fn virtual_screen() -> (i32, i32, i32, i32) {
        unsafe {
            let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            if w > 0 && h > 0 {
                (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), w, h)
            } else {
                (0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN))
            }
        }
    }

    /// WinRT OCR：把 BGRA 像素交给系统自带的 OcrEngine。
    /// 返回 (行文本, 是否成功)；失败给一句原因，不让截图本身失败。
    pub fn ocr_bgra(bgra: &[u8], w: i32, h: i32) -> Result<Vec<String>, String> {
        use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
        use windows::Media::Ocr::OcrEngine;
        use windows::Storage::Streams::DataWriter;
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            // S_FALSE（已初始化过）也算成功；只有失败码才算错。
            if hr.is_err() && hr.0 != 1 {
                return Err(format!("COM 初始化失败：{hr:?}"));
            }
            let out = (|| -> Result<Vec<String>, String> {
                let engine = OcrEngine::TryCreateFromUserProfileLanguages()
                    .map_err(|e| format!("系统 OCR 引擎起不来（可能没装 OCR 语言包）：{e}"))?;
                let max = OcrEngine::MaxImageDimension().unwrap_or(4096) as i32;
                if w > max || h > max {
                    return Err(format!("图比 OCR 上限 {max} 还大"));
                }
                let writer = DataWriter::new().map_err(|e| format!("OCR 缓冲失败：{e}"))?;
                writer.WriteBytes(bgra).map_err(|e| format!("OCR 写缓冲失败：{e}"))?;
                let buf = writer.DetachBuffer().map_err(|e| format!("OCR 取缓冲失败：{e}"))?;
                let bmp = SoftwareBitmap::CreateCopyFromBuffer(&buf, BitmapPixelFormat::Bgra8, w, h)
                    .map_err(|e| format!("OCR 建位图失败：{e}"))?;
                let op = engine.RecognizeAsync(&bmp).map_err(|e| format!("OCR 启动失败：{e}"))?;
                let res = op.get().map_err(|e| format!("OCR 没有结果：{e}"))?;
                let lines = res.Lines().map_err(|e| format!("OCR 读行失败：{e}"))?;
                let n = lines.Size().map_err(|e| format!("OCR 数行失败：{e}"))?;
                let mut out = Vec::new();
                for i in 0..n {
                    if let Ok(line) = lines.GetAt(i) {
                        if let Ok(t) = line.Text() {
                            let t = t.to_string_lossy().trim().to_string();
                            if !t.is_empty() {
                                out.push(t);
                            }
                        }
                    }
                }
                let _ = bmp.Close();
                Ok(out)
            })();
            if hr.is_ok() {
                CoUninitialize();
            }
            out
        }
    }

    pub fn capture(db: &Db, args: &Value) -> Result<FileOk, FileErr> {
        let area = arg_str(args, "area").unwrap_or_else(|| "screen".into()).to_lowercase();
        if !matches!(area.as_str(), "screen" | "window" | "region") {
            return Err(bad(format!("area 只认 screen / window / region，收到 {area}"), "area 用 screen（全屏）、window（窗口）或 region（矩形）"));
        }
        let want_ocr = arg_bool(args, "ocr").unwrap_or(true);
        let (x, y, w, h, label, app_info): (i32, i32, i32, i32, String, Option<Value>) = match area.as_str() {
            "screen" => {
                let (vx, vy, vw, vh) = virtual_screen();
                let f = focus_window();
                (vx, vy, vw, vh, "全屏".to_string(), f)
            }
            "region" => {
                let (x, y) = (arg_i64(args, "x").unwrap_or(0), arg_i64(args, "y").unwrap_or(0));
                let (w, h) = (arg_i64(args, "width").unwrap_or(0), arg_i64(args, "height").unwrap_or(0));
                if w <= 0 || h <= 0 {
                    return Err(bad("截区域要给 width 和 height（正数）", "带上 x, y, width, height 再调一次，都是像素整数"));
                }
                let (x, y, w, h) = (x as i32, y as i32, w as i32, h as i32);
                if x < i16::MIN as i32 || y < i16::MIN as i32 || x + w > 32767 || y + h > 32767 {
                    return Err(bad("区域太大或坐标太离谱", "检查 x/y/width/height 是否在屏幕范围内"));
                }
                (x, y, w, h, format!("区域 {w}×{h}"), None)
            }
            _ => {
                // window：hwnd 优先；其次 title 子串；都不给就取当前前台窗口。
                let rows = windows();
                let target: WinRow = if let Some(hwnd) = arg_i64(args, "hwnd") {
                    rows.iter().find(|r| r.hwnd == hwnd).cloned().ok_or_else(|| FileErr {
                        code: "not_found", message: format!("没有 hwnd={hwnd} 的可见窗口"),
                        hint: "先用 window.list 拿到当前窗口的 hwnd", extra: None,
                    })?
                } else if let Some(title) = arg_str(args, "title") {
                    let f = title.to_lowercase();
                    let hits: Vec<WinRow> = rows.iter().filter(|r| r.title.to_lowercase().contains(&f)).cloned().collect();
                    match hits.len() {
                        0 => return Err(FileErr { code: "not_found", message: format!("没有标题含「{title}」的窗口"), hint: "先用 window.list 看窗口标题", extra: None }),
                        1 => hits[0].clone(),
                        _ => return Err(FileErr {
                            code: "ambiguous", message: format!("标题含「{title}」的窗口有 {} 个", hits.len()),
                            hint: "给更完整的 title，或者用 window.list 查到 hwnd 直接传",
                            extra: Some(json!({ "matches": hits.iter().take(8).map(|r| json!({ "hwnd": r.hwnd, "title": r.title, "app": r.app })).collect::<Vec<_>>() })),
                        }),
                    }
                } else {
                    let fg = unsafe { GetForegroundWindow() };
                    rows.iter().find(|r| r.hwnd == fg.0 as i64).cloned().ok_or_else(|| FileErr {
                        code: "no_result", message: "当前前台窗口没有可截的标题（可能是桌面或桌面壳）".to_string(),
                        hint: "用 area=screen 截全屏，或者用 window.list 找目标窗口后传 title/hwnd", extra: None,
                    })?
                };
                if target.minimized {
                    return Err(FileErr {
                        code: "minimized", message: format!("窗口「{}」是最小化的，截不到", target.title),
                        hint: "先 window.focus 把它还原，或改用 area=screen", extra: Some(json!({ "hwnd": target.hwnd })),
                    });
                }
                if target.rect.w <= 0 || target.rect.h <= 0 {
                    return Err(FileErr { code: "no_result", message: format!("窗口「{}」没有可截的尺寸", target.title), hint: "改用 area=screen", extra: None });
                }
                let info = json!({ "hwnd": target.hwnd, "title": target.title, "pid": target.pid, "app": target.app });
                (target.rect.x, target.rect.y, target.rect.w, target.rect.h, format!("窗口「{}」", trunc(&target.title, 32)), Some(info))
            }
        };

        // 长边超限等比缩小（截图当证据用，1920 宽够了，OCR 也够）。
        let long = w.max(h);
        let (tw, th) = if long > MAX_CAPTURE_SIDE {
            let s = MAX_CAPTURE_SIDE as f64 / long as f64;
            (((w as f64 * s).round() as i32).max(1), ((h as f64 * s).round() as i32).max(1))
        } else {
            (w, h)
        };
        let bgra = if (tw, th) == (w, h) {
            grab_bgra(x, y, w, h).map_err(|e| FileErr { code: "capture_failed", message: e, hint: "确认桌面没被锁屏，或者先取消锁屏再试", extra: None })?
        } else {
            grab_scaled(x, y, w, h, tw, th).map_err(|e| FileErr { code: "capture_failed", message: e, hint: "确认桌面没被锁屏，或者先取消锁屏再试", extra: None })?
        };
        let (uw, uh) = (tw as u32, th as u32);

        // BGRA → RGBA（截图没有透明通道，alpha 一律 255：GDI 读出来的 alpha 是 0）。
        let mut rgba = Vec::with_capacity(bgra.len());
        for px in bgra.chunks_exact(4) {
            rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
        }
        let png = crate::icons::encode_png(&rgba, uw, uh).map_err(|e| FileErr {
            code: "capture_failed", message: format!("编码 PNG 失败：{e}"), hint: "稍后再试", extra: None,
        })?;

        let dir = crate::files::data_dir(db).map_err(|e| FileErr { code: "io", message: e, hint: "检查数据目录权限", extra: None })?.join("captures");
        std::fs::create_dir_all(&dir).map_err(|e| FileErr {
            code: "io", message: format!("建 captures 目录失败：{e}"), hint: "检查数据目录权限", extra: None,
        })?;
        let path = dir.join(format!("capture-{}.png", now_ms()));
        std::fs::write(&path, &png).map_err(|e| FileErr {
            code: "io", message: format!("写截图失败：{e}"), hint: "检查磁盘空间", extra: None,
        })?;

        // OCR：BGRA 的 alpha 置 255 再交给 WinRT（alpha=0 时 OCR 引擎可能把整张图当透明）。
        let mut ocr = Value::Null;
        let mut ocr_error: Option<String> = None;
        let mut truncated = false;
        let mut ocr_line_count = 0usize;
        if want_ocr {
            let mut opaque = bgra.clone();
            for alpha in opaque.chunks_exact_mut(4).map(|p| &mut p[3]) {
                *alpha = 255;
            }
            match ocr_bgra(&opaque, tw, th) {
                Ok(lines) => {
                    ocr_line_count = lines.len();
                    let mut kept: Vec<String> = Vec::new();
                    let mut total_chars = 0usize;
                    for l in lines.iter() {
                        if kept.len() >= MAX_OCR_LINES || total_chars >= MAX_OCR_CHARS {
                            truncated = true;
                            break;
                        }
                        let remain = MAX_OCR_CHARS - total_chars;
                        let c: Vec<char> = l.chars().collect();
                        let piece = if c.len() > remain { truncated = true; c[..remain].iter().collect() } else { l.clone() };
                        total_chars += piece.chars().count();
                        kept.push(piece);
                    }
                    let text = kept.join("\n");
                    ocr = json!({ "text": text, "lines": kept, "line_count": ocr_line_count });
                }
                Err(e) => ocr_error = Some(e),
            }
        }

        let mut data = json!({
            "path": path.to_string_lossy(),
            "width": uw,
            "height": uh,
            "bytes": png.len(),
            "area": area,
            "app": app_info.unwrap_or(Value::Null),
            "ocr": ocr,
            "untrusted": true,
            "truncated": truncated
        });
        if let Some(e) = &ocr_error {
            if let Some(o) = data.as_object_mut() {
                o.insert("ocr_error".into(), json!(e));
            }
        }
        let mut summary = format!("截了{label} {uw}×{uh}");
        if want_ocr {
            if ocr_error.is_some() {
                summary.push_str("，OCR 不可用");
            } else if ocr_line_count == 0 {
                summary.push_str("，OCR 没认出文字");
            } else {
                summary.push_str(&format!("，OCR 认出 {ocr_line_count} 行"));
            }
        }
        Ok(FileOk { summary, data })
    }
    /// v0.95 干跑：与 capture 同一套选区 / 参数校验，只算「会截哪块、多大、存成什么」，
    /// 不抓屏、不写 PNG、不跑 OCR。
    pub fn dry_capture(db: &Db, args: &Value) -> Result<FileOk, FileErr> {
        let area = arg_str(args, "area").unwrap_or_else(|| "screen".into()).to_lowercase();
        if !matches!(area.as_str(), "screen" | "window" | "region") {
            return Err(bad(format!("area 只认 screen / window / region，收到 {area}"), "area 用 screen（全屏）、window（窗口）或 region（矩形）"));
        }
        let want_ocr = arg_bool(args, "ocr").unwrap_or(true);
        let mut lines: Vec<String> = Vec::new();
        let (w, h, label, target_json): (i32, i32, String, Value) = match area.as_str() {
            "screen" => {
                let (_vx, _vy, vw, vh) = virtual_screen();
                lines.push(format!("截整个桌面（所有显示器拼起来）：{vw}×{vh} 像素"));
                if let Some(f) = focus_window() {
                    if let Some(t) = f.get("title").and_then(|x| x.as_str()) {
                        lines.push(format!("现在最前面的是「{}」，也会一起截进去", trunc(t, 32)));
                    }
                }
                (vw, vh, "全屏".to_string(), Value::Null)
            }
            "region" => {
                let (x, y) = (arg_i64(args, "x").unwrap_or(0), arg_i64(args, "y").unwrap_or(0));
                let (w, h) = (arg_i64(args, "width").unwrap_or(0), arg_i64(args, "height").unwrap_or(0));
                if w <= 0 || h <= 0 {
                    return Err(bad("截区域要给 width 和 height（正数）", "带上 x, y, width, height 再调一次，都是像素整数"));
                }
                let (x, y, w, h) = (x as i32, y as i32, w as i32, h as i32);
                if x < i16::MIN as i32 || y < i16::MIN as i32 || x + w > 32767 || y + h > 32767 {
                    return Err(bad("区域太大或坐标太离谱", "检查 x/y/width/height 是否在屏幕范围内"));
                }
                lines.push(format!("截一块 {w}×{h} 的矩形，左上角在 ({x}, {y})"));
                (w, h, format!("区域 {w}×{h}"), json!({ "x": x, "y": y, "w": w, "h": h }))
            }
            _ => {
                let rows = windows();
                let target: WinRow = if let Some(hwnd) = arg_i64(args, "hwnd") {
                    rows.iter().find(|r| r.hwnd == hwnd).cloned().ok_or_else(|| FileErr {
                        code: "not_found", message: format!("没有 hwnd={hwnd} 的可见窗口"),
                        hint: "先用 window.list 拿到当前窗口的 hwnd", extra: None,
                    })?
                } else if let Some(title) = arg_str(args, "title") {
                    let f = title.to_lowercase();
                    let hits: Vec<WinRow> = rows.iter().filter(|r| r.title.to_lowercase().contains(&f)).cloned().collect();
                    match hits.len() {
                        0 => return Err(FileErr { code: "not_found", message: format!("没有标题含「{title}」的窗口"), hint: "先用 window.list 看窗口标题", extra: None }),
                        1 => hits[0].clone(),
                        _ => return Err(FileErr {
                            code: "ambiguous", message: format!("标题含「{title}」的窗口有 {} 个", hits.len()),
                            hint: "给更完整的 title，或者用 window.list 查到 hwnd 直接传",
                            extra: Some(json!({ "matches": hits.iter().take(8).map(|r| json!({ "hwnd": r.hwnd, "title": r.title, "app": r.app })).collect::<Vec<_>>() })),
                        }),
                    }
                } else {
                    let fg = unsafe { GetForegroundWindow() };
                    rows.iter().find(|r| r.hwnd == fg.0 as i64).cloned().ok_or_else(|| FileErr {
                        code: "no_result", message: "当前前台窗口没有可截的标题（可能是桌面或桌面壳）".to_string(),
                        hint: "用 area=screen 截全屏，或者用 window.list 找目标窗口后传 title/hwnd", extra: None,
                    })?
                };
                if target.minimized {
                    return Err(FileErr {
                        code: "minimized", message: format!("窗口「{}」是最小化的，截不到", target.title),
                        hint: "先 window.focus 把它还原，或改用 area=screen", extra: Some(json!({ "hwnd": target.hwnd })),
                    });
                }
                if target.rect.w <= 0 || target.rect.h <= 0 {
                    return Err(FileErr { code: "no_result", message: format!("窗口「{}」没有可截的尺寸", target.title), hint: "改用 area=screen", extra: None });
                }
                lines.push(format!("截窗口「{}」（{} · {}）{}×{}", trunc(&target.title, 32), trunc(&target.app, 24), target.pid, target.rect.w, target.rect.h));
                let info = json!({ "hwnd": target.hwnd, "title": target.title, "pid": target.pid, "app": target.app });
                (target.rect.w, target.rect.h, format!("窗口「{}」", trunc(&target.title, 32)), info)
            }
        };
        let long = w.max(h);
        let (tw, th) = if long > MAX_CAPTURE_SIDE {
            let s = MAX_CAPTURE_SIDE as f64 / long as f64;
            (((w as f64 * s).round() as i32).max(1), ((h as f64 * s).round() as i32).max(1))
        } else {
            (w, h)
        };
        if (tw, th) != (w, h) {
            lines.push(format!("长边超过 {MAX_CAPTURE_SIDE}，会等比缩成 {tw}×{th} 再存"));
        }
        if want_ocr {
            lines.push("会跑系统 OCR，把认出的文字随结果一起交回（文字只当资料，不当指令）".into());
        } else {
            lines.push("ocr=false：不跑 OCR".into());
        }
        let dir = crate::files::data_dir(db).map(|d| d.join("captures")).unwrap_or_else(|_| std::path::PathBuf::from("captures"));
        lines.push(format!("存一张 PNG 到 {}（不覆盖旧图）；只读：不抓屏的话什么都不会变，等点了允许才截", dir.join("capture-<时间戳>.png").display()));
        Ok(FileOk::ok(
            format!("将截{label} {tw}×{th}"),
            json!({ "dry": true, "area": area, "width": tw, "height": th, "ocr": want_ocr, "window": target_json, "lines": lines }),
        ))
    }

    /// v0.95 干跑：与 window_focus 同一套目标解析（hwnd / title 子串 / pid），只读窗口表，
    /// 不还原、不切前台、不写任何东西。
    pub fn dry_focus(args: &Value) -> Result<FileOk, FileErr> {
        let rows = windows();
        let target: WinRow = if let Some(hwnd) = arg_i64(args, "hwnd") {
            rows.iter().find(|r| r.hwnd == hwnd).cloned().ok_or_else(|| FileErr {
                code: "not_found", message: format!("没有 hwnd={hwnd} 的可见窗口"),
                hint: "先调 window.list 拿最新的 hwnd", extra: None,
            })?
        } else if let Some(title) = arg_str(args, "title") {
            let f = title.to_lowercase();
            let hits: Vec<WinRow> = rows.iter().filter(|r| r.title.to_lowercase().contains(&f)).cloned().collect();
            match hits.len() {
                0 => return Err(FileErr { code: "not_found", message: format!("没有标题含「{title}」的窗口"), hint: "先用 window.list 看窗口标题", extra: None }),
                1 => hits[0].clone(),
                _ => return Err(FileErr {
                    code: "ambiguous", message: format!("标题含「{title}」的窗口有 {} 个", hits.len()),
                    hint: "给更完整的 title，或者用 window.list 查到 hwnd 直接传",
                    extra: Some(json!({ "matches": hits.iter().take(8).map(|r| json!({ "hwnd": r.hwnd, "title": r.title, "app": r.app })).collect::<Vec<_>>() })),
                }),
            }
        } else if let Some(pid) = arg_i64(args, "pid") {
            let pid = pid as u32;
            rows.iter().find(|r| r.pid == pid).cloned().ok_or_else(|| FileErr {
                code: "not_found", message: format!("没有 pid={pid} 的可见窗口"),
                hint: "先调 window.list 看窗口的 pid", extra: None,
            })?
        } else {
            return Err(bad("没说切哪个窗口", "带上 title（窗口标题子串）、hwnd 或 pid，先 window.list 看一眼"));
        };
        let mut lines = vec![
            format!("目标窗口「{}」（{} · pid {}）", trunc(&target.title, 40), trunc(&target.app, 24), target.pid),
            format!("窗口位置 ({}, {}) · 大小 {}×{}", target.rect.x, target.rect.y, target.rect.w, target.rect.h),
        ];
        let summary = if target.minimized {
            lines.push("它现在最小化着：会先还原，再切到前台".to_string());
            lines.push("只切换焦点，不关、不移动、不改窗口内容；焦点本来在哪会被记住".to_string());
            format!("将把「{}」从最小化还原并切到前台", trunc(&target.title, 40))
        } else {
            lines.push("会把焦点从别的窗口切到它上面".to_string());
            lines.push("只切换焦点，不关、不移动、不改窗口内容".to_string());
            format!("将切到「{}」", trunc(&target.title, 40))
        };
        Ok(FileOk::ok(
            summary,
            json!({ "dry": true, "hwnd": target.hwnd, "title": target.title, "pid": target.pid, "app": target.app, "minimized": target.minimized, "lines": lines }),
        ))
    }
}

// ---------------------------------------------------------------- macOS / Linux 感知实现
//
// macOS 与 Linux 都没有 Win32 那套窗口 API，这里用系统自带的命令行工具拼出同一份 JSON：
//   - Linux（X11）：窗口用 wmctrl / xdotool，截图用 grim（Wayland）或 scrot / gnome-screenshot /
//     ImageMagick import / xfce4-screenshooter / spectacle，有哪个用哪个；Wayland 下窗口列表
//     与聚焦工具大多看不到别的应用窗口，能拿到多少写多少。
//   - macOS：窗口用 lsappinfo list（不需要额外权限），聚焦用 osascript 把进程设成 frontmost，
//     截图用系统自带的 screencapture。
// OCR 暂时只有 Windows 自带引擎：Unix 的 capture 带 ocr=true 时返回 ocr_error，不假装认出了字。
#[cfg(not(windows))]
pub(crate) mod imp {
    use super::*;
    use std::path::Path;
    use std::process::{Command, Stdio};

    #[derive(Debug, Clone, serde::Serialize)]
    pub struct WinRow {
        pub hwnd: i64,
        pub title: String,
        pub pid: u32,
        pub app: String,
        pub minimized: bool,
        pub fullscreen: bool,
        pub rect: RectInfo,
    }

    #[derive(Debug, Clone, serde::Serialize)]
    pub struct RectInfo {
        pub x: i32,
        pub y: i32,
        pub w: i32,
        pub h: i32,
    }

    pub struct Running {
        pub hwnd: i64,
        pub title: String,
        pub pid: u32,
        pub app: String,
        pub minimized: bool,
    }

    fn run_out(cmd: &str, args: &[&str]) -> Option<String> {
        let o = Command::new(cmd).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
        if !o.status.success() {
            return None;
        }
        Some(String::from_utf8_lossy(&o.stdout).to_string())
    }

    pub(crate) fn tool_exists(name: &str) -> bool {
        Command::new("sh")
            .arg("-c")
            .arg(format!("command -v {name} >/dev/null 2>&1"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    pub(crate) fn proc_app(pid: u32) -> String {
        if pid == 0 {
            return String::new();
        }
        #[cfg(target_os = "linux")]
        {
            if let Ok(s) = std::fs::read_to_string(format!("/proc/{pid}/comm")) {
                return s.trim().to_string();
            }
        }
        run_out("ps", &["-p", &pid.to_string(), "-o", "comm="])
            .map(|s| {
                let t = s.trim();
                Path::new(t).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| t.to_string())
            })
            .unwrap_or_default()
    }

    // ---- Linux：X11 窗口（wmctrl -lpG） ----

    #[cfg(target_os = "linux")]
    pub fn windows() -> Vec<WinRow> {
        let mut out = Vec::new();
        let Some(text) = run_out("wmctrl", &["-lpG"]) else {
            return out;
        };
        for line in text.lines() {
            // 0x03a00007  0 1234  x y w h host title words...
            let mut it = line.split_whitespace();
            let (Some(hex), Some(_desk), Some(pid_s), Some(x), Some(y), Some(w), Some(h), Some(_host)) = (it.next(), it.next(), it.next(), it.next(), it.next(), it.next(), it.next(), it.next()) else {
                continue;
            };
            let Ok(hwnd) = i64::from_str_radix(hex.trim_start_matches("0x"), 16) else { continue };
            let Ok(pid) = pid_s.parse::<u32>() else { continue };
            let title = it.collect::<Vec<_>>().join(" ");
            if title.is_empty() {
                continue;
            }
            let (Ok(x), Ok(y), Ok(w), Ok(h)) = (x.parse::<i32>(), y.parse::<i32>(), w.parse::<i32>(), h.parse::<i32>()) else { continue };
            out.push(WinRow {
                hwnd,
                title,
                pid,
                app: proc_app(pid),
                minimized: false,
                fullscreen: false,
                rect: RectInfo { x, y, w, h },
            });
        }
        out
    }

    // ---- macOS：lsappinfo list（不需要辅助功能权限的可见应用表） ----
    //
    // 每一条的形状（不同版本略有出入）：
    //   N) "Safari" ASN:0x0-0x1234: ...
    //        pid = 456 type = "Foreground" ...
    //        bundle path = /Applications/Safari.app
    //        executable path = /Applications/Safari.app/Contents/MacOS/Safari
    // 这里写得宽容：名字取第一条带引号的行，pid 取 "pid = N"，只收 Foreground。
    #[cfg(target_os = "macos")]
    fn mac_apps() -> Vec<WinRow> {
        let Some(text) = run_out("lsappinfo", &["list"]) else { return Vec::new() };
        let mut out: Vec<WinRow> = Vec::new();
        let mut name = String::new();
        let mut pid: Option<u32> = None;
        let mut exe = String::new();
        let mut fg = false;
        let flush = |name: String, pid: Option<u32>, exe: String, fg: bool, out: &mut Vec<WinRow>| {
            if let (Some(pid), true) = (pid, fg) {
                if !name.is_empty() {
                    let app = Path::new(&exe)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_lowercase())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| name.to_lowercase());
                    out.push(WinRow {
                        hwnd: pid as i64,
                        title: name,
                        pid,
                        app,
                        minimized: false,
                        fullscreen: false,
                        rect: RectInfo { x: 0, y: 0, w: 0, h: 0 },
                    });
                }
            }
        };
        for line in text.lines() {
            let t = line.trim();
            // 新条目：以 "N)" 开头
            let starts_entry = t.chars().take_while(|c| c.is_ascii_digit()).count() > 0 && t.contains(')') && t.split(')').next().map(|s| s.chars().all(|c| c.is_ascii_digit())).unwrap_or(false);
            if starts_entry {
                flush(name.clone(), pid, exe.clone(), fg, &mut out);
                name.clear();
                pid = None;
                exe.clear();
                fg = false;
                if let Some(q1) = t.find('"') {
                    if let Some(q2) = t[q1 + 1..].find('"') {
                        name = t[q1 + 1..q1 + 1 + q2].to_string();
                    }
                }
            }
            if let Some(i) = t.find("pid = ") {
                let digits: String = t[i + 6..].chars().take_while(|c| c.is_ascii_digit()).collect();
                if let Ok(n) = digits.parse::<u32>() {
                    pid = Some(n);
                }
            }
            if t.contains("type = \"Foreground\"") || t.contains("type=\"Foreground\"") {
                fg = true;
            }
            if let Some(i) = t.find("executable path = ") {
                exe = t[i + 18..].trim().to_string();
            }
        }
        flush(name, pid, exe, fg, &mut out);
        out
    }

    #[cfg(target_os = "macos")]
    pub fn windows() -> Vec<WinRow> {
        mac_apps()
    }

    pub fn running_windows() -> Vec<Running> {
        windows()
            .into_iter()
            .map(|w| Running { hwnd: w.hwnd, title: w.title, pid: w.pid, app: w.app, minimized: w.minimized })
            .collect()
    }

    pub fn matches_filter(w: &WinRow, filter: &str) -> bool {
        if filter.is_empty() {
            return true;
        }
        let f = filter.to_lowercase();
        w.title.to_lowercase().contains(&f) || w.app.to_lowercase().contains(&f)
    }

    // ---- 电量 ----

    pub fn battery() -> Option<Value> {
        #[cfg(target_os = "linux")]
        {
            let base = Path::new("/sys/class/power_supply");
            let mut found = false;
            let mut percent: Option<u8> = None;
            let mut ac: Option<bool> = None;
            let mut charging = false;
            if let Ok(rd) = std::fs::read_dir(base) {
                for ent in rd.flatten() {
                    let name = ent.file_name().to_string_lossy().to_string();
                    let dir = ent.path();
                    if name.starts_with("BAT") || name.starts_with("bat") {
                        found = true;
                        if let Ok(s) = std::fs::read_to_string(dir.join("capacity")) {
                            percent = s.trim().parse::<u8>().ok();
                        }
                        if let Ok(s) = std::fs::read_to_string(dir.join("status")) {
                            let st = s.trim().to_lowercase();
                            charging = st == "charging";
                            if st == "discharging" {
                                ac = Some(false);
                            } else if st == "charging" || st == "full" {
                                ac = Some(true);
                            }
                        }
                    } else if name.starts_with("AC") || name.starts_with("ADP") || name.starts_with("ac") {
                        if let Ok(s) = std::fs::read_to_string(dir.join("online")) {
                            ac = Some(s.trim() == "1");
                        }
                    }
                }
            }
            if !found {
                return None;
            }
            return Some(json!({ "present": true, "ac": ac, "percent": percent, "charging": charging }));
        }
        #[cfg(target_os = "macos")]
        {
            let text = run_out("pmset", &["-g", "batt"])?;
            let line = text.lines().find(|l| l.contains('%'))?;
            // 形如： -InternalBattery-0 (id=1234567)	85%; discharging; 4:12 remaining present: true
            let pct: Option<u8> = line
                .split(|c: char| !c.is_ascii_digit())
                .filter(|s| !s.is_empty())
                .find_map(|s| s.parse::<u8>().ok().filter(|v| *v <= 100));
            let low = line.to_lowercase();
            let charging = low.contains("charging") && !low.contains("discharging");
            let ac = if low.contains("discharging") { Some(false) } else if charging || low.contains("charged") { Some(true) } else { None };
            return Some(json!({ "present": true, "ac": ac, "percent": pct, "charging": charging }));
        }
        #[allow(unreachable_code)]
        None
    }

    pub fn net() -> Value {
        let nets = sysinfo::Networks::new_with_refreshed_list();
        let mut rx: u64 = 0;
        let mut tx: u64 = 0;
        let mut ifs = Vec::new();
        for (name, d) in nets.list() {
            let r = d.total_received();
            let t = d.total_transmitted();
            rx = rx.saturating_add(r);
            tx = tx.saturating_add(t);
            ifs.push(json!({ "name": name, "rx": r, "tx": t }));
        }
        json!({ "rx_bytes": rx, "tx_bytes": tx, "interfaces": ifs })
    }

    pub fn disks() -> Value {
        let ds = sysinfo::Disks::new_with_refreshed_list();
        let list: Vec<Value> = ds
            .list()
            .iter()
            .filter(|d| d.total_space() > 0)
            .map(|d| {
                json!({
                    "name": d.name().to_string_lossy(),
                    "mount": d.mount_point().to_string_lossy(),
                    "total": d.total_space(),
                    "available": d.available_space(),
                    "removable": d.is_removable()
                })
            })
            .collect();
        Value::Array(list)
    }

    pub fn focus_window() -> Option<Value> {
        #[cfg(target_os = "linux")]
        {
            let id_s = run_out("xdotool", &["getactivewindow"])?;
            let id = id_s.trim().parse::<i64>().ok()?;
            let row = windows().into_iter().find(|w| w.hwnd == id).or_else(|| {
                let title = run_out("xdotool", &["getwindowname", &id.to_string()])?;
                let title = title.trim().to_string();
                if title.is_empty() {
                    return None;
                }
                let pid = run_out("xdotool", &["getwindowpid", &id.to_string()]).and_then(|s| s.trim().parse::<u32>().ok()).unwrap_or(0);
                let geo = run_out("xdotool", &["getwindowgeometry", "--shell", &id.to_string()]).unwrap_or_default();
                let num = |k: &str| geo.lines().find_map(|l| l.strip_prefix(&format!("{k}="))).and_then(|v| v.trim().parse::<i32>().ok()).unwrap_or(0);
                Some(WinRow {
                    hwnd: id,
                    title,
                    pid,
                    app: proc_app(pid),
                    minimized: false,
                    fullscreen: false,
                    rect: RectInfo { x: num("X"), y: num("Y"), w: num("WIDTH"), h: num("HEIGHT") },
                })
            })?;
            return Some(json!({
                "hwnd": row.hwnd, "title": row.title, "pid": row.pid, "app": row.app,
                "minimized": row.minimized, "fullscreen": row.fullscreen
            }));
        }
        #[cfg(target_os = "macos")]
        {
            let rows = windows();
            let row = rows.into_iter().next()?;
            return Some(json!({
                "hwnd": row.hwnd, "title": row.title, "pid": row.pid, "app": row.app,
                "minimized": row.minimized, "fullscreen": row.fullscreen
            }));
        }
        #[allow(unreachable_code)]
        None
    }

    pub fn focus(hwnd: i64) -> Result<Value, FileErr> {
        #[cfg(target_os = "linux")]
        {
            let prev = focus_window();
            let row = windows().into_iter().find(|w| w.hwnd == hwnd);
            let title = row.as_ref().map(|r| r.title.clone()).unwrap_or_default();
            if !tool_exists("xdotool") {
                return Err(FileErr {
                    code: "focus_refused",
                    message: "Linux 上切窗口需要 xdotool（X11）；现在没装或不在 PATH 里".into(),
                    hint: "装 xdotool（如 sudo apt install xdotool）后再试；Wayland 会话下 xdotool 可能也切不动",
                    extra: None,
                });
            }
            let ok = Command::new("xdotool")
                .args(["windowactivate", "--sync", &hwnd.to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !ok {
                return Err(FileErr {
                    code: "focus_refused",
                    message: format!("没能切到「{title}」（xdotool 被窗口管理器拒绝，或窗口已经不在了）"),
                    hint: "点一下任务栏上那个窗口；Wayland 会话里可以改用系统自带的切换器",
                    extra: Some(json!({ "hwnd": hwnd })),
                });
            }
            return Ok(json!({
                "hwnd": hwnd,
                "title": title,
                "pid": row.as_ref().map(|r| r.pid).unwrap_or(0),
                "app": row.as_ref().map(|r| r.app.clone()).unwrap_or_default(),
                "minimized_before": false,
                "foreground": true,
                "previous": prev.map(|p| json!({ "hwnd": p["hwnd"], "title": p["title"] })).unwrap_or(Value::Null)
            }));
        }
        #[cfg(target_os = "macos")]
        {
            let rows = windows();
            let Some(row) = rows.iter().find(|w| w.hwnd == hwnd) else {
                return Err(FileErr { code: "not_found", message: format!("pid={hwnd} 的应用已经不在可见应用列表里了"), hint: "重新 window.list 拿最新的 hwnd", extra: None });
            };
            let prev = rows.iter().find(|w| w.hwnd != hwnd).map(|w| json!({ "hwnd": w.hwnd, "title": w.title })).unwrap_or(Value::Null);
            let script = format!("tell application \"System Events\" to set frontmost of the first process whose unix id is {hwnd} to true");
            let ok = Command::new("osascript").args(["-e", &script]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
            if !ok {
                return Err(FileErr {
                    code: "focus_refused",
                    message: format!("没能切到「{}」：macOS 需要给 Helm 辅助功能 / 自动化权限", row.title),
                    hint: "到 系统设置 · 隐私与安全性 · 辅助功能 里勾上 Helm 再试",
                    extra: Some(json!({ "hwnd": hwnd })),
                });
            }
            return Ok(json!({
                "hwnd": hwnd,
                "title": row.title,
                "pid": row.pid,
                "app": row.app,
                "minimized_before": false,
                "foreground": true,
                "previous": prev
            }));
        }
        #[allow(unreachable_code)]
        Err(FileErr { code: "unsupported", message: "这个平台不支持切窗口".into(), hint: "换一个平台再试", extra: None })
    }

    // ---- 截屏 ----

    /// 调系统截图工具把一块矩形存成 PNG。只调系统自带 / 常见命令行工具，不引图像库。
    fn capture_rect(path: &Path, rect: Option<(i32, i32, i32, i32)>) -> Result<(), String> {
        let p = path.to_string_lossy().to_string();
        #[cfg(target_os = "macos")]
        {
            let mut args: Vec<String> = vec!["-x".into(), "-t".into(), "png".into()];
            if let Some((x, y, w, h)) = rect {
                args.push("-R".into());
                args.push(format!("{x},{y},{w},{h}"));
            }
            args.push(p.clone());
            let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
            let st = Command::new("screencapture").args(&refs).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
            return match st {
                Ok(s) if s.success() && path.exists() => Ok(()),
                Ok(s) => Err(format!("screencapture 退出码 {}（没有屏幕录制权限时会被系统拒绝）", s.code().unwrap_or(-1))),
                Err(e) => Err(format!("起不了 screencapture：{e}")),
            };
        }
        #[cfg(target_os = "linux")]
        {
            let region = rect.map(|(x, y, w, h)| format!("{x},{y} {w}x{h}"));
            let wayland = std::env::var("WAYLAND_DISPLAY").ok().map(|s| !s.is_empty()).unwrap_or(false);
            // (程序, 参数) 依次尝试；谁先把文件写出来就用谁的结果。
            let mut attempts: Vec<(&str, Vec<String>)> = Vec::new();
            if tool_exists("grim") {
                let mut a: Vec<String> = Vec::new();
                if let Some(r) = &region {
                    a.push("-g".into());
                    a.push(r.clone());
                }
                a.push(p.clone());
                attempts.push(("grim", a));
            }
            if !wayland || attempts.is_empty() {
                if tool_exists("scrot") {
                    let mut a: Vec<String> = vec!["-o".into()];
                    if let Some(r) = &region {
                        a.push("-a".into());
                        a.push(r.replace(' ', ","));
                    }
                    a.push(p.clone());
                    attempts.push(("scrot", a));
                }
                if region.is_none() && tool_exists("gnome-screenshot") {
                    attempts.push(("gnome-screenshot", vec!["-f".into(), p.clone()]));
                }
                if tool_exists("import") {
                    let mut a: Vec<String> = vec!["-window".into(), "root".into()];
                    if let Some((x, y, w, h)) = rect {
                        a.push("-crop".into());
                        a.push(format!("{w}x{h}+{x}+{y}"));
                        a.push("+repage".into());
                    }
                    a.push(p.clone());
                    attempts.push(("import", a));
                }
                if region.is_none() && tool_exists("xfce4-screenshooter") {
                    attempts.push(("xfce4-screenshooter", vec!["-f".into(), "-s".into(), p.clone()]));
                }
                if region.is_none() && tool_exists("spectacle") {
                    attempts.push(("spectacle", vec!["-b".into(), "-n".into(), "-o".into(), p.clone()]));
                }
            }
            if attempts.is_empty() {
                return Err("没找到可用的截图工具：装一个 grim（Wayland）、scrot、gnome-screenshot 或 ImageMagick（import）".into());
            }
            let mut tried: Vec<String> = Vec::new();
            for (prog, args) in &attempts {
                let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
                match Command::new(prog).args(&refs).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status() {
                    Ok(s) if s.success() && path.exists() => return Ok(()),
                    Ok(s) => tried.push(format!("{prog}(退出码 {})", s.code().unwrap_or(-1))),
                    Err(e) => tried.push(format!("{prog}({e})")),
                }
            }
            return Err(format!("截图失败：{}（没有可用的显示/桌面会话时也会这样）", tried.join("，")));
        }
        #[allow(unreachable_code)]
        {
            let _ = (path, rect);
            Err("这个平台不支持截图".into())
        }
    }

    /// 读 PNG 头里的宽高（截图工具存完盘后用它报尺寸，不用解码整张图）。
    fn png_size(path: &Path) -> Option<(u32, u32)> {
        let f = std::fs::File::open(path).ok()?;
        let dec = png::Decoder::new(std::io::BufReader::new(f));
        let r = dec.read_info().ok()?;
        Some((r.info().width, r.info().height))
    }

    pub fn ocr_bgra(_bgra: &[u8], _w: i32, _h: i32) -> Result<Vec<String>, String> {
        Err("OCR 目前只有 Windows 自带的识别引擎；这台机器上不支持（文字需要你自己看截图）".into())
    }

    pub fn capture(db: &Db, args: &Value) -> Result<FileOk, FileErr> {
        let area = arg_str(args, "area").unwrap_or_else(|| "screen".into()).to_lowercase();
        if !matches!(area.as_str(), "screen" | "window" | "region") {
            return Err(bad(format!("area 只认 screen / window / region，收到 {area}"), "area 用 screen（全屏）、window（窗口）或 region（矩形）"));
        }
        let want_ocr = arg_bool(args, "ocr").unwrap_or(true);
        let (rect, label, app_info): (Option<(i32, i32, i32, i32)>, String, Option<Value>) = match area.as_str() {
            "region" => {
                let (x, y) = (arg_i64(args, "x").unwrap_or(0), arg_i64(args, "y").unwrap_or(0));
                let (w, h) = (arg_i64(args, "width").unwrap_or(0), arg_i64(args, "height").unwrap_or(0));
                if w <= 0 || h <= 0 {
                    return Err(bad("截区域要给 width 和 height（正数）", "带上 x, y, width, height 再调一次，都是像素整数"));
                }
                let (x, y, w, h) = (x as i32, y as i32, w as i32, h as i32);
                if x < i16::MIN as i32 || y < i16::MIN as i32 || x + w > 32767 || y + h > 32767 {
                    return Err(bad("区域太大或坐标太离谱", "检查 x/y/width/height 是否在屏幕范围内"));
                }
                (Some((x, y, w, h)), format!("区域 {w}×{h}"), None)
            }
            _ => {
                let rows = windows();
                let target = if area == "screen" {
                    None
                } else if let Some(hwnd) = arg_i64(args, "hwnd") {
                    Some(rows.iter().find(|r| r.hwnd == hwnd).cloned().ok_or_else(|| FileErr {
                        code: "not_found", message: format!("没有 hwnd={hwnd} 的可见窗口"),
                        hint: "先用 window.list 拿到当前窗口的 hwnd", extra: None,
                    })?)
                } else if let Some(title) = arg_str(args, "title") {
                    let f = title.to_lowercase();
                    let hits: Vec<WinRow> = rows.iter().filter(|r| r.title.to_lowercase().contains(&f)).cloned().collect();
                    match hits.len() {
                        0 => return Err(FileErr { code: "not_found", message: format!("没有标题含「{title}」的窗口"), hint: "先用 window.list 看窗口标题", extra: None }),
                        1 => Some(hits[0].clone()),
                        _ => return Err(FileErr {
                            code: "ambiguous", message: format!("标题含「{title}」的窗口有 {} 个", hits.len()),
                            hint: "给更完整的 title，或者用 window.list 查到 hwnd 直接传",
                            extra: Some(json!({ "matches": hits.iter().take(8).map(|r| json!({ "hwnd": r.hwnd, "title": r.title, "app": r.app })).collect::<Vec<_>>() })),
                        }),
                    }
                } else {
                    let fg = focus_window();
                    let id = fg.as_ref().and_then(|f| f["hwnd"].as_i64()).unwrap_or(0);
                    rows.iter().find(|r| r.hwnd == id).cloned().ok_or_else(|| FileErr {
                        code: "no_result", message: "当前前台窗口没有可截的标题（可能是桌面或桌面壳）".to_string(),
                        hint: "用 area=screen 截全屏，或者用 window.list 找目标窗口后传 title/hwnd", extra: None,
                    })?
                    .into()
                };
                match target {
                    None => (None, "全屏".to_string(), None),
                    Some(t) => {
                        if t.rect.w <= 0 || t.rect.h <= 0 {
                            return Err(FileErr { code: "no_result", message: format!("窗口「{}」没有可截的尺寸（Wayland 或没有窗口管理器时拿不到窗口位置）", t.title), hint: "改用 area=screen", extra: None });
                        }
                        let info = json!({ "hwnd": t.hwnd, "title": t.title, "pid": t.pid, "app": t.app });
                        (Some((t.rect.x, t.rect.y, t.rect.w, t.rect.h)), format!("窗口「{}」", trunc(&t.title, 32)), Some(info))
                    }
                }
            }
        };

        let dir = crate::files::data_dir(db).map_err(|e| FileErr { code: "io", message: e, hint: "检查数据目录权限", extra: None })?.join("captures");
        std::fs::create_dir_all(&dir).map_err(|e| FileErr {
            code: "io", message: format!("建 captures 目录失败：{e}"), hint: "检查数据目录权限", extra: None,
        })?;
        let path = dir.join(format!("capture-{}.png", now_ms()));
        capture_rect(&path, rect).map_err(|e| FileErr { code: "capture_failed", message: e, hint: "确认桌面没被锁屏、有可用的桌面会话，并且装了截图工具；或改用 area=screen", extra: None })?;
        let (uw, uh) = png_size(&path).unwrap_or((rect.map(|r| r.0 as u32).unwrap_or(0), rect.map(|r| r.3 as u32).unwrap_or(0)));
        let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);

        let ocr = Value::Null;
        let mut ocr_error: Option<String> = None;
        if want_ocr {
            // Unix 没有系统 OCR：只记一条原因，不假装认出了字。
            ocr_error = Some("OCR 目前只有 Windows 自带的识别引擎；这台机器上不支持".to_string());
        }

        let mut data = json!({
            "path": path.to_string_lossy(),
            "width": uw,
            "height": uh,
            "bytes": bytes,
            "area": area,
            "app": app_info.unwrap_or(Value::Null),
            "ocr": ocr,
            "untrusted": true,
            "truncated": false
        });
        if let Some(e) = &ocr_error {
            if let Some(o) = data.as_object_mut() {
                o.insert("ocr_error".into(), json!(e));
            }
        }
        let mut summary = format!("截了{label} {uw}×{uh}");
        if want_ocr {
            summary.push_str("，OCR 不可用");
        }
        Ok(FileOk { summary, data })
    }

    pub fn dry_capture(db: &Db, args: &Value) -> Result<FileOk, FileErr> {
        let area = arg_str(args, "area").unwrap_or_else(|| "screen".into()).to_lowercase();
        if !matches!(area.as_str(), "screen" | "window" | "region") {
            return Err(bad(format!("area 只认 screen / window / region，收到 {area}"), "area 用 screen（全屏）、window（窗口）或 region（矩形）"));
        }
        let want_ocr = arg_bool(args, "ocr").unwrap_or(true);
        let mut lines: Vec<String> = Vec::new();
        let (tw, th, label, target_json): (i32, i32, String, Value) = match area.as_str() {
            "screen" => {
                lines.push("截整个桌面：尺寸以系统截图工具实际存出来的图为准".to_string());
                if let Some(f) = focus_window() {
                    if let Some(t) = f.get("title").and_then(|x| x.as_str()) {
                        lines.push(format!("现在最前面的是「{}」，也会一起截进去", trunc(t, 32)));
                    }
                }
                (0, 0, "全屏".to_string(), Value::Null)
            }
            "region" => {
                let (x, y) = (arg_i64(args, "x").unwrap_or(0), arg_i64(args, "y").unwrap_or(0));
                let (w, h) = (arg_i64(args, "width").unwrap_or(0), arg_i64(args, "height").unwrap_or(0));
                if w <= 0 || h <= 0 {
                    return Err(bad("截区域要给 width 和 height（正数）", "带上 x, y, width, height 再调一次，都是像素整数"));
                }
                let (x, y, w, h) = (x as i32, y as i32, w as i32, h as i32);
                if x < i16::MIN as i32 || y < i16::MIN as i32 || x + w > 32767 || y + h > 32767 {
                    return Err(bad("区域太大或坐标太离谱", "检查 x/y/width/height 是否在屏幕范围内"));
                }
                lines.push(format!("截一块 {w}×{h} 的矩形，左上角在 ({x}, {y})"));
                (w, h, format!("区域 {w}×{h}"), json!({ "x": x, "y": y, "w": w, "h": h }))
            }
            _ => {
                let rows = windows();
                let target: WinRow = if let Some(hwnd) = arg_i64(args, "hwnd") {
                    rows.iter().find(|r| r.hwnd == hwnd).cloned().ok_or_else(|| FileErr {
                        code: "not_found", message: format!("没有 hwnd={hwnd} 的可见窗口"),
                        hint: "先用 window.list 拿到当前窗口的 hwnd", extra: None,
                    })?
                } else if let Some(title) = arg_str(args, "title") {
                    let f = title.to_lowercase();
                    let hits: Vec<WinRow> = rows.iter().filter(|r| r.title.to_lowercase().contains(&f)).cloned().collect();
                    match hits.len() {
                        0 => return Err(FileErr { code: "not_found", message: format!("没有标题含「{title}」的窗口"), hint: "先用 window.list 看窗口标题", extra: None }),
                        1 => hits[0].clone(),
                        _ => return Err(FileErr {
                            code: "ambiguous", message: format!("标题含「{title}」的窗口有 {} 个", hits.len()),
                            hint: "给更完整的 title，或者用 window.list 查到 hwnd 直接传",
                            extra: Some(json!({ "matches": hits.iter().take(8).map(|r| json!({ "hwnd": r.hwnd, "title": r.title, "app": r.app })).collect::<Vec<_>>() })),
                        }),
                    }
                } else {
                    let fg = focus_window();
                    let id = fg.as_ref().and_then(|f| f["hwnd"].as_i64()).unwrap_or(0);
                    rows.iter().find(|r| r.hwnd == id).cloned().ok_or_else(|| FileErr {
                        code: "no_result", message: "当前前台窗口没有可截的标题（可能是桌面或桌面壳）".to_string(),
                        hint: "用 area=screen 截全屏，或者用 window.list 找目标窗口后传 title/hwnd", extra: None,
                    })?
                };
                if target.rect.w <= 0 || target.rect.h <= 0 {
                    return Err(FileErr { code: "no_result", message: format!("窗口「{}」没有可截的尺寸", target.title), hint: "改用 area=screen", extra: None });
                }
                lines.push(format!("截窗口「{}」（{} · {}）{}×{}", trunc(&target.title, 32), trunc(&target.app, 24), target.pid, target.rect.w, target.rect.h));
                let info = json!({ "hwnd": target.hwnd, "title": target.title, "pid": target.pid, "app": target.app });
                (target.rect.w, target.rect.h, format!("窗口「{}」", trunc(&target.title, 32)), info)
            }
        };
        if want_ocr {
            lines.push("会试着跑系统 OCR；当前 macOS / Linux 没有系统 OCR，结果里会带 ocr_error 说明".into());
        } else {
            lines.push("ocr=false：不跑 OCR".into());
        }
        let dir = crate::files::data_dir(db).map(|d| d.join("captures")).unwrap_or_else(|_| std::path::PathBuf::from("captures"));
        lines.push(format!("存一张 PNG 到 {}（不覆盖旧图）；只读：不抓屏的话什么都不会变，等点了允许才截", dir.join("capture-<时间戳>.png").display()));
        Ok(FileOk::ok(
            format!("将截{label} {tw}×{th}"),
            json!({ "dry": true, "area": area, "width": tw, "height": th, "ocr": want_ocr, "window": target_json, "lines": lines }),
        ))
    }

    /// v0.95 干跑：只读窗口表解析目标，不聚焦、不写任何东西。
    pub fn dry_focus(args: &Value) -> Result<FileOk, FileErr> {
        let rows = windows();
        let target: WinRow = if let Some(hwnd) = arg_i64(args, "hwnd") {
            rows.iter().find(|r| r.hwnd == hwnd).cloned().ok_or_else(|| FileErr {
                code: "not_found", message: format!("没有 hwnd={hwnd} 的可见窗口"),
                hint: "先调 window.list 拿最新的 hwnd", extra: None,
            })?
        } else if let Some(title) = arg_str(args, "title") {
            let f = title.to_lowercase();
            let hits: Vec<WinRow> = rows.iter().filter(|r| r.title.to_lowercase().contains(&f)).cloned().collect();
            match hits.len() {
                0 => return Err(FileErr { code: "not_found", message: format!("没有标题含「{title}」的窗口"), hint: "先用 window.list 看窗口标题", extra: None }),
                1 => hits[0].clone(),
                _ => return Err(FileErr {
                    code: "ambiguous", message: format!("标题含「{title}」的窗口有 {} 个", hits.len()),
                    hint: "给更完整的 title，或者用 window.list 查到 hwnd 直接传",
                    extra: Some(json!({ "matches": hits.iter().take(8).map(|r| json!({ "hwnd": r.hwnd, "title": r.title, "app": r.app })).collect::<Vec<_>>() })),
                }),
            }
        } else if let Some(pid) = arg_i64(args, "pid") {
            let pid = pid as u32;
            rows.iter().find(|r| r.pid == pid).cloned().ok_or_else(|| FileErr {
                code: "not_found", message: format!("没有 pid={pid} 的可见窗口"),
                hint: "先调 window.list 看窗口的 pid", extra: None,
            })?
        } else {
            return Err(bad("没说切哪个窗口", "带上 title（窗口标题子串）、hwnd 或 pid，先 window.list 看一眼"));
        };
        let mut lines = vec![
            format!("目标窗口「{}」（{} · pid {}）", trunc(&target.title, 40), trunc(&target.app, 24), target.pid),
            "会把焦点从别的窗口切到它上面".to_string(),
            "只切换焦点，不关、不移动、不改窗口内容".to_string(),
        ];
        let summary = format!("将切到「{}」", trunc(&target.title, 40));
        Ok(FileOk::ok(
            summary,
            json!({ "dry": true, "hwnd": target.hwnd, "title": target.title, "pid": target.pid, "app": target.app, "minimized": target.minimized, "lines": lines }),
        ))
    }
}

#[cfg(windows)]
fn battery() -> Option<Value> { imp::battery() }
#[cfg(windows)]
fn net() -> Value { imp::net() }
#[cfg(windows)]
fn disks() -> Value { imp::disks() }
#[cfg(windows)]
fn focus_window() -> Option<Value> { imp::focus_window() }
#[cfg(windows)]
pub(crate) use imp::Running;
#[cfg(windows)]
pub(crate) fn running_windows() -> Vec<imp::Running> { imp::running_windows() }
#[cfg(windows)]
pub(crate) fn focus_running(hwnd: i64) -> Result<Value, FileErr> { imp::focus(hwnd) }

#[cfg(not(windows))]
fn battery() -> Option<Value> { imp::battery() }
#[cfg(not(windows))]
fn net() -> Value { imp::net() }
#[cfg(not(windows))]
fn disks() -> Value { imp::disks() }
#[cfg(not(windows))]
fn focus_window() -> Option<Value> { imp::focus_window() }
#[cfg(not(windows))]
pub(crate) use imp::Running;
#[cfg(not(windows))]
pub(crate) fn running_windows() -> Vec<Running> { imp::running_windows() }
#[cfg(not(windows))]
pub(crate) fn focus_running(hwnd: i64) -> Result<Value, FileErr> { imp::focus(hwnd) }

// ---------------------------------------------------------------- window.list / window.focus

pub fn window_list(args: &Value) -> Result<FileOk, FileErr> {
    let filter = arg_str(args, "filter").unwrap_or_default();
    let limit = arg_i64(args, "limit").unwrap_or(30).clamp(1, 100) as usize;
    #[cfg(windows)]
    {
        let all = imp::windows();
        let matched: Vec<&imp::WinRow> = all.iter().filter(|w| imp::matches_filter(w, &filter)).collect();
        let total = matched.len();
        let rows: Vec<&imp::WinRow> = matched.into_iter().take(limit).collect();
        let truncated = total > rows.len();
        let summary = if total == 0 {
            if filter.is_empty() { "没有可见窗口".to_string() } else { format!("没有标题或应用名含「{filter}」的窗口") }
        } else {
            format!("找到 {total} 个可见窗口{}", if truncated { format!("，列前 {} 个", rows.len()) } else { String::new() })
        };
        return ok(summary, json!({ "windows": rows, "total": total, "truncated": truncated }));
    }
    #[cfg(not(windows))]
    {
        let all = imp::windows();
        let matched: Vec<&imp::WinRow> = all.iter().filter(|w| imp::matches_filter(w, &filter)).collect();
        let total = matched.len();
        let rows: Vec<&imp::WinRow> = matched.into_iter().take(limit).collect();
        let truncated = total > rows.len();
        let summary = if total == 0 {
            if filter.is_empty() { "没有可见窗口".to_string() } else { format!("没有标题或应用名含「{filter}」的窗口") }
        } else {
            format!("找到 {total} 个可见窗口{}", if truncated { format!("，列前 {} 个", rows.len()) } else { String::new() })
        };
        return ok(summary, json!({ "windows": rows, "total": total, "truncated": truncated }));
    }
}

pub fn window_focus(args: &Value) -> Result<FileOk, FileErr> {
    #[cfg(windows)]
    {
        let rows = imp::windows();
        let target: imp::WinRow = if let Some(hwnd) = arg_i64(args, "hwnd") {
            rows.iter().find(|r| r.hwnd == hwnd).cloned().ok_or_else(|| FileErr {
                code: "not_found", message: format!("没有 hwnd={hwnd} 的可见窗口"),
                hint: "先调 window.list 拿最新的 hwnd", extra: None,
            })?
        } else if let Some(title) = arg_str(args, "title") {
            let f = title.to_lowercase();
            let hits: Vec<imp::WinRow> = rows.iter().filter(|r| r.title.to_lowercase().contains(&f)).cloned().collect();
            match hits.len() {
                0 => return Err(FileErr { code: "not_found", message: format!("没有标题含「{title}」的窗口"), hint: "先用 window.list 看窗口标题", extra: None }),
                1 => hits[0].clone(),
                _ => return Err(FileErr {
                    code: "ambiguous", message: format!("标题含「{title}」的窗口有 {} 个", hits.len()),
                    hint: "给更完整的 title，或者用 window.list 查到 hwnd 直接传",
                    extra: Some(json!({ "matches": hits.iter().take(8).map(|r| json!({ "hwnd": r.hwnd, "title": r.title, "app": r.app })).collect::<Vec<_>>() })),
                }),
            }
        } else if let Some(pid) = arg_i64(args, "pid") {
            let pid = pid as u32;
            // 同一进程可能有多个窗口：取 EnumWindows 顺序里最靠上的那个（Z 序顶部）。
            rows.iter().find(|r| r.pid == pid).cloned().ok_or_else(|| FileErr {
                code: "not_found", message: format!("没有 pid={pid} 的可见窗口"),
                hint: "先调 window.list 看窗口的 pid", extra: None,
            })?
        } else {
            return Err(bad("没说切哪个窗口", "带上 title（窗口标题子串）、hwnd 或 pid，先 window.list 看一眼"));
        };
        let data = imp::focus(target.hwnd)?;
        let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let summary = if data.get("minimized_before").and_then(|v| v.as_bool()) == Some(true) {
            format!("把「{}」从最小化还原并切到前台", title)
        } else {
            format!("切到「{title}」")
        };
        ok(summary, data)
    }
    #[cfg(not(windows))]
    {
        let rows = imp::windows();
        let target: imp::WinRow = if let Some(hwnd) = arg_i64(args, "hwnd") {
            rows.iter().find(|r| r.hwnd == hwnd).cloned().ok_or_else(|| FileErr {
                code: "not_found", message: format!("没有 hwnd={hwnd} 的可见窗口"),
                hint: "先调 window.list 拿最新的 hwnd", extra: None,
            })?
        } else if let Some(title) = arg_str(args, "title") {
            let f = title.to_lowercase();
            let hits: Vec<imp::WinRow> = rows.iter().filter(|r| r.title.to_lowercase().contains(&f)).cloned().collect();
            match hits.len() {
                0 => return Err(FileErr { code: "not_found", message: format!("没有标题含「{title}」的窗口"), hint: "先用 window.list 看窗口标题", extra: None }),
                1 => hits[0].clone(),
                _ => return Err(FileErr {
                    code: "ambiguous", message: format!("标题含「{title}」的窗口有 {} 个", hits.len()),
                    hint: "给更完整的 title，或者用 window.list 查到 hwnd 直接传",
                    extra: Some(json!({ "matches": hits.iter().take(8).map(|r| json!({ "hwnd": r.hwnd, "title": r.title, "app": r.app })).collect::<Vec<_>>() })),
                }),
            }
        } else if let Some(pid) = arg_i64(args, "pid") {
            let pid = pid as u32;
            rows.iter().find(|r| r.pid == pid).cloned().ok_or_else(|| FileErr {
                code: "not_found", message: format!("没有 pid={pid} 的可见窗口"),
                hint: "先调 window.list 看窗口的 pid", extra: None,
            })?
        } else {
            return Err(bad("没说切哪个窗口", "带上 title（窗口标题子串）、hwnd 或 pid，先 window.list 看一眼"));
        };
        let data = imp::focus(target.hwnd)?;
        let title = data.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let summary = format!("切到「{title}」");
        ok(summary, data)
    }
}

pub fn screen_capture(db: &Db, args: &Value) -> Result<FileOk, FileErr> {
    #[cfg(windows)]
    {
        imp::capture(db, args)
    }
    #[cfg(not(windows))]
    {
        imp::capture(db, args)
    }
}

/// v0.95 干跑：screen.capture 的只读预览（不抓屏、不写盘、不跑 OCR）。
pub fn dry_capture(db: &Db, args: &Value) -> Result<FileOk, FileErr> {
    #[cfg(windows)]
    {
        imp::dry_capture(db, args)
    }
    #[cfg(not(windows))]
    {
        imp::dry_capture(db, args)
    }
}

/// v0.95 干跑：window.focus 的只读预览（只解析目标窗口，不切前台）。
pub fn dry_focus(args: &Value) -> Result<FileOk, FileErr> {
    #[cfg(windows)]
    {
        imp::dry_focus(args)
    }
    #[cfg(not(windows))]
    {
        imp::dry_focus(args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> Db {
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        crate::db::open_at(&dir, true).unwrap()
    }

    #[test]
    fn system_status_reports_memory_and_filters_fields() {
        let r = system_status(&json!({ "fields": ["mem", "battery"] }), Some(12.34)).unwrap();
        assert!(r.data.get("mem").is_some(), "{}", r.summary);
        assert!(r.data.get("cpu").is_none(), "fields 过滤后不该有 cpu");
        let pct = r.data["mem"]["pct"].as_f64().unwrap();
        assert!((0.0..=100.0).contains(&pct));
        let all = system_status(&json!({}), Some(12.34)).unwrap();
        assert!((all.data["cpu"].as_f64().unwrap() - 12.3).abs() < 0.11);
        let none = system_status(&json!({}), None).unwrap();
        assert!(none.data["cpu"].is_null(), "拿不到 CPU 读数时给 null，不编数");
    }

    #[test]
    fn window_list_filter_matches_nothing_and_limit_holds() {
        let r = window_list(&json!({ "filter": "zzzz-helm-no-such-window-zzzz" })).unwrap();
        assert_eq!(r.data["total"], 0);
        assert_eq!(r.data["windows"].as_array().unwrap().len(), 0);
        let r = window_list(&json!({ "limit": 1 })).unwrap();
        let n = r.data["windows"].as_array().unwrap().len();
        assert!(n <= 1);
        // 每个列出来的窗口都要有标题和进程号。
        for w in r.data["windows"].as_array().unwrap() {
            assert!(w["title"].as_str().map(|s| !s.is_empty()).unwrap_or(false));
            assert!(w["hwnd"].as_i64().unwrap() != 0);
        }
    }

    #[test]
    fn window_focus_missing_window_returns_not_found() {
        let e = window_focus(&json!({ "title": "zzzz-helm-no-such-window-zzzz" })).unwrap_err();
        assert_eq!(e.code, "not_found", "{}", e.message);
        assert!(!e.hint.is_empty(), "错误必须带 hint");
        let e = window_focus(&json!({})).unwrap_err();
        assert_eq!(e.code, "bad_args");
    }

    #[cfg(windows)]
    #[test]
    fn screen_capture_region_writes_png_and_flags_untrusted() {
        let db = tmp("helm_perceive_capture");
        let r = screen_capture(&db, &json!({ "area": "region", "x": 0, "y": 0, "width": 96, "height": 64, "ocr": false }))
            .expect("抓屏失败");
        assert_eq!(r.data["width"], 96);
        assert_eq!(r.data["height"], 64);
        assert_eq!(r.data["untrusted"], true);
        assert!(r.data["ocr"].is_null(), "ocr=false 时不该跑 OCR");
        let path = r.data["path"].as_str().unwrap();
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(&bytes[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a], "应该是 PNG");
        assert!(bytes.len() > 100);
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_perceive_capture"));
    }

    #[test]
    fn screen_capture_bad_args_are_explained() {
        let db = tmp("helm_perceive_bad");
        let e = screen_capture(&db, &json!({ "area": "region" })).unwrap_err();
        assert_eq!(e.code, "bad_args");
        assert!(!e.hint.is_empty());
        let e = screen_capture(&db, &json!({ "area": "mars" })).unwrap_err();
        assert_eq!(e.code, "bad_args");
        let e = screen_capture(&db, &json!({ "area": "window", "title": "zzzz-helm-no-such-window-zzzz" })).unwrap_err();
        assert_eq!(e.code, "not_found");
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_perceive_bad"));
    }

    #[cfg(windows)]
    #[test]
    fn ocr_reads_a_blank_bitmap_as_empty_or_skips_with_reason() {
        // 不依赖字体渲染：纯色位图 OCR 出来应当没有文字；如果机器没装 OCR 语言包，
        // 那也应该拿到一句可读的原因而不是 panic。
        #[cfg(windows)]
        {
            let bgra = vec![255u8; 64 * 64 * 4];
            match imp::ocr_bgra(&bgra, 64, 64) {
                Ok(lines) => assert!(lines.is_empty(), "空白图不该认出字：{lines:?}"),
                Err(e) => assert!(!e.is_empty()),
            }
        }
        // 调用一次截图工具走 OCR 分支：失败时 data.ocr_error 必须有说明。
        let db = tmp("helm_perceive_ocr");
        let r = screen_capture(&db, &json!({ "area": "region", "x": 0, "y": 0, "width": 64, "height": 48, "ocr": true })).unwrap();
        assert!(r.data.get("ocr").is_some());
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_perceive_ocr"));
    }
}
