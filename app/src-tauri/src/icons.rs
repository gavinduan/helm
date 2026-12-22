//! 速达的应用图标：从 .lnk / exe 里取 32×32 图标，转成 PNG 缓存到 icons/。
//!
//! 为什么不留首字母色块：色块只是「还没有图标」时的占位。用户对图标的识别是
//! 肌肉记忆级别的——VS Code 的蓝、Edge 的彩色漩涡，一眼就找到；换成「V」要读字。
//!
//! 取图标的正确姿势是 IShellItemImageFactory 而不是 ExtractIconEx：
//! 前者走和资源管理器完全相同的渲染路径，UWP 应用、带图标覆盖的快捷方式、
//! 高 DPI 的 256px 资源都能拿到；后者对 UWP 返回空白。
//!
//! 缓存键 = 目标路径 + mtime + 尺寸：应用升级后 mtime 变，图标自动重取。

use std::path::PathBuf;

use crate::apps::App;
use crate::db::Db;

/// 卡片上显示 32 CSS 像素，2x 屏按 64 取，缩小显示比放大清晰。
pub const ICON_PX: u32 = 64;

/// 取图标时给 Shell 的尺寸。给它 64，系统会挑最接近的 48/64 资源再缩放。
/// 非 Windows 下 extract 是返回 Err 的桩，这个常量没人用，但 png_for 里会传它。
const REQUEST_PX: i32 = 64;

fn icons_dir(db: &Db) -> PathBuf {
    let dir = db
        .path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
        .join("icons");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// FNV-1a：只为「同一个东西永远同一条缓存」，不参与安全判断。
fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn cache_key(target: &str) -> String {
    let mtime = std::fs::metadata(target)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{:016x}", fnv(&format!("{target}|{mtime}|{ICON_PX}")))
}

/// 拿一个应用的图标 PNG（磁盘缓存优先）。没有图标返回 None——
/// 前端会退回首字母色块，不是错误。
pub fn png_for(db: &Db, app: &App) -> Option<Vec<u8>> {
    let path = cached_path(db, &app.target);

    if let Ok(bytes) = std::fs::read(&path) {
        if !bytes.is_empty() {
            return Some(bytes);
        }
    }

    let bytes = match extract(&app.target, REQUEST_PX) {
        Ok(b) if !b.is_empty() => b,
        Ok(_) => {
            eprintln!("[helm] 图标为空：{}", app.target);
            return None;
        }
        Err(e) => {
            eprintln!("[helm] 图标失败 {}：{e}", app.target);
            return None;
        }
    };
    if std::fs::write(&path, &bytes).is_err() {
        // 写不进去也还能显示，只是下次要重取。
    }
    // 顺手把路径记进库，方便「图标在哪」这类排查；UI 不依赖它。
    if let Ok(conn) = db.lock() {
        let _ = conn.execute(
            "UPDATE apps SET icon_path=?2 WHERE id=?1",
            rusqlite::params![app.id, path.to_string_lossy()],
        );
    }
    Some(bytes)
}

/// 把 PNG 包成 data URL。前端 <img :src> 直接用，不需要 asset 协议和 CSP 例外。
pub fn data_url(db: &Db, app: &App) -> Option<String> {
    let bytes = png_for(db, app)?;
    Some(format!("data:image/png;base64,{}", b64(&bytes)))
}

pub fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(windows)]
fn extract(target: &str, px: i32) -> Result<Vec<u8>, String> {
    use std::mem::size_of;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HWND, SIZE};
    use windows::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS,
    };
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
    };

    unsafe {
        // 命令可能跑在任意线程上；成对初始化/反初始化，别假设主线程已经初始化过。
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let uninit = hr.is_ok();

        let wide: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None)
                .map_err(|e| format!("取图标失败：{e}"))?;

        let hbmp = factory
            .GetImage(
                SIZE { cx: px, cy: px },
                SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
            )
            .map_err(|e| format!("渲染图标失败：{e}"))?;

        // 用 GetDIBits 统一读像素：既支持 DIB section（带 alpha），也支持 DDB（alpha 缺失）。
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = px;
        bi.bmiHeader.biHeight = -px; // 负数 = 自上而下，省一次翻转
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB.0;

        let mut buf = vec![0u8; (px * px * 4) as usize];
        let screen = GetDC(HWND(0));
        let lines = GetDIBits(
            screen,
            hbmp,
            0,
            px as u32,
            Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
            &mut bi,
            DIB_RGB_COLORS,
        );
        let _ = ReleaseDC(HWND(0), screen);
        let _ = DeleteObject(hbmp);
        if uninit {
            CoUninitialize();
        }
        if lines == 0 {
            return Err("读图标像素失败".into());
        }

        // 返回的是 BGRA。Shell 的图标是预乘 alpha 的，直接当非预乘用会在
        // 深色背景上边缘发白——反乘一次还原。
        let mut any_alpha = false;
        for i in 0..(px * px) as usize {
            if buf[i * 4 + 3] != 0 {
                any_alpha = true;
                break;
            }
        }
        let mut rgba = Vec::with_capacity(buf.len());
        for i in 0..(px * px) as usize {
            let b = buf[i * 4];
            let g = buf[i * 4 + 1];
            let r = buf[i * 4 + 2];
            let a = if any_alpha { buf[i * 4 + 3] } else { 255 };
            if a == 255 || a == 0 {
                rgba.extend_from_slice(&[r, g, b, a]);
            } else {
                let fix = |c: u8| ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
                rgba.extend_from_slice(&[fix(r), fix(g), fix(b), a]);
            }
        }

        encode_png(&rgba, px as u32, px as u32)
    }
}

#[cfg(not(windows))]
fn extract(_target: &str, _px: i32) -> Result<Vec<u8>, String> {
    Err("图标提取目前只实现了 Windows".into())
}

pub fn encode_png(rgba: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// 缓存文件的全路径。排查「图标为什么不变」时用得上，UI 不依赖。
pub fn cached_path(db: &Db, target: &str) -> PathBuf {
    cached_path_key(db, &cache_key(target))
}

fn cached_path_key(db: &Db, key: &str) -> PathBuf {
    icons_dir(db).join(format!("{key}.png"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_reference() {
        assert_eq!(b64(b""), "");
        assert_eq!(b64(b"f"), "Zg==");
        assert_eq!(b64(b"fo"), "Zm8=");
        assert_eq!(b64(b"foo"), "Zm9v");
        assert_eq!(b64(b"foob"), "Zm9vYg==");
    }

    #[test]
    fn key_changes_with_target() {
        assert_ne!(cache_key("C:/a.lnk"), cache_key("C:/b.lnk"));
    }

    #[test]
    fn cached_path_lives_under_icons() {
        let dir = std::env::temp_dir().join(format!("helm-icons-{}", crate::db::now_ms()));
        let db = crate::db::open_at(&dir, true).expect("开库");
        let p = cached_path(&db, "C:/Program Files/Code/Code.exe");
        assert!(p.to_string_lossy().contains("icons"));
        assert!(p.extension().unwrap() == "png");
        std::fs::remove_dir_all(&dir).ok();
    }
}
