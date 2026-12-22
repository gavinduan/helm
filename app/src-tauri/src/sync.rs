//! 云同步（v0.88）：E2E 加密快照。
//!
//! 三个决定：
//! 1. **不引服务器。** 同步目录就是一个文件夹——OneDrive / Dropbox / 坚果云 / 局域网共享都行；
//!    Helm 只读写其中一个文件 \`helm-sync.helm\`。默认目录 \`<数据目录>/sync\`。
//! 2. **端到端口令加密。** 口令不进库、不上传；只在本机内存里用来派生密钥：
//!    PBKDF2-HMAC-SHA256（60 万轮，盐 16 字节随机）→ 32 字节密钥；
//!    XChaCha20-Poly1305（24 字节随机 nonce，认证加密）加密整份 \`helm-export\` 快照。
//!    信封 JSON 里只有算法参数、时间、设备名与各类条数，没有一条业务数据。
//! 3. **拉取 = 用解出来的快照走 \`settings::import\`。** 整份替换本机数据、拉取前自动留一份
//!    整目录安全快照；同步目录与「上次同步」回执是本机的，不会被对方的覆盖。
//!
//! 文件：
//! \`\`\`json
//! {
//!   "format": "helm-sync", "version": 1,
//!   "kdf": "pbkdf2-sha256", "rounds": 600000, "salt": "<base64 16B>",
//!   "cipher": "xchacha20poly1305", "nonce": "<base64 24B>",
//!   "created_at": 1797000000000, "device": "PC-NAME", "version_app": "0.88.0",
//!   "counts": { ... }, "ciphertext": "<base64>"
//! }
//! \`\`\`
//! 限制：整份覆盖式的「最后上传者赢」，不做条目级合并；口令忘了就解不开（没有找回）。

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chacha20poly1305::aead::rand_core::RngCore;
use chacha20poly1305::aead::{Aead, KeyInit, OsRng, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::db::{self, Db};
use crate::settings::{self, ExportCounts};

/// settings 里存同步目录的键（空 / 缺省 = <数据目录>/sync）。
pub const KEY_DIR: &str = "sync.dir";
/// settings 里存上次同步回执的键。
pub const KEY_LAST: &str = "sync.last";
/// 同步目录里的文件名。
pub const FILE_NAME: &str = "helm-sync.helm";
pub const FORMAT: &str = "helm-sync";
pub const VERSION: i64 = 1;
pub const KDF: &str = "pbkdf2-sha256";
pub const CIPHER: &str = "xchacha20poly1305";
/// 生产用的 PBKDF2 轮数。
pub const ROUNDS: u32 = 600_000;
/// 打开文件时接受的轮数范围（防止被塞一个天文数字拖死界面）。
const MIN_ROUNDS: u32 = 1_000;
const MAX_ROUNDS: u32 = 20_000_000;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 24;
const AAD: &[u8] = b"helm-sync-v1";
/// 口令最短长度：太短的口令对离线爆破几乎没有抵抗力。
pub const PASS_MIN: usize = 4;

/// 云端文件的信息（只有信封明文部分）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct RemoteInfo {
    pub path: String,
    pub bytes: u64,
    pub created_at: i64,
    pub device: String,
    pub app_version: String,
    pub modified_at: i64,
    pub counts: Option<ExportCounts>,
}

/// 一次上传 / 拉取的回执（存 settings["sync.last"]，也随 state 返回）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct LastSync {
    /// "push"（上传）或 "pull"（拉取）
    pub action: String,
    /// 本机完成这次同步的时刻（毫秒）
    pub at: i64,
    /// 云端文件字节数
    pub bytes: u64,
    /// 这份快照的导出时刻（上传时是本机导出时间；拉取时是云端信封的 created_at）
    pub created_at: i64,
    pub device: String,
    pub counts: Option<ExportCounts>,
    /// 拉取时自动留的安全快照名字；上传没有
    #[serde(default)]
    pub safety: Option<String>,
}

/// 设置页要的总状态：配置的目录、实际解析出的目录、云端文件信息、上次同步回执。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct SyncState {
    pub dir: String,
    pub resolved: String,
    pub remote: Option<RemoteInfo>,
    pub last: Option<LastSync>,
    /// 同步目录里有个同名文件但读不成信封时的说明
    #[serde(default)]
    pub problem: Option<String>,
}

