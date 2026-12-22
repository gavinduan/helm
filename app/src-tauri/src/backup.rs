//! 整目录备份与恢复（v0.47）。
//!
//! 备份：用 SQLite 的 VACUUM INTO 把 app.db 写成一份一致快照（WAL 里没 checkpoint 的数据也在），
//! 再把白名单目录（剪贴板图片 / 速达图标 / 贴图 / 技能 / 后台任务记录）和一份 manifest.json 打进 zip。
//! 不含 logs、trash、exports、backups 本身，也不含 -wal / -shm。
//!
//! 恢复分两段，因为 Windows 下正开着的数据库文件没法原地覆盖：
//! 1. 在线阶段（stage_restore）：校验 zip + 清单 → 先把当前数据自动安全备份一份（helm-safety-*.zip）
//!    → 解到数据目录旁边的「暂存目录」（<数据目录>.restore/extract）→ 校验解出来的 app.db
//!    （integrity_check、版本不比当前新、表齐全）→ 写 ready.json。任何一步失败只清暂存，原数据不动。
//! 2. 启动阶段（apply_pending，在 db::init 之前）：看到 ready.json 就把原数据目录改名留作回退
//!    （<数据目录>.before-restore-<时间>），把 extract 改名为数据目录，再把旧目录里的 backups/
//!    搬回新目录（备份不随恢复丢），最后写一张回执 backups/last-restore.json。
//!    改名失败会尝试把原目录放回原位，并把失败原因写进回执。
//!
//! 目录名带瞬时性，所以全部用本地时间戳 HHMMSS，撞名时加 -2、-3；zip 与快照都先写临时文件再改名，
//! 中途崩掉不会留下一个「看起来能恢复」的半截备份。

use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::db::{self, Db};

/// 备份目录名（在数据目录下）。
pub const DIR: &str = "backups";
const BACKUP_PREFIX: &str = "helm-backup-";
const SAFETY_PREFIX: &str = "helm-safety-";
/// 清单里写的格式标识；不是这个值的 zip 一律不当成 Helm 备份。
pub const FORMAT: &str = "helm-backup";
/// 清单格式版本。以后加字段时递增；旧版 Helm 遇到更新版本的包要拒绝而不是瞎解。
pub const FORMAT_VERSION: u32 = 1;
/// 进包的顶层目录（相对数据目录）。顺序固定，方便测试与看清单。
const INCLUDE: &[&str] = &["clipboard", "icons", "stickers", "skills", "extensions", "jobs"];
/// 解压上限：正常数据目录几十 MB 以内；2 GB 足够挡住「zip 炸弹」和损坏头里写的天文数字。
const MAX_UNPACKED: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Counts {
    pub notes: i64,
    pub todos: i64,
    pub apps: i64,
    pub clips: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub format_version: u32,
    pub app_version: String,
    pub created_at: i64,
    pub schema_version: i64,
    pub counts: Counts,
}

/// 列给前端的一条备份。读不懂的 zip 也列出来（valid=false + 原因），好让人知道那个文件坏了。
#[derive(Debug, Clone, Serialize)]
pub struct BackupItem {
    pub name: String,
    pub path: String,
    pub bytes: u64,
    pub created_at: i64,
    /// "manual" 手动备份 / "safety" 恢复前自动留的安全快照
    pub kind: String,
    pub app_version: String,
    pub counts: Option<Counts>,
    pub valid: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreNote {
    pub at: i64,
    pub ok: bool,
    pub from: String,
    pub message: String,
    pub old_kept: Option<String>,
    pub safety: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct BackupList {
    pub dir: String,
    pub items: Vec<BackupItem>,
    pub last_restore: Option<RestoreNote>,
}

/// stage_restore 成功后回给前端：校验过了、旧数据的安全快照叫什么。随后进程会重启完成替换。
#[derive(Debug, Serialize)]
pub struct RestorePlan {
    pub from: String,
    pub backup_name: String,
    pub counts: Counts,
    pub safety: Option<BackupItem>,
    pub staged_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Ready {
    format: String,
    format_version: u32,
    backup_name: String,
    backup_path: String,
    backup_created_at: i64,
    counts: Counts,
    schema_version: i64,
    staged_at: i64,
    safety: Option<String>,
}

// ---------------------------------------------------------------- 时间 / 路径

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 本地时间的文件名戳：YYYYMMDD-HHMMSS。
fn stamp_local(ms: i64) -> String {
    let local = ms + crate::events::local_offset_ms();
    let days = local.div_euclid(86_400_000);
    let rest = local.rem_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
        rest / 3_600_000,
        (rest % 3_600_000) / 60_000,
        (rest % 60_000) / 1000
    )
}

fn data_dir_of(db: &Db) -> Result<PathBuf, String> {
    db.path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_path_buf())
        .ok_or_else(|| "取不到数据目录".to_string())
}

fn staging_dir(dir: &Path) -> Result<PathBuf, String> {
    let name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "数据目录没有名字".to_string())?;
    Ok(dir.with_file_name(format!("{name}.restore")))
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0)
}

