//! 手机看板（v0.92）：局域网只读快照 HTTP 服务。
//!
//! 三个决定：
//! 1. **不引框架、不引服务器。** 标准库 TcpListener + 线程，只监听 GET，五个路由：
//!    /（页面） /manifest.webmanifest /icon.png /api/snapshot（数据） /api/ping。
//! 2. **只读，口令保护的是数据不是页面。** 页面、清单、图标是静态资源；/api/snapshot 要口令，
//!    口令是随机 24 位 hex，存 settings mobile.token；二维码里带 #t=<口令>，只在本机片段里，
//!    浏览器不会把它发给服务器。换口令 = 重新随机并重启监听。
//! 3. **快照每次现查。** 今天待办（含逾期）、接下来 3 天的日程、最近 5 篇速记、今日专注。
//!    只读 DB，不写任何东西；快照 JSON 里只带展示需要的字段（不带笔记全文、不带密钥）。

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use chacha20poly1305::aead::rand_core::RngCore;
use chacha20poly1305::aead::OsRng;
use serde::Serialize;

use crate::db::{self, Db};

/// 默认端口：避开常见服务端口。
pub const DEFAULT_PORT: u16 = 47321;
/// settings 键：开关（"1" / "0"）。
pub const KEY_ON: &str = "mobile.on";
/// settings 键：端口。
pub const KEY_PORT: &str = "mobile.port";
/// settings 键：口令。
pub const KEY_TOKEN: &str = "mobile.token";
/// 日程往前看多少天。
const EVENT_DAYS: i64 = 3;
/// 快照里最多几条日程 / 速记 / 待办。
const MAX_EVENTS: usize = 8;
const MAX_NOTES: usize = 5;
const MAX_TODOS: usize = 20;
/// 速记预览字数。
const PREVIEW_CHARS: usize = 80;
/// 请求头上限（字节），防坏客户端把内存撑爆。
const MAX_HEAD: usize = 16 * 1024;

const PAGE_HTML: &str = include_str!("mobile_page.html");
const MANIFEST: &str = r##"{"name":"Helm 手机看板","short_name":"Helm","start_url":"/","display":"standalone","background_color":"#0d0f12","theme_color":"#0d0f12","icons":[{"src":"/icon.png","sizes":"128x128","type":"image/png"}]}"##;
const ICON_PNG: &[u8] = include_bytes!("../icons/128x128.png");

/// 运行中的监听。stop 用原子标志通知线程退出；join 保证端口已释放。
struct Running {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    port: u16,
    started_at: i64,
}

/// 由 Tauri 托管的监听状态。
#[derive(Default)]
pub struct Mobile {
    inner: Mutex<Option<Running>>,
}

/// 给前端的完整状态（不含监听线程句柄）。
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MobileState {
    /// 偏好里是否开着（持久值）。
    pub on: bool,
    /// 此刻是否真的在监听。
    pub running: bool,
    pub port: u16,
    /// 随机口令；未生成过时为空串。
    pub token: String,
    /// 扫码地址（带 #t= 口令）；未运行时为空。
    pub url: Option<String>,
    /// 不含口令的基地址（浏览器打开后手动填口令时才用得上）。
    pub base: Option<String>,
    /// 所有可用的地址（本机 + 局域网）。
    pub urls: Vec<String>,
    pub error: Option<String>,
    pub started_at: i64,
}

/// 快照里的待办（只读）。
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MobileTodo {
    pub id: i64,
    pub title: String,
    pub due_at: Option<i64>,
    pub priority: i64,
    pub overdue: bool,
}

/// 快照里的日程。
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MobileEvent {
    pub id: i64,
    pub title: String,
    pub start_at: i64,
    pub end_at: i64,
    pub all_day: bool,
    pub category: String,
    pub note: Option<String>,
}

/// 快照里的速记（标题 + 预览，不带全文）。
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MobileNote {
    pub id: i64,
    pub title: String,
    pub preview: String,
    pub updated_at: i64,
}

/// 今日专注。
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct MobileFocus {
    pub running: bool,
    pub left_min: i64,
    pub rounds: i64,
    pub minutes: i64,
}

