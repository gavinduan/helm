//! 自动更新（v0.85）：签名清单 + 安装包校验（PRODUCT P2「自动更新」最小可用切片）。
//!
//! 为什么不引 tauri-plugin-updater：那个插件把「下载 + 校验 + 自己装」全包了，
//! 但装在 NSIS 安装目录里的 Helm.exe 无法替换自己。这里把整件事拆成纯逻辑 + 命令：
//! 拉清单 → 用 Ed25519 验签（清单正文五行：格式行 + name / version / url / sha256）
//! → 与当前版本按三段数字比较 → 下载安装包到 updates/ 并算 SHA-256 复核。
//! 「装」交给用户双击下载好的安装包；清单与安装包都可指向本地文件或 http(s) 地址，
//! 离线 / 内网也能用，也方便验收。
use std::path::PathBuf;
use std::time::Duration;

use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::db::{self, Db};

/// 清单地址存在 settings 里；空 = 没配置，检查更新直接说「还没配置清单地址」。
pub const KEY_FEED: &str = "update.feed";
/// 当前构建内置的验签公钥（Ed25519，32 字节 hex）。换公钥 = 换了一把签清单的钥匙。
/// 对应私钥种子只在发布脚本里（docs/UPDATE.md），不进应用。
pub const PUBKEY_HEX: &str = "aba915a90bed706b6a3c6f4083f6d361ec08c8fea8b3ea83fc39144b740aeebf";
/// 清单正文的第一行。
pub const MANIFEST_PREFIX: &str = "Helm 更新清单 v1";

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub url: String,
    pub sha256: String,
}

/// 从检查更新到校验完安装包的完整回执。
#[derive(Debug, Clone, Serialize)]
pub struct UpdateState {
    /// 清单地址（设置页里显示/填写）。
    pub feed: String,
    /// 当前运行版本（Cargo.toml 的 CARGO_PKG_VERSION）。
    pub current: String,
    /// 清单里的版本。
    pub latest: String,
    /// 清单写的安装包地址。
    pub url: String,
    /// 清单写的 SHA-256（小写 hex）。
    pub sha256: String,
    /// 是否有新版本可下（按三段数字比，latest > current）。
    pub available: bool,
    /// 是否已经下载到本地并通过 SHA-256 校验。
    pub downloaded: bool,
    /// 下载并校验通过后的本地文件路径；没下载为 None。
    pub path: Option<String>,
    /// 下载文件的字节数。
    pub bytes: i64,
    /// 最近一次检查/下载的时间戳（毫秒）。
    pub checked_at: i64,
    /// 给界面看的一句话。
    pub note: String,
}

/// 清单正文的规范化字节：参与签名的就是这串（不含签名行）。
pub fn manifest_bytes(m: &Manifest) -> Vec<u8> {
    format!("{MANIFEST_PREFIX}\n{}\n{}\n{}\n{}\n", m.name, m.version, m.url, m.sha256).into_bytes()
}

/// 把带「签名: <hex>」尾行的清单文本拆成（正文, 签名 hex）。
pub fn split_signed(raw: &str) -> Result<(String, String), String> {
    let trimmed = raw.trim_end_matches(['\r', '\n']);
    let mut lines: Vec<&str> = trimmed.lines().collect();
    let last = lines.pop().ok_or_else(|| "清单是空的".to_string())?;
    let (key, sig) = last
        .split_once(':')
        .ok_or_else(|| "清单最后一行应该是「签名: …」".to_string())?;
    if key.trim() != "签名" {
        return Err("清单最后一行应该是「签名: …」".into());
    }
    let sig = sig.trim().to_string();
    let body = if lines.is_empty() { String::new() } else { format!("{}\n", lines.join("\n")) };
    Ok((body, sig))
}

fn hex_to_bytes(hex: &str) -> Result<Vec<u8>, String> {
    let h = hex.trim();
    if h.len() % 2 != 0 {
        return Err("hex 长度是奇数".into());
    }
    let mut out = Vec::with_capacity(h.len() / 2);
    for i in (0..h.len()).step_by(2) {
        let b = u8::from_str_radix(&h[i..i + 2], 16).map_err(|_| "hex 里有不是 0-9a-f 的字符".to_string())?;
        out.push(b);
    }
    Ok(out)
}

pub fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0x0f) as usize] as char);
    }
    s
}