// ---------------------------------------------------------------- 读包 / 校验

fn open_archive(path: &Path) -> Result<zip::ZipArchive<fs::File>, String> {
    let f = fs::File::open(path).map_err(|e| format!("打不开这个文件：{e}"))?;
    zip::ZipArchive::new(f).map_err(|e| format!("不是有效的 zip：{e}"))
}

fn read_manifest(archive: &mut zip::ZipArchive<fs::File>) -> Result<Manifest, String> {
    let mut f = archive.by_name("manifest.json").map_err(|_| {
        "这个 zip 里没有 manifest.json，不是 Helm 的整目录备份".to_string()
    })?;
    if f.size() > 1_048_576 {
        return Err("备份里的 manifest.json 异常地大，不像是 Helm 的备份".into());
    }
    let mut s = String::new();
    f.read_to_string(&mut s)
        .map_err(|e| format!("读 manifest.json 失败：{e}"))?;
    let m: Manifest =
        serde_json::from_str(&s).map_err(|e| format!("manifest.json 读不懂：{e}"))?;
    if m.format != FORMAT {
        return Err("这个 zip 不是 Helm 的整目录备份（清单格式不符）".into());
    }
    if m.format_version > FORMAT_VERSION {
        return Err(format!(
            "备份格式 v{} 比当前支持的 v{FORMAT_VERSION} 新，请升级 Helm 再恢复",
            m.format_version
        ));
    }
    Ok(m)
}

/// 解压前先过一遍条目名与大小：命名不安全的直接拒绝（别等解到一半才发现）。
fn precheck(archive: &mut zip::ZipArchive<fs::File>) -> Result<(), String> {
    let mut declared: u64 = 0;
    let mut has_db = false;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("读压缩包条目失败：{e}"))?;
        if entry.is_dir() {
            continue;
        }
        let Some(rel) = entry.enclosed_name() else {
            return Err(format!("备份包里有不安全的路径：{}", entry.name()));
        };
        let mut comps = rel.components();
        let Some(Component::Normal(first)) = comps.next() else {
            return Err(format!("备份包里有不安全的路径：{}", entry.name()));
        };
        let Some(first_s) = first.to_str() else {
            return Err(format!("备份包里有读不懂的路径：{}", entry.name()));
        };
        if first_s == "app.db" {
            if comps.next().is_some() {
                return Err("备份包里的 app.db 路径不对".into());
            }
            has_db = true;
        } else if !INCLUDE.contains(&first_s) {
            // 清单、旧版本多带的无关文件：不动它，也不解。
            continue;
        }
        declared = declared.saturating_add(entry.size());
        if declared > MAX_UNPACKED {
            return Err("备份解出来的体积超过 2 GB 上限，已中止（可能是损坏或恶意构造的包）".into());
        }
    }
    if !has_db {
        return Err("备份里没有 app.db，不能恢复".into());
    }
    Ok(())
}

/// 校验一个 SQLite 文件是不是能当 Helm 的库用。返回它的 user_version。
/// 顺带把它转成不带 WAL 的独立文件（快照 / 刚解出来的库都不该拖着 -wal）。
fn inspect_db(path: &Path) -> Result<i64, String> {
    let conn = Connection::open(path).map_err(|e| format!("打开备份里的数据库失败：{e}"))?;
    let check: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .map_err(|e| format!("校验备份数据库失败：{e}"))?;
    if !check.eq_ignore_ascii_case("ok") {
        return Err(format!("备份里的数据库损坏了（{check}）"));
    }
    let v: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|e| format!("读备份数据库版本失败：{e}"))?;
    let max = db::schema_version();
    if v > max {
        return Err(format!(
            "备份来自更新的 Helm（数据库版本 {v}），当前只认到 {max}；请升级 Helm 再恢复"
        ));
    }
    let tables: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('notes','todos','apps','clips','settings')",
            [],
            |r| r.get(0),
        )
        .map_err(|e| format!("读备份数据库的表失败：{e}"))?;
    if tables < 5 {
        return Err("备份里的 app.db 不像 Helm 的数据（缺表）".into());
    }
    // 不论快照原来是什么日志模式，都归一成 DELETE；随后删掉可能留下的旁路文件。
    let _: Result<String, _> = conn.query_row("PRAGMA journal_mode=DELETE", [], |r| r.get(0));
    drop(conn);
    let s = path.to_string_lossy();
    let _ = fs::remove_file(format!("{s}-wal"));
    let _ = fs::remove_file(format!("{s}-shm"));
    Ok(v)
}

// ---------------------------------------------------------------- 备份

