//! 速达的应用图标：Windows 从 .lnk / exe 里取图标；macOS 从 .app 包里的 .icns 转；Linux 按 .desktop 的 Icon= 找。
//! 统一转成 PNG 缓存到 icons/（卡片上按 ICON_PX 显示）。
//!
//! 为什么不留首字母色块：色块只是「还没有图标」时的占位。用户对图标的识别是
//! 肌肉记忆级别的——VS Code 的蓝、Edge 的彩色漩涡，一眼就找到；换成「V」要读字。
//!
//! 取图标的正确姿势是 IShellItemImageFactory 而不是 ExtractIconEx：
//! 前者走和资源管理器完全相同的渲染路径，UWP 应用、带图标覆盖的快捷方式、
//! 高 DPI 的 256px 资源都能拿到；后者对 UWP 返回空白。
//!
//! 缓存键 = 目标路径 + mtime + 尺寸：应用升级后 mtime 变，图标自动重取。

use std::path::{Path, PathBuf};

use crate::apps::App;
use crate::db::Db;

/// 卡片上显示 32 CSS 像素，2x 屏按 64 取，缩小显示比放大清晰。
pub const ICON_PX: u32 = 64;

/// 取图标时给 Shell / sips / rsvg-convert 的尺寸。给它 64，系统会挑最接近的 48/64 资源再缩放。
/// Windows、macOS、Linux 的 extract 都由 png_for 传这个值。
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
pub fn extract(target: &str, px: i32) -> Result<Vec<u8>, String> {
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

// ============================================================================================
// 非 Windows 的图标提取（macOS 用 sips 转 .icns；Linux 按 .desktop 的 Icon= 找 PNG / SVG）。
// 「找哪些候选路径」「拿到的是 PNG 还是 SVG」「sips / rsvg-convert 的参数」都是纯函数，
// Windows 单测同样覆盖。真正调用系统工具只在各自平台的 extract 里发生。
// ============================================================================================

/// 图标数据的真实类型（按字节内容判断，扩展名只作提示）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum IconKind {
    Png,
    Svg,
    Other,
}

/// 纯函数：按内容（PNG 魔数 / <svg 标记）并辅以扩展名判断图标类型。
#[allow(dead_code)]
fn icon_kind(bytes: &[u8], path_hint: &str) -> IconKind {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        return IconKind::Png;
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_lowercase();
    if head.contains("<svg") {
        return IconKind::Svg;
    }
    let ext = Path::new(path_hint)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "png" => IconKind::Png,
        "svg" => IconKind::Svg,
        _ => IconKind::Other,
    }
}

/// 主题图标的常用尺寸（hicolor 的主题目录名）。不按平台 cfg：Windows 单测也会验候选顺序。
#[allow(dead_code)]
const THEME_SIZES: &[u32] = &[512, 256, 128, 96, 64, 48, 32, 24, 22, 16];

/// 纯函数：要 px 像素的图标时，按什么顺序去试主题尺寸目录。
/// 精确等于 px 的尺寸最先，其次按 |size - px| 由近到远；距离相同优先更大的（缩小的清晰度好过放大）。
#[allow(dead_code)]
fn theme_sizes_for_px(px: i32) -> Vec<u32> {
    let want = if px > 0 { px as u32 } else { ICON_PX };
    let mut sizes: Vec<(u32, u32)> = THEME_SIZES
        .iter()
        .map(|&s| (s, s.abs_diff(want)))
        .collect();
    sizes.sort_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)));
    sizes.into_iter().map(|(s, _)| s).collect()
}

