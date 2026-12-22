//! v0.82 全屏启动壳：记住上次所在的显示器与窗口矩形，启动时回到那块屏。
//!
//! ARCHITECTURE §3.2：默认全屏、Esc/F11 退出全屏变成可拖动窗口、退出全屏后记住窗口
//! 位置尺寸、多显示器下记录 monitor.name / 工作区坐标、启动时恢复到上次屏幕、
//! 全屏时去掉圆角。
//!
//! 为什么位置要后端记、不交给 tao：tao 只会在同一次进程内退出全屏时把窗口
//! SetWindowPlacement 回进入前的矩形；进程重启后没人记得上次在哪块屏。所以这里
//! 把「最后一块正常窗口矩形 + 它所在的显示器名/工作区」落到 settings 表
//! （key = window.last）：app_ready 切全屏前先摆过去，再 set_fullscreen，这样
//! Borderless(None) 取到的 current_monitor 就是那块屏。
//!
//! 全屏/最小化时的 Moved/Resized 坐标是整屏矩形（或 -32000），不能覆盖 normal；
//! 只在「非全屏 && 非最小化」时采样，并对连发的移动事件做 300ms 节流。

use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

use crate::db::{self, Db};

/// settings 表里的 key。
pub const KEY: &str = "window.last";
/// 正常窗口态采样节流：一次拖动会连发几十条 Moved/Resized，不必每条都写库。
pub const SAVE_EVERY_MS: u64 = 300;
/// 全屏边沿（进入 / 退出 / 启动摆位）后的静默期：tao 的 SetWindowPlacement 是异步的，
/// 这段时间里的 Moved/Resized 不算正常窗口态。
pub const SETTLE_MS: u64 = 250;

/// 记住的窗口矩形（物理像素）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

/// 落库的窗口记忆。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct LastWindow {
    /// 显示器设备名，Windows 上形如 \\.\DISPLAY1；None = 当时没读到。
    #[serde(default)]
    pub monitor: Option<String>,
    /// 该显示器的工作区（物理像素，去掉任务栏）——显示器改名/换口时按坐标兜底。
    #[serde(default)]
    pub work: Option<Rect>,
    /// 该显示器的完整边界（物理像素）。
    #[serde(default)]
    pub bounds: Option<Rect>,
    /// 最近一次「正常窗口态」的矩形（物理像素）。
    #[serde(default)]
    pub normal: Option<Rect>,
    /// 上次观察到的全屏状态。
    #[serde(default)]
    pub fullscreen: bool,
    #[serde(default)]
    pub updated_at: i64,
}

/// 上一次写库的时刻（节流用）。
static LAST_SAVE: Mutex<Option<Instant>> = Mutex::new(None);
/// 静默期截止（全屏边沿与退出全屏后的摆位）。
static IGNORE_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);
/// 上一次观察到的全屏状态：只在边沿上动圆角 / 落标记。
static LAST_FS: Mutex<Option<bool>> = Mutex::new(None);

/// 诊断开关：设了环境变量 HELM_WIN_TRACE 时才往 stderr 打窗口采样的每一步（排查「补采没落库」用）。
fn trace(msg: &str) {
    if std::env::var_os("HELM_WIN_TRACE").is_some() {
        eprintln!("[win] {msg}");
    }
}

fn should_throttle(now: Instant, last: Option<Instant>) -> bool {
    matches!(last, Some(t) if now.duration_since(t) < Duration::from_millis(SAVE_EVERY_MS))
}

fn in_ignore_window(now: Instant, until: Option<Instant>) -> bool {
    matches!(until, Some(t) if now < t)
}

/// 两个矩形是否有重叠（按面积 > 0 算）。
fn overlaps(a: Rect, b: Rect) -> bool {
    let ax2 = a.x + a.w as i32;
    let ay2 = a.y + a.h as i32;
    let bx2 = b.x + b.w as i32;
    let by2 = b.y + b.h as i32;
    a.x < bx2 && b.x < ax2 && a.y < by2 && b.y < ay2
}