/// /api/snapshot 的返回体。
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Snapshot {
    pub generated_at: i64,
    /// 展示用日期 "YYYY-MM-DD"。
    pub day: String,
    pub todos: Vec<MobileTodo>,
    /// 逾期未完成总数（todos 里的 overdue 已标在每条上）。
    pub overdue: i64,
    /// 没有截止日期的未完成待办数。
    pub unscheduled: i64,
    pub events: Vec<MobileEvent>,
    pub notes: Vec<MobileNote>,
    pub focus: MobileFocus,
}

// ---------- 时间 ----------

fn ymd_from_days(z: i64) -> (i64, i64, i64) {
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

/// 本地日期 -> (年, 月, 日)。
fn local_ymd(ms: i64) -> (i64, i64, i64) {
    let local = ms + crate::events::local_offset_ms();
    ymd_from_days(local.div_euclid(86_400_000))
}

/// focus.history / 前端 dayKey 用的键："YYYY-M-D"（月日不补零）。
fn day_key(ms: i64) -> String {
    let (y, m, d) = local_ymd(ms);
    format!("{y}-{m}-{d}")
}

fn display_day(ms: i64) -> String {
    let (y, m, d) = local_ymd(ms);
    format!("{y:04}-{m:02}-{d:02}")
}

// ---------- 快照 ----------

fn collapse(s: &str) -> String {
    let mut out = String::new();
    for w in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

fn preview_of(content: &str) -> String {
    let flat = collapse(content);
    if flat.chars().count() <= PREVIEW_CHARS {
        return flat;
    }
    let mut out: String = flat.chars().take(PREVIEW_CHARS).collect();
    out.push('…');
    out
}

fn focus_of(db: &Db, now: i64) -> MobileFocus {
    let mut f = MobileFocus::default();
    if let Some(hist) = db::setting_get(db, "focus.history").ok().flatten() {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&hist) {
            if let Some(e) = v.get(day_key(now)) {
                f.rounds = e.get("rounds").and_then(|x| x.as_i64()).unwrap_or(0);
                f.minutes = e.get("minutes").and_then(|x| x.as_i64()).unwrap_or(0);
            }
        }
    }
    if let Some(st) = db::setting_get(db, "focus.state").ok().flatten() {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&st) {
            let running = v.get("running").and_then(|x| x.as_bool()).unwrap_or(false);
            let until = v.get("until").and_then(|x| x.as_i64()).unwrap_or(0);
            if running && until > now {
                f.running = true;
                f.left_min = (until - now + 59_999) / 60_000;
            }
        }
    }
    f
}

/// 取一份快照。now 由调用方给，方便测试。
pub fn snapshot_at(db: &Db, now: i64) -> Result<Snapshot, String> {
    let day_start = crate::events::local_day_start(now);
    let day_end = day_start + 86_400_000;

    let all = db::todo_list(db, 500)?;
    let mut todos = Vec::new();
    let mut overdue = 0i64;
    let mut unscheduled = 0i64;
    for t in all.into_iter().filter(|t| !t.done) {
        match t.due_at {
            None => unscheduled += 1,
            Some(d) if d < day_end => {
                let late = d < now;
                if late {
                    overdue += 1;
                }
                if todos.len() < MAX_TODOS {
                    todos.push(MobileTodo {
                        id: t.id,
                        title: t.title,
                        due_at: Some(d),
                        priority: t.priority,
                        overdue: late,
                    });
                }
            }
            _ => {}
        }
    }

    let events: Vec<MobileEvent> = crate::events::list(db, now, now + EVENT_DAYS * 86_400_000)?
        .into_iter()
        .take(MAX_EVENTS)
        .map(|e| MobileEvent {
            id: e.id,
            title: e.title,
            start_at: e.start_at,
            end_at: e.end_at,
            all_day: e.all_day,
            category: e.category,
            note: e.note,
        })
        .collect();

    let notes: Vec<MobileNote> = db::note_list(db, 60)?
        .into_iter()
        .take(MAX_NOTES)
        .map(|n| MobileNote {
            id: n.id,
            title: if n.title.trim().is_empty() { "（无标题）".to_string() } else { n.title },
            preview: preview_of(&n.content),
            updated_at: n.updated_at,
        })
        .collect();

    Ok(Snapshot {
        generated_at: now,
        day: display_day(now),
        todos,
        overdue,
        unscheduled,
        events,
        notes,
        focus: focus_of(db, now),
    })
}