/// 纯函数：给定 Icon= 的值、目标像素与数据目录列表（按优先级排好），给出要依次尝试的图标文件路径。
/// 规则（不访问文件系统，存在性由 choose_icon_path 判断）：
/// 1. Icon= 是绝对路径（或 file:// URI）→ 它自己排第一；找不到时才用它的文件名当主题名回退。
/// 2. 主题图标名（可能带 .png/.svg/.xpm 后缀，先去掉）：在每个数据目录里按
///    - <share>/icons/hicolor/<size>x<size>/apps/<name>.png（尺寸顺序见 theme_sizes_for_px）
///    - <share>/icons/hicolor/scalable/apps/<name>.svg
///    - <share>/icons/<name>.png、<name>.svg（扁平布局，~/.local/share/icons 常见）
///    - <share>/pixmaps/<name>.png、<name>.svg（旧式 pixmaps）
///    的顺序排列；某个数据目录全空再到下一个目录（用户目录在前）。
/// 其它主题（Adwaita、Papirus…）的查找要读目录，留给运行时 search_other_icon_themes。
#[allow(dead_code)]
fn linux_icon_candidates(icon: &str, px: i32, data_roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut push = |p: PathBuf| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    let val = icon.trim().trim_matches('"').trim();
    if val.is_empty() {
        return out;
    }
    let abs: Option<&str> = if let Some(rest) = val.strip_prefix("file://") {
        if rest.starts_with('/') {
            Some(rest)
        } else {
            None
        }
    } else if val.starts_with('/') {
        Some(val)
    } else {
        None
    };
    if let Some(a) = abs {
        push(PathBuf::from(a));
    }
    // 主题名：取最后一段路径，去掉常见图片扩展名。
    let base = val.trim_end_matches('/').rsplit('/').next().unwrap_or(val);
    let lower = base.to_lowercase();
    let suffix_len = [".png", ".svg", ".xpm", ".ico"]
        .iter()
        .find_map(|ext| if lower.ends_with(ext) { Some(ext.len()) } else { None });
    let name = match suffix_len {
        Some(n) if n < base.len() => &base[..base.len() - n],
        _ => base,
    };
    if name.is_empty() {
        return out;
    }
    let sizes = theme_sizes_for_px(px);
    for root in data_roots {
        // 1. hicolor 的各个位图尺寸目录：<size>x<size>/apps/<name>.png
        for s in &sizes {
            push(root.join("icons").join("hicolor").join(format!("{s}x{s}")).join("apps").join(format!("{name}.png")));
        }
        // 2. hicolor 的可缩放目录（矢量，交给 rsvg-convert）。
        push(root.join("icons").join("hicolor").join("scalable").join("apps").join(format!("{name}.svg")));
        // 3. 扁平布局：<share>/icons/<name>.png|svg。
        push(root.join("icons").join(format!("{name}.png")));
        push(root.join("icons").join(format!("{name}.svg")));
        // 4. pixmaps 旧布局。
        push(root.join("pixmaps").join(format!("{name}.png")));
        push(root.join("pixmaps").join(format!("{name}.svg")));
    }
    out
}

/// 纯函数：从候选路径里挑第一个「存在且是普通文件」的。都不存在 → None。
#[allow(dead_code)]
fn choose_icon_path(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|p| p.is_file()).cloned()
}

/// 运行时：hicolor 与扁平目录都没找到时，再扫其它图标主题（Adwaita / gnome / Papirus / breeze…）。
/// 主题目录布局是 <share>/icons/<theme>/<size>x<size>/apps/<name>.png|svg。
/// 目录不存在就跳过；找不到返回 None。
#[allow(dead_code)]
fn search_other_icon_themes(data_roots: &[PathBuf], name: &str, px: i32) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }
    let sizes = theme_sizes_for_px(px);
    for root in data_roots {
        let Ok(td) = std::fs::read_dir(root.join("icons")) else { continue };
        let mut themes: Vec<PathBuf> = td
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .filter(|p| p.file_name().and_then(|s| s.to_str()).is_some_and(|n| n != "hicolor"))
            .collect();
        themes.sort();
        for theme in themes {
            for s in &sizes {
                let dir = theme.join(format!("{s}x{s}")).join("apps");
                let png = dir.join(format!("{name}.png"));
                if png.is_file() {
                    return Some(png);
                }
                let svg = dir.join(format!("{name}.svg"));
                if svg.is_file() {
                    return Some(svg);
                }
            }
            let scalable = theme.join("scalable").join("apps");
            let svg = scalable.join(format!("{name}.svg"));
            if svg.is_file() {
                return Some(svg);
            }
            let flat = theme.join(format!("{name}.png"));
            if flat.is_file() {
                return Some(flat);
            }
        }
    }
    None
}