/// 把窗口夹回显示器工作区里，保证它至少还看得见、抓得回来。
/// 宽度/高度不超过工作区；左右至少留 80px 可见，顶部不低于工作区顶边、底部至少留 48px。
pub fn clamp_to_work(r: Rect, work: Rect) -> Rect {
    if work.w == 0 || work.h == 0 {
        return r;
    }
    let w = r.w.min(work.w).max(1);
    let h = r.h.min(work.h).max(1);
    let min_x = work.x + 80 - w as i32;
    let max_x = work.x + work.w as i32 - 80;
    // 窗口已经和整块工作区一样宽/高：贴齐，不再允许左右/上下偏移（否则会一边露出 80px 空白）。
    let x = if w == work.w || min_x > max_x { work.x } else { r.x.clamp(min_x, max_x) };
    let min_y = work.y;
    let max_y = work.y + work.h as i32 - 48;
    let y = if h == work.h || min_y > max_y { work.y } else { r.y.clamp(min_y, max_y) };
    Rect { x, y, w, h }
}

/// 启动前要摆的矩形：
/// - 记过 normal → 夹进目标工作区后原样摆回（窗口态位置尺寸被记住）；
/// - 只记过显示器、没记过 normal → 用当前默认窗口尺寸，居中放到目标屏。
pub fn startup_rect(last: &LastWindow, work: Rect, fallback: Rect) -> Rect {
    if let Some(n) = last.normal {
        return clamp_to_work(n, work);
    }
    let r = clamp_to_work(fallback, work);
    if work.w == 0 || work.h == 0 {
        return r;
    }
    Rect {
        x: work.x + (work.w as i32 - r.w as i32) / 2,
        y: work.y + (work.h as i32 - r.h as i32) / 2,
        w: r.w,
        h: r.h,
    }
}

/// 上次记录是否就是这块显示器（名字一致，或工作区坐标一致/有重叠）。
/// 不是的话说明上次那块屏不在了：启动时回主屏并按记住的窗口大小居中，而不是硬塞到主屏角落。
pub fn monitor_matches(last: &LastWindow, name: &Option<String>, work: Rect) -> bool {
    if let (Some(a), Some(b)) = (last.monitor.as_deref(), name.as_deref()) {
        if a == b {
            return true;
        }
    }
    match last.work {
        Some(w) => w == work || overlaps(w, work),
        None => false,
    }
}

/// 把矩形在工作区里居中（尺寸已由 clamp_to_work 夹过）。
pub fn centered_within(r: Rect, work: Rect) -> Rect {
    if work.w == 0 || work.h == 0 {
        return r;
    }
    Rect {
        x: work.x + (work.w as i32 - r.w as i32) / 2,
        y: work.y + (work.h as i32 - r.h as i32) / 2,
        w: r.w,
        h: r.h,
    }
}

/// 挑启动时该去的显示器：上次的名字命中 → 工作区坐标命中 → 工作区有重叠 → 主屏。
/// 纯函数：monitors = [(name, work_area)]；返回 (下标, 工作区)。
pub fn pick_monitor<'a>(
    monitors: &'a [(Option<String>, Rect)],
    last: &LastWindow,
    primary: Option<usize>,
) -> Option<(usize, Rect)> {
    if monitors.is_empty() {
        return None;
    }
    if let Some(name) = last.monitor.as_deref() {
        if let Some((i, (_, w))) = monitors.iter().enumerate().find(|(_, (n, _))| n.as_deref() == Some(name)) {
            return Some((i, *w));
        }
    }
    if let Some(work) = last.work {
        if let Some((i, (_, w))) = monitors.iter().enumerate().find(|(_, (_, w))| *w == work) {
            return Some((i, *w));
        }
        if let Some((i, (_, w))) = monitors.iter().enumerate().find(|(_, (_, w))| overlaps(*w, work)) {
            return Some((i, *w));
        }
    }
    let idx = primary.unwrap_or(0).min(monitors.len() - 1);
    Some((idx, monitors[idx].1))
}

fn parts(x: i32, y: i32, w: u32, h: u32) -> Rect {
    Rect { x, y, w, h }
}

fn work_of(m: &tauri::Monitor) -> Rect {
    let wa = m.work_area();
    parts(wa.position.x, wa.position.y, wa.size.width, wa.size.height)
}

fn bounds_of(m: &tauri::Monitor) -> Rect {
    parts(m.position().x, m.position().y, m.size().width, m.size().height)
}