// ---------- 口令 / 端口 ----------

fn new_token() -> String {
    let mut b = [0u8; 12];
    OsRng.fill_bytes(&mut b);
    let mut s = String::with_capacity(24);
    for x in b {
        s.push_str(&format!("{x:02x}"));
    }
    s
}

fn read_port(db: &Db) -> u16 {
    db::setting_get(db, KEY_PORT)
        .ok()
        .flatten()
        .and_then(|s| s.trim().parse::<u16>().ok())
        .filter(|p| *p >= 1024)
        .unwrap_or(DEFAULT_PORT)
}

fn read_token(db: &Db) -> String {
    db::setting_get(db, KEY_TOKEN)
        .ok()
        .flatten()
        .map(|s| s.trim().to_string())
        .filter(|s| s.len() >= 8 && s.chars().all(|c| c.is_ascii_hexdigit()))
        .unwrap_or_default()
}

/// 局域网 IPv4：非回环、非链路本地、非未指定。
fn is_lan_v4(ip: Ipv4Addr) -> bool {
    !ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified() && !ip.is_broadcast() && !ip.is_multicast()
}

/// 枚举本机局域网 IPv4（私有段优先）。
fn lan_ips() -> Vec<Ipv4Addr> {
    let nets = sysinfo::Networks::new_with_refreshed_list();
    let mut private = Vec::new();
    let mut other = Vec::new();
    for (_, data) in nets.list() {
        for n in data.ip_networks() {
            if let IpAddr::V4(v4) = n.addr {
                if !is_lan_v4(v4) {
                    continue;
                }
                let is_private = v4.is_private();
                let bucket = if is_private { &mut private } else { &mut other };
                if !bucket.contains(&v4) {
                    bucket.push(v4);
                }
            }
        }
    }
    private.extend(other);
    private
}

fn urls_for(port: u16, token: &str) -> (Vec<String>, Option<String>, Option<String>) {
    let mut bases = vec![format!("http://127.0.0.1:{port}/")];
    for ip in lan_ips() {
        bases.push(format!("http://{ip}:{port}/"));
    }
    let base = bases.first().cloned();
    let frag = if token.is_empty() { String::new() } else { format!("#t={token}") };
    let urls = bases.iter().map(|b| format!("{b}{frag}")).collect();
    (urls, base, bases.get(1).cloned())
}

/// 当前状态（只读设置 + 内存里的监听）。
pub fn state(db: &Db, mob: &Mobile) -> MobileState {
    let on = db::setting_get(db, KEY_ON).ok().flatten().as_deref() == Some("1");
    let token = read_token(db);
    let saved_port = read_port(db);
    let g = mob.inner.lock().ok();
    let running = g.as_ref().and_then(|x| x.as_ref());
    let (is_running, port, started_at) = match running {
        Some(r) => (true, r.port, r.started_at),
        None => (false, saved_port, 0),
    };
    let mut out = MobileState {
        on,
        running: is_running,
        port,
        token: token.clone(),
        url: None,
        base: None,
        urls: Vec::new(),
        error: None,
        started_at,
    };
    if is_running {
        let (urls, base, lan) = urls_for(port, &token);
        // url 用局域网地址（手机扫得到）；没有局域网地址时退回本机地址。
        let picked = if lan.is_some() && urls.len() > 1 { urls[1].clone() } else { urls[0].clone() };
        out.url = Some(picked);
        out.base = base;
        out.urls = urls;
    }
    out
}

fn stop_running(mob: &Mobile) {
    let taken = mob.inner.lock().ok().and_then(|mut g| g.take());
    if let Some(mut r) = taken {
        r.stop.store(true, Ordering::SeqCst);
        if let Some(h) = r.handle.take() {
            let _ = h.join();
        }
    }
}

