//! 模型配置：服务商、Base URL、模型名，以及那把 Key 该放哪里。
//!
//! 一条硬规则（ARCHITECTURE §17.2）：**Key 不进 settings 表**。
//! 表里只有 provider / base_url / model，Key 进 Windows 凭据管理器
//! （target `helm/model`）。这样把 %APPDATA%\Helm 整个目录拷给别人也不泄露 Key。
//!
//! 为什么不用「存本地加密文件」这条兜底：DPAPI 只在同用户同机器可解，
//! 便携版拷到别的机器就全废；凭据管理器是系统提供的、用户能自己看见和删掉的地方，
//! 出问题时（企业策略禁写）我们退到「只存内存，本次运行有效」并明确告诉用户。

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::db::Db;

const KEY_SETTING: &str = "model.cfg";
const CRED_SERVICE: &str = "helm";
const CRED_USER: &str = "model";

/// 出厂默认模型名：装了就能用，不用先去官网查该填什么。
pub const MODEL_DEFAULT: &str = "deepseek-chat";

/// 设置页 / 引导里列出的官方模型（写库时按名字选，也能自己填）。
pub const MODELS: &[&str] = &["deepseek-chat", "deepseek-reasoner"];

/// 用户能看到的那部分配置。`has_key` 是给界面用的：真值永不出现在这里。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCfg {
    #[serde(default = "d_provider")]
    pub provider: String,
    #[serde(default = "d_base")]
    pub base_url: String,
    #[serde(default = "d_model")]
    pub model: String,
    /// 上次测试的结果：None 表示从没测过（与「测过但失败」要分开）。
    #[serde(default)]
    pub last_ok: Option<bool>,
    #[serde(default)]
    pub last_ms: Option<i64>,
    #[serde(default)]
    pub last_at: Option<i64>,
    /// 能不能看图：None = 按模型名自动判断，Some(true/false) = 用户手动指定。
    #[serde(default)]
    pub vision: Option<bool>,
}

fn d_provider() -> String {
    "deepseek".into()
}
fn d_base() -> String {
    "https://api.deepseek.com".into()
}

fn d_model() -> String {
    MODEL_DEFAULT.into()
}

impl Default for ModelCfg {
    fn default() -> Self {
        ModelCfg {
            provider: d_provider(),
            base_url: d_base(),
            model: d_model(),
            last_ok: None,
            last_ms: None,
            last_at: None,
            vision: None,
        }
    }
}

/// 按模型名猜能不能看图。只认常见多模态模型名；认不出来就当不能，
/// 宁可少发图也不让纯文本模型因为多出来的 image_url 整轮报错。
fn guess_vision(model: &str) -> bool {
    let m = model.trim().to_lowercase();
    if m.is_empty() {
        return false;
    }
    const YES: [&str; 30] = [
        "gpt-4o", "gpt-4.1", "gpt-4.5", "gpt-5", "chatgpt-4o",
        "claude", "gemini", "glm-4v", "glm-4.1v", "glm-4.5v",
        "qwen-vl", "qwen2-vl", "qwen2.5-vl", "qwen3-vl", "qwen2.5-omni", "qwen3-omni",
        "llava", "internvl", "minicpm-v", "pixtral", "vision",
        "deepseek-vl", "kimi-vl", "llama4", "llama-4", "gemma-3",
        "phi-3.5-vision", "phi-4-multimodal", "step-1v", "doubao-vision",
    ];
    if YES.iter().any(|k| m.contains(k)) {
        return true;
    }
    // o1 / o3 / o4-mini 这类：只认整串开头，免得 "foo1" 误判。
    m == "o1" || m.starts_with("o1-") || m == "o3" || m.starts_with("o3-")
        || m == "o4-mini" || m.starts_with("o4-mini-")
        || m.ends_with("-vl") || m.contains("-vl-")
}

/// 显式设置优先，否则按模型名自动判断。
pub fn vision_effective(cfg: &ModelCfg) -> bool {
    match cfg.vision {
        Some(v) => v,
        None => guess_vision(&cfg.model),
    }
}

/// 这一轮要不要把图放进消息里。
pub fn vision_on(db: &Db) -> bool {
    vision_effective(&read(db))
}

fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn read(db: &Db) -> ModelCfg {
    let raw: Option<String> = db
        .conn
        .lock()
        .ok()
        .and_then(|c| {
            c.query_row(
                "SELECT value FROM settings WHERE key=?1",
                params![KEY_SETTING],
                |r| r.get(0),
            )
            .ok()
        });
    raw.and_then(|s| serde_json::from_str::<ModelCfg>(&s).ok())
        .unwrap_or_default()
}

fn write(db: &Db, cfg: &ModelCfg) -> Result<(), String> {
    let json = serde_json::to_string(cfg).map_err(|e| format!("序列化模型配置失败：{e}"))?;
    let conn = db.conn.lock().map_err(|_| "数据库被占用".to_string())?;
    conn.execute(
        "INSERT INTO settings(key,value) VALUES(?1,?2)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![KEY_SETTING, json],
    )
    .map_err(|e| format!("保存模型配置失败：{e}"))?;
    Ok(())
}

/// 凭据管理器里的那一把。读不到当「没设过」，不报错——
/// 用户可能刚刚在系统里把它删了，那不是应用的故障。
fn cred() -> Option<keyring::Entry> {
    keyring::Entry::new(CRED_SERVICE, CRED_USER).ok()
}

pub fn has_key() -> bool {
    cred()
        .and_then(|e| e.get_password().ok())
        .map(|s| !s.is_empty())
        .unwrap_or(false)
}

/// 给前端发请求用。只在「要真的调一次」时取，不缓存到 localStorage。
fn get_key() -> Result<String, String> {
    let e = cred().ok_or("系统凭据不可用")?;
    e.get_password().map_err(|_| "还没有填 API Key".into())
}

/// 界面状态：配置 + 有没有 Key + 上次测试结果。
#[derive(Serialize)]
pub struct ModelState {
    #[serde(flatten)]
    pub cfg: ModelCfg,
    /// 这一轮到底发不发图（显式设置，或按模型名自动猜出来的结果）。
    pub vision_effective: bool,
    pub has_key: bool,
    /// 凭据管理器写不进去时为真——此时 Key 只在本进程内存里有效。
    pub key_volatile: bool,
}