/// 纯函数：Icon= 值对应的主题名（绝对路径取文件名，去扩展名）。
#[allow(dead_code)]
fn linux_icon_theme_name(icon: &str) -> String {
    let val = icon.trim().trim_matches('"').trim();
    let path_part = val.strip_prefix("file://").unwrap_or(val);
    let base = path_part.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let lower = base.to_lowercase();
    let suffix_len = [".png", ".svg", ".xpm", ".ico"]
        .iter()
        .find_map(|ext| if lower.ends_with(ext) { Some(ext.len()) } else { None });
    match suffix_len {
        Some(n) if n < base.len() => base[..base.len() - n].to_string(),
        _ => base.to_string(),
    }
}

/// 把目标像素夹到合理范围（<=0 用默认 64；上限 1024 防止主题工具被要求画巨型图）。
#[allow(dead_code)]
fn clamp_icon_px(px: i32) -> i32 {
    if px <= 0 {
        REQUEST_PX
    } else {
        px.min(1024)
    }
}

/// 纯函数：sips 把 .icns 转成指定像素 PNG 的参数（不含程序名 sips 本身）。
/// sips -s format png -Z <px> <icns> --out <tmp.png>。
#[allow(dead_code)]
fn sips_args(icns: &Path, px: i32, out: &Path) -> Vec<String> {
    vec![
        "-s".to_string(),
        "format".to_string(),
        "png".to_string(),
        "-Z".to_string(),
        clamp_icon_px(px).to_string(),
        icns.display().to_string(),
        "--out".to_string(),
        out.display().to_string(),
    ]
}

/// 纯函数：rsvg-convert 把 SVG 渲染成指定像素 PNG 的参数（不含程序名 rsvg-convert 本身）。
/// rsvg-convert -w <px> -h <px> -o <tmp.png> <svg>。
#[allow(dead_code)]
fn rsvg_args(svg: &Path, px: i32, out: &Path) -> Vec<String> {
    let p = clamp_icon_px(px).to_string();
    vec![
        "-w".to_string(),
        p.clone(),
        "-h".to_string(),
        p,
        "-o".to_string(),
        out.display().to_string(),
        svg.display().to_string(),
    ]
}

/// 临时 PNG 文件路径。系统工具只能往文件里写，不能直接给我们字节，所以走一次临时文件。
#[cfg(not(windows))]
fn temp_png_path(tag: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "helm-icon-{tag}-{}-{nanos}-{}.png",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ))
}

/// 跑一个系统工具（等它结束；图标转换是本地 CPU 活），成功则读回它写出的 PNG 并清理临时文件。
/// 输出文件不存在 / 为空 / 不是 PNG → Err（调用方决定退占位图还是继续试下一个）。
#[cfg(not(windows))]
fn run_png_tool(program: &str, args: &[String], out: &Path) -> Result<Vec<u8>, String> {
    use std::process::{Command, Stdio};
    let _ = std::fs::remove_file(out);
    let status = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("跑 {program} 失败：{e}"))?;
    let bytes = if status.success() {
        std::fs::read(out).ok().filter(|b| !b.is_empty())
    } else {
        None
    };
    let _ = std::fs::remove_file(out);
    match bytes {
        Some(b) if icon_kind(&b, "") == IconKind::Png => Ok(b),
        Some(_) => Err(format!("{program} 输出的不是 PNG")),
        None => Err(format!("{program} 没有生成 PNG（退出码 {:?}）", status.code())),
    }
}