fn start_listener(db: &Db, mob: &Mobile, port: u16, token: String) -> Result<(), String> {
    stop_running(mob);
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))
        .map_err(|e| format!("端口 {port} 打不开：{e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("端口 {port} 设非阻塞失败：{e}"))?;
    let dir = db.path.parent().unwrap_or_else(|| std::path::Path::new(".")).to_path_buf();
    let portable = db.portable;
    let stop = Arc::new(AtomicBool::new(false));
    let stop_t = stop.clone();
    let tok = token.clone();
    let handle = std::thread::Builder::new()
        .name("helm-mobile".to_string())
        .spawn(move || {
            // 线程自己开一条只读用途的连接（WAL 允许并发读）。
            let dbx = match db::open_at(&dir, portable) {
                Ok(d) => Arc::new(d),
                Err(e) => {
                    eprintln!("[helm] 手机看板打不开数据库：{e}");
                    return;
                }
            };
            loop {
                if stop_t.load(Ordering::SeqCst) {
                    break;
                }
                match listener.accept() {
                    Ok((stream, _)) => {
                        let t = tok.clone();
                        let d = Arc::clone(&dbx);
                        // 每条连接单独一个短线程：慢客户端不堵后面的请求。
                        let _ = std::thread::Builder::new().name("helm-mobile-req".to_string()).spawn(move || {
                            let _ = handle_conn(stream, &d, &t);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
            drop(listener);
        })
        .map_err(|e| format!("手机看板线程起不来：{e}"))?;
    let mut g = mob.inner.lock().map_err(|_| "Mobile 锁被污染".to_string())?;
    *g = Some(Running { stop, handle: Some(handle), port, started_at: db::now_ms() });
    Ok(())
}

/// 开 / 关。port 给了就顺手改端口（1024–65535）。返回最新状态。
pub fn set(db: &Db, mob: &Mobile, on: bool, port: Option<u16>) -> Result<MobileState, String> {
    if let Some(p) = port {
        if p < 1024 {
            return Err("端口得在 1024–65535 之间（1024 以下要管理员权限）".to_string());
        }
        db::setting_set(db, KEY_PORT, &p.to_string())?;
    }
    if on {
        let mut token = read_token(db);
        if token.is_empty() {
            token = new_token();
            db::setting_set(db, KEY_TOKEN, &token)?;
        }
        let p = read_port(db);
        match start_listener(db, mob, p, token) {
            Ok(()) => {
                db::setting_set(db, KEY_ON, "1")?;
            }
            Err(e) => {
                let _ = db::setting_set(db, KEY_ON, "0");
                return Err(e);
            }
        }
    } else {
        stop_running(mob);
        db::setting_set(db, KEY_ON, "0")?;
    }
    Ok(state(db, mob))
}

/// 换一个口令（开着就立即用新口令重启监听）。
pub fn rotate(db: &Db, mob: &Mobile) -> Result<MobileState, String> {
    let token = new_token();
    db::setting_set(db, KEY_TOKEN, &token)?;
    let on = db::setting_get(db, KEY_ON).ok().flatten().as_deref() == Some("1");
    if on {
        let p = read_port(db);
        start_listener(db, mob, p, token)?;
    }
    Ok(state(db, mob))
}

/// 启动时调用：偏好里开着就恢复监听。失败不打断启动，只记 eprintln。
pub fn boot(db: &Db, mob: &Mobile) {
    let on = db::setting_get(db, KEY_ON).ok().flatten().as_deref() == Some("1");
    if !on {
        return;
    }
    let mut token = read_token(db);
    if token.is_empty() {
        token = new_token();
        if let Err(e) = db::setting_set(db, KEY_TOKEN, &token) {
            eprintln!("[helm] 手机看板写口令失败：{e}");
            return;
        }
    }
    let p = read_port(db);
    if let Err(e) = start_listener(db, mob, p, token) {
        eprintln!("[helm] 手机看板恢复监听失败：{e}");
    }
}

// ---------- HTTP ----------

struct Request {
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
}

fn parse_head(head: &str) -> Option<Request> {
    let mut lines = head.split("\r\n");
    let first = lines.next()?;
    let mut it = first.split_whitespace();
    let method = it.next()?.to_string();
    let target = it.next()?.to_string();
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (target, String::new()),
    };
    let mut headers = Vec::new();
    for l in lines {
        if let Some((k, v)) = l.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    Some(Request { method, path, query, headers })
}

fn read_request(stream: &TcpStream) -> Option<Request> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut buf = Vec::new();
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.by_ref().take(1024 as u64).read_line(&mut line).ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(line.as_bytes());
        if buf.len() > MAX_HEAD {
            buf.truncate(MAX_HEAD);
            break;
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
    }
    let head = String::from_utf8_lossy(&buf);
    parse_head(head.trim_end_matches(['\r', '\n']))
}

fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        500 => "Internal Server Error",
        _ => "OK",
    }
}

fn write_resp(stream: &mut TcpStream, code: u16, ctype: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {code} {}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        reason(code),
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn json_resp(stream: &mut TcpStream, code: u16, v: &serde_json::Value) {
    let body = serde_json::to_vec(v).unwrap_or_else(|_| b"{}".to_vec());
    write_resp(stream, code, "application/json; charset=utf-8", &body);
}

fn header<'a>(req: &'a Request, name: &str) -> Option<&'a str> {
    req.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

fn query_value(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return Some(v.to_string());
        }
    }
    None
}

/// 定长比较，免得按字符短路泄漏口令长度以外的东西。
fn same_token(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

/// 检查口令：优先 X-Helm-Token 头，其次 ?token=。
fn token_ok(req: &Request, token: &str) -> bool {
    let given = header(req, "x-helm-token").map(|s| s.to_string()).or_else(|| query_value(&req.query, "token"));
    match given {
        Some(g) => same_token(g.trim(), token),
        None => false,
    }
}

fn handle_conn(mut stream: TcpStream, db: &Db, token: &str) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let Some(req) = read_request(&stream) else {
        write_resp(&mut stream, 400, "application/json; charset=utf-8", b"{\"error\":\"bad request\"}");
        return Ok(());
    };
    if req.method != "GET" && req.method != "HEAD" {
        json_resp(&mut stream, 405, &serde_json::json!({"error":"只读看板：只支持 GET"}));
        return Ok(());
    }
    match req.path.as_str() {
        "/" | "/index.html" => {
            write_resp(&mut stream, 200, "text/html; charset=utf-8", PAGE_HTML.as_bytes());
        }
        "/manifest.webmanifest" | "/manifest.json" => {
            write_resp(&mut stream, 200, "application/manifest+json; charset=utf-8", MANIFEST.as_bytes());
        }
        "/icon.png" | "/icon" => {
            write_resp(&mut stream, 200, "image/png", ICON_PNG);
        }
        "/api/ping" => {
            json_resp(&mut stream, 200, &serde_json::json!({"ok":true,"app":"helm"}));
        }
        "/api/snapshot" => {
            if token.is_empty() || !token_ok(&req, token) {
                json_resp(&mut stream, 401, &serde_json::json!({"error":"口令不对——扫一下设置页上那个二维码"}));
                return Ok(());
            }
            match snapshot_at(db, db::now_ms()) {
                Ok(s) => match serde_json::to_value(&s) {
                    Ok(v) => json_resp(&mut stream, 200, &v),
                    Err(e) => json_resp(&mut stream, 500, &serde_json::json!({"error":format!("快照序列化失败：{e}")})),
                },
                Err(e) => json_resp(&mut stream, 500, &serde_json::json!({"error":e})),
            }
        }
        _ => json_resp(&mut stream, 404, &serde_json::json!({"error":"没有这个页面"})),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream as Client;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("helm-mobile-{name}-{}", db::now_ms()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn free_port() -> u16 {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let p = l.local_addr().unwrap().port();
        drop(l);
        p
    }

    /// 发一条原始 HTTP 请求，返回 (状态码, 响应头原文小写, body 字节)。
    fn req(port: u16, raw: &str) -> (u16, String, Vec<u8>) {
        let mut c = Client::connect(("127.0.0.1", port)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        c.write_all(raw.as_bytes()).unwrap();
        let mut buf = Vec::new();
        c.read_to_end(&mut buf).unwrap();
        let pos = buf.windows(4).position(|w| w == b"\r\n\r\n").expect("响应里没有头尾分隔");
        let head = String::from_utf8_lossy(&buf[..pos]).to_string();
        let code = head.split_whitespace().nth(1).and_then(|s| s.parse::<u16>().ok()).unwrap_or(0);
        (code, head.to_ascii_lowercase(), buf[pos + 4..].to_vec())
    }

    fn get(port: u16, path: &str, token: Option<&str>) -> (u16, String, Vec<u8>) {
        let mut raw = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n");
        if let Some(t) = token {
            raw.push_str(&format!("X-Helm-Token: {t}\r\n"));
        }
        raw.push_str("Connection: close\r\n\r\n");
        req(port, &raw)
    }

    #[test]
    fn snapshot_reflects_real_db_data_and_leaves_out_done_or_far_items() {
        let d = tmp("snap");
        let db = db::open_at(&d, false).unwrap();
        let now = db::now_ms();
        let day_start = crate::events::local_day_start(now);
        let today_end = day_start + 86_400_000;

        let a = db::todo_create(&db, "今天要交的稿子", Some((now + 3_600_000).min(today_end - 1000)), Some(2)).unwrap();
        let b = db::todo_create(&db, "昨天没做完的事", Some(day_start - 3_600_000), None).unwrap();
        let c = db::todo_create(&db, "下周才到期", Some(today_end + 5 * 86_400_000), None).unwrap();
        let _ = db::todo_create(&db, "没有日期的事", None, None).unwrap();
        let done = db::todo_create(&db, "已经做完的事", Some(now), None).unwrap();
        let _ = db::todo_toggle(&db, done.id, Some(true));

        let ev = crate::events::create(&db, "设计评审", now + 5_400_000, now + 9_000_000, false, "work", Some("带上三张图")).unwrap();
        let _ = crate::events::create(&db, "下个月的会", now + 40 * 86_400_000, now + 40 * 86_400_000 + 3_600_000, false, "work", None).unwrap();
        let n = db::note_create(&db, "周报草稿", "这周做了  很多事\n第二行还有内容，后面还要继续写很久很久很久很久很久很久很久很久很久很久很久很久很久很久很久很久很久很久很久很久很久很久很久很久很久。").unwrap();
        let (y, m, dd) = local_ymd(now);
        db::setting_set(&db, "focus.history", &format!("{{\"{y}-{m}-{dd}\":{{\"rounds\":2,\"minutes\":50}}}}")).unwrap();
        db::setting_set(&db, "focus.state", &format!("{{\"running\":true,\"until\":{}}}", now + 12 * 60_000 + 30_000)).unwrap();

        let s = snapshot_at(&db, now).unwrap();
        assert_eq!(s.day, format!("{y:04}-{m:02}-{dd:02}"));
        assert_eq!(s.todos.len(), 2, "只列今天到期与逾期的未完成待办：{:?}", s.todos);
        assert_eq!(s.todos[0].id, b.id, "逾期在前");
        assert!(s.todos[0].overdue);
        assert_eq!(s.todos[1].id, a.id);
        assert!(!s.todos[1].overdue);
        assert_eq!(s.todos[1].priority, 2);
        assert_eq!(s.overdue, 1);
        assert_eq!(s.unscheduled, 1);
        assert!(!s.todos.iter().any(|t| t.id == c.id || t.id == done.id));
        assert_eq!(s.events.len(), 1);
        assert_eq!(s.events[0].id, ev.id);
        assert_eq!(s.events[0].title, "设计评审");
        assert_eq!(s.events[0].category, "work");
        assert_eq!(s.notes.len(), 1);
        assert_eq!(s.notes[0].id, n.id);
        assert!(s.notes[0].preview.starts_with("这周做了 很多事 第二行"));
        assert!(s.notes[0].preview.chars().count() <= PREVIEW_CHARS + 1);
        assert!(!s.notes[0].preview.contains('\n'));
        assert_eq!(s.focus.rounds, 2);
        assert_eq!(s.focus.minutes, 50);
        assert!(s.focus.running);
        assert_eq!(s.focus.left_min, 13, "12 分 30 秒向上取整到 13 分钟");

        // 专注停了 → running=false, left_min 0。
        db::setting_set(&db, "focus.state", "{\"running\":false,\"until\":0}").unwrap();
        let s2 = snapshot_at(&db, now).unwrap();
        assert!(!s2.focus.running);
        assert_eq!(s2.focus.left_min, 0);
        assert_eq!(s2.focus.minutes, 50);
        drop(db);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn http_serves_static_page_and_guards_snapshot_with_token() {
        let d = tmp("http");
        let db = db::open_at(&d, false).unwrap();
        let _ = db::todo_create(&db, "手机上看得到的待办", Some(db::now_ms() + 3_600_000), None).unwrap();
        let _ = db::todo_create(&db, "没有日期的事", None, None).unwrap();
        let port = free_port();
        let mob = Mobile::default();
        let st = set(&db, &mob, true, Some(port)).unwrap();
        assert!(st.running && st.on, "{st:?}");
        assert_eq!(st.token.len(), 24);
        assert_eq!(st.port, port);
        let url = st.url.clone().unwrap();
        assert!(url.ends_with(&format!("#t={}", st.token)), "{url}");
        assert!(st.base.as_deref().unwrap().starts_with(&format!("http://127.0.0.1:{port}/")));

        let (code, head, body) = get(port, "/", None);
        assert_eq!(code, 200);
        assert!(head.contains("text/html"));
        let html = String::from_utf8(body).unwrap();
        assert!(html.contains("Helm") && html.contains("/api/snapshot"));
        assert!(!html.contains(&st.token), "页面本身不带口令");

        let (code, head, body) = get(port, "/manifest.webmanifest", None);
        assert_eq!(code, 200);
        assert!(head.contains("application/manifest+json"));
        let man: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(man["name"], "Helm 手机看板");
        assert_eq!(man["display"], "standalone");

        let (code, _, body) = get(port, "/icon.png", None);
        assert_eq!(code, 200);
        assert_eq!(&body[..8], b"\x89PNG\r\n\x1a\n");

        let (code, _, _) = get(port, "/api/ping", None);
        assert_eq!(code, 200);

        // 没带 / 带错口令 → 401，且不泄漏任何数据。
        let (code, _, body) = get(port, "/api/snapshot", None);
        assert_eq!(code, 401);
        let txt = String::from_utf8(body).unwrap();
        assert!(txt.contains("口令不对") && !txt.contains("手机上看得到的待办"), "{txt}");
        let (code, _, _) = get(port, "/api/snapshot", Some("000000000000000000000000"));
        assert_eq!(code, 401);
        let (code, _, _) = get(port, &format!("/api/snapshot?token=wrong"), None);
        assert_eq!(code, 401);

        // 头里带口令 → 200，JSON 里有真实数据。
        let (code, head, body) = get(port, "/api/snapshot", Some(&st.token));
        assert_eq!(code, 200, "{}", String::from_utf8_lossy(&body));
        assert!(head.contains("application/json") && head.contains("no-store"));
        let snap: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(snap["unscheduled"], 1);
        assert_eq!(snap["todos"][0]["title"], "手机上看得到的待办");
        assert_eq!(snap["todos"][0]["overdue"], false);
        assert!(snap["focus"].is_object() && snap["events"].is_array() && snap["notes"].is_array());

        // ?token= 也认（浏览器里手动填口令的退路）。
        let (code, _, _) = req(port, &format!("GET /api/snapshot?token={} HTTP/1.1\r\nHost: x\r\n\r\n", st.token));
        assert_eq!(code, 200);

        // 只读：POST 405，未知路径 404。
        let (code, _, body) = req(port, "POST /api/snapshot HTTP/1.1\r\nHost: x\r\nX-Helm-Token: wrong\r\nContent-Length: 2\r\n\r\n{}");
        assert_eq!(code, 405);
        assert!(String::from_utf8_lossy(&body).contains("只读"));
        let (code, _, _) = get(port, "/nope", None);
        assert_eq!(code, 404);

        // 关掉之后端口释放、连不上。
        let st = set(&db, &mob, false, None).unwrap();
        assert!(!st.running && !st.on);
        assert!(st.url.is_none());
        assert!(Client::connect(("127.0.0.1", port)).is_err(), "关掉后端口应该关着");
        drop(db);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn set_rotate_and_boot_persist_token_and_port() {
        let d = tmp("ctl");
        let db = db::open_at(&d, false).unwrap();
        let mob = Mobile::default();

        let st = state(&db, &mob);
        assert!(!st.on && !st.running && st.port == DEFAULT_PORT && st.token.is_empty() && st.url.is_none());

        // 低于 1024 或占用的端口给出人话。
        let e = set(&db, &mob, true, Some(80)).unwrap_err();
        assert!(e.contains("1024"), "{e}");
        let taken = TcpListener::bind(("0.0.0.0", 0)).unwrap();
        let busy = taken.local_addr().unwrap().port();
        if busy >= 1024 {
            let e = set(&db, &mob, true, Some(busy)).unwrap_err();
            assert!(e.contains("打不开"), "{e}");
            assert_eq!(db::setting_get(&db, KEY_ON).unwrap().as_deref(), Some("0"), "起不来不能留着 on=1");
        }
        drop(taken);

        let port = free_port();
        let a = set(&db, &mob, true, Some(port)).unwrap();
        assert!(a.running && a.on);
        assert_eq!(db::setting_get(&db, KEY_ON).unwrap().as_deref(), Some("1"));
        assert_eq!(db::setting_get(&db, KEY_TOKEN).unwrap().as_deref(), Some(a.token.as_str()));
        assert!(a.token.chars().all(|c| c.is_ascii_hexdigit()));
        let (code, _, _) = get(port, "/api/snapshot", Some(&a.token));
        assert_eq!(code, 200);

        // 换口令：旧口令立刻失效、新口令可用，端口不变。
        let b = rotate(&db, &mob).unwrap();
        assert_ne!(a.token, b.token);
        assert_eq!(b.port, port);
        assert!(b.running);
        assert_eq!(get(port, "/api/snapshot", Some(&a.token)).0, 401);
        assert_eq!(get(port, "/api/snapshot", Some(&b.token)).0, 200);
        assert_eq!(db::setting_get(&db, KEY_TOKEN).unwrap().as_deref(), Some(b.token.as_str()));

        // 端口写进设置；关掉后保留口令与端口，只是不监听。
        set(&db, &mob, false, None).unwrap();
        assert_eq!(read_port(&db), port);
        assert_eq!(read_token(&db), b.token);
        assert!(Client::connect(("127.0.0.1", port)).is_err());

        // boot：偏好 off 不起；手动把 on 置 1 再 boot（模拟重启）会恢复监听且沿用口令。
        let mob2 = Mobile::default();
        boot(&db, &mob2);
        assert!(!state(&db, &mob2).running);
        db::setting_set(&db, KEY_ON, "1").unwrap();
        boot(&db, &mob2);
        let c = state(&db, &mob2);
        assert!(c.running && c.port == port && c.token == b.token, "{c:?}");
        assert_eq!(get(port, "/api/snapshot", Some(&b.token)).0, 200);
        stop_running(&mob2);
        drop(db);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn lan_filter_and_url_shape() {
        assert!(!is_lan_v4(Ipv4Addr::new(127, 0, 0, 1)));
        assert!(!is_lan_v4(Ipv4Addr::new(169, 254, 3, 4)));
        assert!(!is_lan_v4(Ipv4Addr::new(0, 0, 0, 0)));
        assert!(!is_lan_v4(Ipv4Addr::new(255, 255, 255, 255)));
        assert!(!is_lan_v4(Ipv4Addr::new(224, 0, 0, 1)));
        assert!(is_lan_v4(Ipv4Addr::new(192, 168, 1, 20)));
        assert!(is_lan_v4(Ipv4Addr::new(10, 0, 0, 8)));
        let (urls, base, _) = urls_for(12345, "abc");
        assert!(base.unwrap().starts_with("http://127.0.0.1:12345/"));
        assert!(urls[0].ends_with("/#t=abc"));
        let (urls, _, _) = urls_for(12345, "");
        assert!(!urls[0].contains('#'));
        assert_eq!(day_key(0), format!("{}-{}-{}", local_ymd(0).0, local_ymd(0).1, local_ymd(0).2));
    }
}