thread_local! {
    /// 凭据管理器不可用（企业策略禁写）时的内存兜底。
    static VOLATILE_KEY: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

pub fn get(db: &Db) -> ModelState {
    let vol = VOLATILE_KEY.with(|v| v.borrow().is_some());
    let cfg = read(db);
    let vision_effective = vision_effective(&cfg);
    ModelState {
        has_key: has_key() || vol,
        cfg,
        vision_effective,
        key_volatile: vol && !has_key(),
    }
}

/// 存配置。`api_key` 为 None 表示「不动已有的 Key」，
/// 为 Some("") 表示「清掉」——三态比两个布尔参数清楚。
pub fn set(db: &Db, provider: &str, base_url: &str, model: &str, api_key: Option<String>) -> Result<ModelState, String> {
    let mut cfg = read(db);
    cfg.provider = provider.trim().to_string();
    cfg.base_url = base_url.trim().trim_end_matches('/').to_string();
    cfg.model = model.trim().to_string();
    write(db, &cfg)?;

    if let Some(k) = api_key {
        let k = k.trim().to_string();
        match cred() {
            Some(e) if k.is_empty() => {
                let _ = e.delete_credential();
                VOLATILE_KEY.with(|v| *v.borrow_mut() = None);
            }
            Some(e) => match e.set_password(&k) {
                Ok(()) => VOLATILE_KEY.with(|v| *v.borrow_mut() = None),
                Err(_) => VOLATILE_KEY.with(|v| *v.borrow_mut() = Some(k)),
            },
            None => VOLATILE_KEY.with(|v| *v.borrow_mut() = if k.is_empty() { None } else { Some(k) }),
        }
    }
    Ok(get(db))
}

/// 取 Key 明文，只给「测一下」和将来的请求用。
pub fn key() -> Result<String, String> {
    if let Some(k) = VOLATILE_KEY.with(|v| v.borrow().clone()) {
        return Ok(k);
    }
    get_key()
}

/// 设置「能不能看图」：auto = 按模型名自己判断，on = 总是发图，off = 从不发图。
pub fn set_vision(db: &Db, mode: &str) -> Result<ModelState, String> {
    let mut cfg = read(db);
    cfg.vision = match mode.trim().to_lowercase().as_str() {
        "auto" | "" => None,
        "on" | "true" | "yes" => Some(true),
        "off" | "false" | "no" => Some(false),
        other => return Err(format!("vision 只认 auto / on / off，收到 {other}")),
    };
    write(db, &cfg)?;
    Ok(get(db))
}

/// 记录一次测试结果。`ok=false` 也要记——「测过但失败」与「从没测过」
/// 在界面上是两种不同的状态（DESIGN §19.3）。
pub fn record_test(db: &Db, ok: bool, ms: i64) -> Result<ModelState, String> {
    let mut cfg = read(db);
    cfg.last_ok = Some(ok);
    cfg.last_ms = Some(ms);
    cfg.last_at = Some(now_ms());
    write(db, &cfg)?;
    Ok(get(db))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cfg_roundtrip_keeps_fields() {
        let dir = std::env::temp_dir().join("helm_model_test");
        let _ = std::fs::remove_dir_all(&dir);
        let db = crate::db::open_at(&dir, true).unwrap();
        let cfg = ModelCfg {
            provider: "ollama".into(),
            base_url: "http://127.0.0.1:11434/v1".into(),
            model: "qwen2.5".into(),
            last_ok: Some(true),
            last_ms: Some(238),
            last_at: Some(1),
            vision: Some(true),
        };
        write(&db, &cfg).unwrap();
        let back = read(&db);
        assert_eq!(back.provider, "ollama");
        assert_eq!(back.model, "qwen2.5");
        assert_eq!(back.last_ms, Some(238));
        assert_eq!(back.vision, Some(true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn vision_guesses_from_model_name_and_can_be_overridden() {
        assert!(guess_vision("gpt-4o-mini"));
        assert!(guess_vision("claude-3-5-sonnet"));
        assert!(guess_vision("qwen2.5-vl-7b"));
        assert!(guess_vision("o4-mini"));
        assert!(!guess_vision("deepseek-chat"));
        assert!(!guess_vision(""));
        let mut cfg = ModelCfg::default();
        cfg.model = "deepseek-chat".into();
        assert!(!vision_effective(&cfg));
        cfg.vision = Some(true);
        assert!(vision_effective(&cfg), "手动开了就得发图");
        cfg.model = "gpt-4o".into();
        cfg.vision = Some(false);
        assert!(!vision_effective(&cfg), "手动关了就不发");

        let dir = std::env::temp_dir().join("helm_model_vision");
        let _ = std::fs::remove_dir_all(&dir);
        let db = crate::db::open_at(&dir, true).unwrap();
        assert!(!vision_on(&db), "默认 deepseek 不开图");
        set_vision(&db, "on").unwrap();
        assert!(vision_on(&db));
        set_vision(&db, "off").unwrap();
        assert!(!vision_on(&db));
        set_vision(&db, "auto").unwrap();
        assert_eq!(read(&db).vision, None);
        assert!(set_vision(&db, "bogus").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fresh_install_defaults_to_official_deepseek() {
        let dir = std::env::temp_dir().join("helm_model_test3");
        let _ = std::fs::remove_dir_all(&dir);
        let db = crate::db::open_at(&dir, true).unwrap();
        let cfg = read(&db);
        assert_eq!(cfg.provider, "deepseek");
        assert_eq!(cfg.base_url, "https://api.deepseek.com");
        assert_eq!(cfg.model, "deepseek-chat");
        assert_eq!(cfg.model, MODEL_DEFAULT);
        // 旧版写下的配置少了 model 字段时回落到官方默认名；
        // 用户主动清空的字段（空串）保持空，不回填。
        let mut v = serde_json::to_value(ModelCfg::default()).unwrap();
        v.as_object_mut().unwrap().remove("model");
        let old: ModelCfg = serde_json::from_value(v).unwrap();
        assert_eq!(old.model, "deepseek-chat");
        assert_eq!(old.base_url, "https://api.deepseek.com");
        let cleared = ModelCfg { model: String::new(), base_url: String::new(), ..ModelCfg::default() };
        assert_eq!(cleared.model, "");
        assert_eq!(cleared.base_url, "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn base_url_loses_trailing_slash() {
        let dir = std::env::temp_dir().join("helm_model_test2");
        let _ = std::fs::remove_dir_all(&dir);
        let db = crate::db::open_at(&dir, true).unwrap();
        set(&db, "custom", "https://x.dev/v1///", "m", None).unwrap();
        assert_eq!(read(&db).base_url, "https://x.dev/v1");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