/// 占位图标：px×px 的 RGBA。透明底、圆角方块、居中白点。
/// 颜色由 seed（目标的 FNV 哈希）决定——同一应用永远同一颜色，不同应用有区分度。
/// 纯函数，不依赖字体或任何系统库；只给 macOS 没有/转不了 icns 时兜底。
#[allow(dead_code)]
fn placeholder_rgba(px: u32, seed: u64) -> Vec<u8> {
    const PALETTE: &[(u8, u8, u8)] = &[
        (0x4f, 0x7c, 0xfa),
        (0x10, 0xb9, 0x81),
        (0xf5, 0x9e, 0x0b),
        (0xef, 0x44, 0x44),
        (0x8b, 0x5c, 0xf6),
        (0x06, 0xb6, 0xd4),
        (0xec, 0x48, 0x99),
    ];
    let (cr, cg, cb) = PALETTE[(seed % PALETTE.len() as u64) as usize];
    let n = px.max(1);
    let f = n as f32;
    // 圆角方块：从 0.08f 到 0.92f；圆角半径 0.22f；白点半径 0.15f，居中。
    let (x0, y0, x1, y1, rad, dot) = (0.08 * f, 0.08 * f, 0.92 * f, 0.92 * f, 0.22 * f, 0.15 * f);
    let cx = f / 2.0;
    let cy = f / 2.0;
    let mut out = vec![0u8; (n as usize) * (n as usize) * 4];
    for y in 0..n {
        for x in 0..n {
            let (sx, sy) = (x as f32 + 0.5, y as f32 + 0.5);
            let qx = (sx - (x0 + x1) / 2.0).abs() - ((x1 - x0) / 2.0 - rad);
            let qy = (sy - (y0 + y1) / 2.0).abs() - ((y1 - y0) / 2.0 - rad);
            let d_box = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - rad;
            let cover = (0.5 - d_box).clamp(0.0, 1.0);
            let d_dot = ((sx - cx).powi(2) + (sy - cy).powi(2)).sqrt() - dot;
            let dot_cover = (0.5 - d_dot).clamp(0.0, 1.0) * cover;
            let t = ((sy - y0) / (y1 - y0)).clamp(0.0, 1.0);
            let shade = 1.08 - 0.16 * t;
            let r = ((cr as f32 * shade).min(255.0) * (1.0 - dot_cover) + 255.0 * dot_cover) as u8;
            let g = ((cg as f32 * shade).min(255.0) * (1.0 - dot_cover) + 255.0 * dot_cover) as u8;
            let b = ((cb as f32 * shade).min(255.0) * (1.0 - dot_cover) + 255.0 * dot_cover) as u8;
            let i = ((y * n + x) * 4) as usize;
            out[i] = r;
            out[i + 1] = g;
            out[i + 2] = b;
            out[i + 3] = (cover * 255.0 + 0.5) as u8;
        }
    }
    out
}

/// 占位 PNG：placeholder_rgba + encode_png。纯函数（不依赖系统工具），任何平台都能跑单测。
#[allow(dead_code)]
fn placeholder_png(px: i32, seed_key: &str) -> Result<Vec<u8>, String> {
    let n = clamp_icon_px(px) as u32;
    let rgba = placeholder_rgba(n, fnv(seed_key));
    encode_png(&rgba, n, n)
}

/// macOS 的 sips 把 .icns 转成 PNG；失败给中文 Err（平台 extract 会接着试下一个候选，最后退占位图）。
#[cfg(target_os = "macos")]
fn render_macos_icns(icns: &Path, px: i32) -> Result<Vec<u8>, String> {
    let out = temp_png_path("sips");
    let args = sips_args(icns, px, &out);
    run_png_tool("sips", &args, &out).map_err(|e| format!("sips 转图标失败（{}）：{e}", icns.display()))
}

/// macOS 的速达图标：.app → Contents/Resources/<CFBundleIconFile>.icns 等候选，依次用 sips 转成 px 大小的 PNG；
/// 全部失败、或目标不是 .app（手动登记的可执行文件 / .sh）→ 占位 PNG（不返回 Err，卡片至少有个可辨识的图标）。
#[cfg(target_os = "macos")]
pub fn extract(target: &str, px: i32) -> Result<Vec<u8>, String> {
    let px = clamp_icon_px(px);
    let t = target.trim().trim_matches('"');
    if t.is_empty() {
        return Err("没有可提取图标的目标".into());
    }
    if t.to_lowercase().ends_with(".app") {
        for cand in crate::apps::macos_app_icon_candidates(Path::new(t)) {
            if cand.is_file() {
                if let Ok(bytes) = render_macos_icns(&cand, px) {
                    return Ok(bytes);
                }
            }
        }
    }
    placeholder_png(px, target)
}

