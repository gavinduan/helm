//! 剪贴板历史（ARCHITECTURE §6）。
//!
//! 监听 WM_CLIPBOARDUPDATE：一个 message-only 窗口 + 自己的消息循环线程。
//! 不轮询——轮询要么慢半拍，要么一直占着一个核。
//!
//! 读取优先级：CF_UNICODETEXT → CF_HDROP（文件）→ CF_DIB（图片）。
//! 去重按内容哈希：同一句话复制两次只更新时间，列表里不长两行。
//! 图片落盘 clipboard/images/<hash>.png，DB 只存路径。

use rusqlite::{params, OptionalExtension};
use serde::Serialize;

use crate::db::{now_ms, Db};

/// 只留最近这么多条（固定的不参与淘汰）。再多的历史没人翻，只会拖慢启动。
const KEEP: i64 = 500;
/// 超过这个长度的文本不入库：可能是把一大段日志/代码全文复制了。
const MAX_TEXT: usize = 200_000;

#[derive(Serialize, Clone)]
pub struct Clip {
    pub id: i64,
    pub kind: String,
    pub content: Option<String>,
    pub image_path: Option<String>,
    pub pinned: bool,
    pub created_at: i64,
}

const COLS: &str = "id, kind, content, image_path, pinned, created_at";

fn row_to_clip(row: &rusqlite::Row<'_>) -> rusqlite::Result<Clip> {
    Ok(Clip {
        id: row.get(0)?,
        kind: row.get(1)?,
        content: row.get(2)?,
        image_path: row.get(3)?,
        pinned: row.get::<_, i64>(4)? != 0,
        created_at: row.get(5)?,
    })
}

/// 列表。固定的在前，其余按时间倒序。
pub fn list(db: &Db, limit: i64, kind: Option<&str>) -> Result<Vec<Clip>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {COLS} FROM clips WHERE (?1 = '' OR kind = ?1)
             ORDER BY pinned DESC, created_at DESC LIMIT ?2"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![kind.unwrap_or(""), limit], row_to_clip)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

/// 搜索。clips 没进 FTS5（内容短、条数少），LIKE 足够。
pub fn search(db: &Db, q: &str, limit: i64) -> Result<Vec<Clip>, String> {
    let needle = format!("%{}%", q.trim());
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {COLS} FROM clips WHERE content LIKE ?1
             ORDER BY pinned DESC, created_at DESC LIMIT ?2"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![needle, limit], row_to_clip)
        .map_err(|e| e.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())
}

pub fn pin(db: &Db, id: i64, on: Option<bool>) -> Result<bool, String> {
    let conn = db.lock()?;
    let cur: i64 = conn
        .query_row("SELECT pinned FROM clips WHERE id=?1", params![id], |r| r.get(0))
        .map_err(|_| format!("没有 id={id} 的剪贴板记录"))?;
    let next = on.unwrap_or(cur == 0);
    conn.execute(
        "UPDATE clips SET pinned=?2 WHERE id=?1",
        params![id, if next { 1 } else { 0 }],
    )
    .map_err(|e| e.to_string())?;
    Ok(next)
}

pub fn delete(db: &Db, id: i64) -> Result<(), String> {
    let path = {
        let conn = db.lock()?;
        let path: Option<String> = conn
            .query_row("SELECT image_path FROM clips WHERE id=?1", params![id], |r| r.get(0))
            .map_err(|_| format!("没有 id={id} 的剪贴板记录"))?;
        conn.execute("DELETE FROM clips WHERE id=?1", params![id])
            .map_err(|e| e.to_string())?;
        path
    };
    // 图片文件跟着走，否则 clipboard/images 会越攒越多。
    if let Some(p) = path {
        let _ = std::fs::remove_file(p);
    }
    Ok(())
}

