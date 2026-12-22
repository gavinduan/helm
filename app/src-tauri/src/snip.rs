//! 截图与桌面贴图（v0.42，PRODUCT P1「截图 / 贴图」）。
//!
//! 全屏框选：全局键 Ctrl+Shift+A（或命令面板 / 标题栏相机按钮 / 剪贴板页「截图」）
//! → 后端按主窗所在显示器抓一张冻结帧 → 主窗切全屏，前端 SnipOverlay 把这一帧铺成画面
//! → 拖动框选 → 复制到剪贴板 / 贴到桌面 / 保存到「图片\Helm截图」。
//!
//! 贴图：每张钉在桌面上的截图 = 一个独立的透明无边框置顶小窗（label sticker-<id>，
//! 前端 Sticker.vue），位置存 stickers 表（逻辑像素），重启由 restore_stickers 还原。
//! PNG 落在 <数据目录>\stickers\。关主窗 / 托盘退出时置 EXITING，让贴图窗的
//! Destroyed 回调别把要留给下次启动的记录删掉。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use rusqlite::params;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

use crate::db::{self, now_ms, Db};

// ---------------------------------------------------------------- 状态

/// 一次进行中的框选会话。整个屏幕的 BGRA 原始帧留着给 snip_finish 裁剪，
/// PNG data URL 惰性编码一次缓存下来（前端可能重试取帧）。
struct Session {
    origin_x: i32,
    origin_y: i32,
    /// 主窗（= 被截显示器）的缩放因子：物理像素 ÷ 它 = 贴图窗的逻辑坐标。
    scale: f64,
    width: u32,
    height: u32,
    bgra: Vec<u8>,
    data_url: Option<String>,
    prev_fullscreen: bool,
    prev_visible: bool,
    hidden_stickers: Vec<String>,
}

#[derive(Default)]
pub struct Snip {
    inner: Mutex<Option<Session>>,
}

#[derive(Serialize)]
pub struct SnipFrame {
    pub width: u32,
    pub height: u32,
    pub data_url: String,
}