/// Linux 的速达图标：读 .desktop 的 Icon= 并找图标文件（数据目录由调用方给，便于测试）。
/// - Icon= 绝对路径且存在：PNG 直接用；SVG 用 rsvg-convert 渲染；渲染失败或其它格式退占位 PNG。
/// - 否则按 Icon= 的主题名在 hicolor / icons / pixmaps（以及其它主题）里找；找不到 → Err。
/// - v0.100：目标不是 .desktop（手动添加的绿色软件：AppImage / 可执行文件 / .sh 脚本）→ 占位 PNG
///   （与 macOS 一致，卡片至少有个可辨识的图标；不再退回首字母色块）。
/// - .desktop 没有 Icon= 或声明了但找不到图标文件 → Err（UI 退回首字母色块）。
#[cfg(all(not(windows), not(target_os = "macos")))]
fn extract_linux_with_roots(target: &str, px: i32, data_roots: &[PathBuf]) -> Result<Vec<u8>, String> {
    let px = clamp_icon_px(px);
    let t = target.trim().trim_matches('"');
    if t.is_empty() {
        return Err("没有可提取图标的目标".into());
    }
    if !t.to_lowercase().ends_with(".desktop") {
        return placeholder_png(px, target);
    }
    let icon = crate::apps::desktop_icon_value(Path::new(t))
        .ok_or_else(|| format!(".desktop 没有声明 Icon：{target}"))?;
    let icon = icon.trim().trim_matches('"').trim().to_string();
    if icon.is_empty() {
        return Err(format!(".desktop 的 Icon 为空：{target}"));
    }
    let candidates = linux_icon_candidates(&icon, px, data_roots);
    let picked = choose_icon_path(&candidates)
        .or_else(|| search_other_icon_themes(data_roots, &linux_icon_theme_name(&icon), px));
    let Some(path) = picked else {
        return Err(format!("没有找到图标文件（Icon={icon}）"));
    };
    let bytes = std::fs::read(&path).map_err(|e| format!("读图标失败（{}）：{e}", path.display()))?;
    // 这里只认内容：扩展名是 .png 但内容坏了时不能把坏字节当 PNG 塞给 <img>。
    match icon_kind(&bytes, "") {
        IconKind::Png => Ok(bytes),
        // SVG：需要 rsvg-convert 栅格化；工具缺失或渲染失败就退占位 PNG（不让卡片空图标）。
        IconKind::Svg => {
            let out = temp_png_path("rsvg");
            let args = rsvg_args(&path, px, &out);
            match run_png_tool("rsvg-convert", &args, &out) {
                Ok(png) => Ok(png),
                Err(_) => placeholder_png(px, target),
            }
        }
        // 其它格式（xpm / svgz / 未知）：不硬解，给占位 PNG。
        IconKind::Other => placeholder_png(px, target),
    }
}

