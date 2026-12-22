//! MCP 客户端（TOOLS.md §10）：把外部 MCP 服务器的工具接进 Helm 的 Agent。
//!
//! 五个决定：
//! 1. **两种传输**：stdio（子进程，按行分隔的 JSON-RPC 2.0）与 Streamable HTTP
//!    （POST + application/json 或 text/event-stream 响应）。都是同步实现——
//!    和 llm.rs 同一个理由：Helm 的 Agent 本来就是同步循环，不为了 MCP 引一个运行时。
//! 2. **连接常驻 + 目录缓存**：stdio 子进程连上后一直活着（tools/call 共享同一进程，
//!    服务器内存里的状态对后续调用可见）；tools/list 结果缓存 30 秒，失败缓存 20 秒，
//!    这样一次 tool.search 不会被挂掉的服务器反复拖 10 秒。
//! 3. **失败隔离**：每个服务器独立连接、独立超时、独立报错。一个连不上只影响它自己的工具。
//! 4. **名字**：暴露给模型的名字是 mcp__<server>__<tool>，只含 [a-z0-9_-]，最长 64——
//!    OpenAI 兼容接口的 function name 限制。原始 server/tool 名留在目录里给 UI 和审计看。
//! 5. **外部内容一律不可信**：调用结果在 agent 里统一标 data.untrusted=true；
//!    非只读工具默认 kind=act / risk=1，按默认矩阵进审批。

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::{self, Db};

/// 保存服务器列表的设置键（JSON 数组）。
pub const KEY_SERVERS: &str = "mcp.servers";
/// 每个服务器的人工权限覆盖：{"name": "auto"|"ask"|"deny"}。不存 pref.v1，
/// 因为前端的 pref.v1 清理只认 44 个原生工具名，会把不认识的键丢掉。
pub const KEY_PERMS: &str = "mcp.perms";

/// 连接 + initialize + tools/list 的等待上限（TOOLS.md §10：连接超时 10s）。
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const LIST_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_CALL_TIMEOUT_MS: u64 = 60_000;
const MIN_TIMEOUT_MS: u64 = 1_000;
const MAX_TIMEOUT_MS: u64 = 300_000;
/// tools/list 缓存多久。
const OK_TTL: Duration = Duration::from_secs(30);
/// 连接失败后多久内不再重试（避免每次检索都卡 10 秒）。
const FAIL_TTL: Duration = Duration::from_secs(20);
/// 单次工具结果最多喂给模型多少字符。
const MAX_RESULT_CHARS: usize = 20_000;
/// 协议版本：客户端能说的最新版；服务器回别的版本也照用（向后兼容）。
const PROTOCOL_VERSION: &str = "2025-06-18";
const MAX_TOOLS_PER_SERVER: usize = 200;
const MAX_PAGES: usize = 10;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn default_transport() -> String {
    "stdio".to_string()
}
fn default_true() -> bool {
    true
}
fn default_timeout() -> u64 {
    DEFAULT_CALL_TIMEOUT_MS
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ServerCfg {
    pub name: String,
    #[serde(default = "default_transport")]
    pub transport: String,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_timeout")]
    pub timeout_ms: u64,
}

impl ServerCfg {
    fn signature(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolView {
    /// 暴露给模型的合成名。
    pub name: String,
    /// 服务器里的原始工具名。
    pub raw: String,
    pub title: String,
    pub desc: String,
    pub read_only: bool,
    pub kind: String,
    pub risk: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ServerView {
    pub name: String,
    pub transport: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub enabled: bool,
    pub timeout_ms: u64,
    pub tools: Vec<ToolView>,
    /// 最近一次连接/列工具是否成功。
    pub ok: bool,
    /// 是否已经尝试过连接（false = 刚加进来还没测）。
    pub checked: bool,
    pub error: Option<String>,
    pub latency_ms: u64,
    pub server_info: String,
    pub protocol: String,
    /// 生效的服务器级权限：auto / ask / deny（覆盖或默认口径）。
    pub perm: String,
    /// true = 用户在设置里手动覆盖过；false = 跟随默认（全只读自动，否则询问）。
    pub perm_custom: bool,
}

#[derive(Debug, Clone)]
pub struct McpErr {
    pub code: &'static str,
    pub message: String,
    pub hint: String,
}

impl McpErr {
    fn new(code: &'static str, message: impl Into<String>, hint: impl Into<String>) -> Self {
        Self { code, message: message.into(), hint: hint.into() }
    }
    fn unavailable(msg: impl Into<String>) -> Self {
        Self::new("mcp_unavailable", msg, "去 设置 → MCP 看看这个服务器：测试连接、检查命令或地址；不需要就禁用")
    }
    fn timeout(what: &str, d: Duration) -> Self {
        Self::new(
            "mcp_timeout",
            format!("{what}在 {} 秒内没有响应，已中止等待", d.as_secs_f32().round()),
            "服务器可能卡住了或太慢：去 设置 → MCP 测试连接，或把超时调大；这一步没有执行完，别当成功了",
        )
    }
}

// ---------------------------------------------------------------- 配置

/// 校验并规范化一份服务器配置（来自前端或测试）。
pub fn normalize(v: &Value) -> Result<ServerCfg, String> {
    let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    if name.is_empty() {
        return Err("给服务器起个名字（会出现在工具名里）".into());
    }
    if name.chars().count() > 40 {
        return Err("名字最多 40 个字".into());
    }
    let transport = v
        .get("transport")
        .and_then(|x| x.as_str())
        .unwrap_or("stdio")
        .trim()
        .to_ascii_lowercase();
    if transport != "stdio" && transport != "http" {
        return Err("transport 只认 stdio 或 http".into());
    }
    let command = v.get("command").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    let url = v.get("url").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    if transport == "stdio" && command.is_empty() {
        return Err("stdio 服务器要填启动命令，比如 node 或 npx".into());
    }
    if transport == "http" && !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("HTTP 服务器要填以 http:// 或 https:// 开头的地址".into());
    }
    let args: Vec<String> = match v.get("args") {
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect(),
        Some(Value::String(s)) => s.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect(),
        _ => Vec::new(),
    };
    if args.iter().any(|a| a.chars().count() > 2000) {
        return Err("单个参数太长了".into());
    }
    let str_map = |key: &str| -> Result<BTreeMap<String, String>, String> {
        let mut out = BTreeMap::new();
        match v.get(key) {
            Some(Value::Object(m)) => {
                for (k, val) in m {
                    if let Some(s) = val.as_str() {
                        let k = k.trim();
                        if !k.is_empty() {
                            out.insert(k.to_string(), s.to_string());
                        }
                    }
                }
            }
            Some(Value::String(s)) => {
                // 前端「每行一个 KEY=VALUE」的写法。
                for line in s.lines() {
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }
                    let Some((k, val)) = line.split_once('=') else {
                        return Err(format!("「{line}」看不懂，要 KEY=VALUE 一行一个"));
                    };
                    if !k.trim().is_empty() {
                        out.insert(k.trim().to_string(), val.trim().to_string());
                    }
                }
            }
            _ => {}
        }
        Ok(out)
    };
    let env = str_map("env")?;
    let headers = str_map("headers")?;
    let timeout_ms = v
        .get("timeout_ms")
        .and_then(|x| x.as_u64().or_else(|| x.as_str().and_then(|s| s.trim().parse().ok())))
        .unwrap_or(DEFAULT_CALL_TIMEOUT_MS)
        .clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS);
    let enabled = v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(true);
    Ok(ServerCfg { name, transport, command, args, env, url, headers, enabled, timeout_ms })
}

pub fn load(db: &Db) -> Vec<ServerCfg> {
    let raw = db::setting_get(db, KEY_SERVERS).ok().flatten().unwrap_or_default();
    let Ok(arr) = serde_json::from_str::<Value>(&raw) else {
        return Vec::new();
    };
    let mut out: Vec<ServerCfg> = Vec::new();
    for item in arr.as_array().into_iter().flatten() {
        if let Ok(cfg) = normalize(item) {
            if !out.iter().any(|c| c.name == cfg.name) {
                out.push(cfg);
            }
        }
    }
    out
}

fn store(db: &Db, list: &[ServerCfg]) -> Result<(), String> {
    db::setting_set(db, KEY_SERVERS, &serde_json::to_string(list).map_err(|e| e.to_string())?)
}

pub fn save(db: &Db, v: &Value) -> Result<String, String> {
    let cfg = normalize(v)?;
    let mut list = load(db);
    if let Some(slot) = list.iter_mut().find(|c| c.name == cfg.name) {
        *slot = cfg.clone();
    } else {
        if list.len() >= 50 {
            return Err("最多接 50 个 MCP 服务器".into());
        }
        list.push(cfg.clone());
    }
    store(db, &list)?;
    drop_server(&cfg.name);
    Ok(cfg.name)
}

pub fn remove(db: &Db, name: &str) -> Result<(), String> {
    let mut list = load(db);
    list.retain(|c| c.name != name);
    store(db, &list)?;
    drop_server(name);
    let mut perms = load_perms(db);
    if perms.remove(name).is_some() {
        let _ = db::setting_set(db, KEY_PERMS, &serde_json::to_string(&perms).unwrap_or_default());
    }
    Ok(())
}

pub fn load_perms(db: &Db) -> HashMap<String, String> {
    let raw = db::setting_get(db, KEY_PERMS).ok().flatten().unwrap_or_default();
    let mut out = HashMap::new();
    if let Ok(Value::Object(m)) = serde_json::from_str::<Value>(&raw) {
        for (k, v) in m {
            if let Some(s) = v.as_str() {
                if matches!(s, "auto" | "ask" | "deny") {
                    out.insert(k, s.to_string());
                }
            }
        }
    }
    out
}

/// 设置某个服务器的权限覆盖；空串 = 回到默认（只读自动，其余询问）。
pub fn set_perm(db: &Db, name: &str, perm: &str) -> Result<(), String> {
    if !load(db).iter().any(|c| c.name == name) {
        return Err(format!("没有叫「{name}」的 MCP 服务器"));
    }
    let mut perms = load_perms(db);
    if perm.is_empty() {
        perms.remove(name);
    } else if matches!(perm, "auto" | "ask" | "deny") {
        perms.insert(name.to_string(), perm.to_string());
    } else {
        return Err("权限只认 auto / ask / deny".into());
    }
    db::setting_set(db, KEY_PERMS, &serde_json::to_string(&perms).map_err(|e| e.to_string())?)
}

// ---------------------------------------------------------------- 命名

fn slug(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "x".to_string()
    } else {
        trimmed
    }
}