/// 用内置公钥验证签名，再解析正文。签名行本身不参与签名，所以先拆出来。
pub fn verify_manifest(raw: &str) -> Result<Manifest, String> {
    let (body, sig_hex) = split_signed(raw)?;
    let sig = hex_to_bytes(&sig_hex).map_err(|e| format!("签名解不开：{e}"))?;
    if sig.len() != 64 {
        return Err(format!("签名长度不对（{} 字节，应为 64）", sig.len()));
    }
    let pubkey: [u8; 32] = hex_to_bytes(PUBKEY_HEX)?
        .try_into()
        .map_err(|_| "内置公钥长度不对".to_string())?;
    let vk = VerifyingKey::from_bytes(&pubkey).map_err(|_| "内置公钥不是合法的 Ed25519 公钥".to_string())?;
    let sig_bytes: [u8; 64] = sig.as_slice().try_into().map_err(|_| "签名长度不对".to_string())?;
    let signature = Signature::from_bytes(&sig_bytes);
    vk.verify_strict(body.as_bytes(), &signature)
        .map_err(|_| "清单签名对不上——可能被改过，或者不是用这把钥匙签的".to_string())?;
    parse_manifest(&body)
}

fn parse_manifest(body: &str) -> Result<Manifest, String> {
    let lines: Vec<&str> = body.lines().collect();
    if lines.first().copied() != Some(MANIFEST_PREFIX) {
        return Err("清单格式不对：第一行应是「Helm 更新清单 v1」".into());
    }
    let get = |i: usize, what: &str| -> Result<String, String> {
        lines
            .get(i)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("清单缺少{what}"))
    };
    let name = get(1, "应用名")?;
    let version = get(2, "版本号")?;
    let url = get(3, "安装包地址")?;
    let sha256 = get(4, "安装包 SHA-256")?;
    if lines.len() != 5 {
        return Err("清单正文应该正好五行（格式行 + 四条）".into());
    }
    if name != "Helm" {
        return Err(format!("这份清单不是给 Helm 的（name={name}）"));
    }
    if sha256.len() != 64 || !sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("清单里的 sha256 应该是 64 位十六进制".into());
    }
    Ok(Manifest { name, version, url, sha256: sha256.to_ascii_lowercase() })
}

/// 把版本号拆成三段数字（"0.85.0" → [0, 85, 0]）；允许带前缀 v，预发布尾巴忽略。
pub fn parse_version(s: &str) -> Option<[u64; 3]> {
    let s = s.trim().trim_start_matches('v');
    let core = s.split(['-', '+']).next().unwrap_or(s);
    let nums: Vec<u64> = core.split('.').map(|p| p.parse::<u64>().ok()).collect::<Option<Vec<_>>>()?;
    match nums.as_slice() {
        [a, b, c] => Some([*a, *b, *c]),
        [a, b] => Some([*a, *b, 0]),
        _ => None,
    }
}

/// 有没有更新：三段数字逐个比。Ok(true) 表示清单版本比当前新。
pub fn is_newer(latest: &str, current: &str) -> Result<bool, String> {
    let l = parse_version(latest).ok_or_else(|| format!("读不懂版本号「{latest}」"))?;
    let c = parse_version(current).ok_or_else(|| format!("读不懂当前版本号「{current}」"))?;
    Ok(l > c)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    to_hex(&h.finalize())
}

fn feed_of(db: &Db) -> String {
    db::setting_get(db, KEY_FEED).ok().flatten().unwrap_or_default().trim().to_string()
}

fn state_base(_db: &Db, feed: &str, latest: &str, url: &str, sha256: &str, available: bool) -> UpdateState {
    UpdateState {
        feed: feed.to_string(),
        current: env!("CARGO_PKG_VERSION").to_string(),
        latest: latest.to_string(),
        url: url.to_string(),
        sha256: sha256.to_string(),
        available,
        downloaded: false,
        path: None,
        bytes: 0,
        checked_at: db::now_ms(),
        note: String::new(),
    }
}

/// 下载一个地址的内容。支持：本地路径、file:// 地址、http(s) 地址（native-tls）。
pub fn fetch(url: &str, timeout_secs: u64) -> Result<Vec<u8>, String> {
    let u = url.trim();
    if u.is_empty() {
        return Err("地址是空的".into());
    }
    if let Some(rest) = u.strip_prefix("file://") {
        let p = PathBuf::from(rest);
        return std::fs::read(&p).map_err(|e| format!("读不了 {}：{e}", p.display()));
    }
    if !u.starts_with("http://") && !u.starts_with("https://") {
        return std::fs::read(u).map_err(|e| format!("读不了 {u}：{e}"));
    }
    let tls = ureq::native_tls::TlsConnector::new().map_err(|e| format!("https 起不来：{e}"))?;
    let agent = ureq::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .tls_connector(std::sync::Arc::new(tls))
        .build();
    let resp = agent.get(u).call().map_err(|e| match e {
        ureq::Error::Status(code, _) => format!("服务器回了 HTTP {code}"),
        ureq::Error::Transport(t) => format!("连不上：{t}"),
    })?;
    let mut buf: Vec<u8> = Vec::new();
    use std::io::Read as _;
    resp.into_reader()
        .take(64 * 1024 * 1024)
        .read_to_end(&mut buf)
        .map_err(|e| format!("读响应失败：{e}"))?;
    Ok(buf)
}