/// 清空非固定项。固定的是用户明确说「这个留着」的，不该被一键清掉。
pub fn clear_unpinned(db: &Db) -> Result<i64, String> {
    let (n, paths) = {
        let conn = db.lock()?;
        let mut stmt = conn
            .prepare("SELECT image_path FROM clips WHERE pinned=0 AND image_path IS NOT NULL")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        let paths = rows.collect::<rusqlite::Result<Vec<String>>>().map_err(|e| e.to_string())?;
        let n = conn
            .execute("DELETE FROM clips WHERE pinned=0", [])
            .map_err(|e| e.to_string())? as i64;
        (n, paths)
    };
    for p in paths {
        let _ = std::fs::remove_file(p);
    }
    Ok(n)
}

/// 批量删除（v0.67「清理建议」一次删选中的几条）。
/// 一个事务里删完再回收图片文件：不会出现删了一半的中间态。
/// 返回实际删掉的条数；重复的 id 去重，已经不存在的跳过、不算错。
pub fn delete_many(db: &Db, ids: &[i64]) -> Result<i64, String> {
    let mut uniq: Vec<i64> = Vec::new();
    for id in ids {
        if !uniq.contains(id) {
            uniq.push(*id);
        }
    }
    if uniq.is_empty() {
        return Ok(0);
    }
    let (n, paths) = {
        let conn = db.lock()?;
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        let mut paths: Vec<String> = Vec::new();
        let mut n = 0i64;
        for id in &uniq {
            let path: Option<String> = tx
                .query_row("SELECT image_path FROM clips WHERE id=?1", params![id], |r| r.get::<_, Option<String>>(0))
                .optional()
                .map_err(|e| e.to_string())?
                .flatten();
            let done = tx
                .execute("DELETE FROM clips WHERE id=?1", params![id])
                .map_err(|e| e.to_string())?;
            if done > 0 {
                n += done as i64;
                if let Some(p) = path {
                    paths.push(p);
                }
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        (n, paths)
    };
    for p in paths {
        let _ = std::fs::remove_file(p);
    }
    Ok(n)
}

fn fnv1a(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn hash_of(kind: &str, content: &str) -> String {
    format!("{kind}:{:016x}", fnv1a(content))
}

/// 一条文本。同 hash 只把 created_at 推到现在——列表里回到顶部，不长第二条。
pub fn record_text(db: &Db, text: &str) -> Result<Option<Clip>, String> {
    let t = text.trim_end();
    if t.trim().is_empty() || t.len() > MAX_TEXT {
        return Ok(None);
    }
    let kind = classify(t);
    let hash = hash_of(kind, t);
    {
        let conn = db.lock()?;
        conn.execute(
            "INSERT INTO clips (kind, content, hash, created_at, pinned) VALUES (?1, ?2, ?3, ?4, 0)
             ON CONFLICT(hash) DO UPDATE SET created_at=excluded.created_at",
            params![kind, t, hash, now_ms()],
        )
        .map_err(|e| e.to_string())?;
        trim(&conn)?;
    }
    by_hash(db, &hash)
}

pub fn record_files(db: &Db, files: &[String]) -> Result<Option<Clip>, String> {
    if files.is_empty() {
        return Ok(None);
    }
    let content = files.join("\n");
    let hash = hash_of("file", &content);
    {
        let conn = db.lock()?;
        conn.execute(
            "INSERT INTO clips (kind, content, hash, created_at, pinned) VALUES ('file', ?1, ?2, ?3, 0)
             ON CONFLICT(hash) DO UPDATE SET created_at=excluded.created_at",
            params![content, hash, now_ms()],
        )
        .map_err(|e| e.to_string())?;
        trim(&conn)?;
    }
    by_hash(db, &hash)
}

pub fn record_image(db: &Db, png: &[u8]) -> Result<Option<Clip>, String> {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in png {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let hash = format!("image:{h:016x}");
    let dir = db
        .path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default()
        .join("clipboard")
        .join("images");
    std::fs::create_dir_all(&dir).map_err(|e| format!("建图片目录失败：{e}"))?;
    let path = dir.join(format!("{h:016x}.png"));
    if !path.exists() {
        std::fs::write(&path, png).map_err(|e| format!("写图片失败：{e}"))?;
    }
    {
        let conn = db.lock()?;
        conn.execute(
            "INSERT INTO clips (kind, image_path, hash, created_at, pinned) VALUES ('image', ?1, ?2, ?3, 0)
             ON CONFLICT(hash) DO UPDATE SET created_at=excluded.created_at",
            params![path.display().to_string(), hash, now_ms()],
        )
        .map_err(|e| e.to_string())?;
        trim(&conn)?;
    }
    by_hash(db, &hash)
}

fn by_hash(db: &Db, hash: &str) -> Result<Option<Clip>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(&format!("SELECT {COLS} FROM clips WHERE hash=?1"))
        .map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query_map(params![hash], row_to_clip)
        .map_err(|e| e.to_string())?;
    Ok(rows.next().transpose().map_err(|e| e.to_string())?)
}

fn trim(conn: &rusqlite::Connection) -> Result<(), String> {
    conn.execute(
        "DELETE FROM clips WHERE pinned=0 AND id NOT IN (
             SELECT id FROM clips WHERE pinned=0 ORDER BY created_at DESC LIMIT ?1)",
        params![KEEP],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// 链接 / 代码 / 文本。判据很粗，只为了换个图标——判错也不会让人困惑。
fn classify(t: &str) -> &'static str {
    let trimmed = t.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !trimmed.contains('\n')
        && (lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("www.")
            || lower.starts_with("mailto:"))
    {
        return "link";
    }
    if t.contains('\n') {
        let codeish = [
            "fn ", "const ", "let ", "function ", "import ", "def ", "class ", "return ",
            "=>", "};", "#!/", "SELECT ", "curl ",
        ];
        if codeish.iter().any(|k| t.contains(k)) {
            return "code";
        }
        return "text";
    }
    if lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".pdf") {
        return "file";
    }
    "text"
}

/// 图片的 data URL。卡片上直接 <img src>，不用 asset 协议和 CSP 例外。
pub fn image_data_url(db: &Db, id: i64) -> Result<Option<String>, String> {
    let path: Option<String> = {
        let conn = db.lock()?;
        conn.query_row("SELECT image_path FROM clips WHERE id=?1", params![id], |r| r.get(0))
            .map_err(|_| format!("没有 id={id} 的剪贴板记录"))?
    };
    let Some(p) = path else { return Ok(None) };
    let bytes = std::fs::read(p).map_err(|e| format!("读图片失败：{e}"))?;
    Ok(Some(format!(
        "data:image/png;base64,{}",
        crate::icons::b64(&bytes)
    )))
}

// ---------------------------------------------------------------- 写回

/// 写回剪贴板之后监听会收到一次自己的更新。用这个标记跳过，
/// 否则「粘贴回剪贴板」会把自己的历史项顶到最上面，看起来像刚复制过。
static SUPPRESS: std::sync::Mutex<Option<u64>> = std::sync::Mutex::new(None);

pub fn copy_back(db: &Db, id: i64) -> Result<(), String> {
    let clip = {
        let conn = db.lock()?;
        conn.query_row(
            &format!("SELECT {COLS} FROM clips WHERE id=?1"),
            params![id],
            row_to_clip,
        )
        .map_err(|_| format!("没有 id={id} 的剪贴板记录"))?
    };
    match clip.kind.as_str() {
        "image" => {
            let p = clip.image_path.ok_or_else(|| "这条记录没有图片".to_string())?;
            let bytes = std::fs::read(&p).map_err(|e| format!("读图片失败：{e}"))?;
            put_image(&bytes)
        }
        "file" => {
            let files: Vec<String> = clip
                .content
                .unwrap_or_default()
                .lines()
                .map(|s| s.to_string())
                .collect();
            put_files(&files)
        }
        _ => put_text(&clip.content.unwrap_or_default()),
    }
}

// ---------------------------------------------------------------- 记录开关

/// 是否在记录。暂停开关写 settings 表；监听线程每次事件读一次——
/// 一秒几次的读，换「改了立刻生效」很划算。
pub fn recording(db: &Db) -> bool {
    let Ok(conn) = db.lock() else { return true };
    let v: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key='clip.paused'", [], |r| r.get(0))
        .ok();
    v.as_deref() != Some("1")
}

pub fn set_paused(db: &Db, paused: bool) -> Result<bool, String> {
    let conn = db.lock()?;
    conn.execute(
        "INSERT INTO settings (key, value) VALUES ('clip.paused', ?1)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![if paused { "1" } else { "0" }],
    )
    .map_err(|e| e.to_string())?;
    Ok(paused)
}

// ---------------------------------------------------------------- 监听

#[cfg(windows)]
pub fn spawn_watcher(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        if let Err(e) = win::watch_loop(app) {
            eprintln!("[helm] 剪贴板监听退出：{e}");
        }
    });
}