/// mcp__<server>__<tool>；只留 [a-z0-9_-]，最长 64。超长时截断并附一段稳定短哈希防撞名。
pub fn exposed_name(server: &str, tool: &str) -> String {
    let base = format!("mcp__{}__{}", slug(server), slug(tool));
    if base.len() <= 64 {
        return base;
    }
    // 稳定的 FNV-1a 32 位，避免「截断后两个长名字变同一个」。
    let mut h: u32 = 0x811c_9dc5;
    for b in base.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    let cut = 64 - 9;
    format!("{}_{:08x}", &base[..cut], h)
}

/// 在一组服务器里给每个服务器一个不撞的 slug（重名时后者加 _2、_3）。
pub fn server_slugs(cfgs: &[ServerCfg]) -> HashMap<String, String> {
    let mut used: HashMap<String, usize> = HashMap::new();
    let mut out = HashMap::new();
    for c in cfgs {
        let base = slug(&c.name);
        let n = used.entry(base.clone()).or_insert(0);
        *n += 1;
        let s = if *n == 1 { base } else { format!("{base}_{n}") };
        out.insert(c.name.clone(), s);
    }
    out
}

// ---------------------------------------------------------------- 目录

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolInfo {
    /// 服务器里的原始名。
    pub name: String,
    pub exposed: String,
    pub title: String,
    pub description: String,
    pub input_schema: Value,
    pub read_only: bool,
}

impl ToolInfo {
    pub fn kind(&self) -> &'static str {
        if self.read_only {
            "read"
        } else {
            "act"
        }
    }
    pub fn risk(&self) -> i64 {
        if self.read_only {
            0
        } else {
            1
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Catalog {
    sig: String,
    tools: Vec<ToolInfo>,
    fetched_at: Option<Instant>,
    failed_at: Option<Instant>,
    error: Option<String>,
    latency_ms: u64,
    server_info: String,
    protocol: String,
    checked: bool,
}

impl Catalog {
    fn fresh(&self) -> bool {
        if self.sig.is_empty() || !self.checked {
            return false;
        }
        if self.error.is_some() {
            self.failed_at.map(|t| t.elapsed() < FAIL_TTL).unwrap_or(false)
        } else {
            self.fetched_at.map(|t| t.elapsed() < OK_TTL).unwrap_or(false)
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
struct Inner {
    conns: HashMap<String, Conn>,
    catalogs: HashMap<String, Catalog>,
}

#[derive(Clone)]
enum Conn {
    Stdio(Arc<StdioConn>),
    Http(Arc<HttpConn>),
}

static INNER: OnceLock<Mutex<Inner>> = OnceLock::new();

fn inner() -> &'static Mutex<Inner> {
    INNER.get_or_init(|| Mutex::new(Inner::default()))
}

fn drop_server(name: &str) {
    let mut g = lock(inner());
    g.conns.remove(name);
    g.catalogs.remove(name);
}

/// 退出前收掉所有子进程，不留孤儿 node。
#[allow(dead_code)]
pub fn shutdown_all() {
    let mut g = lock(inner());
    g.conns.clear();
    g.catalogs.clear();
}

// ---------------------------------------------------------------- stdio 传输

pub(crate) struct StdioConn {
    stdin: Mutex<ChildStdin>,
    pending: Arc<Mutex<HashMap<i64, mpsc::Sender<Value>>>>,
    next_id: AtomicI64,
    alive: Arc<AtomicBool>,
    child: Mutex<Child>,
    stderr_tail: Arc<Mutex<Vec<String>>>,
    /// initialize 回的 serverInfo（name version）。
    info: Mutex<String>,
    protocol: Mutex<String>,
}

impl Drop for StdioConn {
    fn drop(&mut self) {
        let _ = lock(&self.child).kill();
    }
}

fn build_command(cfg: &ServerCfg) -> Command {
    #[cfg(windows)]
    let low = cfg.command.to_ascii_lowercase();
    #[cfg(windows)]
    let via_cmd = low.ends_with(".cmd") || low.ends_with(".bat");
    #[cfg(not(windows))]
    let via_cmd = false;

    let mut c = if via_cmd {
        let mut c = Command::new("cmd");
        c.arg("/D").arg("/C").arg(&cfg.command);
        c
    } else {
        Command::new(&cfg.command)
    };
    c.args(&cfg.args)
        .envs(&cfg.env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

fn spawn_stdio(cfg: &ServerCfg) -> Result<Arc<StdioConn>, McpErr> {
    let mut child = build_command(cfg).spawn().map_err(|e| {
        McpErr::unavailable(format!("服务器「{}」起不来：{e}（命令：{}）", cfg.name, cfg.command))
    })?;
    let stdin = child.stdin.take().ok_or_else(|| McpErr::unavailable("拿不到子进程的标准输入"))?;
    let stdout = child.stdout.take().ok_or_else(|| McpErr::unavailable("拿不到子进程的标准输出"))?;
    let stderr = child.stderr.take();
    let pending: Arc<Mutex<HashMap<i64, mpsc::Sender<Value>>>> = Arc::new(Mutex::new(HashMap::new()));
    let alive = Arc::new(AtomicBool::new(true));
    let stderr_tail: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));

    // stdout 读线程：按行解析 JSON-RPC 响应，按 id 投递。
    {
        let pending = pending.clone();
        let alive = alive.clone();
        thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                let Ok(line) = line else { break; };
                let t = line.trim();
                if t.is_empty() {
                    continue;
                }
                let Ok(msg) = serde_json::from_str::<Value>(t) else {
                    continue; // 服务器打的日志混进 stdout 了，不当协议消息
                };
                if let Some(id) = msg.get("id").and_then(|v| v.as_i64()) {
                    // 有 method 又没有 result/error 的是服务器反向请求，忽略。
                    if msg.get("method").is_some() && msg.get("result").is_none() && msg.get("error").is_none() {
                        continue;
                    }
                    if let Some(tx) = lock(&pending).remove(&id) {
                        let _ = tx.send(msg);
                    }
                }
            }
            alive.store(false, Ordering::SeqCst);
            // 关掉所有等待者的发送端：它们会立刻收到 Disconnected 而不是等到超时。
            lock(&pending).clear();
        });
    }
    if let Some(err) = stderr {
        let tail = stderr_tail.clone();
        thread::spawn(move || {
            let reader = BufReader::new(err);
            for line in reader.lines().map_while(Result::ok) {
                let mut g = lock(&tail);
                g.push(line.chars().take(300).collect());
                if g.len() > 12 {
                    g.remove(0);
                }
            }
        });
    }

    Ok(Arc::new(StdioConn {
        stdin: Mutex::new(stdin),
        pending,
        next_id: AtomicI64::new(1),
        alive,
        child: Mutex::new(child),
        stderr_tail,
        info: Mutex::new(String::new()),
        protocol: Mutex::new(String::new()),
    }))
}

fn stdio_stderr(conn: &StdioConn) -> String {
    let g = lock(&conn.stderr_tail);
    if g.is_empty() {
        String::new()
    } else {
        format!("；服务器错误输出：{}", g.iter().rev().take(4).cloned().collect::<Vec<_>>().join(" | "))
    }
}

fn stdio_request(conn: &StdioConn, method: &str, params: Value, timeout: Duration, what: &str) -> Result<Value, McpErr> {
    if !conn.alive.load(Ordering::SeqCst) {
        return Err(McpErr::unavailable(format!("{what}：服务器进程已经退出{}", stdio_stderr(conn))));
    }
    let id = conn.next_id.fetch_add(1, Ordering::SeqCst);
    let msg = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
    let (tx, rx) = mpsc::channel::<Value>();
    lock(&conn.pending).insert(id, tx);
    let sent = {
        let mut stdin = lock(&conn.stdin);
        writeln!(stdin, "{msg}").and_then(|_| stdin.flush())
    };
    if let Err(e) = sent {
        lock(&conn.pending).remove(&id);
        return Err(McpErr::unavailable(format!("给服务器「{what}」写请求失败：{e}{}", stdio_stderr(conn))));
    }
    match rx.recv_timeout(timeout) {
        Ok(resp) => unwrap_rpc(resp, what),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            lock(&conn.pending).remove(&id);
            Err(McpErr::timeout(what, timeout))
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            lock(&conn.pending).remove(&id);
            Err(McpErr::unavailable(format!("服务器在「{what}」时断开了连接{}", stdio_stderr(conn))))
        }
    }
}