/// 信封（明文部分 + 密文）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Envelope {
    pub format: String,
    pub version: i64,
    pub kdf: String,
    pub rounds: u32,
    pub salt: String,
    pub cipher: String,
    pub nonce: String,
    pub created_at: i64,
    pub device: String,
    #[serde(default)]
    pub app_version: String,
    #[serde(default)]
    pub counts: Option<ExportCounts>,
    pub ciphertext: String,
}

/// 本机名字（写进信封，方便一眼看出云端那份是谁上传的）。取不到就叫「这台电脑」。
pub fn device_name() -> String {
    let raw = std::env::var("COMPUTERNAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "这台电脑".to_string());
    raw.trim().chars().take(48).collect()
}

/// 数据目录（app.db 所在目录）。
fn data_dir(db: &Db) -> Result<std::path::PathBuf, String> {
    db.path
        .parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| "取不到数据目录".to_string())
}

/// 实际用的同步目录：配置了就用配置的（支持相对路径，相对数据目录）；没配置就用 <数据目录>/sync。
pub fn resolve_dir(db: &Db) -> Result<(String, std::path::PathBuf), String> {
    let configured = db::setting_get(db, KEY_DIR)?.unwrap_or_default().trim().to_string();
    let base = data_dir(db)?;
    if configured.is_empty() {
        Ok((String::new(), base.join("sync")))
    } else {
        let p = std::path::Path::new(&configured);
        let abs = if p.is_absolute() {
            p.to_path_buf()
        } else {
            base.join(p)
        };
        Ok((configured, abs))
    }
}

/// 派生 32 字节密钥。
fn derive_key(pass: &str, salt: &[u8], rounds: u32) -> [u8; 32] {
    let mut key = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<Sha256>(pass.as_bytes(), salt, rounds, &mut key);
    key
}

/// 把一份快照正文加密封进信封字符串。\`rounds\` 生产用 \`ROUNDS\`，测试传小值。
pub fn seal(payload: &str, pass: &str, rounds: u32, device: &str, counts: Option<ExportCounts>, created_at: i64) -> Result<String, String> {
    if pass.is_empty() {
        return Err("先填同步口令——它只用来加解密，不会上传，也不会存进本机".into());
    }
    if pass.chars().count() < PASS_MIN {
        return Err(format!("同步口令至少 {PASS_MIN} 个字符"));
    }
    if !(MIN_ROUNDS..=MAX_ROUNDS).contains(&rounds) {
        return Err(format!("轮数 {rounds} 不在合理范围里"));
    }
    let mut salt = [0u8; SALT_LEN];
    let mut nonce = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut salt);
    OsRng.fill_bytes(&mut nonce);
    let key = derive_key(pass, &salt, rounds);
    let cipher = XChaCha20Poly1305::new(Key::from_slice(&key));
    let ct = cipher
        .encrypt(XNonce::from_slice(&nonce), Payload { msg: payload.as_bytes(), aad: AAD })
        .map_err(|e| format!("加密失败：{e}"))?;
    let env = Envelope {
        format: FORMAT.to_string(),
        version: VERSION,
        kdf: KDF.to_string(),
        rounds,
        salt: B64.encode(salt),
        cipher: CIPHER.to_string(),
        nonce: B64.encode(nonce),
        created_at,
        device: device.to_string(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        counts,
        ciphertext: B64.encode(&ct),
    };
    let mut out = serde_json::to_string_pretty(&env).map_err(|e| format!("序列化信封失败：{e}"))?;
    out.push('\n');
    Ok(out)
}

fn dec_b64(s: &str, what: &str) -> Result<Vec<u8>, String> {
    B64.decode(s.trim()).map_err(|_| format!("同步文件的 {what} 不是合法的 base64"))
}