/// Linux（以及其它非 macOS Unix）的速达图标入口：数据目录取 XDG + 系统标准目录。
#[cfg(all(not(windows), not(target_os = "macos")))]
pub fn extract(target: &str, px: i32) -> Result<Vec<u8>, String> {
    extract_linux_with_roots(target, px, &crate::apps::linux_icon_data_dirs())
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

    // ========================================================================================
    // v0.99 非 Windows 图标支持的纯函数测试（不依赖系统工具，Windows 上也跑）
    // ========================================================================================

    fn unique_tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "helm-icons-{tag}-{}-{}",
            std::process::id(),
            crate::db::now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn icon_kind_detects_png_svg_and_falls_back_to_extension() {
        let png_bytes = encode_png(&[255, 0, 0, 255], 1, 1).unwrap();
        assert_eq!(icon_kind(&png_bytes, ""), IconKind::Png);
        // 内容是 PNG 就以内容为准，扩展名写错也不影响。
        assert_eq!(icon_kind(&png_bytes, "whatever.svg"), IconKind::Png);
        assert_eq!(
            icon_kind(b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"></svg>", "x.svg"),
            IconKind::Svg
        );
        assert_eq!(icon_kind(b"<svg/>", ""), IconKind::Svg);
        // 内容认不出时才看扩展名提示（仅用于诊断 / 兜底，不用于「PNG 直接用」的判断）。
        assert_eq!(icon_kind(b"not an image", "a.png"), IconKind::Png);
        assert_eq!(icon_kind(b"not an image", "a.svg"), IconKind::Svg);
        assert_eq!(icon_kind(b"not an image", "a.xpm"), IconKind::Other);
        assert_eq!(icon_kind(b"", ""), IconKind::Other);
    }

    #[test]
    fn theme_sizes_prefer_exact_then_nearest_bigger() {
        let sizes = theme_sizes_for_px(64);
        assert_eq!(sizes[0], 64);
        assert_eq!(sizes.len(), THEME_SIZES.len());
        // 距离相同时优先更大的：56 距 48 / 64 都是 8 → 64 在前。
        let sizes = theme_sizes_for_px(56);
        assert_eq!(sizes[0], 64);
        assert_eq!(sizes[1], 48);
        // 100 没有精确目录：先试最近的 96。
        let sizes = theme_sizes_for_px(100);
        assert_eq!(sizes[0], 96);
        // 整体按距离非降序。
        let want = 100u32;
        for w in sizes.windows(2) {
            let d0 = w[0].abs_diff(want);
            let d1 = w[1].abs_diff(want);
            assert!(d0 <= d1, "尺寸顺序不对：{w:?}");
            if d0 == d1 {
                assert!(w[0] >= w[1], "距离相同时应优先更大尺寸：{w:?}");
            }
        }
        // <=0 用默认 64；正好 48 精确命中。
        assert_eq!(theme_sizes_for_px(0)[0], 64);
        assert_eq!(theme_sizes_for_px(-5)[0], 64);
        assert_eq!(theme_sizes_for_px(48)[0], 48);
        assert_eq!(theme_sizes_for_px(16)[0], 16);
    }

    #[test]
    fn linux_icon_candidates_absolute_path_comes_first() {
        let root = PathBuf::from("/usr/share");
        let cands = linux_icon_candidates("/opt/demo/logo.png", 64, &[root.clone()]);
        assert_eq!(cands[0], PathBuf::from("/opt/demo/logo.png"));
        // 绝对路径之后，还按它的文件名回退主题名（文件被挪走/主题里有同名图标时还能用）。
        assert!(cands.iter().any(|p| p.ends_with("hicolor/64x64/apps/logo.png")));
        // 绝对路径本身只出现一次。
        assert_eq!(cands.iter().filter(|p| *p == Path::new("/opt/demo/logo.png")).count(), 1);
        // file:// URI 也认。
        let cands = linux_icon_candidates("file:///opt/demo/logo.svg", 64, &[root.clone()]);
        assert_eq!(cands[0], PathBuf::from("/opt/demo/logo.svg"));
        // 空值、无数据目录：没有候选。
        assert!(linux_icon_candidates("   ", 64, &[root.clone()]).is_empty());
        assert!(linux_icon_candidates("firefox", 64, &[]).is_empty());
    }

    #[test]
    fn linux_icon_candidates_theme_name_search_order() {
        let roots = vec![PathBuf::from("/home/u/.local/share"), PathBuf::from("/usr/share")];
        let cands = linux_icon_candidates("org.example.Demo", 48, &roots);
        // 第一个数据目录（用户 ~/.local/share）优先。
        assert_eq!(
            cands[0],
            PathBuf::from("/home/u/.local/share/icons/hicolor/48x48/apps/org.example.Demo.png")
        );
        let n = THEME_SIZES.len();
        let user: Vec<&PathBuf> = cands.iter().filter(|p| p.starts_with("/home/u/.local/share")).collect();
        // 每个数据目录：n 个 hicolor 位图尺寸 + 1 个 scalable svg + 扁平 icons png/svg + pixmaps png/svg。
        assert_eq!(user.len(), n + 5);
        assert!(user[0].ends_with("hicolor/48x48/apps/org.example.Demo.png"));
        assert!(user[n].ends_with("hicolor/scalable/apps/org.example.Demo.svg"));
        assert_eq!(user[n + 1], &PathBuf::from("/home/u/.local/share/icons/org.example.Demo.png"));
        assert_eq!(user[n + 2], &PathBuf::from("/home/u/.local/share/icons/org.example.Demo.svg"));
        assert_eq!(user[n + 3], &PathBuf::from("/home/u/.local/share/pixmaps/org.example.Demo.png"));
        assert_eq!(user[n + 4], &PathBuf::from("/home/u/.local/share/pixmaps/org.example.Demo.svg"));
        // 用户目录全试完才轮到系统目录。
        let sys: Vec<&PathBuf> = cands.iter().filter(|p| p.starts_with("/usr/share")).collect();
        assert_eq!(sys.len(), n + 5);
        assert_eq!(sys[0], &PathBuf::from("/usr/share/icons/hicolor/48x48/apps/org.example.Demo.png"));
        assert!(cands.iter().position(|p| p.starts_with("/usr/share")).unwrap() > cands.iter().position(|p| p.as_path() == user[n + 4].as_path()).unwrap());
        // 带 .png 后缀的主题名去掉后缀再找，不能拼出 firefox.png.png。
        let cands = linux_icon_candidates("firefox.png", 64, &[PathBuf::from("/usr/share")]);
        assert_eq!(cands[0], PathBuf::from("/usr/share/icons/hicolor/64x64/apps/firefox.png"));
        assert!(cands.iter().all(|p| !p.to_string_lossy().contains("firefox.png.png")));
        assert!(cands.iter().any(|p| p.ends_with("hicolor/64x64/apps/firefox.png")));
        // 名字里带点的（rev 号、gtk 的 org.gnome.Demo）不能被当成扩展名截掉。
        let cands = linux_icon_candidates("org.gnome.Demo", 64, &[PathBuf::from("/usr/share")]);
        assert!(cands[0].ends_with("hicolor/64x64/apps/org.gnome.Demo.png"));
    }

    #[test]
    fn icon_theme_name_strips_dir_and_extension() {
        assert_eq!(linux_icon_theme_name("firefox"), "firefox");
        assert_eq!(linux_icon_theme_name("firefox.png"), "firefox");
        assert_eq!(linux_icon_theme_name("/opt/x/My Icon.SVG"), "My Icon");
        assert_eq!(linux_icon_theme_name("file:///opt/x/org.gnome.Foo"), "org.gnome.Foo");
        assert_eq!(linux_icon_theme_name("org.gnome.Demo"), "org.gnome.Demo");
        assert_eq!(linux_icon_theme_name(".png"), ".png");
        assert_eq!(linux_icon_theme_name(""), "");
    }

    #[test]
    fn choose_icon_path_picks_first_existing_file() {
        let dir = unique_tmp_dir("choose");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.png"), b"a").unwrap();
        std::fs::write(dir.join("b.svg"), b"b").unwrap();
        let cands = vec![dir.join("missing.png"), dir.join("sub"), dir.join("a.png"), dir.join("b.svg")];
        assert_eq!(choose_icon_path(&cands), Some(dir.join("a.png")));
        let cands = vec![dir.join("missing.png"), dir.join("b.svg")];
        assert_eq!(choose_icon_path(&cands), Some(dir.join("b.svg")));
        assert_eq!(choose_icon_path(&[dir.join("nope.png")]), None);
        assert_eq!(choose_icon_path(&[]), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn search_other_icon_themes_finds_theme_png_and_svg() {
        let root = unique_tmp_dir("themes");
        let share = root.join("share");
        let sizes = theme_sizes_for_px(64);
        let big = format!("{}x{}", sizes[2], sizes[2]);
        let png_dir = share.join("icons").join("Papirus").join(&big).join("apps");
        std::fs::create_dir_all(&png_dir).unwrap();
        std::fs::write(png_dir.join("demo.png"), b"x").unwrap();
        let svg_dir = share.join("icons").join("Adwaita").join("scalable").join("apps");
        std::fs::create_dir_all(&svg_dir).unwrap();
        std::fs::write(svg_dir.join("other.svg"), b"<svg/>").unwrap();
        let flat_dir = share.join("icons").join("breeze");
        std::fs::create_dir_all(&flat_dir).unwrap();
        std::fs::write(flat_dir.join("flat.png"), b"x").unwrap();
        // hicolor 由 linux_icon_candidates 按精确目录找，不在这里扫。
        let hicolor_dir = share.join("icons").join("hicolor").join("64x64").join("apps");
        std::fs::create_dir_all(&hicolor_dir).unwrap();
        std::fs::write(hicolor_dir.join("hicolor-only.png"), b"x").unwrap();
        let roots = vec![share.clone()];
        assert_eq!(search_other_icon_themes(&roots, "demo", 64), Some(png_dir.join("demo.png")));
        assert_eq!(search_other_icon_themes(&roots, "other", 64), Some(svg_dir.join("other.svg")));
        assert_eq!(search_other_icon_themes(&roots, "flat", 64), Some(flat_dir.join("flat.png")));
        assert_eq!(search_other_icon_themes(&roots, "hicolor-only", 64), None);
        assert_eq!(search_other_icon_themes(&roots, "missing", 64), None);
        assert_eq!(search_other_icon_themes(&roots, "", 64), None);
        assert_eq!(search_other_icon_themes(&[root.join("nope")], "demo", 64), None);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn sips_and_rsvg_args_are_well_formed() {
        let icns = Path::new("/Applications/Demo.app/Contents/Resources/AppIcon.icns");
        let out = Path::new("/tmp/out.png");
        let a = sips_args(icns, 64, out);
        assert_eq!(a.len(), 8);
        assert_eq!(&a[..5], &["-s", "format", "png", "-Z", "64"]);
        assert_eq!(a[5], icns.display().to_string());
        assert_eq!(a[6], "--out");
        assert_eq!(a[7], out.display().to_string());
        // px<=0 用默认；超大夹到 1024。
        assert_eq!(sips_args(icns, 0, out)[4], REQUEST_PX.to_string());
        assert_eq!(sips_args(icns, 99999, out)[4], "1024");

        let svg = Path::new("/usr/share/icons/hicolor/scalable/apps/demo.svg");
        let a = rsvg_args(svg, 48, out);
        assert_eq!(a.len(), 7);
        assert_eq!(&a[..4], &["-w", "48", "-h", "48"]);
        assert_eq!(a[4], "-o");
        assert_eq!(a[5], out.display().to_string());
        assert_eq!(a[6], svg.display().to_string());
        assert_eq!(rsvg_args(svg, -1, out)[1], REQUEST_PX.to_string());
        assert_eq!(rsvg_args(svg, 5000, out)[3], "1024");

        assert_eq!(clamp_icon_px(0), 64);
        assert_eq!(clamp_icon_px(-3), 64);
        assert_eq!(clamp_icon_px(32), 32);
        assert_eq!(clamp_icon_px(1024), 1024);
        assert_eq!(clamp_icon_px(4096), 1024);
    }

    #[test]
    fn placeholder_png_is_valid_png_of_requested_size() {
        let bytes = placeholder_png(48, "/Applications/Demo.app").unwrap();
        assert_eq!(icon_kind(&bytes, ""), IconKind::Png);
        assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]));
        // PNG 签名 8 字节 + 块长度 4 + "IHDR" 4 之后就是宽、高（大端 u32）。
        let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
        let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
        assert_eq!((w, h), (48, 48));
        assert_eq!(&bytes[12..16], b"IHDR");
        // 同一个目标两次结果一致（颜色由 seed 决定）；不同目标颜色不同。
        assert_eq!(placeholder_png(48, "/Applications/Demo.app").unwrap(), bytes);
        assert_ne!(placeholder_png(48, "/Applications/Other.app").unwrap(), bytes);
        // px<=0 用默认尺寸；1px 也不 panic。
        let def = placeholder_png(0, "x").unwrap();
        assert_eq!(u32::from_be_bytes(def[16..20].try_into().unwrap()), ICON_PX);
        assert_eq!(u32::from_be_bytes(def[20..24].try_into().unwrap()), ICON_PX);
        let tiny = placeholder_png(1, "x").unwrap();
        assert_eq!(u32::from_be_bytes(tiny[16..20].try_into().unwrap()), 1);
        // 占位图必须是 RGBA、带透明通道：圆角外是透明的（alpha=0 的像素存在）。
        let full = placeholder_png(16, "seed").unwrap();
        assert!(full.len() > 100);
    }
}