fn stdio_notify(conn: &StdioConn, method: &str, params: Value) -> Result<(), McpErr> {
    let msg = json!({ "jsonrpc": "2.0", "method": method, "params": params });
    let mut stdin = lock(&conn.stdin);
    writeln!(stdin, "{msg}").and_then(|_| stdin.flush()).map_err(|e| McpErr::unavailable(format!("给服务器写通知失败：{e}")))
}

fn unwrap_rpc(resp: Value, what: &str) -> Result<Value, McpErr> {
    if let Some(err) = resp.get("error") {
        let code = err.get("code").and_then(|v| v.as_i64()).unwrap_or(0);
        let message = err.get("message").and_then(|v| v.as_str()).unwrap_or("未知错误");
        return Err(McpErr::new(
            "mcp_rpc_error",
            format!("{what}：服务器返回错误 {code}：{}", message.chars().take(300).collect::<String>()),
            "看错误信息：方法不支持 / 参数不对 / 服务器内部错了。改配置或换个工具",
        ));
    }
    Ok(resp.get("result").cloned().unwrap_or(Value::Null))
}

fn parse_tools(result: &Value, server_slug: &str, prev: &[ToolInfo]) -> Vec<ToolInfo> {
    let mut out: Vec<ToolInfo> = prev.to_vec();
    let Some(arr) = result.get("tools").and_then(|v| v.as_array()) else {
        return out;
    };
    for t in arr {
        if out.len() >= MAX_TOOLS_PER_SERVER {
            break;
        }
        let Some(name) = t.get("name").and_then(|v| v.as_str()).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
            continue;
        };
        if out.iter().any(|x| x.name == name) {
            continue;
        }
        let annotations = t.get("annotations");
        let read_only = annotations.and_then(|a| a.get("readOnlyHint")).and_then(|v| v.as_bool()).unwrap_or(false);
        let title = t
            .get("title")
            .and_then(|v| v.as_str())
            .or_else(|| annotations.and_then(|a| a.get("title")).and_then(|v| v.as_str()))
            .unwrap_or("")
            .to_string();
        let description = t.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let input_schema = match t.get("inputSchema").or_else(|| t.get("input_schema")) {
            Some(s) if s.get("type").and_then(|v| v.as_str()) == Some("object") => s.clone(),
            Some(s) if s.is_object() && s.get("properties").is_some() => {
                let mut s = s.clone();
                s["type"] = json!("object");
                s
            }
            _ => json!({ "type": "object", "properties": {} }),
        };
        let mut exposed = exposed_name(server_slug, name);
        if out.iter().any(|x| x.exposed == exposed) {
            let mut k = 2;
            loop {
                let cand = format!("{}_{}", &exposed[..exposed.len().min(61)], k);
                if !out.iter().any(|x| x.exposed == cand) {
                    exposed = cand;
                    break;
                }
                k += 1;
            }
        }
        out.push(ToolInfo { name: name.to_string(), exposed, title, description, input_schema, read_only });
    }
    out
}

/// 连上一个 stdio 服务器并完成 initialize 握手。不写全局注册表。
fn stdio_connect(cfg: &ServerCfg) -> Result<Arc<StdioConn>, McpErr> {
    let conn = spawn_stdio(cfg)?;
    let init = stdio_request(
        &conn,
        "initialize",
        json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": { "name": "Helm", "version": env!("CARGO_PKG_VERSION") }
        }),
        CONNECT_TIMEOUT,
        &format!("连接「{}」", cfg.name),
    )?;
    if let Some(p) = init.get("protocolVersion").and_then(|v| v.as_str()) {
        *lock(&conn.protocol) = p.to_string();
    }
    if let Some(si) = init.get("serverInfo") {
        let n = si.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let ver = si.get("version").and_then(|v| v.as_str()).unwrap_or("");
        *lock(&conn.info) = format!("{n} {ver}").trim().to_string();
    }
    stdio_notify(&conn, "notifications/initialized", json!({}))?;
    Ok(conn)
}

fn stdio_list_tools(conn: &StdioConn, server_slug: &str) -> Result<Vec<ToolInfo>, McpErr> {
    let mut tools: Vec<ToolInfo> = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let params = match &cursor {
            Some(c) => json!({ "cursor": c }),
            None => json!({}),
        };
        let res = stdio_request(conn, "tools/list", params, LIST_TIMEOUT, "列出工具")?;
        tools = parse_tools(&res, server_slug, &tools);
        cursor = res.get("nextCursor").and_then(|v| v.as_str()).map(|s| s.to_string()).filter(|s| !s.is_empty());
        if cursor.is_none() || tools.len() >= MAX_TOOLS_PER_SERVER {
            break;
        }
    }
    Ok(tools)
}

// ---------------------------------------------------------------- HTTP 传输（Streamable HTTP）

struct HttpConn {
    agent: ureq::Agent,
    url: String,
    headers: BTreeMap<String, String>,
    next_id: AtomicI64,
    session: Mutex<String>,
    protocol: Mutex<String>,
    info: Mutex<String>,
}

impl HttpConn {
    fn info(&self) -> String {
        lock(&self.info).clone()
    }
    fn protocol(&self) -> String {
        lock(&self.protocol).clone()
    }
}