/// 解开信封：返回（快照正文, 信封明文）。口令不对或密文被改都会在认证标签上失败。
pub fn open(text: &str, pass: &str) -> Result<(String, Envelope), String> {
    if pass.is_empty() {
        return Err("先填同步口令——它只用来加解密，不会上传，也不会存进本机".into());
    }
    let env: Envelope = serde_json::from_str(text.trim()).map_err(|_| "同步目录里的文件不是 Helm 同步信封（不是合法 JSON）".to_string())?;
    if env.format != FORMAT {
        return Err(format!("不是 Helm 同步文件（format 是「{}」）", env.format));
    }
    if env.version != VERSION {
        return Err(format!("不支持的同步格式版本 {}——这一版只认 {VERSION}", env.version));
    }
    if env.kdf != KDF {
        return Err(format!("不认识的密钥派生方式「{}」", env.kdf));
    }
    if env.cipher != CIPHER {
        return Err(format!("不认识的加密算法「{}」", env.cipher));
    }
    if !(MIN_ROUNDS..=MAX_ROUNDS).contains(&env.rounds) {
        return Err(format!("信封里的轮数 {} 不在合理范围里", env.rounds));
    }
    let salt = dec_b64(&env.salt, "salt")?;
    let nonce = dec_b64(&env.nonce, "nonce")?;
    let ct = dec_b64(&env.ciphertext, "ciphertext")?;
    if salt.len() != SALT_LEN || nonce.len() != NONCE_LEN || ct.is_empty() {
        return Err("同步文件损坏了（盐 / nonce / 密文长度不对）".into());
    }
    let key = derive_key(pass, &salt, env.rounds);
    let cipher = XChaCha20Poly1305::new(Key::from_slice(&key));
    let pt = cipher
        .decrypt(XNonce::from_slice(&nonce), Payload { msg: &ct, aad: AAD })
        .map_err(|_| "口令不对，或者云端的这份文件坏了（解密校验没通过）".to_string())?;
    let text = String::from_utf8(pt).map_err(|_| "解密出来的不是 UTF-8 文字".to_string())?;
    Ok((text, env))
}

/// 只读信封的明文部分（不碰口令、不解密）。
pub fn peek(text: &str) -> Result<Envelope, String> {
    let env: Envelope = serde_json::from_str(text.trim()).map_err(|_| "不是 Helm 同步信封".to_string())?;
    if env.format != FORMAT {
        return Err(format!("不是 Helm 同步文件（format 是「{}」）", env.format));
    }
    if env.version != VERSION {
        return Err(format!("不支持的同步格式版本 {}", env.version));
    }
    Ok(env)
}

fn counts_of_last(db: &Db) -> Result<Option<LastSync>, String> {
    let Some(raw) = db::setting_get(db, KEY_LAST)? else {
        return Ok(None);
    };
    Ok(serde_json::from_str::<LastSync>(&raw).ok())
}

fn write_last(db: &Db, last: &LastSync) -> Result<(), String> {
    let s = serde_json::to_string(last).map_err(|e| format!("序列化同步回执失败：{e}"))?;
    db::setting_set(db, KEY_LAST, &s).map_err(|e| format!("记录同步回执失败：{e}"))
}

/// 看状态（只读，不联网、不解密）。
pub fn state(db: &Db) -> Result<SyncState, String> {
    let (configured, dir) = resolve_dir(db)?;
    let path = dir.join(FILE_NAME);
    let mut remote = None;
    let mut problem = None;
    if path.exists() {
        match std::fs::read_to_string(&path) {
            Ok(text) => match peek(&text) {
                Ok(env) => {
                    let meta = std::fs::metadata(&path).ok();
                    let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(text.len() as u64);
                    let modified_at = meta
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_millis() as i64)
                        .unwrap_or(0);
                    remote = Some(RemoteInfo {
                        path: path.display().to_string(),
                        bytes,
                        created_at: env.created_at,
                        device: env.device.clone(),
                        app_version: env.app_version.clone(),
                        modified_at,
                        counts: env.counts.clone(),
                    });
                }
                Err(e) => problem = Some(e),
            },
            Err(e) => problem = Some(format!("读不了同步文件：{e}")),
        }
    }
    Ok(SyncState {
        dir: configured,
        resolved: dir.display().to_string(),
        remote,
        last: counts_of_last(db)?,
        problem,
    })
}