#[cfg(not(windows))]
pub fn spawn_watcher(_app: tauri::AppHandle) {}

#[cfg(windows)]
mod win {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::OnceLock;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HGLOBAL, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{BITMAPINFOHEADER, BI_RGB};
    use windows::Win32::System::DataExchange::{
        AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
        IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
    };
    use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
        TranslateMessage, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE, WNDCLASSW,
        WNDCLASS_STYLES, WM_CLIPBOARDUPDATE,
    };

    const CF_TEXT: u32 = CF_UNICODETEXT.0 as u32;
    const CF_DIB_FMT: u32 = CF_DIB.0 as u32;
    const CF_HDROP_FMT: u32 = CF_HDROP.0 as u32;
    // CF_DIBV5 是 CF_DIB 的超集（带 alpha 掩码）。程序把 Bitmap 丢进剪贴板时常常
    // 只放这一个，只认 CF_DIB 会漏掉整类图片。
    const CF_DIBV5_FMT: u32 = CF_DIBV5.0 as u32;

    static PENDING: AtomicBool = AtomicBool::new(false);
    static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn open_clipboard() -> bool {
        for _ in 0..10 {
            if unsafe { OpenClipboard(HWND(0)) }.is_ok() {
                return true;
            }
            // 别的程序正开着剪贴板（浏览器复制大图时常见），等一下再来。
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        false
    }

    pub(super) fn watch_loop(app: tauri::AppHandle) -> Result<(), String> {
        let _ = APP.set(app);
        unsafe {
            let hinst = GetModuleHandleW(None).map_err(|e| format!("取模块句柄失败：{e}"))?;
            let class = wide("HelmClipboardWatcher");
            let title = wide("Helm clipboard");
            let wc = WNDCLASSW {
                style: WNDCLASS_STYLES(0),
                lpfnWndProc: Some(wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst.into(),
                hIcon: Default::default(),
                hCursor: Default::default(),
                hbrBackground: Default::default(),
                lpszMenuName: PCWSTR::null(),
                lpszClassName: PCWSTR(class.as_ptr()),
            };
            if RegisterClassW(&wc) == 0 {
                return Err(format!(
                    "注册消息窗类失败：{}",
                    windows::core::Error::from_win32()
                ));
            }
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class.as_ptr()),
                PCWSTR(title.as_ptr()),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                None,
                hinst,
                None,
            );
            if hwnd.0 == 0 {
                return Err(format!(
                    "建消息窗失败：{}",
                    windows::core::Error::from_win32()
                ));
            }
            AddClipboardFormatListener(hwnd).map_err(|e| format!("挂剪贴板监听失败：{e}"))?;

            let mut msg = MSG::default();
            loop {
                let r = GetMessageW(&mut msg, HWND(0), 0, 0);
                if r.0 == 0 || r.0 == -1 {
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
                if PENDING.swap(false, Ordering::SeqCst) {
                    // 采集放在消息循环里而不是窗口过程里：读剪贴板要开锁、写库要等锁，
                    // 在 wndproc 里做这些会让系统消息卡住。
                    capture();
                }
            }
        }
        Ok(())
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if msg == WM_CLIPBOARDUPDATE {
            PENDING.store(true, Ordering::SeqCst);
        }
        DefWindowProcW(hwnd, msg, w, l)
    }

    // ------------------------------------------------------------ 写入

    /// 要放到剪贴板上的东西：格式号 + 原始字节。字节内容按各格式自己的布局拼好。
    fn put(items: &[(u32, Vec<u8>)]) -> Result<(), String> {
        if !open_clipboard() {
            return Err("剪贴板被别的程序占着，稍后再试".into());
        }
        unsafe {
            let _ = EmptyClipboard();
            for (fmt, bytes) in items {
                let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len())
                    .map_err(|e| format!("分配剪贴板内存失败：{e}"))?;
                let p = GlobalLock(h) as *mut u8;
                if p.is_null() {
                    return Err("锁定剪贴板内存失败".into());
                }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
                let _ = GlobalUnlock(h);
                // SetClipboardData 收走所有权：这里不能再 GlobalFree。
                SetClipboardData(*fmt, HANDLE(h.0 as isize))
                    .map_err(|e| format!("写剪贴板失败：{e}"))?;
            }
            let _ = CloseClipboard();
        }
        Ok(())
    }

    pub(super) fn put_text(text: &str) -> Result<(), String> {
        let mut bytes: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        bytes.extend_from_slice(&[0, 0]);
        *SUPPRESS.lock().unwrap() = Some(super::fnv1a(text));
        put(&[(CF_TEXT, bytes)])
    }

    pub(super) fn put_files(files: &[String]) -> Result<(), String> {
        // CF_HDROP = DROPFILES 头（20 字节）+ 一串双零结尾的宽字符路径。
        let mut head = vec![0u8; 20];
        head[0..4].copy_from_slice(&20u32.to_le_bytes()); // pFiles 偏移
        head[16..20].copy_from_slice(&1u32.to_le_bytes()); // fWide = TRUE
        for f in files {
            for u in f.encode_utf16() {
                head.extend_from_slice(&u.to_le_bytes());
            }
            head.extend_from_slice(&[0, 0]);
        }
        head.extend_from_slice(&[0, 0]);
        *SUPPRESS.lock().unwrap() = Some(super::fnv1a(&files.join("\n")));
        put(&[(CF_HDROP_FMT, head)])
    }

    pub(super) fn put_image(png: &[u8]) -> Result<(), String> {
        let img = super::decode_png(png)?;
        // 剪贴板的图片格式是 DIB（BITMAPINFOHEADER + 自下而上的 BGRA），不是 PNG。
        let w = img.width as usize;
        let h = img.height as usize;
        let stride = w * 4;
        let mut dib = vec![0u8; 40 + stride * h];
        let header = BITMAPINFOHEADER {
            biSize: 40,
            biWidth: w as i32,
            biHeight: h as i32,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: (stride * h) as u32,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        dib[..40].copy_from_slice(unsafe {
            std::slice::from_raw_parts(&header as *const _ as *const u8, 40)
        });
        for y in 0..h {
            let src = y * stride;
            let dst = 40 + (h - 1 - y) * stride; // DIB 自下而上
            for x in 0..w {
                let s = src + x * 4;
                let d = dst + x * 4;
                dib[d] = img.rgba[s + 2]; // B
                dib[d + 1] = img.rgba[s + 1]; // G
                dib[d + 2] = img.rgba[s]; // R
                dib[d + 3] = img.rgba[s + 3];
            }
        }
        put(&[(CF_DIB_FMT, dib)])
    }

    // ------------------------------------------------------------ 读取

    /// 打开 → 取值 → 关掉。拿不到（被占用）返回 None，调用方当作「这轮没读到」。
    fn with_clipboard<T>(f: impl FnOnce() -> T) -> Option<T> {
        if !open_clipboard() {
            return None;
        }
        let v = f();
        unsafe {
            let _ = CloseClipboard();
        }
        Some(v)
    }

    fn read_text() -> Option<String> {
        if unsafe { IsClipboardFormatAvailable(CF_TEXT) }.is_err() {
            return None;
        }
        with_clipboard(|| unsafe {
            let h = GetClipboardData(CF_TEXT).ok()?;
            let p = GlobalLock(HGLOBAL(h.0 as *mut std::ffi::c_void)) as *const u16;
            if p.is_null() {
                return None;
            }
            let mut len = 0usize;
            while *p.add(len) != 0 {
                len += 1;
                if len > super::MAX_TEXT {
                    break;
                }
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
            let _ = GlobalUnlock(HGLOBAL(h.0 as *mut std::ffi::c_void));
            Some(s)
        })?
    }

    fn read_files() -> Option<Vec<String>> {
        if unsafe { IsClipboardFormatAvailable(CF_HDROP_FMT) }.is_err() {
            return None;
        }
        with_clipboard(|| unsafe {
            let h = GetClipboardData(CF_HDROP_FMT).ok()?;
            let drop = HDROP(h.0);
            let count = DragQueryFileW(drop, 0xFFFF_FFFF, None);
            if count == 0 {
                return None;
            }
            let mut out = Vec::new();
            for i in 0..count {
                let len = DragQueryFileW(drop, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(drop, i, Some(&mut buf));
                out.push(String::from_utf16_lossy(&buf[..len]));
            }
            Some(out)
        })?
    }

    fn read_image() -> Option<Vec<u8>> {
        let fmt = if unsafe { IsClipboardFormatAvailable(CF_DIB_FMT) }.is_ok() {
            CF_DIB_FMT
        } else if unsafe { IsClipboardFormatAvailable(CF_DIBV5_FMT) }.is_ok() {
            CF_DIBV5_FMT
        } else {
            return None;
        };
        let raw = with_clipboard(|| unsafe {
            let h = GetClipboardData(fmt).ok()?;
            let size = GlobalSize(HGLOBAL(h.0 as *mut std::ffi::c_void)).min(64 * 1024 * 1024);
            let p = GlobalLock(HGLOBAL(h.0 as *mut std::ffi::c_void)) as *const u8;
            if p.is_null() {
                return None;
            }
            let v = std::slice::from_raw_parts(p, size).to_vec();
            let _ = GlobalUnlock(HGLOBAL(h.0 as *mut std::ffi::c_void));
            Some(v)
        })??;
        dib_to_png(&raw).ok().flatten()
    }

    /// CF_DIB → PNG。只处理 BI_RGB 的 24/32 位：
    /// 资源管理器截图、浏览器复制图片都是这两种，够覆盖绝大多数情况。
    fn dib_to_png(raw: &[u8]) -> Result<Option<Vec<u8>>, String> {
        if raw.len() < 40 {
            return Ok(None);
        }
        let rd_u32 = |o: usize| u32::from_le_bytes([raw[o], raw[o + 1], raw[o + 2], raw[o + 3]]);
        let rd_i32 = |o: usize| i32::from_le_bytes([raw[o], raw[o + 1], raw[o + 2], raw[o + 3]]);
        let rd_u16 = |o: usize| u16::from_le_bytes([raw[o], raw[o + 1]]);
        let size = rd_u32(0) as usize;
        if size < 40 || size > raw.len() {
            return Ok(None);
        }
        let width = rd_i32(4);
        let height = rd_i32(8);
        let bpp = rd_u16(14) as usize;
        let compression = rd_u32(16);
        if width <= 0 || height == 0 || width > 20000 || height.abs() > 20000 {
            return Ok(None);
        }
        if (compression != 0 && compression != 3) || (bpp != 24 && bpp != 32) {
            return Ok(None);
        }
        let w = width as usize;
        let top_down = height < 0;
        let h = height.unsigned_abs() as usize;
        let clr_used = rd_u32(32) as usize;
        // BI_BITFIELDS：40 字节头后面紧跟三个掩码。掩码不是标准 BGRA 的面宽太杂，
        // 先只认真正常见的这一种，其余宁可不记也不要记成花屏。
        let mut offset = size + clr_used * 4;
        if compression == 3 {
            if raw.len() < 52 {
                return Ok(None);
            }
            let (r, g, b) = (rd_u32(40), rd_u32(44), rd_u32(48));
            if (r, g, b) != (0x00FF_0000, 0x0000_FF00, 0x0000_00FF) {
                return Ok(None);
            }
            offset += 12;
        }
        let stride = ((w * bpp + 31) / 32) * 4;
        if offset + stride * h > raw.len() {
            return Ok(None);
        }
        let mut rgba = vec![0u8; w * h * 4];
        // 32 位图里第 4 个字节通常不是 alpha（System.Drawing、部分旧程序留全 0）。
        // 先把像素拷出来，再判断这些 0 是「真的全透明」还是「根本没填」。
        for y in 0..h {
            let sy = if top_down { y } else { h - 1 - y };
            let row = offset + sy * stride;
            for x in 0..w {
                let s = row + x * (bpp / 8);
                let d = (y * w + x) * 4;
                rgba[d] = raw[s + 2];
                rgba[d + 1] = raw[s + 1];
                rgba[d + 2] = raw[s];
                rgba[d + 3] = if bpp == 32 { raw[s + 3] } else { 255 };
            }
        }
        if bpp == 32 && rgba.chunks(4).all(|p| p[3] == 0) {
            // alpha 全 0 说明这张图没带透明信息（而不是整张全透明），补成不透明，
            // 否则粘出来的图在页面上是一片空白。
            for p in rgba.chunks_mut(4) {
                p[3] = 255;
            }
        }
        Ok(Some(super::encode_png(&rgba, w as u32, h as u32)?))
    }

    /// 采到一条就告诉前端一次，卡片据此刷新——
    /// 比每 3 秒轮询一次舒服：复制完抬头就能看见，而空闲时一次 invoke 也没有。
    fn announce(app: &tauri::AppHandle, clip: Option<super::Clip>) {
        use tauri::Emitter;
        if let Some(c) = clip {
            let _ = app.emit("clip", c);
        }
    }

    fn capture() {
        let Some(app) = APP.get() else { return };
        let state = tauri::Manager::state::<crate::AppState>(app);
        let db = &state.db;
        if !super::recording(db) {
            return;
        }
        // 文本优先：复制一段带格式的文字时图片格式也在剪贴板上，
        // 但用户想要的一定是文字。
        if let Some(text) = read_text() {
            let h = super::fnv1a(&text);
            let skip = {
                let mut g = SUPPRESS.lock().unwrap();
                let was = *g == Some(h);
                if was {
                    *g = None;
                }
                was
            };
            if !skip {
                announce(app, super::record_text(db, &text).ok().flatten());
            }
            return;
        }
        if let Some(files) = read_files() {
            announce(app, super::record_files(db, &files).ok().flatten());
            return;
        }
        if let Some(png) = read_image() {
            announce(app, super::record_image(db, &png).ok().flatten());
        }
    }
}

// ---------------------------------------------------------------- 非 Windows 占位

#[cfg(not(windows))]
fn put_text(_t: &str) -> Result<(), String> {
    Err("剪贴板目前只实现了 Windows".into())
}
#[cfg(not(windows))]
fn put_files(_f: &[String]) -> Result<(), String> {
    Err("剪贴板目前只实现了 Windows".into())
}
#[cfg(not(windows))]
fn put_image(_p: &[u8]) -> Result<(), String> {
    Err("剪贴板目前只实现了 Windows".into())
}

#[cfg(windows)]
use win::{put_files, put_image, put_text};

/// 给 clipboard.copy 工具用的公开包装（与 copy_back 同一条底层路径）。
pub fn put_clipboard_text(text: &str) -> Result<(), String> {
    put_text(text)
}
pub fn put_clipboard_files(files: &[String]) -> Result<(), String> {
    put_files(files)
}
pub fn put_clipboard_image(png: &[u8]) -> Result<(), String> {
    put_image(png)
}

/// 按 id 取一条（clipboard.copy 按 id 把某条历史写回剪贴板要用）。
pub fn get(db: &Db, id: i64) -> Result<Option<Clip>, String> {
    let conn = db.lock()?;
    let mut stmt = conn
        .prepare(&format!("SELECT {COLS} FROM clips WHERE id=?1"))
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query(params![id]).map_err(|e| e.to_string())?;
    match rows.next().map_err(|e| e.to_string())? {
        Some(r) => Ok(Some(row_to_clip(r).map_err(|e| e.to_string())?)),
        None => Ok(None),
    }
}

// ---------------------------------------------------------------- PNG

#[cfg(windows)]
fn encode_png(rgba: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    crate::icons::encode_png(rgba, w, h)
}

#[cfg(windows)]
struct Rgba {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

#[cfg(windows)]
fn decode_png(bytes: &[u8]) -> Result<Rgba, String> {
    let dec = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => {
            let mut v = Vec::with_capacity(buf.len() / 3 * 4);
            for px in buf.chunks_exact(3) {
                v.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            v
        }
        other => return Err(format!("暂不支持这种 PNG 格式：{other:?}")),
    };
    Ok(Rgba {
        width: info.width,
        height: info.height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{migrate, Db};
    use std::path::PathBuf;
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
    fn classify_recognises_links_and_code() {
        assert_eq!(classify("https://example.com/a"), "link");
        assert_eq!(classify("fn main() {\n}\n"), "code");
        assert_eq!(classify("买咖啡豆"), "text");
    }

    #[test]
    fn same_text_twice_is_one_row_and_moves_to_top() {
        let db = mem();
        let a = record_text(&db, "买咖啡豆").unwrap().unwrap();
        record_text(&db, "别的东西").unwrap();
        let b = record_text(&db, "买咖啡豆").unwrap().unwrap();
        assert_eq!(a.id, b.id);
        assert!(b.created_at >= a.created_at);
        assert_eq!(list(&db, 50, None).unwrap().len(), 2);
    }

    #[test]
    fn empty_and_whitespace_are_ignored() {
        let db = mem();
        assert!(record_text(&db, "   \n ").unwrap().is_none());
        assert!(record_text(&db, "").unwrap().is_none());
    }

    #[test]
    fn pin_keeps_item_out_of_clear() {
        let db = mem();
        let a = record_text(&db, "要留着的").unwrap().unwrap();
        record_text(&db, "可以清的").unwrap();
        assert!(pin(&db, a.id, Some(true)).unwrap());
        assert_eq!(clear_unpinned(&db).unwrap(), 1);
        let left = list(&db, 50, None).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].content.as_deref(), Some("要留着的"));
    }

    #[test]
    fn delete_many_removes_selected_only_and_tolerates_repeats_and_missing() {
        let db = mem();
        let a = record_text(&db, "第一条").unwrap().unwrap();
        let b = record_text(&db, "第二条").unwrap().unwrap();
        let c = record_text(&db, "第三条").unwrap().unwrap();
        // 重复 id 只算一次；不存在的 id 跳过不算错；没选中的留着。
        let n = delete_many(&db, &[a.id, a.id, 999_999, c.id]).unwrap();
        assert_eq!(n, 2);
        let left = list(&db, 50, None).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, b.id);
        assert_eq!(delete_many(&db, &[]).unwrap(), 0);
        assert_eq!(delete_many(&db, &[a.id]).unwrap(), 0);
    }
}