fn http_connect(cfg: &ServerCfg) -> Result<Arc<HttpConn>, McpErr> {
    let tls = ureq::native_tls::TlsConnector::new()
        .map_err(|e| McpErr::new("mcp_transport", format!("https 起不来：{e}"), "检查系统 TLS 配置"))?;
    let agent = ureq::builder()
        .timeout(CONNECT_TIMEOUT)
        .redirects(5)
        .tls_connector(Arc::new(tls))
        .build();
    let conn = Arc::new(HttpConn {
        agent,
        url: cfg.url.clone(),
        headers: cfg.headers.clone(),
        next_id: AtomicI64::new(1),
        session: Mutex::new(String::new()),
        protocol: Mutex::new(String::new()),
        info: Mutex::new(String::new()),
    });
    let id = conn.next_id.fetch_add(1, Ordering::SeqCst);
    let msg = json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "initialize",
        "params": {
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": { "name": "Helm", "version": env!("CARGO_PKG_VERSION") }
        }
    });
    let what = format!("连接「{}」", cfg.name);
    let reply = http_post(&conn, &msg, Some(id), CONNECT_TIMEOUT, &what)?;
    let result = reply.result.unwrap_or(Value::Null);
    let proto = result.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or(PROTOCOL_VERSION).to_string();
    *lock(&conn.protocol) = reply.protocol.clone().unwrap_or_else(|| proto.clone());
    if let Some(si) = result.get("serverInfo") {
        let n = si.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let ver = si.get("version").and_then(|v| v.as_str()).unwrap_or("");
        *lock(&conn.info) = format!("{n} {ver}").trim().to_string();
    }
    let note = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    // 通知不关心回执，失败也不影响后续（多数服务器回 202 空响应）。
    let _ = http_post(&conn, &note, None, CONNECT_TIMEOUT, &what);
    Ok(conn)
}

struct HttpReply {
    result: Option<Value>,
    protocol: Option<String>,
}

/// 从 text/event-stream 正文里挑出 id 匹配的 JSON-RPC 响应。
/// 只按 SSE 的最小规则读：空行分派事件，data: 行拼接；注释与其它字段忽略。
fn pick_sse_response(sse: &str, want_id: Option<i64>, what: &str) -> Result<Option<Value>, McpErr> {
    let mut data: Vec<String> = Vec::new();
    let mut events: Vec<String> = Vec::new();
    for line in sse.lines() {
        if line.is_empty() {
            if !data.is_empty() {
                events.push(data.join("\n"));
                data.clear();
            }
            continue;
        }
        if line.starts_with(':') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("data:") {
            data.push(rest.strip_prefix(' ').unwrap_or(rest).to_string());
        }
    }
    if !data.is_empty() {
        events.push(data.join("\n"));
    }
    for ev in events {
        let Ok(v) = serde_json::from_str::<Value>(&ev) else {
            continue; // 心跳/注释式的 data 不是 JSON，跳过
        };
        let msgs: Vec<&Value> = match &v {
            Value::Array(a) => a.iter().collect(),
            _ => vec![&v],
        };
        for m in msgs {
            let rid = m.get("id").and_then(|x| x.as_i64());
            let has_reply = m.get("result").is_some() || m.get("error").is_some();
            if !has_reply {
                continue; // 服务器发来的通知（进度等），跳过
            }
            if want_id.is_none() || rid == want_id {
                return Ok(Some(m.clone()));
            }
        }
    }
    let _ = what;
    Ok(None)
}

fn http_post(conn: &HttpConn, msg: &Value, want_id: Option<i64>, timeout: Duration, what: &str) -> Result<HttpReply, McpErr> {
    let mut req = conn
        .agent
        .post(&conn.url)
        .timeout(timeout)
        .set("Content-Type", "application/json")
        .set("Accept", "application/json, text/event-stream");
    for (k, v) in &conn.headers {
        req = req.set(k, v);
    }
    let sid = lock(&conn.session).clone();
    if !sid.is_empty() {
        req = req.set("Mcp-Session-Id", &sid);
    }
    let proto = lock(&conn.protocol).clone();
    if !proto.is_empty() {
        req = req.set("MCP-Protocol-Version", &proto);
    }
    let resp = match req.send_string(&msg.to_string()) {
        Ok(r) => r,
        Err(ureq::Error::Status(code, r)) => {
            let text = r.into_string().unwrap_or_default();
            let detail: String = text.chars().take(200).collect();
            let (hint, code_str) = match code {
                401 | 403 => ("服务器要鉴权：在设置 → MCP 的「请求头」里填上对的 Authorization / API Key", "mcp_auth"),
                404 => ("地址或路径不对，或者会话已过期（重新保存一次再测）", "mcp_http"),
                405 => ("这个地址不接受 POST：确认填的是 Streamable HTTP 端点，不是网页页面", "mcp_http"),
                400 => ("请求被服务器拒绝：多半是会话过期或协议版本不兼容，重新保存一次再测", "mcp_http"),
                _ => ("服务器报错了；看状态码：5xx 是服务端问题，稍后再试", "mcp_http"),
            };
            return Err(McpErr::new(code_str, format!("{what}：服务器返回 HTTP {code} {detail}"), hint));
        }
        Err(ureq::Error::Transport(t)) => {
            let text = t.to_string();
            let low = text.to_lowercase();
            if low.contains("timed out") || low.contains("timeout") {
                return Err(McpErr::timeout(what, timeout));
            }
            let shown: String = text.chars().take(200).collect();
            return Err(McpErr::new(
                "mcp_transport",
                format!("{what}：连不上 {}（{shown}）", conn.url),
                "检查地址、端口和网络；本地服务器要确认它已经启动",
            ));
        }
    };
    let status = resp.status();
    // 会话 id 直接从响应头写进连接；HttpReply 只需要把结果和协议版本带回给调用方。
    let protocol = resp.header("mcp-protocol-version").map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let ctype = resp.header("content-type").unwrap_or("").to_ascii_lowercase();
    // 会话 id 要赶在 resp 被消费之前读出来。
    if let Some(s) = resp.header("mcp-session-id").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        *lock(&conn.session) = s;
    }
    let text = resp.into_string().map_err(|e| McpErr::new("mcp_transport", format!("{what}：读响应失败：{e}"), "稍后重试"))?;
    if status == 202 || (status == 204) || text.trim().is_empty() {
        return Ok(HttpReply { result: None, protocol });
    }
    if ctype.contains("text/event-stream") {
        let picked = pick_sse_response(&text, want_id, what)?;
        return match picked {
            Some(m) => Ok(HttpReply { result: Some(unwrap_rpc(m, what)?), protocol }),
            None if want_id.is_none() => Ok(HttpReply { result: None, protocol }),
            None => Err(McpErr::new(
                "mcp_protocol",
                format!("{what}：服务器开了一个事件流，但没有给出对应的结果"),
                "服务器可能只支持旧版 HTTP+SSE 传输；这种传输暂不支持，换一个 stdio 或 Streamable HTTP 的服务器",
            )),
        };
    }
    let v: Value = serde_json::from_str(&text).map_err(|_| {
        let shown: String = text.chars().take(160).collect();
        McpErr::new("mcp_protocol", format!("{what}：服务器回的不是 JSON（{shown}）"), "确认地址指向的是 MCP 端点，而不是网页或别的 API")
    })?;
    // 普通 JSON 响应也可能是批量数组：挑出 id 匹配的那条。
    let picked = if v.is_array() {
        v.as_array().and_then(|a| {
            a.iter()
                .find(|m| m.get("id").and_then(|x| x.as_i64()) == want_id && (m.get("result").is_some() || m.get("error").is_some()))
                .cloned()
        })
    } else {
        Some(v)
    };
    match picked {
        Some(m) => Ok(HttpReply { result: Some(unwrap_rpc(m, what)?), protocol }),
        None if want_id.is_none() => Ok(HttpReply { result: None, protocol }),
        None => Err(McpErr::new("mcp_protocol", format!("{what}：服务器的响应里找不到对应的 id"), "重新测一次；还不行就换服务器")),
    }
}

fn http_rpc(conn: &HttpConn, method: &str, params: Value, timeout: Duration, what: &str) -> Result<Value, McpErr> {
    let id = conn.next_id.fetch_add(1, Ordering::SeqCst);
    let msg = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
    let reply = http_post(conn, &msg, Some(id), timeout, what)?;
    Ok(reply.result.unwrap_or(Value::Null))
}