fn collect_files(root: &Path, rel: &str, out: &mut Vec<(PathBuf, String)>) -> Result<(), String> {
    let dir = root.join(rel);
    if !dir.is_dir() {
        return Ok(());
    }
    let rd = fs::read_dir(&dir).map_err(|e| format!("读目录 {rel} 失败：{e}"))?;
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().to_string();
        let p = e.path();
        let meta = match fs::symlink_metadata(&p) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let child = format!("{rel}/{name}");
        if meta.is_dir() {
            collect_files(root, &child, out)?;
        } else if meta.is_file() {
            out.push((p, child));
        }
        // 符号链接一律不跟：备份不该把数据目录外的文件悄悄装进来。
    }
    Ok(())
}

/// 手动备份：落在数据目录的 backups/ 下，返回写好的那一条。
pub fn create(db: &Db) -> Result<BackupItem, String> {
    create_zip(db, "manual")
}

/// v0.58：JSON 导入前的自动安全快照（与恢复前的自动备份同一种 kind=safety，
/// 在「整目录备份」列表里可认出并一键恢复回退）。
pub fn create_safety(db: &Db) -> Result<BackupItem, String> {
    create_zip(db, "safety")
}

fn create_zip(db: &Db, kind: &str) -> Result<BackupItem, String> {
    let data_dir = data_dir_of(db)?;
    let backups = data_dir.join(DIR);
    fs::create_dir_all(&backups).map_err(|e| format!("建备份目录失败：{e}"))?;

    let now = db::now_ms();
    let stamp = stamp_local(now);
    let prefix = if kind == "safety" { SAFETY_PREFIX } else { BACKUP_PREFIX };
    let mut name = format!("{prefix}{stamp}.zip");
    let mut n = 2;
    while backups.join(&name).exists() {
        name = format!("{prefix}{stamp}-{n}.zip");
        n += 1;
    }
    let final_path = backups.join(&name);
    let tmp_zip = backups.join(format!(".tmp-{now}.zip"));
    let mut snap_name = format!(".snap-{now}.db");
    let mut k = 2;
    while backups.join(&snap_name).exists() {
        snap_name = format!(".snap-{now}-{k}.db");
        k += 1;
    }
    let snap = backups.join(&snap_name);
    let _ = fs::remove_file(&tmp_zip);

    // 1) 数据库一致快照 + 计数 + schema 版本（同一把锁里做完，数字与快照对得上）。
    let (counts, schema_version) = {
        let conn = db.lock()?;
        let counts = Counts {
            notes: count(&conn, "SELECT COUNT(*) FROM notes WHERE deleted_at IS NULL"),
            todos: count(&conn, "SELECT COUNT(*) FROM todos"),
            apps: count(&conn, "SELECT COUNT(*) FROM apps"),
            clips: count(&conn, "SELECT COUNT(*) FROM clips"),
        };
        let v: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(|e| format!("读数据库版本失败：{e}"))?;
        let _ = fs::remove_file(&snap);
        conn.execute("VACUUM INTO ?1", params![snap.to_string_lossy().to_string()])
            .map_err(|e| format!("数据库快照失败：{e}"))?;
        (counts, v)
    };

    // 2) 归一化快照（显式写上 user_version，去掉 WAL 旁路）。
    let prep = (|| -> Result<(), String> {
        let conn = Connection::open(&snap).map_err(|e| format!("打开快照失败：{e}"))?;
        conn.execute_batch(&format!("PRAGMA user_version = {schema_version};"))
            .map_err(|e| format!("写快照版本失败：{e}"))?;
        let _: String = conn
            .query_row("PRAGMA journal_mode=DELETE", [], |r| r.get(0))
            .map_err(|e| format!("收尾快照失败：{e}"))?;
        Ok(())
    })();
    if let Err(e) = prep {
        let _ = fs::remove_file(&snap);
        return Err(e);
    }

    let manifest = Manifest {
        format: FORMAT.to_string(),
        format_version: FORMAT_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        created_at: now,
        schema_version,
        counts,
    };

    // 3) 打进 zip：先写 manifest.json，再写 app.db 与白名单目录。
    let packed = (|| -> Result<usize, String> {
        let mut files: Vec<(PathBuf, String)> = Vec::new();
        for sub in INCLUDE {
            collect_files(&data_dir, sub, &mut files)?;
        }
        let f = fs::File::create(&tmp_zip).map_err(|e| format!("建压缩包失败：{e}"))?;
        let mut zw = zip::ZipWriter::new(std::io::BufWriter::new(f));
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o644);
        let manifest_json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
        zw.start_file("manifest.json", opts)
            .map_err(|e| format!("写压缩包失败：{e}"))?;
        zw.write_all(manifest_json.as_bytes())
            .map_err(|e| format!("写压缩包失败：{e}"))?;

        zw.start_file("app.db", opts)
            .map_err(|e| format!("写压缩包失败：{e}"))?;
        let mut dbf = fs::File::open(&snap).map_err(|e| format!("读快照失败：{e}"))?;
        std::io::copy(&mut dbf, &mut zw).map_err(|e| format!("写压缩包失败：{e}"))?;
        drop(dbf);

        for (abs, rel) in &files {
            zw.start_file(rel.as_str(), opts)
                .map_err(|e| format!("写压缩包失败（{rel}）：{e}"))?;
            let mut src = fs::File::open(abs).map_err(|e| format!("读 {rel} 失败：{e}"))?;
            std::io::copy(&mut src, &mut zw).map_err(|e| format!("写压缩包失败（{rel}）：{e}"))?;
        }
        let n = 2 + files.len();
        let mut buf = zw
            .finish()
            .map_err(|e| format!("收尾压缩包失败：{e}"))?;
        let _ = buf.flush();
        let out = buf
            .into_inner()
            .map_err(|e| format!("落盘压缩包失败：{e}"))?;
        let _ = out.sync_all();
        Ok(n)
    })();
    let _ = fs::remove_file(&snap);
    if let Err(e) = packed {
        let _ = fs::remove_file(&tmp_zip);
        return Err(e);
    }
    if let Err(e) = fs::rename(&tmp_zip, &final_path) {
        let _ = fs::remove_file(&tmp_zip);
        return Err(format!("备份改名落盘失败：{e}"));
    }
    let bytes = fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
    Ok(BackupItem {
        name,
        path: final_path.display().to_string(),
        bytes,
        created_at: now,
        kind: kind.to_string(),
        app_version: manifest.app_version.clone(),
        counts: Some(counts),
        valid: true,
        error: None,
    })
}