fn monitor_table(win: &WebviewWindow) -> (Vec<(Option<String>, Rect)>, Option<usize>) {
    let mut list = Vec::new();
    let mut primary = None;
    let prim_name = win.primary_monitor().ok().flatten().and_then(|m| m.name().cloned());
    if let Ok(ms) = win.available_monitors() {
        for m in ms {
            let name = m.name().cloned();
            if primary.is_none() && name.is_some() && name == prim_name {
                primary = Some(list.len());
            }
            list.push((name, work_of(&m)));
        }
    }
    (list, primary)
}

/// 当前窗口所在的显示器：(名字, 完整边界, 工作区)。
fn current_screen(win: &WebviewWindow) -> Option<(Option<String>, Rect, Rect)> {
    let m = win.current_monitor().ok().flatten()?;
    Some((m.name().cloned(), bounds_of(&m), work_of(&m)))
}

pub fn load(db: &Db) -> Option<LastWindow> {
    let raw = db::setting_get(db, KEY).ok().flatten()?;
    serde_json::from_str::<LastWindow>(&raw).ok()
}

fn store(db: &Db, w: &LastWindow) -> Result<(), String> {
    let raw = serde_json::to_string(w).map_err(|e| e.to_string())?;
    db::setting_set(db, KEY, &raw)
}

/// 全屏边沿：短暂忽略随之而来的 Moved/Resized 采样。
pub fn note_fullscreen(fullscreen: bool) {
    if let Ok(mut g) = IGNORE_UNTIL.lock() {
        *g = Some(Instant::now() + Duration::from_millis(SETTLE_MS));
    }
    let _ = fullscreen;
}

/// 启动时：有记忆就把窗口摆到上次那块屏（工作区里的 normal 矩形）；没记忆就不动，
/// 交给 OS 默认位置与首帧全屏。调用方随后再 show + set_fullscreen。
pub fn restore_before_fullscreen(db: &Db, win: &WebviewWindow) {
    let Some(last) = load(db) else { return };
    let (table, primary) = monitor_table(win);
    let Some((idx, work)) = pick_monitor(&table, &last, primary) else { return };
    let cur = match (win.outer_position(), win.outer_size()) {
        (Ok(p), Ok(s)) if s.width > 0 && s.height > 0 => parts(p.x, p.y, s.width, s.height),
        _ => parts(work.x, work.y, work.w, work.h),
    };
    // 上次那块屏还在：原样（夹进工作区）摆回；上次那块屏不在了：回主屏，按记住的窗口尺寸居中。
    let matched = monitor_matches(&last, &table[idx].0, work);
    let r = if matched {
        startup_rect(&last, work, cur)
    } else {
        let want = last.normal.unwrap_or(cur);
        centered_within(clamp_to_work(want, work), work)
    };
    // 上次那块屏不在了：把「重新安置到这块屏后的矩形」写成新的 normal，
    // 否则退出全屏时又会按旧记录（在已经拔掉的屏上的坐标）摆回去。
    if !matched {
        let mut rec = last.clone();
        rec.normal = Some(r);
        rec.monitor = table[idx].0.clone();
        rec.work = Some(work);
        let _ = store(db, &rec);
    }
    // Win32 SetWindowPos 直接给外框矩形：绕开 tao 未装饰窗口 set_inner_size 的固定偏移
    // （实测会把记住的 2835×1645 变成 2859×1659，再被补采写成新 normal，记忆越滚越大）。
    win_set_rect(win, r);
}

/// 全屏边沿（不管是不是从事件里观察到的）：切圆角、记标记、进入静默期。
/// observe 与 window_set_fullscreen 共用它，避免两边各写一套状态。
pub fn apply_fullscreen(win: &WebviewWindow, db: &Db, fs: bool) {
    if let Ok(mut g) = LAST_FS.lock() {
        *g = Some(fs);
    }
    set_square_corners(win, fs);
    note_fullscreen(fs);
    mark_fullscreen(db, win, fs);
    if !fs {
        // 退出全屏后 tao 会把窗口 SetWindowPlacement 回进入前的矩形，但那一波 Resized
        // 落在静默期里、静默期过后不会再来事件。等静默期过了补采一次：
        // 把「退出全屏后真正回到的窗口位置尺寸」记成 normal（下次启动 / 再退全屏都回到这里）。
        let _ = db;
        let app = win.app_handle().clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(SETTLE_MS + 70));
            snap_back_normal(&app);
        });
    }
}