fn http_list_tools(conn: &HttpConn, server_slug: &str) -> Result<Vec<ToolInfo>, McpErr> {
    let mut tools: Vec<ToolInfo> = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let params = match &cursor {
            Some(c) => json!({ "cursor": c }),
            None => json!({}),
        };
        let res = http_rpc(conn, "tools/list", params, LIST_TIMEOUT, "列出工具")?;
        tools = parse_tools(&res, server_slug, &tools);
        cursor = res.get("nextCursor").and_then(|v| v.as_str()).map(|s| s.to_string()).filter(|s| !s.is_empty());
        if cursor.is_none() || tools.len() >= MAX_TOOLS_PER_SERVER {
            break;
        }
    }
    Ok(tools)
}

// ---------------------------------------------------------------- 连接 + 目录缓存

fn connect(cfg: &ServerCfg) -> Result<Conn, McpErr> {
    if cfg.transport == "http" {
        http_connect(cfg).map(Conn::Http)
    } else {
        stdio_connect(cfg).map(Conn::Stdio)
    }
}

fn list_via(conn: &Conn, server_slug: &str) -> Result<Vec<ToolInfo>, McpErr> {
    match conn {
        Conn::Stdio(c) => stdio_list_tools(c, server_slug),
        Conn::Http(c) => http_list_tools(c, server_slug),
    }
}

fn conn_dead(conn: &Conn) -> bool {
    match conn {
        Conn::Stdio(c) => !c.alive.load(Ordering::SeqCst),
        Conn::Http(_) => false,
    }
}

fn conn_meta(conn: &Conn) -> (String, String) {
    match conn {
        Conn::Stdio(c) => (lock(&c.info).clone(), lock(&c.protocol).clone()),
        Conn::Http(c) => (c.info(), c.protocol()),
    }
}

/// 确保 g 里有这个服务器的最新目录（必要时连接 + tools/list）。返回目录副本与是否成功。
fn ensure_catalog(g: &mut Inner, cfg: &ServerCfg, slug: &str) -> Catalog {
    let sig = cfg.signature();
    if let Some(cat) = g.catalogs.get(&cfg.name) {
        if cat.sig == sig && cat.fresh() && g.conns.get(&cfg.name).map(|c| !conn_dead(c)).unwrap_or(false) {
            return cat.clone();
        }
    }
    // 配置变了或连接断了：丢掉旧连接。
    let stale = g.catalogs.get(&cfg.name).map(|c| c.sig != sig).unwrap_or(false);
    let dead = g.conns.get(&cfg.name).map(conn_dead).unwrap_or(false);
    if stale || dead {
        g.conns.remove(&cfg.name);
    }
    // 失败冷却期内不重连。
    if let Some(cat) = g.catalogs.get(&cfg.name) {
        if cat.sig == sig && cat.error.is_some() && cat.failed_at.map(|t| t.elapsed() < FAIL_TTL).unwrap_or(false) {
            return cat.clone();
        }
    }
    let started = Instant::now();
    let result: Result<(Conn, Vec<ToolInfo>, String, String), McpErr> = (|| {
        let conn = match g.conns.get(&cfg.name) {
            Some(c) => c.clone(),
            None => connect(cfg)?,
        };
        let tools = list_via(&conn, slug)?;
        let (info, proto) = conn_meta(&conn);
        Ok((conn, tools, info, proto))
    })();
    let latency_ms = started.elapsed().as_millis() as u64;
    match result {
        Ok((conn, tools, info, proto)) => {
            g.conns.insert(cfg.name.clone(), conn);
            let cat = Catalog {
                sig,
                tools,
                fetched_at: Some(Instant::now()),
                failed_at: None,
                error: None,
                latency_ms,
                server_info: info,
                protocol: proto,
                checked: true,
            };
            g.catalogs.insert(cfg.name.clone(), cat.clone());
            cat
        }
        Err(e) => {
            // 握手失败/列表失败：stdin/stdout 管道可能已经坏了，丢掉连接让下次重来。
            g.conns.remove(&cfg.name);
            let cat = Catalog {
                sig,
                tools: Vec::new(),
                fetched_at: None,
                failed_at: Some(Instant::now()),
                error: Some(e.message.clone()),
                latency_ms,
                server_info: String::new(),
                protocol: String::new(),
                checked: true,
            };
            g.catalogs.insert(cfg.name.clone(), cat.clone());
            cat
        }
    }
}

fn default_perm_of(tools: &[ToolInfo]) -> String {
    if !tools.is_empty() && tools.iter().all(|t| t.read_only) {
        "auto".to_string()
    } else {
        "ask".to_string()
    }
}

fn view_of(cfg: &ServerCfg, cat: Option<&Catalog>, perms: &HashMap<String, String>, slug: &str) -> ServerView {
    let tools: Vec<ToolInfo> = cat
        .filter(|c| c.sig == cfg.signature())
        .map(|c| c.tools.clone())
        .unwrap_or_default();
    let base = default_perm_of(&tools);
    let perm = perms.get(&cfg.name).cloned().unwrap_or(base);
    ServerView {
        name: cfg.name.clone(),
        transport: cfg.transport.clone(),
        command: cfg.command.clone(),
        args: cfg.args.clone(),
        env: cfg.env.clone(),
        url: cfg.url.clone(),
        headers: cfg.headers.clone(),
        enabled: cfg.enabled,
        timeout_ms: cfg.timeout_ms,
        tools: tools
            .iter()
            .map(|t| ToolView {
                name: exposed_name(slug, &t.name),
                raw: t.name.clone(),
                title: t.title.clone(),
                desc: t.description.clone(),
                read_only: t.read_only,
                kind: t.kind().to_string(),
                risk: t.risk(),
            })
            .collect(),
        ok: cat.map(|c| c.error.is_none() && c.checked).unwrap_or(false),
        checked: cat.map(|c| c.checked).unwrap_or(false),
        error: cat.and_then(|c| c.error.clone()),
        latency_ms: cat.map(|c| c.latency_ms).unwrap_or(0),
        server_info: cat.map(|c| c.server_info.clone()).unwrap_or_default(),
        protocol: cat.map(|c| c.protocol.clone()).unwrap_or_default(),
        perm,
        perm_custom: perms.contains_key(&cfg.name),
    }
}

/// 设置页列服务器：启用的会确保连上并列出工具（有缓存）；禁用的只回显已有目录。
pub fn list_servers(db: &Db) -> Vec<ServerView> {
    let cfgs = load(db);
    let perms = load_perms(db);
    let slugs = server_slugs(&cfgs);
    let mut g = lock(inner());
    let mut out = Vec::new();
    for cfg in &cfgs {
        let slug = slugs.get(&cfg.name).cloned().unwrap_or_else(|| slug(&cfg.name));
        if cfg.enabled {
            ensure_catalog(&mut g, cfg, &slug);
        }
        let cat = g.catalogs.get(&cfg.name).cloned();
        out.push(view_of(cfg, cat.as_ref(), &perms, &slug));
    }
    out
}

/// 目录里有工具变化的已启用服务器（给 agent 用）：返回 (配置, 工具列表, 默认权限)。
pub fn enabled_tools(db: &Db) -> Vec<(ServerCfg, Vec<ToolInfo>, String)> {
    let cfgs = load(db);
    let slugs = server_slugs(&cfgs);
    let mut g = lock(inner());
    let mut out = Vec::new();
    for cfg in cfgs.iter().filter(|c| c.enabled) {
        let slug = slugs.get(&cfg.name).cloned().unwrap_or_else(|| slug(&cfg.name));
        let cat = ensure_catalog(&mut g, cfg, &slug);
        if cat.error.is_some() {
            continue;
        }
        let tools: Vec<ToolInfo> = cat.tools.iter().filter_map(|t| {
            let mut t2 = t.clone();
            t2.exposed = exposed_name(&slug, &t.name);
            Some(t2)
        }).collect();
        out.push((cfg.clone(), tools, default_perm_of(&cat.tools)));
    }
    out
}