#[derive(Serialize)]
pub struct SnipDone {
    pub action: String,
    pub message: String,
    pub path: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct StickerRow {
    pub id: i64,
    pub path: String,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub created_at: i64,
}

#[derive(Serialize)]
pub struct StickerView {
    pub id: i64,
    pub data_url: String,
}

static EXITING: AtomicBool = AtomicBool::new(false);

/// 应用要退出了（关主窗 / 托盘退出）：贴图窗被销毁时不要当成「用户关掉贴图」去删记录。
pub fn mark_exiting() {
    EXITING.store(true, Ordering::SeqCst);
}

pub fn is_exiting() -> bool {
    EXITING.load(Ordering::SeqCst)
}

// ---------------------------------------------------------------- 开始截图

/// 抓当前显示器并对准全屏覆盖层。已经在截图里就直接返回 Ok（幂等）。
pub fn start(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<Snip>();
    let mut guard = state.inner.lock().map_err(|_| "截图状态锁被污染".to_string())?;
    if guard.is_some() {
        return Ok(());
    }
    let main = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口不存在".to_string())?;
    let prev_visible = main.is_visible().unwrap_or(true);
    let prev_fullscreen = main.is_fullscreen().unwrap_or(false);
    let scale = main.scale_factor().unwrap_or(1.0).max(0.25);

    // 取主窗中心点所在的显示器：用户把 Helm 放哪块屏，就截哪块屏。
    #[cfg(windows)]
    let (ox, oy, fw, fh) = {
        let mut rect: Option<(i32, i32, i32, i32)> = None;
        if let (Ok(pos), Ok(sz)) = (main.outer_position(), main.inner_size()) {
            let cx = pos.x + (sz.width as i32) / 2;
            let cy = pos.y + (sz.height as i32) / 2;
            rect = win::monitor_rect_at(cx, cy);
        }
        if rect.is_none() {
            rect = win::monitor_rect_at(0, 0);
        }
        rect.ok_or_else(|| "找不到可截取的显示器".to_string())?
    };
    // Unix：不区分多显示器，整张主屏抓下来，宽高以 PNG 解码结果为准。
    #[cfg(not(windows))]
    let (ox, oy, fw, fh, unix_bgra) = {
        let _ = &main;
        win::grab_screen()?
    };

    // 先把桌面上的贴图收起来，别让截图把自己钉过的图又截进去。
    let mut hidden = Vec::new();
    for (label, w) in app.webview_windows() {
        if label.starts_with("sticker-") && w.is_visible().unwrap_or(false) && w.hide().is_ok() {
            hidden.push(label);
        }
    }
    if !hidden.is_empty() {
        // 等 DWM 把透明窗从桌面上撤掉再抓帧。
        std::thread::sleep(std::time::Duration::from_millis(90));
    }

    #[cfg(windows)]
    let bgra_res: Result<Vec<u8>, String> = win::grab_bgra(ox, oy, fw, fh);
    #[cfg(not(windows))]
    let bgra_res: Result<Vec<u8>, String> = Ok(unix_bgra);
    let bgra = match bgra_res {
        Ok(b) => b,
        Err(e) => {
            for l in &hidden {
                if let Some(w) = app.get_webview_window(l) {
                    let _ = w.show();
                }
            }
            return Err(e);
        }
    };

    *guard = Some(Session {
        origin_x: ox,
        origin_y: oy,
        scale,
        width: fw as u32,
        height: fh as u32,
        bgra,
        data_url: None,
        prev_fullscreen,
        prev_visible,
        hidden_stickers: hidden,
    });
    drop(guard);

    let _ = main.show();
    let _ = main.unminimize();
    let _ = main.set_fullscreen(true);
    let _ = main.set_focus();
    let _ = app.emit_to("main", "snip", ());
    Ok(())
}

/// 前端收到 snip 事件后来取冻结帧：整屏 PNG 的 data URL（只编码一次）。
pub fn frame(snip: &Snip) -> Result<SnipFrame, String> {
    let mut g = snip.inner.lock().map_err(|_| "截图状态锁被污染".to_string())?;
    let s = g.as_mut().ok_or_else(|| "当前没有进行中的截图".to_string())?;
    if s.data_url.is_none() {
        let rgba = bgra_to_rgba(&s.bgra);
        let png = encode_png(&rgba, s.width, s.height, true)?;
        s.data_url = Some(format!(
            "data:image/png;base64,{}",
            crate::icons::b64(&png)
        ));
    }
    Ok(SnipFrame {
        width: s.width,
        height: s.height,
        data_url: s.data_url.clone().unwrap_or_default(),
    })
}

/// 结束一次框选：action = copy | pin | save | cancel。
/// 无论成败都会把主窗恢复成截图前的样子，并重新显示被暂时收起的贴图。
pub fn finish(
    app: &AppHandle,
    action: &str,
    x: Option<i64>,
    y: Option<i64>,
    w: Option<i64>,
    h: Option<i64>,
) -> Result<SnipDone, String> {
    let state = app.state::<Snip>();
    let sess = {
        let mut g = state.inner.lock().map_err(|_| "截图状态锁被污染".to_string())?;
        g.take()
    };
    let Some(s) = sess else {
        return Err("当前没有进行中的截图".to_string());
    };

    let mut pending_sticker: Option<i64> = None;
    let result: Result<SnipDone, String> = (|| match action {
        "cancel" => Ok(SnipDone {
            action: "cancel".into(),
            message: String::new(),
            path: None,
        }),
        "copy" | "save" | "pin" => {
            let (x, y, w, h) = (
                x.ok_or_else(|| "缺少选区".to_string())?,
                y.ok_or_else(|| "缺少选区".to_string())?,
                w.ok_or_else(|| "缺少选区".to_string())?,
                h.ok_or_else(|| "缺少选区".to_string())?,
            );
            let (rgba, cw, ch) = crop_bgra(&s.bgra, s.width, s.height, x, y, w, h)?;
            // 复制 / 贴图要立刻有反馈：用最快档；保存到磁盘用默认档，文件小一点。
            let fast = action != "save";
            let png = encode_png(&rgba, cw, ch, fast)?;
            match action {
                "copy" => {
                    crate::clips::put_clipboard_image(&png)?;
                    Ok(SnipDone {
                        action: "copy".into(),
                        message: "已复制到剪贴板".into(),
                        path: None,
                    })
                }
                "save" => {
                    let path = save_shot(&png, win::local_parts())?;
                    Ok(SnipDone {
                        action: "save".into(),
                        message: format!("已保存到 图片\\Helm截图\\{}", file_label(&path)),
                        path: Some(path.display().to_string()),
                    })
                }
                _ => {
                    let id = store_sticker(app, &png, &s, x, y, cw, ch)?;
                    pending_sticker = Some(id);
                    Ok(SnipDone {
                        action: "pin".into(),
                        message: "已贴到桌面".into(),
                        path: None,
                    })
                }
            }
        }
        other => Err(format!("不认识的截图动作：{other}")),
    })();

    restore_main(app, &s);

    if let Some(id) = pending_sticker {
        match open_sticker_by_id(app, id) {
            Ok(()) => {}
            Err(e) => {
                purge_sticker(app, id);
                return Err(e);
            }
        }
    }
    result
}

/// 把主窗还原成截图前的全屏 / 可见状态，再把暂时收起的贴图叫回来。
fn restore_main(app: &AppHandle, s: &Session) {
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.set_fullscreen(s.prev_fullscreen);
        if s.prev_visible {
            let _ = main.show();
        } else {
            let _ = main.hide();
        }
    }
    for l in &s.hidden_stickers {
        if let Some(w) = app.get_webview_window(l) {
            let _ = w.show();
        }
    }
}