/// 退出全屏静默期过后：把窗口摆回记住的 normal 外框矩形并记成 normal。
/// 为什么不能只 sample：tao 的 SetWindowPlacement 在未装饰窗口上还原出的尺寸会带一层偏移
/// （2835×1645 → 2859×1659），若直接采成新 normal，记忆会一次比一次大、也和用户摆的不一致。
fn snap_back_normal(app: &tauri::AppHandle) {
    use tauri::Manager;
    let Some(win) = app.get_webview_window("main") else { return };
    let st = app.state::<crate::AppState>();
    let db: &Db = &st.db;
    if win.is_fullscreen().unwrap_or(false) || win.is_minimized().unwrap_or(false) {
        return;
    }
    let Some(last) = load(db) else { return };
    let cur = match (win.outer_position(), win.outer_size()) {
        (Ok(p), Ok(s)) if s.width > 0 && s.height > 0 => parts(p.x, p.y, s.width, s.height),
        _ => return,
    };
    // 目标矩形按「记住的屏还在不在」决定：在 → 原样（夹进工作区）；不在 → 回当前屏居中。
    let target = match current_screen(&win) {
        Some((name, _bounds, work)) => {
            if monitor_matches(&last, &name, work) {
                startup_rect(&last, work, cur)
            } else {
                let want = last.normal.unwrap_or(cur);
                centered_within(clamp_to_work(want, work), work)
            }
        }
        None => last.normal.unwrap_or(cur),
    };
    if target != cur {
        trace(&format!("snap_back: 摆回 {:?}（当前 {:?}）", target, cur));
        win_set_rect(&win, target);
    }
    sample_app(app);
}

/// 直接按外框（物理像素）摆窗口：SET 位置 + 尺寸一次完成，不经过 tao 的内尺寸换算。
#[cfg(windows)]
fn win_set_rect(win: &WebviewWindow, r: Rect) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
    if let Ok(h) = win.hwnd() {
        let raw = h.0 as isize;
        unsafe {
            let _ = SetWindowPos(HWND(raw), None, r.x, r.y, r.w as i32, r.h as i32, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        if let Ok(mut g) = IGNORE_UNTIL.lock() {
            *g = Some(Instant::now() + Duration::from_millis(SETTLE_MS));
        }
    }
}

#[cfg(not(windows))]
fn win_set_rect(win: &WebviewWindow, r: Rect) {
    // macOS / Linux 没有 Win32 的 SetWindowPos：用 tao 的物理像素定位与尺寸接口，
    // 先定尺寸再摆位置（部分窗口管理器会按尺寸修正位置）。
    let _ = win.set_size(PhysicalSize::new(r.w, r.h));
    let _ = win.set_position(PhysicalPosition::new(r.x, r.y));
    if let Ok(mut g) = IGNORE_UNTIL.lock() {
        *g = Some(Instant::now() + Duration::from_millis(SETTLE_MS));
    }
}

/// 窗口移动 / 改尺寸时由 lib.rs 的事件处理调用（只在正常窗口态落库）；
/// 同时观察全屏边沿：切圆角、记 fullscreen 标记。返回 Some(fs) 表示全屏状态刚翻转。
pub fn observe(win: &WebviewWindow, db: &Db) -> Option<bool> {
    let fs = win.is_fullscreen().unwrap_or(false);
    let changed = {
        let Ok(mut g) = LAST_FS.lock() else { return None };
        let c = *g != Some(fs);
        *g = Some(fs);
        c
    };
    if changed {
        apply_fullscreen(win, db, fs);
    }
    if !changed {
        sample(win, db);
    }
    if changed { Some(fs) } else { None }
}

/// 全屏边沿：记下当前所在显示器（名字 / 边界 / 工作区）与 fullscreen 标记，不动 normal。
/// 进入全屏时 current_monitor 就是即将全屏的那块屏；退出全屏后是窗口恢复到的那块屏。
fn mark_fullscreen(db: &Db, win: &WebviewWindow, fs: bool) {
    let Some((name, bounds, work)) = current_screen(win) else { return };
    let mut rec = load(db).unwrap_or_default();
    rec.monitor = name;
    rec.bounds = Some(bounds);
    rec.work = Some(work);
    rec.fullscreen = fs;
    rec.updated_at = db::now_ms();
    let _ = store(db, &rec);
}

/// 正常窗口态采样：把窗口的物理矩形、所在显示器名与工作区写进 window.last。
pub fn sample(win: &WebviewWindow, db: &Db) {
    let now = Instant::now();
    {
        let Ok(ig) = IGNORE_UNTIL.lock() else { return };
        if in_ignore_window(now, *ig) {
            trace("sample: 静默期内，跳过");
            return;
        }
    }
    let fs = win.is_fullscreen().unwrap_or(false);
    let min = win.is_minimized().unwrap_or(false);
    if fs || min {
        trace(&format!("sample: 全屏={fs} 最小化={min}，跳过"));
        return;
    }
    let wait_more = {
        let Ok(mut last) = LAST_SAVE.lock() else { return };
        match *last {
            Some(t) if should_throttle(now, Some(t)) => {
                // 拖拽/缩放会连发事件，最后一条常落在节流窗里：约到窗口结束再补采一次，
                // 否则「拖到一半松手」的最终位置会被丢掉。
                let elapsed = now.duration_since(t).as_millis() as u64;
                Some(SAVE_EVERY_MS.saturating_sub(elapsed).max(1) + 25)
            }
            _ => {
                *last = Some(now);
                None
            }
        }
    };
    if let Some(ms) = wait_more {
        let _ = db;
        let app = win.app_handle().clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            sample_app(&app);
        });
        return;
    }
    let (Ok(pos), Ok(size)) = (win.outer_position(), win.outer_size()) else { trace("sample: 读不到位置/尺寸"); return };
    if size.width < 200 || size.height < 120 {
        trace(&format!("sample: 尺寸过小 {}×{}", size.width, size.height));
        return;
    }
    let Some((name, bounds, work)) = current_screen(win) else { trace("sample: 读不到所在显示器"); return };
    let normal = parts(pos.x, pos.y, size.width, size.height);
    trace(&format!("sample: 写入 normal={:?} monitor={:?}", normal, name));
    let mut rec = load(db).unwrap_or_default();
    if rec.normal == Some(normal) && rec.monitor == name && rec.work == Some(work) && rec.bounds == Some(bounds) && !rec.fullscreen {
        return;
    }
    rec.normal = Some(normal);
    rec.monitor = name;
    rec.work = Some(work);
    rec.bounds = Some(bounds);
    rec.fullscreen = false;
    rec.updated_at = db::now_ms();
    let _ = store(db, &rec);
}