/// 强制重测一个服务器（丢弃缓存与旧连接）。
pub fn test_server(db: &Db, name: &str) -> Result<ServerView, String> {
    let cfgs = load(db);
    let cfg = cfgs.iter().find(|c| c.name == name).ok_or_else(|| format!("没有叫「{name}」的 MCP 服务器"))?;
    drop_server(name);
    let perms = load_perms(db);
    let slugs = server_slugs(&cfgs);
    let slug = slugs.get(name).cloned().unwrap_or_else(|| slug(name));
    let mut g = lock(inner());
    let cat = if cfg.enabled {
        ensure_catalog(&mut g, cfg, &slug)
    } else {
        // 禁用的也能测：临时连一次，不留在注册表里。
        let res = (|| {
            let conn = connect(cfg)?;
            let tools = list_via(&conn, &slug)?;
            let (info, proto) = conn_meta(&conn);
            Ok::<Catalog, McpErr>(Catalog {
                sig: cfg.signature(),
                tools,
                fetched_at: Some(Instant::now()),
                failed_at: None,
                error: None,
                latency_ms: 0,
                server_info: info,
                protocol: proto,
                checked: true,
            })
        })();
        match res {
            Ok(c) => c,
            Err(e) => Catalog { sig: cfg.signature(), error: Some(e.message), checked: true, failed_at: Some(Instant::now()), ..Default::default() },
        }
    };
    Ok(view_of(cfg, Some(&cat), &perms, &slug))
}

// ---------------------------------------------------------------- 调用

#[derive(Debug, Clone)]
pub struct CallResult {
    pub server: String,
    pub tool: String,
    pub is_error: bool,
    pub text: String,
    pub structured: Option<Value>,
}

/// 把 MCP tools/call 的 result 摊平成给模型看的一段文字 + 可选结构化内容。
pub fn flatten_result(result: &Value) -> (bool, String, Option<Value>) {
    let is_error = result.get("isError").and_then(|v| v.as_bool()).unwrap_or(false);
    let mut parts: Vec<String> = Vec::new();
    if let Some(items) = result.get("content").and_then(|v| v.as_array()) {
        for it in items {
            let ty = it.get("type").and_then(|v| v.as_str()).unwrap_or("");
            match ty {
                "text" => {
                    if let Some(t) = it.get("text").and_then(|v| v.as_str()) {
                        parts.push(t.to_string());
                    }
                }
                "image" | "audio" => {
                    let mime = it.get("mimeType").and_then(|v| v.as_str()).unwrap_or(ty);
                    let size = it.get("data").and_then(|v| v.as_str()).map(|s| s.len()).unwrap_or(0);
                    parts.push(format!("[{}：{}，约 {} 字节；Helm 不展示 MCP 的内嵌媒体]", if ty == "image" { "图片" } else { "音频" }, mime, size));
                }
                "resource" => {
                    let r = it.get("resource");
                    if let Some(t) = r.and_then(|r| r.get("text")).and_then(|v| v.as_str()) {
                        parts.push(t.to_string());
                    } else if let Some(r) = r {
                        let uri = r.get("uri").and_then(|v| v.as_str()).unwrap_or("");
                        let mime = r.get("mimeType").and_then(|v| v.as_str()).unwrap_or("未知类型");
                        parts.push(format!("[资源 {uri}（{mime}）不是文本，未展示]"));
                    }
                }
                "resource_link" => {
                    let name = it.get("name").and_then(|v| v.as_str()).unwrap_or("资源");
                    let uri = it.get("uri").and_then(|v| v.as_str()).unwrap_or("");
                    parts.push(format!("[资源链接 {name}：{uri}]"));
                }
                other => {
                    parts.push(format!("[{other} 类型的内容未展示]"));
                }
            }
        }
    }
    let structured = result.get("structuredContent").cloned().filter(|v| !v.is_null());
    if parts.is_empty() {
        if let Some(s) = &structured {
            parts.push(s.to_string());
        }
    }
    let mut text = parts.join("\n").trim().to_string();
    if text.is_empty() {
        text = if is_error { "（服务器说调用失败，但没给原因）".to_string() } else { "（服务器返回了空结果）".to_string() };
    }
    if text.chars().count() > MAX_RESULT_CHARS {
        let cut: String = text.chars().take(MAX_RESULT_CHARS).collect();
        text = format!("{cut}\n…（内容过长，已截断）");
    }
    (is_error, text, structured)
}

/// 按合成名调用一个 MCP 工具。只允许调用已启用服务器上的工具。
pub fn call(db: &Db, exposed: &str, args: &Value) -> Result<CallResult, McpErr> {
    let cfgs = load(db);
    let slugs = server_slugs(&cfgs);
    // 1. 先从缓存里按合成名找。
    let mut found: Option<(ServerCfg, ToolInfo, String)> = None;
    {
        let mut g = lock(inner());
        for cfg in cfgs.iter().filter(|c| c.enabled) {
            let slug = slugs.get(&cfg.name).cloned().unwrap_or_else(|| slug(&cfg.name));
            let cat = ensure_catalog(&mut g, cfg, &slug);
            if let Some(t) = cat.tools.iter().find(|t| exposed_name(&slug, &t.name) == exposed) {
                found = Some((cfg.clone(), t.clone(), slug.clone()));
                break;
            }
        }
    }
    let (cfg, tool, slug) = found.ok_or_else(|| {
        McpErr::new(
            "unknown_tool",
            format!("没有叫 {exposed} 的 MCP 工具"),
            "去 设置 → MCP 测试连接；服务器可能被禁用或工具列表变了，重新用 tool.search 找一次",
        )
    })?;
    let _ = slug;
    if let Some(p) = load_perms(db).get(&cfg.name) {
        if p == "deny" {
            return Err(McpErr::new("mcp_denied", format!("MCP 服务器「{}」已被禁用（设置 → MCP）", cfg.name), "别绕过：告诉用户需要在设置里改权限"));
        }
    }
    let timeout = Duration::from_millis(cfg.timeout_ms.clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS));
    let what = format!("调用 {} · {}", cfg.name, tool.name);
    let arguments = if args.is_object() { args.clone() } else { json!({}) };
    let params = json!({ "name": tool.name, "arguments": arguments });
    let mut g = lock(inner());
    let conn = g.conns.get(&cfg.name).cloned().ok_or_else(|| McpErr::unavailable(format!("服务器「{}」还没连上", cfg.name)))?;
    let result = match &conn {
        Conn::Stdio(c) => {
            let r = stdio_request(c, "tools/call", params, timeout, &what);
            if !c.alive.load(Ordering::SeqCst) {
                g.conns.remove(&cfg.name);
            }
            r
        }
        Conn::Http(c) => http_rpc(c, "tools/call", params, timeout, &what),
    };
    drop(g);
    let result = result.map_err(|e| match e.code {
        "mcp_timeout" => McpErr::new(
            e.code,
            e.message.clone(),
            "这一步没有拿到结果，别当成成功了：可以稍后重试、把设置里的超时调大，或换一个服务器",
        ),
        _ => e,
    })?;
    let (is_error, text, structured) = flatten_result(&result);
    Ok(CallResult { server: cfg.name, tool: tool.name, is_error, text, structured })
}