// ---------------------------------------------------------------- 纯图像处理

fn bgra_to_rgba(bgra: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bgra.len());
    for px in bgra.chunks_exact(4) {
        out.extend_from_slice(&[px[2], px[1], px[0], 255]);
    }
    out
}

fn encode_png(rgba: &[u8], w: u32, h: u32, fast: bool) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(if fast {
            png::Compression::Fastest
        } else {
            png::Compression::Balanced
        });
        let mut writer = enc.write_header().map_err(|e| format!("编码 PNG 失败：{e}"))?;
        writer
            .write_image_data(rgba)
            .map_err(|e| format!("写入 PNG 失败：{e}"))?;
    }
    Ok(out)
}

/// 选区与画面求交：超出画面的部分裁掉，完全在外或非正尺寸返回 None。
fn clamp_rect(fw: u32, fh: u32, x: i64, y: i64, w: i64, h: i64) -> Option<(u32, u32, u32, u32)> {
    if w <= 0 || h <= 0 {
        return None;
    }
    let x1 = x.max(0);
    let y1 = y.max(0);
    let x2 = (x + w).min(fw as i64);
    let y2 = (y + h).min(fh as i64);
    if x2 <= x1 || y2 <= y1 {
        return None;
    }
    Some((x1 as u32, y1 as u32, (x2 - x1) as u32, (y2 - y1) as u32))
}

/// 从整帧 BGRA（像素坐标，原点在帧左上）裁一块，转成 RGBA（alpha 一律 255：桌面截图没有透明）。
fn crop_bgra(
    bgra: &[u8],
    fw: u32,
    fh: u32,
    x: i64,
    y: i64,
    w: i64,
    h: i64,
) -> Result<(Vec<u8>, u32, u32), String> {
    if bgra.len() < (fw as usize) * (fh as usize) * 4 {
        return Err("画面缓冲不完整".into());
    }
    let (cx, cy, cw, ch) = clamp_rect(fw, fh, x, y, w, h).ok_or_else(|| "选区不在画面内".to_string())?;
    let mut out = Vec::with_capacity((cw as usize) * (ch as usize) * 4);
    let stride = fw as usize * 4;
    for row in 0..ch {
        let start = (cy as usize + row as usize) * stride + cx as usize * 4;
        let end = start + cw as usize * 4;
        for px in bgra[start..end].chunks_exact(4) {
            out.extend_from_slice(&[px[2], px[1], px[0], 255]);
        }
    }
    Ok((out, cw, ch))
}

fn shot_stem(p: (u16, u16, u16, u16, u16, u16, u16)) -> String {
    format!(
        "Helm截图_{:04}{:02}{:02}_{:02}{:02}{:02}",
        p.0, p.1, p.2, p.3, p.4, p.5
    )
}

/// 同名的已有文件不覆盖：加 _2、_3 ……（同一秒连拍两张也能都留下来）。
fn unique_path(dir: &Path, stem: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.png"));
    if !first.exists() {
        return first;
    }
    for n in 2..100_000 {
        let p = dir.join(format!("{stem}_{n}.png"));
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{stem}_{}.png", now_ms()))
}

fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// 保存到「图片\Helm截图\」。PNG 已编码好，这里只管落盘。
fn save_shot(png: &[u8], parts: (u16, u16, u16, u16, u16, u16, u16)) -> Result<PathBuf, String> {
    let dir = win::pictures_dir()?.join("Helm截图");
    std::fs::create_dir_all(&dir).map_err(|e| format!("建截图目录失败：{e}"))?;
    let path = unique_path(&dir, &shot_stem(parts));
    std::fs::write(&path, png).map_err(|e| format!("写截图文件失败：{e}"))?;
    Ok(path)
}

// ---------------------------------------------------------------- 贴图存储

fn row_to_sticker(r: &rusqlite::Row<'_>) -> rusqlite::Result<StickerRow> {
    Ok(StickerRow {
        id: r.get(0)?,
        path: r.get(1)?,
        x: r.get(2)?,
        y: r.get(3)?,
        w: r.get(4)?,
        h: r.get(5)?,
        created_at: r.get(6)?,
    })
}

const STICKER_COLS: &str = "id, path, x, y, w, h, created_at";

pub fn db_list(db: &Db) -> Result<Vec<StickerRow>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(&format!("SELECT {STICKER_COLS} FROM stickers ORDER BY id"))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], row_to_sticker)
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn db_get(db: &Db, id: i64) -> Result<Option<StickerRow>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(&format!("SELECT {STICKER_COLS} FROM stickers WHERE id=?1"))
        .map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query_map(params![id], row_to_sticker)
        .map_err(|e| e.to_string())?;
    Ok(rows.next().transpose().map_err(|e| e.to_string())?)
}