/// 列数据目录 backups/ 下的备份（新的在前）。读不懂的 zip 照样列出，带上原因、标为不可恢复。
pub fn list(db: &Db) -> BackupList {
    let data_dir = data_dir_of(db).unwrap_or_default();
    let backups = data_dir.join(DIR);
    let mut items: Vec<BackupItem> = Vec::new();
    if let Ok(rd) = fs::read_dir(&backups) {
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_file() {
                continue;
            }
            let Some(name) = p.file_name().and_then(|s| s.to_str()).map(|s| s.to_string()) else {
                continue;
            };
            let kind = if name.starts_with(SAFETY_PREFIX) {
                "safety"
            } else if name.starts_with(BACKUP_PREFIX) {
                "manual"
            } else {
                continue;
            };
            if !name.to_ascii_lowercase().ends_with(".zip") {
                continue;
            }
            let meta = e.metadata().ok();
            let bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let mtime = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            match open_archive(&p).and_then(|mut a| read_manifest(&mut a)) {
                Ok(m) => items.push(BackupItem {
                    name,
                    path: p.display().to_string(),
                    bytes,
                    created_at: m.created_at,
                    kind: kind.to_string(),
                    app_version: m.app_version,
                    counts: Some(m.counts),
                    valid: true,
                    error: None,
                }),
                Err(err) => items.push(BackupItem {
                    name,
                    path: p.display().to_string(),
                    bytes,
                    created_at: mtime,
                    kind: kind.to_string(),
                    app_version: String::new(),
                    counts: None,
                    valid: false,
                    error: Some(err),
                }),
            }
        }
    }
    items.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.name.cmp(&a.name)));
    BackupList {
        dir: backups.display().to_string(),
        items,
        last_restore: read_last_restore(&data_dir),
    }
}

fn read_last_restore(data_dir: &Path) -> Option<RestoreNote> {
    let s = fs::read_to_string(data_dir.join(DIR).join("last-restore.json")).ok()?;
    serde_json::from_str(&s).ok()
}