/// 保存同步目录（空串 = 回到默认 <数据目录>/sync）。返回保存后的状态。
pub fn set_dir(db: &Db, dir: &str) -> Result<SyncState, String> {
    let d = dir.trim();
    if d.chars().count() > 400 {
        return Err("同步目录太长了（最多 400 个字符）".into());
    }
    if d.contains('\n') || d.contains('\r') {
        return Err("同步目录不能换行".into());
    }
    db::setting_set(db, KEY_DIR, d).map_err(|e| format!("保存同步目录失败：{e}"))?;
    state(db)
}

fn now_ms() -> i64 {
    db::now_ms()
}

/// 上传：把本机数据导出成一份快照 → 加密封进同步目录的 helm-sync.helm（先写临时文件再改名，不会留半截）。
/// 返回上传后的状态。
pub fn push(db: &Db, pass: &str) -> Result<SyncState, String> {
    // 口令校验放在导出之前，免得口令不合格还白写一份导出文件。
    if pass.is_empty() {
        return Err("先填同步口令——它只用来加解密，不会上传，也不会存进本机".into());
    }
    if pass.chars().count() < PASS_MIN {
        return Err(format!("同步口令至少 {PASS_MIN} 个字符"));
    }
    let info = settings::export(db)?;
    let exported_at = info.at;
    let payload = std::fs::read_to_string(&info.path).map_err(|e| format!("读不了刚导出的快照：{e}"))?;
    let sealed = seal(&payload, pass, ROUNDS, &device_name(), Some(info.counts.clone()), exported_at)?;
    let (_, dir) = resolve_dir(db)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("建不了同步目录 {}：{e}", dir.display()))?;
    let path = dir.join(FILE_NAME);
    let tmp = dir.join(format!("{FILE_NAME}.tmp"));
    std::fs::write(&tmp, sealed.as_bytes()).map_err(|e| format!("写同步文件失败：{e}"))?;
    // Windows 上 rename 覆盖已有文件不一定成（std 用 MoveFileEx 覆盖，可以）；保险起见失败就删了再改一次。
    if let Err(e) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&path);
        std::fs::rename(&tmp, &path).map_err(|e2| format!("替换同步文件失败：{e2}（{e}）"))?;
    }
    let bytes = sealed.len() as u64;
    let last = LastSync {
        action: "push".into(),
        at: now_ms(),
        bytes,
        created_at: exported_at,
        device: device_name(),
        counts: Some(info.counts),
        safety: None,
    };
    write_last(db, &last)?;
    state(db)
}