/// 后台线程里的补采：从 AppHandle 取主窗与数据库再走一遍 sample。
fn sample_app(app: &tauri::AppHandle) {
    use tauri::Manager;
    let Some(win) = app.get_webview_window("main") else { return };
    let st = app.state::<crate::AppState>();
    sample(&win, &st.db);
}

/// 给 window_state：当前所在屏的名字 + 全部屏的信息（主屏标出来）。
pub fn monitor_info(win: &WebviewWindow) -> (Option<String>, Vec<crate::commands::MonitorInfo>) {
    let cur = win.current_monitor().ok().flatten().and_then(|m| m.name().cloned());
    let prim_name = win.primary_monitor().ok().flatten().and_then(|m| m.name().cloned());
    let mut out = Vec::new();
    if let Ok(ms) = win.available_monitors() {
        for m in ms {
            let name = m.name().cloned();
            let primary = name.is_some() && name == prim_name;
            out.push(crate::commands::MonitorInfo {
                name,
                primary,
                x: m.position().x,
                y: m.position().y,
                w: m.size().width as i32,
                h: m.size().height as i32,
                work: work_of(&m),
            });
        }
    }
    (cur, out)
}

/// 全屏时让主窗四角保持直角：Windows 11 的 DWM 圆角会把整屏窗口的四个角削掉、露出桌面。
/// DWMWA_WINDOW_CORNER_PREFERENCE=33 → DWMWCP_DONOTROUND=1；退出全屏后交还系统默认。
/// HWND 来自 tauri/tao（windows 0.62），DwmSetWindowAttribute 来自本项目直接依赖的
/// windows 0.57——两个版本的 HWND 是不同类型，所以只取裸指针再包成 0.57 的 HWND。
#[cfg(windows)]
pub fn set_square_corners(win: &WebviewWindow, on: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT, DWMWCP_DONOTROUND,
        DWM_WINDOW_CORNER_PREFERENCE,
    };
    if let Ok(h) = win.hwnd() {
        let raw = h.0 as isize;
        let pref = if on { DWMWCP_DONOTROUND } else { DWMWCP_DEFAULT };
        unsafe {
            let _ = DwmSetWindowAttribute(
                HWND(raw),
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &pref as *const DWM_WINDOW_CORNER_PREFERENCE as *const std::ffi::c_void,
                std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
            );
        }
    }
}