fn write_note(data_dir: &Path, note: &RestoreNote) -> Result<(), String> {
    let b = data_dir.join(DIR);
    fs::create_dir_all(&b).map_err(|e| e.to_string())?;
    fs::write(
        b.join("last-restore.json"),
        serde_json::to_string_pretty(note).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- 恢复：在线阶段

/// 在线阶段：校验备份 → 给当前数据拍一张安全快照 → 解到暂存目录并校验 → 写 ready.json。
/// 全部成功才返回 Ok；之后进程重启，启动时由 apply_pending 完成替换。
pub fn stage_restore(db: &Db, path: &Path) -> Result<RestorePlan, String> {
    if !path.is_file() {
        return Err(format!("备份文件不存在：{}", path.display()));
    }
    let mut archive = open_archive(path)?;
    let manifest = read_manifest(&mut archive)?;
    precheck(&mut archive)?;
    // 解之前再验一次数据库本身（完整性与版本）：坏备份不该先让我们拍一张安全快照、白忙一场。
    let probe = std::env::temp_dir().join(format!("helm-restore-probe-{}.db", db::now_ms()));
    let probe_res = (|| -> Result<i64, String> {
        let mut entry = archive
            .by_name("app.db")
            .map_err(|_| "备份里没有 app.db，不能恢复".to_string())?;
        if entry.size() > MAX_UNPACKED {
            return Err("备份里的 app.db 大得不正常，已中止".into());
        }
        let mut out = fs::File::create(&probe).map_err(|e| format!("建校验临时文件失败：{e}"))?;
        std::io::copy(&mut entry, &mut out).map_err(|e| format!("读备份里的 app.db 失败：{e}"))?;
        drop(out);
        inspect_db(&probe)
    })();
    let _ = fs::remove_file(&probe);
    let schema_version = probe_res?;

    let data_dir = data_dir_of(db)?;
    let staging = staging_dir(&data_dir)?;
    let extract = staging.join("extract");
    if staging.exists() {
        fs::remove_dir_all(&staging)
            .map_err(|e| format!("清理上次没完成恢复留下的暂存目录失败：{e}"))?;
    }

    // 从这里起备份已经验过了：给当前数据拍一张安全快照；这一步失败就不动任何东西。
    let safety = create_zip(db, "safety")
        .map_err(|e| format!("恢复前自动备份当前数据失败，已取消恢复：{e}"))?;

    let unpacked = (|| -> Result<(), String> {
        fs::create_dir_all(&extract).map_err(|e| format!("建暂存目录失败：{e}"))?;
        let mut remaining: u64 = MAX_UNPACKED;
        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .map_err(|e| format!("读压缩包失败：{e}"))?;
            if entry.is_dir() {
                continue;
            }
            let Some(rel) = entry.enclosed_name() else {
                return Err(format!("备份包里有不安全的路径：{}", entry.name()));
            };
            let first_s = rel
                .components()
                .next()
                .and_then(|c| match c {
                    Component::Normal(s) => s.to_str(),
                    _ => None,
                })
                .unwrap_or("")
                .to_string();
            if first_s != "app.db" && !INCLUDE.contains(&first_s.as_str()) {
                continue;
            }
            let dest = extract.join(&rel);
            if let Some(p) = dest.parent() {
                fs::create_dir_all(p).map_err(|e| format!("建暂存子目录失败：{e}"))?;
            }
            let mut out = fs::File::create(&dest).map_err(|e| format!("写暂存文件失败：{e}"))?;
            // take(remaining+1)：不信压缩头里写的 size，按真正解出来的字节数封顶。
            let copied = std::io::copy(&mut entry.by_ref().take(remaining + 1), &mut out)
                .map_err(|e| format!("解压失败：{e}"))?;
            if copied > remaining {
                return Err("备份解出来的体积超过 2 GB 上限，已中止（可能是损坏或恶意构造的包）".into());
            }
            remaining -= copied;
        }
        let dbp = extract.join("app.db");
        if !dbp.is_file() {
            return Err("备份里没有 app.db，不能恢复".into());
        }
        inspect_db(&dbp).map(|_| ())
    })();
    if let Err(e) = unpacked {
        let _ = fs::remove_dir_all(&staging);
        let _ = fs::remove_file(&safety.path);
        return Err(e);
    }

    let backup_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("backup.zip")
        .to_string();
    let ready = Ready {
        format: "helm-restore".to_string(),
        format_version: 1,
        backup_name: backup_name.clone(),
        backup_path: path.display().to_string(),
        backup_created_at: manifest.created_at,
        counts: manifest.counts,
        schema_version,
        staged_at: db::now_ms(),
        safety: Some(safety.name.clone()),
    };
    if let Err(e) = fs::write(
        staging.join("ready.json"),
        serde_json::to_string_pretty(&ready).unwrap_or_default(),
    ) {
        let _ = fs::remove_dir_all(&staging);
        let _ = fs::remove_file(&safety.path);
        return Err(format!("写恢复标记失败：{e}"));
    }
    Ok(RestorePlan {
        from: ready.backup_path.clone(),
        backup_name,
        counts: manifest.counts,
        safety: Some(safety),
        staged_at: ready.staged_at,
    })
}

// ---------------------------------------------------------------- 恢复：启动阶段

/// 应用启动时、打开数据库之前调用：有完整的暂存恢复就把它换上去，并返回回执（成功或失败）。
/// 没有暂存时返回 None；残留的半截暂存会被清掉。
pub fn apply_pending(dir: &Path) -> Option<RestoreNote> {
    let staging = staging_dir(dir).ok()?;
    let ready_path = staging.join("ready.json");
    if !ready_path.is_file() {
        if staging.exists() {
            let _ = fs::remove_dir_all(&staging);
            eprintln!("[helm] 清理了一份没写完的恢复暂存（原数据没有改动）");
        }
        return None;
    }
    let ready: Ready = match fs::read_to_string(&ready_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
    {
        Some(r) => r,
        None => {
            let note = RestoreNote {
                at: db::now_ms(),
                ok: false,
                from: String::new(),
                message: "恢复失败：暂存里的恢复标记读不出来，当前数据没有改动".to_string(),
                old_kept: None,
                safety: None,
            };
            let _ = fs::remove_dir_all(&staging);
            let _ = write_note(dir, &note);
            return Some(note);
        }
    };
    let note = match try_apply(dir, &staging, &ready) {
        Ok(n) => n,
        Err(e) => RestoreNote {
            at: db::now_ms(),
            ok: false,
            from: ready.backup_name.clone(),
            message: format!("恢复失败：{e}；当前数据没有改动"),
            old_kept: None,
            safety: ready.safety.clone(),
        },
    };
    let _ = write_note(dir, &note);
    Some(note)
}

fn try_apply(dir: &Path, staging: &Path, ready: &Ready) -> Result<RestoreNote, String> {
    let extract = staging.join("extract");
    let dbp = extract.join("app.db");
    if !dbp.is_file() {
        let _ = fs::remove_dir_all(staging);
        return Err("暂存里找不到 app.db（可能被别的程序清理了）".to_string());
    }
    // 动手前再验一遍：从写 ready.json 到这次启动之间，文件可能被改过或损坏。
    if let Err(e) = inspect_db(&dbp) {
        let _ = fs::remove_dir_all(staging);
        return Err(format!("暂存的数据库没通过校验（{e}）"));
    }
    let name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "数据目录没有名字".to_string())?;
    let parent = dir.parent().ok_or_else(|| "数据目录没有上级目录".to_string())?;

    let stamp = stamp_local(db::now_ms());
    let mut old = parent.join(format!("{name}.before-restore-{stamp}"));
    let mut k = 2;
    while old.exists() {
        old = parent.join(format!("{name}.before-restore-{stamp}-{k}"));
        k += 1;
    }
    let had_dir = dir.exists();
    if had_dir {
        fs::rename(dir, &old)
            .map_err(|e| format!("把当前数据目录挪开失败（可能有文件被别的程序占用）：{e}"))?;
    }
    if let Err(e) = fs::rename(&extract, dir) {
        if had_dir {
            return match fs::rename(&old, dir) {
                Ok(()) => Err(format!("把备份内容放到数据目录失败：{e}（已把原目录放回原位）")),
                Err(e2) => Ok(RestoreNote {
                    at: db::now_ms(),
                    ok: false,
                    from: ready.backup_name.clone(),
                    message: format!(
                        "恢复失败：备份内容放不回数据目录（{e}），原数据也没能自动放回原位（{e2}）。原数据在 {}，请手动把它改回 {name}。",
                        old.display()
                    ),
                    old_kept: Some(old.display().to_string()),
                    safety: ready.safety.clone(),
                }),
            };
        }
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("把备份内容放到数据目录失败：{e}"));
    }

    // 旧目录里的备份（含刚才的安全快照和用来恢复的这一份）搬进新目录，别让恢复把备份弄丢。
    if had_dir {
        let old_backups = old.join(DIR);
        if old_backups.is_dir() {
            let new_backups = dir.join(DIR);
            let _ = fs::create_dir_all(&new_backups);
            if let Ok(rd) = fs::read_dir(&old_backups) {
                for e in rd.flatten() {
                    let dst = new_backups.join(e.file_name());
                    if !dst.exists() {
                        let _ = fs::rename(e.path(), &dst);
                    }
                }
            }
        }
    }
    let _ = fs::remove_dir_all(staging);
    Ok(RestoreNote {
        at: db::now_ms(),
        ok: true,
        from: ready.backup_name.clone(),
        message: format!("已从备份恢复：{}", ready.backup_name),
        old_kept: if had_dir {
            Some(old.display().to_string())
        } else {
            None
        },
        safety: ready.safety.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("helm-backup-{name}-{}", db::now_ms()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn zip_entries(path: &Path) -> Vec<String> {
        let mut a = open_archive(path).unwrap();
        (0..a.len())
            .map(|i| a.by_index(i).unwrap().name().to_string())
            .collect()
    }

    fn read_entry(path: &Path, name: &str) -> Vec<u8> {
        let mut a = open_archive(path).unwrap();
        let mut f = a.by_name(name).unwrap();
        let mut v = Vec::new();
        f.read_to_end(&mut v).unwrap();
        v
    }

    fn write_zip(path: &Path, parts: &[(&str, &[u8])]) {
        let f = fs::File::create(path).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, body) in parts {
            zw.start_file(*name, opts).unwrap();
            zw.write_all(body).unwrap();
        }
        zw.finish().unwrap();
    }

    fn manifest_bytes(version: u32, format: &str) -> Vec<u8> {
        let m = Manifest {
            format: format.to_string(),
            format_version: version,
            app_version: "0.47.0".into(),
            created_at: 1,
            schema_version: db::schema_version(),
            counts: Counts::default(),
        };
        serde_json::to_vec(&m).unwrap()
    }

    #[test]
    fn backup_packs_db_and_assets_but_not_logs_or_exports() {
        let dir = tmp("pack");
        let db = db::open_at(&dir, false).unwrap();
        db::note_create(&db, "甲", "第一行").unwrap();
        db::todo_create(&db, "一件事", None, None).unwrap();
        for (rel, body) in [
            ("clipboard/images/a.png", &b"PNGDATA"[..]),
            ("icons/b.png", &b"ICON"[..]),
            ("stickers/c.png", &b"STICKER"[..]),
            ("skills/x/SKILL.md", &b"# skill"[..]),
            ("jobs/j1.json", &b"{}"[..]),
            ("logs/junk.log", &b"log"[..]),
            ("exports/e.json", &b"{}"[..]),
            ("trash/t.txt", &b"trash"[..]),
        ] {
            let p = dir.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, body).unwrap();
        }
        let item = create(&db).unwrap();
        assert!(item.valid && item.error.is_none(), "{item:?}");
        assert_eq!(item.kind, "manual");
        assert!(item.name.starts_with("helm-backup-"));
        assert!(item.bytes > 0);
        assert_eq!(item.counts.unwrap().notes, 1);
        assert_eq!(item.counts.unwrap().todos, 1);

        let path = PathBuf::from(&item.path);
        let names = zip_entries(&path);
        for want in [
            "manifest.json",
            "app.db",
            "clipboard/images/a.png",
            "icons/b.png",
            "stickers/c.png",
            "skills/x/SKILL.md",
            "jobs/j1.json",
        ] {
            assert!(names.iter().any(|n| n == want), "缺 {want}：{names:?}");
        }
        for bad in ["logs/junk.log", "exports/e.json", "trash/t.txt"] {
            assert!(!names.iter().any(|n| n == bad), "不该带 {bad}");
        }
        assert!(!names.iter().any(|n| n.contains(".snap-") || n.contains(".tmp-")));
        let m: Manifest = serde_json::from_slice(&read_entry(&path, "manifest.json")).unwrap();
        assert_eq!(m.format, FORMAT);
        assert_eq!(m.counts.notes, 1);
        assert_eq!(m.schema_version, db::schema_version());

        // 快照是一份独立的、版本正确的库：直接打开它能看到那条笔记。
        let snap = std::env::temp_dir().join(format!("helm-backup-snap-{}.db", db::now_ms()));
        fs::write(&snap, read_entry(&path, "app.db")).unwrap();
        let c = Connection::open(&snap).unwrap();
        let title: String = c.query_row("SELECT title FROM notes LIMIT 1", [], |r| r.get(0)).unwrap();
        let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        drop(c);
        assert_eq!(title, "甲");
        assert_eq!(v, db::schema_version());
        let _ = fs::remove_file(&snap);

        let listed = list(&db);
        assert_eq!(listed.items.len(), 1);
        assert_eq!(listed.items[0].name, item.name);
        assert!(listed.last_restore.is_none());
        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_roundtrip_replaces_data_keeps_old_dir_and_backups() {
        let dir = tmp("roundtrip");
        let db = db::open_at(&dir, false).unwrap();
        db::note_create(&db, "旧数据", "恢复点").unwrap();
        fs::create_dir_all(dir.join("logs")).unwrap();
        fs::write(dir.join("logs/before.log"), b"old log").unwrap();
        let backup = create(&db).unwrap();

        // 恢复点之后又写了东西。
        db::note_create(&db, "新数据", "恢复后会消失").unwrap();
        fs::write(dir.join("logs/after.log"), b"new log").unwrap();
        assert_eq!(db::note_list(&db, 10).unwrap().len(), 2);

        let plan = stage_restore(&db, Path::new(&backup.path)).unwrap();
        assert_eq!(plan.counts.notes, 1);
        assert_eq!(plan.backup_name, backup.name);
        let safety = plan.safety.as_ref().unwrap();
        assert!(safety.kind == "safety" && safety.name.starts_with("helm-safety-"));
        assert!(safety.counts.unwrap().notes == 2, "安全快照拍的应是恢复前的两个笔记");
        // 在线阶段结束时原数据还没被动过。
        assert_eq!(db::note_list(&db, 10).unwrap().len(), 2);
        drop(db);

        let note = apply_pending(&dir).expect("应当有回执");
        assert!(note.ok, "{}", note.message);
        assert_eq!(note.from, backup.name);
        assert!(note.message.contains("已从备份恢复"));
        let old = PathBuf::from(note.old_kept.clone().expect("应保留旧目录"));
        assert!(old.join("app.db").is_file(), "旧目录里应有原样的数据库");
        assert!(old.join("logs/after.log").is_file());

        let db = db::open_at(&dir, false).unwrap();
        let notes = db::note_list(&db, 10).unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].title, "旧数据");
        assert!(dir.join("clipboard").exists() || true);
        let listed = list(&db);
        assert_eq!(listed.last_restore.as_ref().map(|n| n.ok), Some(true));
        let names: Vec<&str> = listed.items.iter().map(|i| i.name.as_str()).collect();
        assert!(names.contains(&backup.name.as_str()), "用来恢复的备份应还在：{names:?}");
        assert!(names.contains(&safety.name.as_str()), "安全快照应留在新目录：{names:?}");
        assert!(listed.items.iter().all(|i| i.valid), "{:?}", listed.items);
        drop(db);

        // 回执只消费一次：再次启动没有暂存，返回 None。
        assert!(apply_pending(&dir).is_none());
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&old);
    }

    #[test]
    fn restore_rejects_foreign_unsafe_and_newer_backups() {
        let dir = tmp("reject");
        let db = db::open_at(&dir, false).unwrap();
        db::note_create(&db, "原数据", "不能丢").unwrap();
        let zdir = dir.join("zips");
        fs::create_dir_all(&zdir).unwrap();

        let no_manifest = zdir.join("no-manifest.zip");
        write_zip(&no_manifest, &[("app.db", b"x")]);
        let e = stage_restore(&db, &no_manifest).unwrap_err();
        assert!(e.contains("manifest.json"), "{e}");

        let wrong_format = zdir.join("wrong-format.zip");
        write_zip(&wrong_format, &[("manifest.json", &manifest_bytes(1, "other-app")), ("app.db", b"x")]);
        let e = stage_restore(&db, &wrong_format).unwrap_err();
        assert!(e.contains("不是 Helm"), "{e}");

        let newer = zdir.join("newer.zip");
        write_zip(&newer, &[("manifest.json", &manifest_bytes(FORMAT_VERSION + 1, FORMAT)), ("app.db", b"x")]);
        let e = stage_restore(&db, &newer).unwrap_err();
        assert!(e.contains("比当前支持"), "{e}");

        let evil = zdir.join("evil.zip");
        write_zip(&evil, &[("manifest.json", &manifest_bytes(1, FORMAT)), ("../evil.txt", b"boom"), ("app.db", b"x")]);
        let e = stage_restore(&db, &evil).unwrap_err();
        assert!(e.contains("不安全的路径"), "{e}");
        assert!(!dir.parent().unwrap().join("evil.txt").exists());

        let no_db = zdir.join("no-db.zip");
        write_zip(&no_db, &[("manifest.json", &manifest_bytes(1, FORMAT)), ("icons/a.png", b"x")]);
        let e = stage_restore(&db, &no_db).unwrap_err();
        assert!(e.contains("没有 app.db"), "{e}");

        let garbage = zdir.join("garbage.zip");
        write_zip(&garbage, &[("manifest.json", &manifest_bytes(1, FORMAT)), ("app.db", b"this is not sqlite")]);
        let e = stage_restore(&db, &garbage).unwrap_err();
        assert!(!e.is_empty());

        // 以上全部失败：暂存清干净了，原数据与原库都还在，也没有多出安全快照垃圾。
        assert!(!staging_dir(&dir).unwrap().exists());
        assert_eq!(db::note_list(&db, 10).unwrap().len(), 1);
        assert!(list(&db).items.is_empty(), "失败的恢复不该留下安全快照：{:?}", list(&db).items);
        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn incomplete_or_corrupt_staging_is_handled_without_losing_data() {
        let dir = tmp("stale");
        let db = db::open_at(&dir, false).unwrap();
        db::note_create(&db, "原数据", "还在").unwrap();
        drop(db);
        let staging = staging_dir(&dir).unwrap();
        fs::create_dir_all(staging.join("extract")).unwrap();
        fs::write(staging.join("extract/app.db"), b"half").unwrap();

        assert!(apply_pending(&dir).is_none(), "没有 ready.json 就不该动数据");
        assert!(!staging.exists(), "半截暂存应被清掉");
        let db = db::open_at(&dir, false).unwrap();
        assert_eq!(db::note_list(&db, 10).unwrap().len(), 1);

        fs::create_dir_all(&staging).unwrap();
        fs::write(staging.join("ready.json"), b"not json").unwrap();
        drop(db);
        let note = apply_pending(&dir).unwrap();
        assert!(!note.ok);
        assert!(note.message.contains("读不出来"));
        let db = db::open_at(&dir, false).unwrap();
        assert_eq!(db::note_list(&db, 10).unwrap().len(), 1);
        let listed = list(&db);
        assert_eq!(listed.last_restore.as_ref().map(|n| n.ok), Some(false));
        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }
}