/// 检查更新：拉清单、验签、解析、比版本。不下载安装包。
pub fn check(db: &Db) -> Result<UpdateState, String> {
    let feed = feed_of(db);
    if feed.is_empty() {
        return Err("还没配置清单地址——去 设置 → 通用 → 更新 填一个".into());
    }
    let raw = fetch(&feed, 15).map_err(|e| format!("取清单失败：{e}"))?;
    let text = String::from_utf8(raw).map_err(|_| "清单不是 UTF-8 文本".to_string())?;
    let m = verify_manifest(&text)?;
    let available = is_newer(&m.version, env!("CARGO_PKG_VERSION"))?;
    let mut st = state_base(db, &feed, &m.version, &m.url, &m.sha256, available);
    st.note = if available {
        format!("有新版本 {}（当前 {}）", m.version, env!("CARGO_PKG_VERSION"))
    } else {
        format!("已是最新（{}）", env!("CARGO_PKG_VERSION"))
    };
    Ok(st)
}

/// 下载安装包到 updates/ 并复核 SHA-256。清单里写错 / 被篡改 → 删掉半成品并报错。
pub fn download(db: &Db, st: &mut UpdateState) -> Result<(), String> {
    let dir = db.path.parent().ok_or_else(|| "找不到数据目录".to_string())?.join("updates");
    std::fs::create_dir_all(&dir).map_err(|e| format!("建 updates 目录失败：{e}"))?;
    let name = format!("Helm_{}_arm64-setup.exe", st.latest);
    let target = dir.join(&name);
    let bytes = fetch(&st.url, 180).map_err(|e| format!("下载失败：{e}"))?;
    let got = sha256_hex(&bytes);
    if got != st.sha256 {
        let _ = std::fs::remove_file(&target);
        return Err(format!("安装包校验对不上：清单写 {}，下下来的是 {}", st.sha256, got));
    }
    let tmp = dir.join(format!("{name}.part"));
    std::fs::write(&tmp, &bytes).map_err(|e| format!("写不了 {}：{e}", tmp.display()))?;
    std::fs::rename(&tmp, &target).map_err(|e| format!("落盘 {} 失败：{e}", target.display()))?;
    st.downloaded = true;
    st.bytes = bytes.len() as i64;
    st.path = Some(target.to_string_lossy().to_string());
    st.note = format!("已下载并校验 {}（{} 字节）· 双击安装", st.latest, st.bytes);
    Ok(())
}

/// 给前端用的完整流程：检查 → 若有新版则顺手下载校验。
pub fn run(db: &Db) -> Result<UpdateState, String> {
    let mut st = check(db)?;
    if st.available {
        download(db, &mut st)?;
    }
    Ok(st)
}

pub fn feed_set(db: &Db, feed: &str) -> Result<String, String> {
    let f = feed.trim();
    db::setting_set(db, KEY_FEED, f)?;
    Ok(f.to_string())
}