#[cfg(not(windows))]
pub fn set_square_corners(_win: &WebviewWindow, _on: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: i32, y: i32, w: u32, h: u32) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn pick_monitor_prefers_name_then_work_then_overlap_then_primary() {
        let ms = vec![
            (Some("A".to_string()), r(0, 0, 1920, 1040)),
            (Some("B".to_string()), r(1920, 0, 2560, 1400)),
        ];
        // 名字命中
        let last = LastWindow { monitor: Some("B".into()), work: Some(r(1920, 0, 2560, 1400)), ..Default::default() };
        assert_eq!(pick_monitor(&ms, &last, Some(0)).map(|x| x.0), Some(1));
        // 名字变了（重插/换口）按工作区坐标找回
        let last2 = LastWindow { monitor: Some("GONE".into()), work: Some(r(1920, 0, 2560, 1400)), ..Default::default() };
        assert_eq!(pick_monitor(&ms, &last2, Some(0)).map(|x| x.0), Some(1));
        // 工作区数值变了但仍有重叠：还去那块屏
        let last3 = LastWindow { monitor: Some("GONE".into()), work: Some(r(2000, 30, 2000, 900)), ..Default::default() };
        assert_eq!(pick_monitor(&ms, &last3, Some(0)).map(|x| x.0), Some(1));
        // 名字、工作区都找不到也不重叠：回主屏
        let last4 = LastWindow { monitor: Some("GONE".into()), work: Some(r(5000, 0, 1000, 800)), ..Default::default() };
        assert_eq!(pick_monitor(&ms, &last4, Some(0)).map(|x| x.0), Some(0));
        // 没有记录：主屏；主屏未知：第一块
        assert_eq!(pick_monitor(&ms, &LastWindow::default(), Some(0)).map(|x| x.0), Some(0));
        assert_eq!(pick_monitor(&ms, &LastWindow::default(), Some(1)).map(|x| x.0), Some(1));
        assert_eq!(pick_monitor(&ms, &LastWindow::default(), None).map(|x| x.0), Some(0));
        // 没有任何显示器 / 主屏下标越界不崩
        assert!(pick_monitor(&[], &last, Some(0)).is_none());
        assert_eq!(pick_monitor(&ms, &LastWindow::default(), Some(9)).map(|x| x.0), Some(1));
    }

    #[test]
    fn clamp_keeps_window_reachable_inside_work_area() {
        let work = r(0, 0, 1920, 1040);
        // 常规窗口不动
        assert_eq!(clamp_to_work(r(200, 100, 1200, 800), work), r(200, 100, 1200, 800));
        // 整块在屏外：夹回到至少露出 80×48
        let c = clamp_to_work(r(3000, 0, 1200, 800), work);
        assert_eq!(c.x, 1920 - 80);
        assert_eq!(c.y, 0);
        let d = clamp_to_work(r(-3000, 5000, 1200, 800), work);
        assert_eq!(d.x, 80 - 1200);
        assert_eq!(d.y, 1040 - 48);
        // 比工作区还大：缩到工作区大小并贴齐
        let c2 = clamp_to_work(r(0, 0, 4000, 3000), work);
        assert_eq!((c2.x, c2.y, c2.w, c2.h), (0, 0, 1920, 1040));
        // 负坐标副屏：夹回自己那块屏，不会跑到 (0,0)
        let left = r(-1920, 0, 1920, 1040);
        // 左边缘出界一点但仍够得着：不动
        let c3 = clamp_to_work(r(-2500, 30, 1200, 800), left);
        assert_eq!(c3.x, -2500);
        // 整块在左屏外面：夹回到只露 80px
        let c4 = clamp_to_work(r(-5000, 30, 1200, 800), left);
        assert_eq!(c4.x, -1920 + 80 - 1200);
        // 工作区未知：不动
        assert_eq!(clamp_to_work(r(1, 2, 3, 4), r(0, 0, 0, 0)), r(1, 2, 3, 4));
    }

    #[test]
    fn startup_rect_uses_normal_when_present_and_centers_fallback_when_not() {
        let work = r(100, 50, 1280, 720);
        // 没记过 normal：按当前默认窗口尺寸在目标屏居中
        let first = LastWindow::default();
        let c = startup_rect(&first, work, r(0, 0, 800, 600));
        assert_eq!(c, r(100 + 240, 50 + 60, 800, 600));
        // 记了 normal：原样在副屏工作区内摆回
        let last = LastWindow { normal: Some(r(2000, 80, 1400, 900)), monitor: Some("B".into()), ..Default::default() };
        let work2 = r(1920, 0, 2560, 1400);
        let c2 = startup_rect(&last, work2, r(0, 0, 100, 100));
        assert_eq!(c2, r(2000, 80, 1400, 900));
        // 记了 normal 但显示器变小了：夹进新工作区
        let small = r(1920, 0, 1000, 700);
        let c3 = startup_rect(&last, small, r(0, 0, 100, 100));
        assert_eq!(c3, r(1920, 0, 1000, 700));
    }

    #[test]
    fn monitor_matches_and_centered_fallback_for_missing_screen() {
        let a = Some("A".to_string());
        let b = Some("B".to_string());
        let wa = r(0, 0, 1920, 1040);
        let wb = r(1920, 0, 2560, 1400);
        let last = LastWindow { monitor: b.clone(), work: Some(wb), normal: Some(r(2000, 80, 1400, 900)), ..Default::default() };
        assert!(monitor_matches(&last, &b, wb), "名字一致");
        assert!(monitor_matches(&last, &a, wb), "名字变了但工作区坐标一致");
        assert!(!monitor_matches(&last, &a, wa), "另一块屏且工作区不同");
        // 记录里只有工作区（名字没读到）：按坐标/重叠判断
        let only_work = LastWindow { work: Some(r(1940, 10, 2400, 1300)), ..Default::default() };
        assert!(monitor_matches(&only_work, &b, wb), "工作区有重叠");
        assert!(!monitor_matches(&LastWindow::default(), &a, wa), "空记录不算命中");
        // 上次的屏不在了：回主屏，按记住的窗口大小居中（不贴角）
        let c = centered_within(clamp_to_work(r(2000, 80, 1400, 900), wa), wa);
        assert_eq!(c, r(260, 70, 1400, 900));
        // 窗口比主屏还大：先夹到工作区再居中 → 贴齐整块工作区
        let c2 = centered_within(clamp_to_work(r(2000, 80, 4000, 3000), wa), wa);
        assert_eq!(c2, r(0, 0, 1920, 1040));
        // 工作区未知：不动
        assert_eq!(centered_within(r(5, 6, 7, 8), r(0, 0, 0, 0)), r(5, 6, 7, 8));
    }

    #[test]
    fn throttle_and_ignore_windows() {
        let t = Instant::now();
        assert!(should_throttle(t + Duration::from_millis(100), Some(t)));
        assert!(!should_throttle(t + Duration::from_millis(300), Some(t)));
        assert!(!should_throttle(t + Duration::from_millis(100), None));
        assert!(in_ignore_window(t + Duration::from_millis(100), Some(t + Duration::from_millis(250))));
        assert!(!in_ignore_window(t + Duration::from_millis(250), Some(t + Duration::from_millis(250))));
    }

    #[test]
    fn record_round_trips_through_json_with_old_shape_defaults() {
        let rec = LastWindow {
            monitor: Some("\\\\.\\DISPLAY1".into()),
            work: Some(r(0, 0, 2194, 1323)),
            bounds: Some(r(0, 0, 2194, 1371)),
            normal: Some(r(120, 80, 1500, 950)),
            fullscreen: true,
            updated_at: 42,
        };
        let text = serde_json::to_string(&rec).unwrap();
        let back: LastWindow = serde_json::from_str(&text).unwrap();
        assert_eq!(back, rec);
        // 只写了部分字段（未来/旧版）也能读，缺的给默认
        let partial: LastWindow = serde_json::from_str("{\"monitor\":\"X\"}").unwrap();
        assert_eq!(partial.normal, None);
        assert_eq!(partial.monitor.as_deref(), Some("X"));
        assert!(!partial.fullscreen);
    }
}