pub fn db_insert(db: &Db, path: &str, x: i64, y: i64, w: i64, h: i64) -> Result<i64, String> {
    let conn = db.lock()?;
    conn.execute(
        "INSERT INTO stickers (path, x, y, w, h, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![path, x, y, w, h, now_ms()],
    )
    .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

pub fn db_move(db: &Db, id: i64, x: i64, y: i64) -> Result<(), String> {
    let conn = db.lock()?;
    conn.execute(
        "UPDATE stickers SET x=?2, y=?3 WHERE id=?1",
        params![id, x, y],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn db_delete(db: &Db, id: i64) -> Result<bool, String> {
    let conn = db.lock()?;
    let n = conn
        .execute("DELETE FROM stickers WHERE id=?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(n > 0)
}

/// 把裁好的 PNG 落到 <数据目录>\stickers\ 并记一行。返回新贴图 id。
fn store_sticker(
    app: &AppHandle,
    png: &[u8],
    s: &Session,
    rx: i64,
    ry: i64,
    rw: u32,
    rh: u32,
) -> Result<i64, String> {
    let st = app.state::<crate::AppState>();
    let db = &st.db;
    let (data_dir, _) = db::data_dir(app)?;
    let dir = data_dir.join("stickers");
    std::fs::create_dir_all(&dir).map_err(|e| format!("建贴图目录失败：{e}"))?;
    let path = unique_path(&dir, &format!("shot_{}", now_ms()));
    std::fs::write(&path, png).map_err(|e| format!("写贴图文件失败：{e}"))?;

    // 贴图初始位置 = 截图选区在屏幕上的位置（物理像素 → 窗口逻辑坐标）。
    let px = s.origin_x as f64 + rx as f64;
    let py = s.origin_y as f64 + ry as f64;
    let lx = (px / s.scale).round() as i64;
    let ly = (py / s.scale).round() as i64;
    let lw = (rw as f64 / s.scale).round().max(1.0) as i64;
    let lh = (rh as f64 / s.scale).round().max(1.0) as i64;
    match db_insert(db, &path.display().to_string(), lx, ly, lw, lh) {
        Ok(id) => Ok(id),
        Err(e) => {
            let _ = std::fs::remove_file(&path);
            Err(e)
        }
    }
}

/// 删记录 + 删 PNG（幂等；退出时不动，留给下次启动恢复）。
pub fn purge_sticker(app: &AppHandle, id: i64) {
    let Some(state) = app.try_state::<crate::AppState>() else {
        return;
    };
    if let Ok(Some(row)) = db_get(&state.db, id) {
        let _ = std::fs::remove_file(&row.path);
    }
    let _ = db_delete(&state.db, id);
}

fn sticker_data_url(row: &StickerRow) -> Result<String, String> {
    let bytes = std::fs::read(&row.path).map_err(|e| format!("读贴图图片失败：{e}"))?;
    Ok(format!("data:image/png;base64,{}", crate::icons::b64(&bytes)))
}

// ---------------------------------------------------------------- 贴图窗口

/// 按表里的一行建贴图窗（已存在则只显示）。透明、无边框、置顶、不占任务栏。
pub fn open_sticker_by_id(app: &AppHandle, id: i64) -> Result<(), String> {
    let state = app.state::<crate::AppState>();
    let row = db_get(&state.db, id)?.ok_or_else(|| format!("没有 id={id} 的贴图"))?;
    let label = format!("sticker-{id}");
    if let Some(w) = app.get_webview_window(&label) {
        let _ = w.show();
        return Ok(());
    }
    let url = tauri::WebviewUrl::App(format!("index.html?sticker={id}").into());
    let mut builder = tauri::WebviewWindowBuilder::new(app, &label, url)
        .title("Helm 贴图")
        .inner_size(row.w.max(8) as f64, row.h.max(8) as f64)
        .position(row.x as f64, row.y as f64)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .visible(false)
        .focused(false)
        .background_color(tauri::window::Color(0, 0, 0, 0));
    // WebView2：同一 user data 目录下再建环境时，浏览器参数必须和主窗完全一致，否则
    // CreateCoreWebView2Controller 返回 0x8007139F（ERROR_INVALID_STATE）。
    // 动态创建的窗不会继承 tauri.conf.json 里主窗的 additionalBrowserArgs，这里照抄一份。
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
    let win = builder
        .build()
        .map_err(|e| format!("创建贴图窗口失败：{e}"))?;
    let h = app.clone();
    win.on_window_event(move |e| {
        // 贴图窗被关掉（用户关闭、系统/外部销毁）：清掉记录与 PNG。
        // 退出流程里的销毁不算（EXITING 由 lib.rs 的退出路径先置位）。
        if let WindowEvent::Destroyed = e {
            if !is_exiting() {
                purge_sticker(&h, id);
            }
        }
    });
    Ok(())
}

/// 启动时把上次留在桌面上的贴图认回来；文件被外面删掉了的记录顺手清掉。
pub fn restore_stickers(app: &AppHandle) {
    let state = app.state::<crate::AppState>();
    let rows = match db_list(&state.db) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[helm] 读贴图表失败：{e}");
            return;
        }
    };
    for row in rows {
        if !Path::new(&row.path).is_file() {
            let _ = db_delete(&state.db, row.id);
            continue;
        }
        if let Err(e) = open_sticker_by_id(app, row.id) {
            eprintln!("[helm] 恢复贴图 {} 失败：{e}", row.id);
        }
    }
}

// ---------------------------------------------------------------- 给 IPC 用的贴图操作

pub fn sticker_view(app: &AppHandle, id: i64) -> Result<StickerView, String> {
    let state = app.state::<crate::AppState>();
    let row = db_get(&state.db, id)?.ok_or_else(|| format!("没有 id={id} 的贴图"))?;
    Ok(StickerView {
        id,
        data_url: sticker_data_url(&row)?,
    })
}

/// 页面把图片画上去之后叫一声，这里才把窗显示出来（避免先闪一块空白）。
pub fn sticker_ready(app: &AppHandle, id: i64) -> Result<(), String> {
    if let Some(w) = app.get_webview_window(&format!("sticker-{id}")) {
        w.show().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// 拖动结束（前端防抖后）调一次：位置不问前端要，直接读窗口的真实物理位置再换算逻辑坐标。
pub fn sticker_move(app: &AppHandle, id: i64) -> Result<(), String> {
    let win = app
        .get_webview_window(&format!("sticker-{id}"))
        .ok_or_else(|| format!("贴图窗口 {id} 不存在"))?;
    let pos = win.outer_position().map_err(|e| e.to_string())?;
    let scale = win.scale_factor().unwrap_or(1.0).max(0.25);
    let lx = (pos.x as f64 / scale).round() as i64;
    let ly = (pos.y as f64 / scale).round() as i64;
    let state = app.state::<crate::AppState>();
    db_move(&state.db, id, lx, ly)
}

pub fn sticker_copy(app: &AppHandle, id: i64) -> Result<(), String> {
    let state = app.state::<crate::AppState>();
    let row = db_get(&state.db, id)?.ok_or_else(|| format!("没有 id={id} 的贴图"))?;
    let bytes = std::fs::read(&row.path).map_err(|e| format!("读贴图图片失败：{e}"))?;
    crate::clips::put_clipboard_image(&bytes)
}

pub fn sticker_close(app: &AppHandle, id: i64) -> Result<(), String> {
    purge_sticker(app, id);
    if let Some(w) = app.get_webview_window(&format!("sticker-{id}")) {
        let _ = w.destroy();
    }
    Ok(())
}

// ---------------------------------------------------------------- Windows 抓屏 / 路径 / 时间

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::path::PathBuf;

    use windows::core::GUID;
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, GetMonitorInfoW, MonitorFromPoint, ReleaseDC, SelectObject, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTONEAREST, SRCCOPY,
    };
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::System::SystemInformation::GetLocalTime;
    use windows::Win32::UI::Shell::{
        SHGetKnownFolderPath, FOLDERID_Pictures, KF_FLAG_DEFAULT,
    };

    /// 包含 (px, py) 这块显示器的物理像素矩形（虚拟屏坐标）。拿不到返回 None。
    pub fn monitor_rect_at(px: i32, py: i32) -> Option<(i32, i32, i32, i32)> {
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

    /// GDI 抓一块屏幕像素：返回自上而下的 BGRA（alpha 是 0，用前要补 255）。
    pub fn grab_bgra(x: i32, y: i32, w: i32, h: i32) -> Result<Vec<u8>, String> {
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
                GetDIBits(
                    screen,
                    bmp,
                    0,
                    h as u32,
                    Some(buf.as_mut_ptr() as *mut c_void),
                    &mut bi,
                    DIB_RGB_COLORS,
                )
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

    /// 系统「图片」库的根目录（用户可能把它挪到了 D 盘，别写死 USERPROFILE）。
    pub fn pictures_dir() -> Result<PathBuf, String> {
        unsafe {
            let pw = SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None)
                .map_err(|e| format!("找不到图片目录：{e}"))?;
            let res = pw
                .to_string()
                .map(PathBuf::from)
                .map_err(|e| format!("图片目录路径无效：{e}"));
            CoTaskMemFree(Some(pw.0 as *const c_void));
            res
        }
    }

    /// 本地时间（年月日 时分秒 毫秒）：文件名与图片内容无关，只为了好认。
    pub fn local_parts() -> (u16, u16, u16, u16, u16, u16, u16) {
        let t = unsafe { GetLocalTime() };
        (
            t.wYear,
            t.wMonth,
            t.wDay,
            t.wHour,
            t.wMinute,
            t.wSecond,
            t.wMilliseconds,
        )
    }

    // 仅用于让 GUID 导入在个别 cfg 组合下不报 unused。
    #[allow(dead_code)]
    const _PICTURES_LIBRARY: GUID = FOLDERID_Pictures;
}

#[cfg(not(windows))]
mod win {
    use std::path::PathBuf;
    use std::process::{Command as Proc, Stdio};
    #[allow(unused_imports)]
    use crate::db::now_ms;

    fn run(cmd: &str, args: &[&str]) -> Result<std::process::Output, String> {
        Proc::new(cmd).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().map_err(|e| format!("起不了 {cmd}：{e}"))
    }

    fn which(name: &str) -> bool {
        Proc::new("sh")
            .arg("-c")
            .arg(format!("command -v {name} >/dev/null 2>&1"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    /// Unix 上不区分多显示器：统一返回 None，由 start() 走 grab_screen 取整张主屏。
    pub fn monitor_rect_at(_px: i32, _py: i32) -> Option<(i32, i32, i32, i32)> {
        None
    }

    /// 纯解码：PNG 字节 → (宽, 高, 自上而下 BGRA、alpha 一律 255)。
    fn decode_png_bgra(bytes: &[u8]) -> Result<(i32, i32, Vec<u8>), String> {
        let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = dec.read_info().map_err(|e| format!("解码截图 PNG 失败：{e}"))?;
        let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
        let info = reader.next_frame(&mut buf).map_err(|e| format!("解码截图 PNG 失败：{e}"))?;
        let (w, h) = (info.width as usize, info.height as usize);
        let data = &buf[..info.buffer_size()];
        let mut out = vec![0u8; w * h * 4];
        match info.color_type {
            png::ColorType::Rgba => {
                for (i, px) in data.chunks_exact(4).enumerate() {
                    out[i * 4] = px[2];
                    out[i * 4 + 1] = px[1];
                    out[i * 4 + 2] = px[0];
                    out[i * 4 + 3] = 255;
                }
            }
            png::ColorType::Rgb => {
                for (i, px) in data.chunks_exact(3).enumerate() {
                    out[i * 4] = px[2];
                    out[i * 4 + 1] = px[1];
                    out[i * 4 + 2] = px[0];
                    out[i * 4 + 3] = 255;
                }
            }
            _ => {
                // 灰度（EXPAND 后不会再有调色板 / 低位深）：宽高以 16 位展开前的原尺寸为准，逐像素复制。
                for (i, &g) in data.iter().enumerate().take(w * h) {
                    out[i * 4] = g;
                    out[i * 4 + 1] = g;
                    out[i * 4 + 2] = g;
                    out[i * 4 + 3] = 255;
                }
            }
        }
        Ok((info.width as i32, info.height as i32, out))
    }

    /// 抓整张主屏：返回 (0, 0, 宽, 高, BGRA)。macOS 用 screencapture；Linux 依次试 grim / scrot /
    /// gnome-screenshot / ImageMagick import / xfce4-screenshooter / spectacle。
    pub fn grab_screen() -> Result<(i32, i32, i32, i32, Vec<u8>), String> {
        let tmp = std::env::temp_dir().join(format!("helm-snip-{}.png", now_ms()));
        let p = tmp.to_string_lossy().to_string();
        #[cfg(target_os = "macos")]
        {
            let o = run("screencapture", &["-x", "-t", "png", &p])?;
            if !o.status.success() || !tmp.exists() {
                let _ = std::fs::remove_file(&tmp);
                return Err(format!("screencapture 失败（退出码 {}）；需要给 Helm 屏幕录制权限", o.status.code().unwrap_or(-1)));
            }
        }
        #[cfg(target_os = "linux")]
        {
            let wayland = std::env::var("WAYLAND_DISPLAY").ok().map(|s| !s.is_empty()).unwrap_or(false);
            let mut tries: Vec<(&str, Vec<String>)> = Vec::new();
            if wayland && which("grim") {
                tries.push(("grim", vec![p.clone()]));
            }
            if !wayland || tries.is_empty() {
                if which("scrot") {
                    tries.push(("scrot", vec!["-o".into(), p.clone()]));
                }
                if which("gnome-screenshot") {
                    tries.push(("gnome-screenshot", vec!["-f".into(), p.clone()]));
                }
                if which("import") {
                    tries.push(("import", vec!["-window".into(), "root".into(), p.clone()]));
                }
                if which("xfce4-screenshooter") {
                    tries.push(("xfce4-screenshooter", vec!["-f".into(), "-s".into(), p.clone()]));
                }
                if which("spectacle") {
                    tries.push(("spectacle", vec!["-b".into(), "-n".into(), "-o".into(), p.clone()]));
                }
            }
            if tries.is_empty() {
                return Err("找不到可用截图工具：装 grim（Wayland）、scrot、gnome-screenshot 或 ImageMagick".into());
            }
            let mut errs = Vec::new();
            let mut ok = false;
            for (prog, args) in &tries {
                let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
                match run(prog, &refs) {
                    Ok(o) if o.status.success() && tmp.exists() => { ok = true; break; }
                    Ok(o) => errs.push(format!("{prog} 退出码 {}", o.status.code().unwrap_or(-1))),
                    Err(e) => errs.push(e),
                }
            }
            if !ok {
                let _ = std::fs::remove_file(&tmp);
                return Err(format!("抓屏失败：{}（没有可用的桌面会话时也会这样）", errs.join("，")));
            }
        }
        let res = std::fs::read(&tmp)
            .map_err(|e| format!("读截图文件失败：{e}"))
            .and_then(|b| decode_png_bgra(&b));
        let _ = std::fs::remove_file(&tmp);
        let (w, h, bgra) = res?;
        Ok((0, 0, w, h, bgra))
    }

    pub fn grab_bgra(_x: i32, _y: i32, _w: i32, _h: i32) -> Result<Vec<u8>, String> {
        grab_screen().map(|(_, _, _, _, bgra)| bgra)
    }

    pub fn pictures_dir() -> Result<PathBuf, String> {
        #[cfg(target_os = "macos")]
        {
            let home = std::env::var("HOME").map_err(|_| "读不到 HOME".to_string())?;
            return Ok(PathBuf::from(home).join("Pictures"));
        }
        #[cfg(target_os = "linux")]
        {
            let home = std::env::var("HOME").map_err(|_| "读不到 HOME".to_string())?;
            let cfg = std::env::var("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(&home).join(".config"));
            if let Ok(text) = std::fs::read_to_string(cfg.join("user-dirs.dirs")) {
                if let Some(dir) = xdg_pictures_from(&text, &home) {
                    return Ok(PathBuf::from(dir));
                }
            }
            return Ok(PathBuf::from(home).join("Pictures"));
        }
        #[allow(unreachable_code)]
        Err("这个平台没有图片目录".into())
    }

    #[allow(dead_code)]
    #[cfg(any(target_os = "linux", test))]
    fn xdg_pictures_from(text: &str, home: &str) -> Option<String> {
        for line in text.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("XDG_PICTURES_DIR=") {
                let v = rest.trim().trim_matches('"');
                if v.is_empty() {
                    return None;
                }
                let abs = v.replace("$HOME", home);
                if abs.starts_with('/') {
                    return Some(abs);
                }
            }
        }
        None
    }

    pub fn local_parts() -> (u16, u16, u16, u16, u16, u16, u16) {
        unsafe {
            let secs = libc::time(std::ptr::null_mut());
            let mut tm: libc::tm = std::mem::zeroed();
            libc::localtime_r(&secs, &mut tm);
            let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_millis()).unwrap_or(0);
            (
                (tm.tm_year + 1900) as u16,
                (tm.tm_mon + 1) as u16,
                tm.tm_mday as u16,
                tm.tm_hour as u16,
                tm.tm_min as u16,
                tm.tm_sec as u16,
                ms as u16,
            )
        }
    }
}

// ---------------------------------------------------------------- 单测

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::migrate;
    use std::sync::Mutex;

    fn mem() -> Db {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        migrate(&conn).unwrap();
        Db {
            conn: Mutex::new(conn),
            path: PathBuf::from(":memory:"),
            portable: false,
        }
    }

    #[test]
    fn clamp_rect_trims_to_frame_and_rejects_outside() {
        assert_eq!(clamp_rect(100, 80, 10, 20, 30, 40), Some((10, 20, 30, 40)));
        assert_eq!(clamp_rect(100, 80, -5, -5, 20, 20), Some((0, 0, 15, 15)));
        assert_eq!(clamp_rect(100, 80, 90, 70, 30, 30), Some((90, 70, 10, 10)));
        assert_eq!(clamp_rect(100, 80, 100, 0, 10, 10), None);
        assert_eq!(clamp_rect(100, 80, 0, 0, 0, 10), None);
        assert_eq!(clamp_rect(100, 80, 0, 0, 10, -3), None);
    }

    #[test]
    fn crop_bgra_reads_the_right_pixels_and_makes_them_opaque() {
        // 4×3 的 BGRA 帧：每个像素的 R 通道 = 列号，G = 行号，B = 100，A = 0（GDI 的原始样子）。
        let (fw, fh) = (4u32, 3u32);
        let mut bgra = Vec::new();
        for y in 0..fh {
            for x in 0..fw {
                bgra.extend_from_slice(&[100, y as u8, x as u8, 0]);
            }
        }
        let (rgba, w, h) = crop_bgra(&bgra, fw, fh, 1, 1, 2, 2).unwrap();
        assert_eq!((w, h), (2, 2));
        // 左上 (x=1,y=1)：R=1,G=1,B=100,A=255；右下 (x=2,y=2)：R=2,G=2,…
        assert_eq!(&rgba[0..4], &[1, 1, 100, 255]);
        assert_eq!(&rgba[4..8], &[2, 1, 100, 255]);
        assert_eq!(&rgba[8..12], &[1, 2, 100, 255]);
        assert_eq!(&rgba[12..16], &[2, 2, 100, 255]);
        // 越界选区被裁到画面内而不是报错；完全在外才报错。
        let (rgba2, w2, h2) = crop_bgra(&bgra, fw, fh, 3, 2, 10, 10).unwrap();
        assert_eq!((w2, h2), (1, 1));
        assert_eq!(&rgba2[0..4], &[3, 2, 100, 255]);
        assert!(crop_bgra(&bgra, fw, fh, 9, 9, 2, 2).is_err());
        // 缓冲长度不对要报错，而不是越界 panic。
        assert!(crop_bgra(&bgra[..8], fw, fh, 0, 0, 1, 1).is_err());
    }

    #[test]
    fn encode_png_produces_a_real_rgba_png_of_the_right_size() {
        let rgba: Vec<u8> = (0..(6u32 * 4)).flat_map(|i| [i as u8, 0, 0, 255]).collect();
        let png = encode_png(&rgba, 6, 4, true).unwrap();
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        // png 头：IHDR 紧跟在签名后，宽高是网络序的 6 和 4。
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(u32::from_be_bytes([png[16], png[17], png[18], png[19]]), 6);
        assert_eq!(u32::from_be_bytes([png[20], png[21], png[22], png[23]]), 4);
        // 用解码器读回来逐像素对一遍（快速档也是无损 RGBA）。
        let mut dec = png::Decoder::new(std::io::Cursor::new(&png));
        dec.set_transformations(png::Transformations::IDENTITY);
        let mut reader = dec.read_info().unwrap();
        let mut buf = vec![0u8; reader.output_buffer_size().expect("输出缓冲大小")];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), (6, 4));
        assert_eq!(&buf[..info.buffer_size()], &rgba[..]);
    }

    #[test]
    fn shot_stem_is_sortable_and_filename_safe() {
        assert_eq!(
            shot_stem((2026, 12, 17, 22, 5, 9, 123)),
            "Helm截图_20261217_220509"
        );
    }

    #[test]
    fn unique_path_never_overwrites_an_existing_file() {
        let dir = std::env::temp_dir().join(format!("helm_snip_test_{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = unique_path(&dir, "shot");
        assert_eq!(a.file_name().unwrap().to_string_lossy(), "shot.png");
        std::fs::write(&a, b"a").unwrap();
        let b = unique_path(&dir, "shot");
        assert_eq!(b.file_name().unwrap().to_string_lossy(), "shot_2.png");
        std::fs::write(&b, b"b").unwrap();
        let c = unique_path(&dir, "shot");
        assert_eq!(c.file_name().unwrap().to_string_lossy(), "shot_3.png");
        assert_eq!(std::fs::read(&a).unwrap(), b"a");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sticker_rows_survive_insert_move_list_delete() {
        let db = mem();
        assert!(db_list(&db).unwrap().is_empty());
        let a = db_insert(&db, "C:/x/a.png", 10, 20, 300, 200).unwrap();
        let b = db_insert(&db, "C:/x/b.png", -50, 40, 120, 90).unwrap();
        assert!(a >= 1 && b > a);
        let list = db_list(&db).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].path, "C:/x/a.png");
        assert_eq!(list[0].w, 300);
        assert!(list[0].created_at > 0);
        db_move(&db, a, 777, 888).unwrap();
        let got = db_get(&db, a).unwrap().unwrap();
        assert_eq!((got.x, got.y), (777, 888));
        // 移动不改尺寸和路径。
        assert_eq!((got.w, got.h, got.path.as_str()), (300, 200, "C:/x/a.png"));
        assert!(db_get(&db, 9999).unwrap().is_none());
        assert!(db_delete(&db, a).unwrap());
        assert!(!db_delete(&db, a).unwrap());
        let left = db_list(&db).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, b);
    }
}