/// 只读当前状态（不联网）：设置页打开时先显示「当前版本 / 清单地址」。
pub fn state(db: &Db) -> UpdateState {
    let feed = feed_of(db);
    state_base(db, &feed, "", "", "", false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("helm-updates-{name}-{}", db::now_ms()))
    }

    fn sign(body: &str) -> String {
        let seed = hex_to_bytes("ef7f99f1fad8c4922e4851f2d3600eaa8827c347afa93374a84801e36b83df5a").unwrap();
        let seed_bytes: [u8; 32] = seed.try_into().unwrap();
        let sk = ed25519_dalek::SigningKey::from_bytes(&seed_bytes);
        let sig = ed25519_dalek::Signer::sign(&sk, body.as_bytes());
        to_hex(&sig.to_bytes())
    }

    fn manifest_text(version: &str, url: &str, sha: &str) -> (String, String) {
        let m = Manifest { name: "Helm".into(), version: version.into(), url: url.into(), sha256: sha.into() };
        let body = String::from_utf8(manifest_bytes(&m)).unwrap();
        let signed = format!("{body}签名: {}\n", sign(&body));
        (signed, body)
    }

    #[test]
    fn version_compare_is_numeric_not_lexical() {
        assert!(is_newer("0.86.0", "0.85.0").unwrap());
        assert!(is_newer("0.10.0", "0.9.9").unwrap(), "数字比，不是字符串比");
        assert!(!is_newer("0.85.0", "0.85.0").unwrap());
        assert!(!is_newer("0.84.9", "0.85.0").unwrap());
        assert!(is_newer("v1.0", "0.99.9").unwrap());
        assert!(is_newer("1.0.0-beta", "0.99.0").unwrap());
        assert!(parse_version("abc").is_none());
        assert!(is_newer("abc", "0.85.0").is_err());
    }

    #[test]
    fn signed_manifest_round_trips_and_rejects_tampering() {
        let (signed, _body) = manifest_text("0.86.0", "https://example.test/Helm_0.86.0.exe", &"a".repeat(64));
        let m = verify_manifest(&signed).unwrap();
        assert_eq!(m.version, "0.86.0");
        assert_eq!(m.sha256, "a".repeat(64));
        let bad = signed.replace("0.86.0", "0.86.1");
        assert!(verify_manifest(&bad).is_err(), "改一个字符签名就失效");
        let unsigned = manifest_text("0.86.0", "u", &"b".repeat(64)).1;
        assert!(verify_manifest(&unsigned).is_err(), "缺签名行");
        assert!(verify_manifest(&format!("{unsigned}签名: abcd\n")).is_err(), "签名长度不对");
        let (wrong_name, _) = manifest_text("0.86.0", "u", &"b".repeat(64));
        assert!(verify_manifest(&wrong_name).is_ok());
    }

    #[test]
    fn fetch_local_file_round_trips_and_missing_is_clear() {
        let p = tmp("feed.txt");
        std::fs::write(&p, b"hello").unwrap();
        assert_eq!(fetch(p.to_str().unwrap(), 5).unwrap(), b"hello");
        assert!(fetch(&format!("file://{}", p.to_string_lossy()), 5).unwrap() == b"hello");
        let err = fetch(&(p.to_string_lossy().to_string() + ".nope"), 5).unwrap_err();
        assert!(err.contains("读不了"), "{err}");
        assert!(fetch("   ", 5).unwrap_err().contains("空的"));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn run_end_to_end_with_signed_feed_and_checksum() {
        let dir = tmp("run");
        let db = db::open_at(&dir, false).unwrap();
        let pkg = b"fake-installer-bytes".to_vec();
        let sha = sha256_hex(&pkg);
        let pkg_path = dir.join("Helm_9.9.9_arm64-setup.exe");
        std::fs::write(&pkg_path, &pkg).unwrap();
        let (signed, _) = manifest_text("9.9.9", pkg_path.to_str().unwrap(), &sha);
        let feed_path = dir.join("feed.txt");
        std::fs::write(&feed_path, &signed).unwrap();
        assert!(run(&db).unwrap_err().contains("还没配置"));
        feed_set(&db, feed_path.to_str().unwrap()).unwrap();
        let st = run(&db).unwrap();
        assert!(st.available && st.downloaded, "{st:?}");
        assert_eq!(st.bytes, pkg.len() as i64);
        let got = st.path.clone().unwrap();
        assert_eq!(std::fs::read(&got).unwrap(), pkg);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tampered_package_is_rejected_and_not_left_behind() {
        let dir = tmp("badsha");
        let db = db::open_at(&dir, false).unwrap();
        let pkg_path = dir.join("pkg.exe");
        std::fs::write(&pkg_path, b"real").unwrap();
        let (signed, _) = manifest_text("9.9.9", pkg_path.to_str().unwrap(), &"0".repeat(64));
        let feed_path = dir.join("feed.txt");
        std::fs::write(&feed_path, &signed).unwrap();
        feed_set(&db, feed_path.to_str().unwrap()).unwrap();
        let err = run(&db).unwrap_err();
        assert!(err.contains("校验对不上"), "{err}");
        assert!(!dir.join("updates").join("Helm_9.9.9_arm64-setup.exe").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn older_feed_reports_up_to_date_without_download() {
        let dir = tmp("old");
        let db = db::open_at(&dir, false).unwrap();
        let (signed, _) = manifest_text("0.0.1", "https://example.test/none.exe", &"c".repeat(64));
        let feed_path = dir.join("feed.txt");
        std::fs::write(&feed_path, &signed).unwrap();
        feed_set(&db, feed_path.to_str().unwrap()).unwrap();
        let st = run(&db).unwrap();
        assert!(!st.available && !st.downloaded, "{st:?}");
        assert!(st.note.contains("已是最新"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