/// 拉取：读同步目录里的 helm-sync.helm → 用口令解开 → 走 settings::import 整份替换本机数据
/// （导入前自动留安全快照）→ 把同步目录与本机回执写回。返回拉取后的状态。
pub fn pull(db: &Db, pass: &str) -> Result<SyncState, String> {
    if pass.is_empty() {
        return Err("先填同步口令——它只用来加解密，不会上传，也不会存进本机".into());
    }
    let (my_dir, dir) = resolve_dir(db)?;
    let path = dir.join(FILE_NAME);
    if !path.exists() {
        return Err("同步目录里还没有云端快照——先在有一份数据的机器上点「上传」".into());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("读不了同步文件：{e}"))?;
    let (payload, env) = open(&text, pass)?;
    let res = settings::import(db, Some(&path.display().to_string()), Some(&payload))?;
    // 同步目录是本机的：对方的设置里若带了它自己的 sync.dir，不能跟着过来。
    db::setting_set(db, KEY_DIR, &my_dir).map_err(|e| format!("恢复本机同步目录失败：{e}"))?;
    let last = LastSync {
        action: "pull".into(),
        at: now_ms(),
        bytes: text.len() as u64,
        created_at: env.created_at,
        device: env.device.clone(),
        counts: Some(ExportCounts {
            notes: res.counts.notes,
            todos: res.counts.todos,
            events: res.counts.events,
            memory: res.counts.memory,
            folders: res.counts.folders,
            tags: res.counts.tags,
            apps: res.counts.apps,
            settings: res.counts.settings,
        }),
        safety: Some(res.safety.name.clone()),
    };
    write_last(db, &last)?;
    state(db)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("helm-sync-{name}-{}", db::now_ms()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    const PASS: &str = "correct horse battery";
    const FAST: u32 = 1_000;

    #[test]
    fn seal_and_open_round_trip_hides_payload_and_rejects_wrong_password_or_tampering() {
        let payload = "{\"format\":\"helm-export\",\"notes\":[{\"title\":\"私密速记标题\"}]}";
        let counts = ExportCounts { notes: 1, ..Default::default() };
        let env_text = seal(payload, PASS, FAST, "PC-A", Some(counts.clone()), 1_790_000_000_000).unwrap();
        assert!(!env_text.contains("私密速记标题"), "明文中不能出现业务数据");
        assert!(!env_text.contains("helm-export"), "明文中不能出现快照正文");
        let peeked = peek(&env_text).unwrap();
        assert_eq!(peeked.format, FORMAT);
        assert_eq!(peeked.version, VERSION);
        assert_eq!(peeked.kdf, KDF);
        assert_eq!(peeked.cipher, CIPHER);
        assert_eq!(peeked.rounds, FAST);
        assert_eq!(peeked.device, "PC-A");
        assert_eq!(peeked.created_at, 1_790_000_000_000);
        assert_eq!(peeked.counts, Some(counts));

        let (got, env) = open(&env_text, PASS).unwrap();
        assert_eq!(got, payload);
        assert_eq!(env.ciphertext, peeked.ciphertext);

        // 错口令
        let err = open(&env_text, "wrong password!").unwrap_err();
        assert!(err.contains("口令不对"), "实际：{err}");
        // 篡改密文（改一个字符；base64 里换一个不同的字符）
        let mut bad = peeked.clone();
        let mut ct = bad.ciphertext.clone();
        let last = ct.pop().unwrap();
        ct.push(if last == 'A' { 'B' } else { 'A' });
        bad.ciphertext = ct;
        let bad_text = serde_json::to_string(&bad).unwrap();
        let err = open(&bad_text, PASS).unwrap_err();
        assert!(err.contains("口令不对"), "密文被改应认证失败：{err}");
        // 篡改轮数（密钥变了）
        let mut bad2 = peeked.clone();
        bad2.rounds = FAST + 1;
        let err = open(&serde_json::to_string(&bad2).unwrap(), PASS).unwrap_err();
        assert!(err.contains("口令不对"), "轮数被改应认证失败：{err}");
        // 两次加密盐与 nonce 都不同 → 密文不同
        let env2 = seal(payload, PASS, FAST, "PC-A", None, 0).unwrap();
        assert_ne!(env2, env_text);
        // 口令太短
        let err = seal(payload, "ab", FAST, "PC-A", None, 0).unwrap_err();
        assert!(err.contains("至少"), "实际：{err}");
    }

    #[test]
    fn push_writes_only_ciphertext_and_state_reports_remote_without_password() {
        let root = tmp("push");
        let a = db::open_at(&root.join("a"), false).unwrap();
        let shared = root.join("shared");
        set_dir(&a, &shared.display().to_string()).unwrap();
        db::note_create(&a, "私密速记标题", "只有口令能解开的正文").unwrap();
        db::todo_create(&a, "私密待办", None, None).unwrap();

        // 上传前没有任何云端文件
        let st0 = state(&a).unwrap();
        assert!(st0.remote.is_none());
        assert!(st0.last.is_none());
        assert!(st0.problem.is_none());

        let st = push(&a, PASS).unwrap();
        let remote = st.remote.clone().expect("上传后应看到云端文件");
        assert_eq!(remote.path, shared.join(FILE_NAME).display().to_string());
        assert!(remote.bytes > 100);
        assert_eq!(remote.device, device_name());
        assert!(remote.counts.as_ref().unwrap().notes >= 1);
        assert_eq!(st.last.as_ref().unwrap().action, "push");
        assert_eq!(st.last.as_ref().unwrap().bytes, remote.bytes);
        assert!(!shared.join(format!("{FILE_NAME}.tmp")).exists(), "临时文件不该留下");
        let text = std::fs::read_to_string(&remote.path).unwrap();
        assert!(text.contains("\"format\": \"helm-sync\""));
        assert!(!text.contains("私密速记标题"));
        assert!(!text.contains("私密待办"));
        assert!(!text.contains(PASS));

        // 状态只读：不填口令也能看到云端信息；删掉同步文件后 remote 变回空。
        let again = state(&a).unwrap();
        assert_eq!(again.remote, st.remote);
        std::fs::remove_file(&remote.path).unwrap();
        assert!(state(&a).unwrap().remote.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn pull_replaces_local_data_keeps_sync_dir_leaves_safety_snapshot_and_rejects_wrong_password() {
        let root = tmp("pull");
        let a = db::open_at(&root.join("a"), false).unwrap();
        let b = db::open_at(&root.join("b"), false).unwrap();
        let shared = root.join("shared");
        set_dir(&a, &shared.display().to_string()).unwrap();
        set_dir(&b, &shared.display().to_string()).unwrap();
        db::note_create(&a, "A 的速记", "上传方的正文").unwrap();
        db::todo_create(&a, "A 的待办", None, None).unwrap();
        push(&a, PASS).unwrap();

        db::note_create(&b, "B 的旧速记", "拉取后不该还在").unwrap();
        db::setting_set(&b, "pref.zoom", "90").unwrap();

        // 错口令：报错且 B 的数据纹丝不动。
        let err = pull(&b, "wrong password").unwrap_err();
        assert!(err.contains("口令不对"), "实际：{err}");
        assert!(db::note_list(&b, 100).unwrap().iter().any(|n| n.title == "B 的旧速记"));
        assert!(state(&b).unwrap().last.is_none() || state(&b).unwrap().last.as_ref().unwrap().action == "push");

        let st = pull(&b, PASS).unwrap();
        let notes = db::note_list(&b, 100).unwrap();
        assert!(notes.iter().any(|n| n.title == "A 的速记"), "A 的速记应被拉过来");
        assert!(!notes.iter().any(|n| n.title == "B 的旧速记"), "B 的旧速记应被替换");
        assert!(db::todo_list(&b, 100).unwrap().iter().any(|t| t.title == "A 的待办"));
        let last = st.last.clone().unwrap();
        assert_eq!(last.action, "pull");
        assert_eq!(last.device, device_name());
        let safety = last.safety.clone().expect("拉取应留安全快照");
        assert!(crate::backup::list(&b).items.iter().any(|it| it.name == safety && it.kind == "safety" && it.valid));
        // 同步目录仍是 B 自己的配置
        assert_eq!(st.dir, shared.display().to_string());
        assert_eq!(st.resolved, shared.display().to_string());
        assert_eq!(db::setting_get(&b, KEY_DIR).unwrap().as_deref(), Some(shared.display().to_string().as_str()));
        // 再传一次 B（现在是 A 的数据+本机回执），A 能拉回同样的内容且不丢同步目录
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn validation_and_default_directory() {
        let root = tmp("valid");
        let a = db::open_at(&root.join("a"), false).unwrap();
        // 默认目录 = <数据目录>/sync，配置为空
        let st = state(&a).unwrap();
        assert_eq!(st.dir, "");
        assert_eq!(st.resolved, root.join("a").join("sync").display().to_string());
        // 空口令 / 太短口令
        let err = push(&a, "").unwrap_err();
        assert!(err.contains("同步口令"), "实际：{err}");
        let err = push(&a, "ab").unwrap_err();
        assert!(err.contains("至少"), "实际：{err}");
        let err = pull(&a, PASS).unwrap_err();
        assert!(err.contains("还没有云端快照"), "实际：{err}");
        // 默认目录上传后落在 <数据目录>/sync/helm-sync.helm，无需先配置
        let st = push(&a, PASS).unwrap();
        assert!(root.join("a").join("sync").join(FILE_NAME).exists());
        assert!(st.remote.is_some());
        // 目录里有坏文件：state 给出 problem 而不是报错
        std::fs::write(root.join("a").join("sync").join(FILE_NAME), "not json").unwrap();
        let st = state(&a).unwrap();
        assert!(st.remote.is_none());
        assert!(st.problem.is_some());
        // 清空目录配置 → 回默认；换行被拒
        let st = set_dir(&a, "  ").unwrap();
        assert_eq!(st.dir, "");
        let err = set_dir(&a, "a\nb").unwrap_err();
        assert!(err.contains("换行"), "实际：{err}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