// ---------------------------------------------------------------- 测试

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> Db {
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        crate::db::open_at(&dir, true).unwrap()
    }

    fn node_exe() -> String {
        if let Ok(n) = std::env::var("HELM_TEST_NODE") {
            if !n.trim().is_empty() {
                return n;
            }
        }
        let cand = r"C:\Program Files\nodejs\node.exe";
        if std::path::Path::new(cand).exists() {
            return cand.to_string();
        }
        "node".to_string()
    }

    fn mock_stdio() -> String {
        format!("{}/tests/mock_mcp.mjs", env!("CARGO_MANIFEST_DIR"))
    }

    fn mock_http() -> String {
        format!("{}/tests/mock_mcp_http.mjs", env!("CARGO_MANIFEST_DIR"))
    }

    #[test]
    fn normalize_validates_and_fills_defaults() {
        assert!(normalize(&json!({})).is_err(), "没名字要拒绝");
        assert!(normalize(&json!({"name": "a"})).is_err(), "stdio 没命令要拒绝");
        assert!(normalize(&json!({"name": "a", "transport": "http"})).is_err(), "http 没地址要拒绝");
        assert!(normalize(&json!({"name": "a", "transport": "http", "url": "ftp://x"})).is_err(), "只认 http/https");
        assert!(normalize(&json!({"name": "a", "transport": "sse", "url": "http://x"})).is_err(), "不认识的传输要拒绝");
        let c = normalize(&json!({"name": "  demo  ", "command": " node ", "args": "a.js\n\n  --flag  ", "env": "A=1\nB=two=2", "timeout_ms": 50})).unwrap();
        assert_eq!(c.name, "demo");
        assert_eq!(c.transport, "stdio");
        assert_eq!(c.command, "node");
        assert_eq!(c.args, vec!["a.js", "--flag"]);
        assert_eq!(c.env.get("A").map(|s| s.as_str()), Some("1"));
        assert_eq!(c.env.get("B").map(|s| s.as_str()), Some("two=2"), "值里可以有 =");
        assert!(c.enabled, "默认启用");
        assert_eq!(c.timeout_ms, MIN_TIMEOUT_MS, "超时下限 1s");
        assert!(normalize(&json!({"name": "a", "command": "x", "env": "没有等号"})).is_err());
        let big = normalize(&json!({"name": "a", "transport": "http", "url": "https://example.com/mcp", "timeout_ms": 999999999u64, "enabled": false})).unwrap();
        assert_eq!(big.timeout_ms, MAX_TIMEOUT_MS);
        assert!(!big.enabled);
        let c2 = normalize(&json!({"name": "b", "transport": "http", "url": "http://127.0.0.1:1/mcp", "headers": {"Authorization": "Bearer x"}, "args": ["-y", "pkg"]})).unwrap();
        assert_eq!(c2.args, vec!["-y", "pkg"]);
        assert_eq!(c2.headers.get("Authorization").map(|s| s.as_str()), Some("Bearer x"));
    }

    #[test]
    fn exposed_names_are_sanitized_and_bounded() {
        assert_eq!(exposed_name("mock", "echo"), "mcp__mock__echo");
        assert_eq!(exposed_name("My Server!", "Read-File.v2"), "mcp__my_server__read-file_v2");
        let long_tool = "a_very_long_tool_name_that_keeps_going_and_going_and_going_beyond_limits";
        let n1 = exposed_name("srv", long_tool);
        let n2 = exposed_name("srv", long_tool);
        let n3 = exposed_name("srv", &format!("{long_tool}_x"));
        assert_eq!(n1, n2, "同一个名字必须稳定");
        assert!(n1.len() <= 64, "长度 {} 超了", n1.len());
        assert_ne!(n1, n3, "超长截断要带哈希，不能撞名");
        assert!(n1.starts_with("mcp__srv__"));
        for ch in n1.chars() {
            assert!(ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '-', "非法字符 {ch}");
        }
        assert!(exposed_name("中文服务器", "工具").starts_with("mcp__"), "纯非 ASCII 也要给出合法名字");
        assert!(exposed_name("中文服务器", "工具").len() <= 64);
        let cfgs = vec![
            normalize(&json!({"name": "My MCP", "command": "node"})).unwrap(),
            normalize(&json!({"name": "my.mcp", "command": "node"})).unwrap(),
            normalize(&json!({"name": "my-mcp", "command": "node"})).unwrap(),
        ];
        let slugs = server_slugs(&cfgs);
        assert_eq!(slugs.get("My MCP").unwrap(), "my_mcp", "空格折成下划线");
        assert_eq!(slugs.get("my.mcp").unwrap(), "my_mcp_2", "与 my_mcp 撞了要加序号");
        assert_eq!(slugs.get("my-mcp").unwrap(), "my-mcp", "连字符保留且不撞");
    }

    #[test]
    fn parse_tools_reads_annotations_and_merges_pages() {
        let page1 = json!({"tools": [
            {"name": "echo", "description": "回显", "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}}, "annotations": {"readOnlyHint": true, "title": "回声"}},
            {"name": "writer", "description": "写东西", "inputSchema": {"type": "object", "properties": {}}},
            {"name": "notitle", "title": "有标题"}
        ]});
        let tools = parse_tools(&page1, "srv", &[]);
        assert_eq!(tools.len(), 3);
        assert!(tools[0].read_only && tools[0].title == "回声");
        assert_eq!(tools[0].exposed, "mcp__srv__echo");
        assert!(!tools[1].read_only, "没声明的按写处理");
        assert_eq!(tools[1].kind(), "act");
        assert_eq!(tools[1].risk(), 1);
        assert_eq!(tools[2].title, "有标题");
        assert_eq!(tools[2].input_schema["type"], "object", "缺 schema 兜底成空对象");
        let page2 = json!({"tools": [{"name": "echo"}, {"name": "second", "annotations": {"readOnlyHint": true}}, {"name": ""}]});
        let merged = parse_tools(&page2, "srv", &tools);
        assert_eq!(merged.len(), 4);
        assert_eq!(merged[3].name, "second");
        assert!(merged[3].read_only);
    }

    #[test]
    fn sse_parser_skips_comments_notifications_and_matches_id() {
        let sse = ": keep-alive\n\nevent: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\",\"params\":{}}\n\nevent: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":7,\"result\":{\"ok\":true}}\n\n";
        let got = pick_sse_response(sse, Some(7), "t").unwrap().unwrap();
        assert_eq!(got["result"]["ok"], json!(true));
        assert!(pick_sse_response(sse, Some(8), "t").unwrap().is_none(), "id 不对不算结果");
        let multi = "data: [{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"a\":\r\ndata: 1}}]\r\n\r\n";
        let got = pick_sse_response(multi, Some(1), "t").unwrap().unwrap();
        assert_eq!(got["result"]["a"], json!(1));
        assert!(pick_sse_response("data: not-json\n\n", Some(1), "t").unwrap().is_none());
    }

    #[test]
    fn flatten_result_handles_all_content_shapes() {
        let (err, text, st) = flatten_result(&json!({"content": [{"type": "text", "text": "第一行"}, {"type": "text", "text": "第二行"}], "structuredContent": {"n": 1}}));
        assert!(!err);
        assert_eq!(text, "第一行\n第二行");
        assert_eq!(st, Some(json!({"n": 1})));
        let (err, text, _) = flatten_result(&json!({"isError": true, "content": [{"type": "text", "text": "炸了"}]}));
        assert!(err && text == "炸了");
        let (_, text, _) = flatten_result(&json!({"content": [{"type": "image", "mimeType": "image/png", "data": "AAAA"}]}));
        assert!(text.contains("图片") && text.contains("image/png") && !text.contains("AAAA"), "内嵌图片不应把 base64 塞给模型：{text}");
        let (_, text, _) = flatten_result(&json!({"content": [{"type": "resource", "resource": {"uri": "file:///x", "mimeType": "application/pdf"}}]}));
        assert!(text.contains("file:///x") && text.contains("application/pdf"));
        let (_, text, _) = flatten_result(&json!({"content": [{"type": "resource", "resource": {"uri": "file:///a.txt", "text": "内嵌正文"}}]}));
        assert_eq!(text, "内嵌正文");
        let (_, text, _) = flatten_result(&json!({"content": [{"type": "resource_link", "name": "报告", "uri": "https://x/y"}]}));
        assert!(text.contains("报告") && text.contains("https://x/y"));
        let (_, text, st) = flatten_result(&json!({"structuredContent": {"k": "v"}}));
        assert_eq!(text, "{\"k\":\"v\"}");
        assert!(st.is_some());
        let (_, text, _) = flatten_result(&json!({}));
        assert!(text.contains("空结果"), "{text}");
        let long = "字".repeat(MAX_RESULT_CHARS + 500);
        let (_, text, _) = flatten_result(&json!({"content": [{"type": "text", "text": long}]}));
        assert!(text.chars().count() < MAX_RESULT_CHARS + 30 && text.contains("截断"), "超长要截断：{}", text.chars().count());
    }

    #[test]
    fn stdio_server_roundtrip_shares_process_and_survives_tool_errors() {
        let db = tmp("helm_mcp_stdio");
        save(&db, &json!({"name": "msrv", "command": node_exe(), "args": [mock_stdio()]})).unwrap();
        let views = list_servers(&db);
        assert_eq!(views.len(), 1);
        let v = &views[0];
        assert!(v.ok, "stdio 测试桩应连上：{:?}", v.error);
        assert_eq!(v.tools.len(), 5, "应有 5 个工具：{:?}", v.tools.iter().map(|t| &t.name).collect::<Vec<_>>());
        assert_eq!(v.server_info, "helm-mock 0.39.0");
        assert_eq!(v.perm, "ask", "混有写工具 → 默认整服务器要询问");
        let echo = v.tools.iter().find(|t| t.raw == "echo").unwrap();
        assert_eq!(echo.name, "mcp__msrv__echo");
        assert!(echo.read_only && echo.kind == "read" && echo.risk == 0);
        let add = v.tools.iter().find(|t| t.raw == "add").unwrap();
        assert!(!add.read_only && add.kind == "act" && add.risk == 1);

        let r = call(&db, "mcp__msrv__echo", &json!({"text": "你好，MCP"})).unwrap();
        assert!(!r.is_error);
        assert_eq!(r.text, "你好，MCP");
        let r1 = call(&db, "mcp__msrv__add", &json!({"a": 2, "b": 3})).unwrap();
        assert_eq!(r1.text, "和是 5；账本累计 5");
        assert_eq!(r1.structured, Some(json!({"sum": 5, "ledger": 5})));
        let r2 = call(&db, "mcp__msrv__add", &json!({"a": 10, "b": 0})).unwrap();
        assert_eq!(r2.text, "和是 10；账本累计 15", "第二次调用要看到第一次留下的状态");
        let boom = call(&db, "mcp__msrv__boom", &json!({})).unwrap();
        assert!(boom.is_error);
        assert!(boom.text.contains("爆炸了"));
        let again = call(&db, "mcp__msrv__echo", &json!({"text": "还在"})).unwrap();
        assert_eq!(again.text, "还在");
        let e = call(&db, "mcp__msrv__nope", &json!({})).unwrap_err();
        assert_eq!(e.code, "unknown_tool", "合成名不在目录里就是 unknown_tool");
        let slow = call(&db, "mcp__msrv__slow", &json!({"delayMs": 30})).unwrap();
        assert_eq!(slow.text, "慢慢来也到了");
        let slow2 = call(&db, "mcp__msrv__slow", &json!({"delayMs": 900})).unwrap();
        assert_eq!(slow2.text, "慢慢来也到了");
        remove(&db, "msrv").unwrap();
        assert!(load(&db).is_empty());
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_mcp_stdio"));
    }

    #[test]
    fn stdio_timeout_and_failure_are_isolated() {
        let db = tmp("helm_mcp_fail");
        save(&db, &json!({"name": "ghost", "command": "definitely-not-a-real-command-helm-xyz"})).unwrap();
        save(&db, &json!({"name": "hang", "command": node_exe(), "args": [mock_stdio()], "timeout_ms": 1000})).unwrap();
        save(&db, &json!({"name": "mock", "command": node_exe(), "args": [mock_stdio()]})).unwrap();
        let views = list_servers(&db);
        let ghost = views.iter().find(|v| v.name == "ghost").unwrap();
        assert!(!ghost.ok && ghost.checked && ghost.error.as_deref().unwrap_or("").contains("ghost"), "{:?}", ghost.error);
        assert!(ghost.tools.is_empty());
        let mock = views.iter().find(|v| v.name == "mock").unwrap();
        assert!(mock.ok, "mock 应正常：{:?}", mock.error);
        let hang = views.iter().find(|v| v.name == "hang").unwrap();
        assert!(hang.ok, "hang 的 initialize 正常：{:?}", hang.error);
        let t0 = Instant::now();
        let e = call(&db, "mcp__hang__hang", &json!({})).unwrap_err();
        let spent = t0.elapsed();
        assert_eq!(e.code, "mcp_timeout", "{e:?}");
        assert!(e.hint.contains("别当成成功"), "超时要提醒模型不算成功：{}", e.hint);
        assert!(spent >= Duration::from_millis(900) && spent < Duration::from_secs(4), "等待时间 {spent:?} 应接近 1s 超时");
        assert_eq!(call(&db, "mcp__mock__echo", &json!({"text": "ok"})).unwrap().text, "ok");
        set_perm(&db, "mock", "deny").unwrap();
        let e = call(&db, "mcp__mock__echo", &json!({"text": "x"})).unwrap_err();
        assert_eq!(e.code, "mcp_denied");
        set_perm(&db, "mock", "").unwrap();
        assert!(!load_perms(&db).contains_key("mock"));
        assert!(set_perm(&db, "nobody", "auto").is_err());
        assert!(set_perm(&db, "mock", "maybe").is_err());
        save(&db, &json!({"name": "hang", "command": node_exe(), "args": [mock_stdio()], "timeout_ms": 2000})).unwrap();
        let v = test_server(&db, "hang").unwrap();
        assert!(v.ok);
        assert_eq!(v.timeout_ms, 2000);
        remove(&db, "mock").unwrap();
        remove(&db, "hang").unwrap();
        remove(&db, "ghost").unwrap();
        assert!(test_server(&db, "mock").is_err());
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_mcp_fail"));
    }

    #[test]
    fn http_streamable_server_works_with_json_and_sse() {
        use std::io::BufRead;
        let mut child = Command::new(node_exe())
            .arg(mock_http())
            .arg("0")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("起不来 HTTP 测试桩（需要 node）");
        let stdout = child.stdout.take().unwrap();
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let port: u16 = line.trim().strip_prefix("PORT=").expect("没读到端口").parse().unwrap();
        let base = format!("http://127.0.0.1:{port}");
        let db = tmp("helm_mcp_http");
        save(&db, &json!({"name": "web", "transport": "http", "url": format!("{base}/mcp"), "headers": {"X-Test": "1"}})).unwrap();
        let views = list_servers(&db);
        let v = &views[0];
        assert!(v.ok, "HTTP 测试桩应连上：{:?}", v.error);
        assert_eq!(v.server_info, "helm-mock-http 0.39.0");
        assert_eq!(v.protocol, "2025-03-26", "要记住服务器回的协议版本");
        assert_eq!(v.tools.len(), 2, "tools/list 的 SSE 响应要能解析：{:?}", v.tools);
        assert!(v.tools.iter().any(|t| t.raw == "echo" && t.read_only && t.name == "mcp__web__echo"));
        assert!(v.tools.iter().any(|t| t.raw == "note_it" && !t.read_only));
        let r = call(&db, "mcp__web__echo", &json!({"text": "hi"})).unwrap();
        assert_eq!(r.text, "http:hi");
        let n1 = call(&db, "mcp__web__note_it", &json!({"text": "a"})).unwrap();
        assert_eq!(n1.text, "记下了 1 条");
        assert_eq!(n1.structured, Some(json!({"count": 1})));
        let n2 = call(&db, "mcp__web__note_it", &json!({"text": "b"})).unwrap();
        assert_eq!(n2.text, "记下了 2 条");
        let n3 = call(&db, "mcp__web__note_it", &json!({"text": "c"})).unwrap();
        assert_eq!(n3.text, "记下了 3 条");
        save(&db, &json!({"name": "forbid", "transport": "http", "url": format!("{base}/forbidden")})).unwrap();
        let views = list_servers(&db);
        let f = views.iter().find(|v| v.name == "forbid").unwrap();
        assert!(!f.ok);
        let err = f.error.as_deref().unwrap_or("");
        assert!(err.contains("401"), "401 要写进错误里：{err}");
        let w = views.iter().find(|v| v.name == "web").unwrap();
        assert!(w.ok, "一个服务器 401 不拖累别的：{:?}", w.error);
        save(&db, &json!({"name": "dead", "transport": "http", "url": "http://127.0.0.1:1/mcp"})).unwrap();
        let views = list_servers(&db);
        let d = views.iter().find(|v| v.name == "dead").unwrap();
        assert!(!d.ok && d.error.is_some());
        remove(&db, "web").unwrap();
        remove(&db, "forbid").unwrap();
        remove(&db, "dead").unwrap();
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_mcp_http"));
    }
}

