//! shell.* 工具（TOOLS.md §F）：允许列表 + 授权根内的 cwd + 15 秒超时。
//!
//! - shell.run：同步跑 15 秒内能返回的命令；输出有上限，超限截断并标 truncated；
//!   超时由 taskkill /T /F 杀进程树，结果标 timed_out 并写进摘要「已超时」。
//! - shell.job：后台长任务 start/status/log/kill；日志落数据目录 jobs/<id>.log，
//!   log 按字节 offset 增量读。
//!
//! 安全边界（ARCHITECTURE §16.10 / AGENT §8）：
//!   1. 命令必须先过危险模式检查（删除/关机/写注册表/嵌套 shell/重定向/链式旁路），
//!      命中的命令永远拒绝，哪怕用户把它加进允许列表；
//!   2. 再按允许列表逐段校验（&& / || / | / ; / & 拆开，每段都必须在列表里），
//!      默认只放开常见的只读/构建命令，用户可在 设置 · 权限 里追加前缀；
//!   3. cwd 必须在授权根里（复用 files::check_path）；缺省是数据目录；
//!   4. shell.run / shell.job 不可撤销：change_log 只留痕（undoable=0）。

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::{now_ms, Db};
use crate::files::{FileErr, FileOk};

/// 单次 shell.run 默认/最大超时（TOOLS.md §F：15 秒）。
pub const RUN_TIMEOUT_MS: u64 = 15_000;
/// 输出上限：超出的字节丢弃但继续排空管道，结果标 truncated。
const MAX_STDOUT: usize = 64 * 1024;
const MAX_STDERR: usize = 32 * 1024;
/// shell.job 单次 log 最多读 64KB（增量读，offset 接着上次）。
const MAX_LOG_CHUNK: usize = 64 * 1024;
/// 允许列表设置的 key（JSON 数组，用户追加的前缀）。
const KEY_ALLOW: &str = "shell.allow";
/// Windows: CREATE_NO_WINDOW，避免每次跑命令弹黑框。
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 默认允许列表：常见只读 / 构建 / 查询命令；用户可在设置里追加。
pub const DEFAULT_ALLOW: &[&str] = &[
    "git status",
    "git diff",
    "git log",
    "git branch",
    "git show",
    "git rev-parse",
    "git remote",
    "git tag",
    "git stash list",
    "npm run",
    "npm test",
    "npm ls",
    "npm --version",
    "node --version",
    "node -v",
    "cargo --version",
    "cargo check",
    "cargo test",
    "rustc --version",
    "python --version",
    "python -V",
    "pip --version",
    "dir",
    "echo",
    "type",
    "where",
    "findstr",
    "find",
    "more",
    "sort",
    "tree",
    "hostname",
    "ping",
    "ls",
    "cat",
];

#[derive(Debug, Serialize)]
pub struct AllowInfo {
    pub expr: String,
    pub builtin: bool,
}

static JOB_SEQ: AtomicUsize = AtomicUsize::new(0);
static JOBS: OnceLock<Mutex<HashMap<String, Arc<Job>>>> = OnceLock::new();

struct Job {
    id: String,
    cmd: String,
    cwd: String,
    pid: u32,
    log_path: PathBuf,
    /// 本次进程里起的任务才有 Child；重启后从 jobs/<id>.json 读回来的任务为 None。
    child: Option<Arc<Mutex<Child>>>,
    exit: Arc<Mutex<Option<i32>>>,
    killed: Arc<Mutex<bool>>,
    start_ms: i64,
    /// 进程创建时间（Windows FILETIME，100ns）；用来防 PID 复用，重启后认回同一个进程。
    pid_created: Option<u64>,
    /// meta 文件（jobs/<id>.json），与日志同目录。
    meta_path: PathBuf,
    /// 重启后没有 Child 时，靠探测把「结束了」记下来；Gone 时没有退出码，done 为 true。
    done: Arc<Mutex<bool>>,
}

/// 持久化在 jobs/<id>.json 里的后台任务元数据。
/// 进程重启后内存表没了，靠这份文件 + 进程探测把还在跑的任务找回来。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct JobMeta {
    id: String,
    cmd: String,
    cwd: String,
    pid: u32,
    log_path: String,
    start_ms: i64,
    #[serde(default)]
    pid_created: Option<u64>,
    #[serde(default)]
    killed: bool,
}

/// 进程探测结果（重启后没有 Child，只能看系统里的进程还在不在）。
enum ProcProbe {
    Running,
    Exited(Option<i32>),
    /// 进程已经不在了（或 PID 被复用成了别的进程），拿不到退出码。
    Gone,
}

// ---------------------------------------------------------------- 参数

fn arg_str(args: &Value, key: &str) -> Option<String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn arg_i64(args: &Value, key: &str) -> Option<i64> {
    args.get(key).and_then(|v| v.as_i64())
}

fn bad(msg: impl Into<String>, hint: &'static str) -> FileErr {
    FileErr { code: "bad_args", message: msg.into(), hint, extra: None }
}

// ---------------------------------------------------------------- 允许列表

fn stored_allow(db: &Db) -> Vec<String> {
    crate::db::setting_get(db, KEY_ALLOW)
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default()
}

/// 设置页展示用：内置默认在前，用户追加的在后。
pub fn allow_entries(db: &Db) -> Result<Vec<AllowInfo>, String> {
    let mut out: Vec<AllowInfo> = DEFAULT_ALLOW
        .iter()
        .map(|e| AllowInfo { expr: e.to_string(), builtin: true })
        .collect();
    for s in stored_allow(db) {
        let t = s.trim();
        if t.is_empty() {
            continue;
        }
        if out.iter().any(|x| x.expr.eq_ignore_ascii_case(t)) {
            continue;
        }
        out.push(AllowInfo { expr: t.to_string(), builtin: false });
    }
    Ok(out)
}

pub fn add_allow(db: &Db, raw: &str) -> Result<Vec<AllowInfo>, String> {
    let t = raw.trim();
    if t.is_empty() {
        return Err("要填命令前缀，如 git log 或 npm run".into());
    }
    if t.chars().count() > 120 {
        return Err("前缀太长了（最多 120 字）".into());
    }
    if let Some(reason) = forbidden_entry(t) {
        return Err(format!("这类命令永远被拒绝，不能加进允许列表：{reason}"));
    }
    if DEFAULT_ALLOW.iter().any(|e| e.eq_ignore_ascii_case(t)) {
        return Err(format!("默认允许列表里已经有了：{t}"));
    }
    let mut list = stored_allow(db);
    if list.iter().any(|e| e.trim().eq_ignore_ascii_case(t)) {
        return Err(format!("已经在允许列表里了：{t}"));
    }
    list.push(t.to_string());
    crate::db::setting_set(db, KEY_ALLOW, &json!(list).to_string())?;
    allow_entries(db)
}

pub fn remove_allow(db: &Db, raw: &str) -> Result<Vec<AllowInfo>, String> {
    let t = raw.trim();
    if DEFAULT_ALLOW.iter().any(|e| e.eq_ignore_ascii_case(t)) {
        return Err(format!("默认允许项是内置的，不能取消：{t}"));
    }
    let mut list = stored_allow(db);
    let before = list.len();
    list.retain(|e| !e.trim().eq_ignore_ascii_case(t));
    if list.len() == before {
        return Err(format!("允许列表里没有这一条：{t}"));
    }
    crate::db::setting_set(db, KEY_ALLOW, &json!(list).to_string())?;
    allow_entries(db)
}

// ---------------------------------------------------------------- 危险命令与分段

/// 把命令按 && / || / | / ; / & 拆段（引号里的不算）。每段必须分别通过允许列表。
fn split_segments(cmd: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = cmd.chars().peekable();
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            cur.push(c);
            if c == q {
                quote = None;
            }
            continue;
        }
        if c == '"' || c == '\'' {
            quote = Some(c);
            cur.push(c);
            continue;
        }
        if c == '&' || c == '|' || c == ';' {
            if matches!(chars.peek(), Some('&') | Some('|')) {
                chars.next();
            }
            if !cur.trim().is_empty() {
                out.push(cur.trim().to_string());
            }
            cur.clear();
            continue;
        }
        cur.push(c);
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

/// 引号外是否有这些字符。
fn has_unquoted(cmd: &str, needles: &[char]) -> bool {
    let mut quote: Option<char> = None;
    for c in cmd.chars() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        if c == '"' || c == '\'' {
            quote = Some(c);
            continue;
        }
        if needles.contains(&c) {
            return true;
        }
    }
    false
}

fn first_token(seg: &str) -> String {
    let t = seg.trim().split_whitespace().next().unwrap_or("");
    let t = t.trim_matches('"').trim_matches('\'');
    let lower = t.to_lowercase();
    lower
        .strip_suffix(".exe")
        .unwrap_or(&lower)
        .to_string()
}

/// 永远拒绝的命令（删除类请走 file.trash；不解释为什么只给下一步）。
fn forbidden_reason(seg: &str) -> Option<&'static str> {
    let low = seg.to_lowercase();
    let tok = first_token(seg);
    // 删除类：shell 不做删除，一律走回收站。
    if matches!(
        tok.as_str(),
        "del" | "erase" | "rd" | "rmdir" | "rm" | "deltree" | "remove-item" | "ri" | "unlink"
    ) {
        return Some("删除类命令；删文件请用 file.trash（进回收站，7 天可恢复）");
    }
    // 嵌套 shell / 脚本宿主：绕过允许列表的口子全部堵掉。
    if matches!(
        tok.as_str(),
        "cmd" | "powershell" | "pwsh" | "cscript" | "wscript" | "mshta" | "bash" | "sh" | "wsl" | "runas"
    ) {
        return Some("不支持再起一层 shell / 脚本宿主");
    }
    // 系统级破坏 / 配置类。
    if matches!(
        tok.as_str(),
        "format" | "diskpart" | "bcdedit" | "shutdown" | "restart-computer" | "stop-computer"
            | "logoff" | "reg" | "regedit" | "taskkill" | "wmic" | "takeown" | "icacls" | "cacls"
            | "vssadmin" | "cipher" | "sc" | "net" | "set-executionpolicy" | "invoke-expression" | "iex"
            | "attrib" | "fsutil" | "schtasks"
    ) {
        return Some("系统级命令（关机/注册表/服务/账户/权限/计划任务）永远拒绝");
    }
    if low.contains("| iex") || low.contains("|iex") || low.contains("invoke-expression") {
        return Some("下载执行 / 动态执行永远拒绝");
    }
    if low.contains("-encodedcommand") || low.contains(" -enc ") || low.contains("-enc ") {
        return Some("编码命令永远拒绝");
    }
    None
}

/// 设置页加前缀时的预检：整条按命令语法过一遍危险模式与重定向检查。
fn forbidden_entry(entry: &str) -> Option<String> {
    if has_unquoted(entry, &['>', '<', '`', '$']) {
        return Some("含重定向 / 命令替换 / 变量展开".to_string());
    }
    for seg in split_segments(entry) {
        if let Some(r) = forbidden_reason(&seg) {
            return Some(r.to_string());
        }
    }
    None
}

/// 命令校验：先看危险模式，再逐段对照允许列表。通过返回归一后的分段。
fn check_command(db: &Db, cmd: &str) -> Result<(), FileErr> {
    let c = cmd.trim();
    if c.is_empty() {
        return Err(bad("命令不能为空", "传 cmd，如 git status --short"));
    }
    if c.chars().count() > 2000 {
        return Err(bad("命令太长了（最多 2000 字）", "把逻辑写进脚本文件，再用允许列表里的解释器跑"));
    }
    if has_unquoted(c, &['>', '<', '`']) || c.contains("$(") {
        return Err(FileErr {
            code: "forbidden",
            message: "不支持重定向 / 管道写文件 / 命令替换".into(),
            hint: "写文件用 file.write；只跑能直接输出的命令",
            extra: None,
        });
    }
    let segs = split_segments(c);
    if segs.is_empty() {
        return Err(bad("命令不能为空", "传 cmd，如 git status --short"));
    }
    for seg in &segs {
        if let Some(reason) = forbidden_reason(seg) {
            return Err(FileErr {
                code: "forbidden",
                message: format!("命令被拒绝：{reason}"),
                hint: "换一个安全的做法；告诉用户这条命令为什么不能跑",
                extra: Some(json!({ "segment": seg, "reason": reason })),
            });
        }
    }
    let allow = allow_entries(db).map_err(|e| FileErr {
        code: "no_data_dir",
        message: e,
        hint: "读允许列表失败",
        extra: None,
    })?;
    for seg in &segs {
        let low = seg.trim().to_lowercase();
        let ok = allow.iter().any(|a| {
            let p = a.expr.trim().trim_end_matches('*').trim().to_lowercase();
            !p.is_empty() && (low == p || (low.starts_with(&p) && low.as_bytes().get(p.len()) == Some(&b' ')))
        });
        if !ok {
            let list: Vec<String> = allow.iter().map(|a| a.expr.clone()).collect();
            return Err(FileErr {
                code: "not_allowed",
                message: format!("命令「{}」不在允许列表里", seg),
                hint: "只跑允许列表里的命令；到 设置 · 权限 · shell 允许列表 里加前缀",
                extra: Some(json!({ "segment": seg, "allow": list })),
            });
        }
    }
    Ok(())
}

fn check_cwd(db: &Db, raw: Option<String>) -> Result<PathBuf, FileErr> {
    let base = crate::files::data_dir(db).map_err(|e| FileErr {
        code: "no_data_dir",
        message: e,
        hint: "数据目录不可用",
        extra: None,
    })?;
    let p = match raw {
        Some(s) => crate::files::check_path(db, &s)?,
        None => base,
    };
    if !p.is_dir() {
        return Err(FileErr {
            code: "bad_args",
            message: format!("cwd 不是目录：{}", p.display()),
            hint: "cwd 传授权根里存在的目录",
            extra: None,
        });
    }
    Ok(p)
}

// ---------------------------------------------------------------- 进程与输出

fn base_command(cmd: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new("cmd");
        c.arg("/D").arg("/C").arg(cmd);
        c.creation_flags(CREATE_NO_WINDOW);
        c
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::process::CommandExt;
        let mut c = Command::new("sh");
        c.arg("-c").arg(cmd);
        // 让子进程自成进程组（pgid = pid）：超时 / 停下后台任务时，kill_tree 用
        // kill(-pid) 把 sh 以及它起的整棵进程树一起结束，而不是只杀掉 sh 本身。
        unsafe {
            c.pre_exec(|| {
                libc::setpgid(0, 0);
                Ok(())
            });
        }
        c
    }
}

pub(crate) fn decode_oem(bytes: &[u8]) -> String {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetOEMCP() -> u32;
            fn MultiByteToWideChar(
                code_page: u32,
                dw_flags: u32,
                lp_multi_byte_str: *const u8,
                cb_multi_byte: i32,
                lp_wide_char_str: *mut u16,
                cch_wide_char: i32,
            ) -> i32;
        }
        let cp = unsafe { GetOEMCP() };
        let n = unsafe {
            MultiByteToWideChar(cp, 0, bytes.as_ptr(), bytes.len() as i32, std::ptr::null_mut(), 0)
        };
        if n > 0 {
            let mut buf = vec![0u16; n as usize];
            let m = unsafe {
                MultiByteToWideChar(cp, 0, bytes.as_ptr(), bytes.len() as i32, buf.as_mut_ptr(), n)
            };
            if m > 0 {
                buf.truncate(m as usize);
                return String::from_utf16_lossy(&buf);
            }
        }
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// 输出解码：先按 UTF-8，失败再按系统 OEM 代码页（中文 Windows 是 GBK）。
fn decode_output(bytes: &[u8]) -> String {
    let s = match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => decode_oem(bytes),
    };
    s.replace("\r\n", "\n")
}

fn read_capped<R: Read + Send + 'static>(mut r: R, cap: usize) -> std::thread::JoinHandle<(Vec<u8>, bool)> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let mut truncated = false;
        let mut chunk = [0u8; 8192];
        loop {
            match r.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    if buf.len() < cap {
                        let room = cap - buf.len();
                        let take = room.min(n);
                        buf.extend_from_slice(&chunk[..take]);
                        if take < n {
                            truncated = true;
                        }
                    } else {
                        truncated = true;
                    }
                }
                Err(_) => break,
            }
        }
        (buf, truncated)
    })
}

#[cfg(windows)]
fn kill_tree(pid: u32) {
    use std::os::windows::process::CommandExt;
    let mut c = Command::new("taskkill");
    c.args(["/PID", &pid.to_string(), "/T", "/F"]);
    c.stdout(Stdio::null()).stderr(Stdio::null());
    c.creation_flags(CREATE_NO_WINDOW);
    let _ = c.status();
}
#[cfg(not(windows))]
fn kill_tree(pid: u32) {
    if pid == 0 {
        return;
    }
    let p = pid as libc::pid_t;
    unsafe {
        // 先整组（base_command 里 setpgid 让子进程自成进程组），再补一枪进程本身。
        libc::kill(-p, libc::SIGKILL);
        libc::kill(p, libc::SIGKILL);
    }
}

// ---------------------------------------------------------------- shell.run

pub fn run(db: &Db, args: &Value) -> Result<FileOk, FileErr> {
    let cmd = arg_str(args, "cmd")
        .ok_or_else(|| bad("要传 cmd", "传要执行的命令，如 git status --short"))?;
    check_command(db, &cmd)?;
    let cwd = check_cwd(db, arg_str(args, "cwd"))?;
    let max_secs = (RUN_TIMEOUT_MS / 1000) as i64;
    let secs = arg_i64(args, "timeout").unwrap_or(max_secs).clamp(1, max_secs) as u64;
    let timeout_ms = secs * 1000;
    let started = Instant::now();
    let mut child = base_command(&cmd)
        .current_dir(&cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| FileErr {
            code: "spawn_failed",
            message: format!("起不了进程：{e}"),
            hint: "确认命令存在、cwd 可访问",
            extra: None,
        })?;
    let out_h = child.stdout.take().map(|s| read_capped(s, MAX_STDOUT));
    let err_h = child.stderr.take().map(|s| read_capped(s, MAX_STDERR));
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let mut timed_out = false;
    let code: Option<i32>;
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                code = st.code();
                break;
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    kill_tree(child.id());
                    let _ = child.kill();
                    code = child.wait().ok().and_then(|s| s.code());
                    break;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(FileErr {
                    code: "spawn_failed",
                    message: format!("等进程失败：{e}"),
                    hint: "重试或换个命令",
                    extra: None,
                });
            }
        }
    }
    let (ob, ot) = out_h.map(|h| h.join().unwrap_or_default()).unwrap_or_default();
    let (eb, et) = err_h.map(|h| h.join().unwrap_or_default()).unwrap_or_default();
    let truncated = ot || et;
    let stdout = decode_output(&ob);
    let stderr = decode_output(&eb);
    let duration_ms = started.elapsed().as_millis() as i64;
    let cwd_s = cwd.display().to_string();
    let summary = if timed_out {
        format!("命令 {secs} 秒还没返回，已超时中断")
    } else {
        match code {
            Some(0) => "命令跑完了，退出码 0".to_string(),
            Some(c) => format!("命令退出了，退出码 {c}"),
            None => "命令结束了，拿不到退出码".to_string(),
        }
    };
    if timed_out {
        // v0.78（TOOLS §16.2 / §16.3）：shell.run 超时是不可撤销的失败——命令可能已经执行了一半，
        // retryable=false（再跑一次可能重复副作用）。partial 带上超时前已经抓到的输出与时长。
        let e = FileErr {
            code: "TIMEOUT",
            message: format!("命令 {secs} 秒还没返回，已超时中断"),
            hint: "命令可能已经执行了一半，先 shell.job 看输出再决定换做法",
            extra: Some(json!({
            "retryable": false,
            "cause": "timeout",
            "partial": {
                "cmd": cmd,
                "cwd": cwd_s,
                "stdout": stdout,
                "stderr": stderr,
                "duration_ms": duration_ms,
                "timeout_secs": secs,
                "timed_out": true
            }
            })),
        };
        return Err(e);
    }
    Ok(FileOk {
        summary: summary.clone(),
        data: json!({
            "cmd": cmd,
            "cwd": cwd_s,
            "code": code,
            "stdout": stdout,
            "stderr": stderr,
            "truncated": truncated,
            "timed_out": timed_out,
            "timeout_secs": secs,
            "duration_ms": duration_ms,
            "irreversible": true,
            "summary": summary
        }),
    })
}

// ---------------------------------------------------------------- shell.job

fn jobs() -> &'static Mutex<HashMap<String, Arc<Job>>> {
    JOBS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 后台任务元数据保留多久：14 天后且进程已经不在的，meta 与日志一起清掉。
const JOB_KEEP_MS: i64 = 14 * 24 * 3600 * 1000;

fn jobs_dir(db: &Db) -> Result<PathBuf, FileErr> {
    let data = crate::files::data_dir(db).map_err(|e| FileErr {
        code: "no_data_dir",
        message: e,
        hint: "数据目录不可用",
        extra: None,
    })?;
    let jdir = data.join("jobs");
    fs::create_dir_all(&jdir).map_err(|e| FileErr {
        code: "io",
        message: format!("建任务日志目录失败：{e}"),
        hint: "检查数据目录权限",
        extra: None,
    })?;
    Ok(jdir)
}

fn meta_path_of(jdir: &std::path::Path, id: &str) -> PathBuf {
    jdir.join(format!("{id}.json"))
}

fn write_meta(path: &std::path::Path, meta: &JobMeta) {
    if let Ok(s) = serde_json::to_string_pretty(meta) {
        let _ = fs::write(path, s);
    }
}

/// 读一个后台进程的创建时间（Windows FILETIME，100ns）。拿不到返回 None。
#[cfg(windows)]
fn process_created(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::{CloseHandle, BOOL, FILETIME};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, BOOL(0), pid).ok()?;
        let mut c = FILETIME::default();
        let mut e = FILETIME::default();
        let mut k = FILETIME::default();
        let mut u = FILETIME::default();
        let ok = GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u).is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return None;
        }
        Some(((c.dwHighDateTime as u64) << 32) | c.dwLowDateTime as u64)
    }
}
/// 读一个后台进程的创建时间（Unix 下作为「同一 PID 没被复用」的凭据）：
/// Linux 读 /proc/<pid>/stat 的 starttime（开机后的时钟滴答数）；macOS 没有 /proc，返回 None（只看进程在不在）。
#[cfg(not(windows))]
fn process_created(pid: u32) -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let raw = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // 格式：pid (comm) state ppid ...；comm 可能含空格与括号，从最后一个 ')' 之后切。
        let close = raw.rfind(')')?;
        let rest = raw.get(close + 1..)?.trim();
        // rest 的第 0 项 = state（字段 3），所以字段 22（starttime）是 rest 的第 19 项。
        rest.split_whitespace().nth(19)?.parse::<u64>().ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        None
    }
}

/// 探测一个不在内存表里的后台进程现在什么样。
#[cfg(windows)]
fn probe_process(pid: u32, expect_created: Option<u64>) -> ProcProbe {
    use windows::Win32::Foundation::{
        CloseHandle, BOOL, STILL_ACTIVE, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SYNCHRONIZE,
    };
    if pid == 0 {
        return ProcProbe::Gone;
    }
    unsafe {
        let h = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, BOOL(0), pid)
        {
            Ok(h) => h,
            // 打不开多半是进程不在了；被系统保护/别的用户的进程也会打不开，
            // 但那种进程本来也不是我们起的 cwd 里的子进程。
            Err(_) => return ProcProbe::Gone,
        };
        // PID 可能被复用：创建时间对不上就当原来的进程已经不在了。
        if let (Some(expect), Some(real)) = (expect_created, process_created(pid)) {
            if expect != real {
                let _ = CloseHandle(h);
                return ProcProbe::Gone;
            }
        }
        let mut code: u32 = 0;
        let got = GetExitCodeProcess(h, &mut code).is_ok();
        if got && code != STILL_ACTIVE.0 as u32 {
            let _ = CloseHandle(h);
            return ProcProbe::Exited(Some(code as i32));
        }
        let w = WaitForSingleObject(h, 0);
        if w == WAIT_TIMEOUT {
            let _ = CloseHandle(h);
            return ProcProbe::Running;
        }
        let out = if w == WAIT_OBJECT_0 && got { ProcProbe::Exited(Some(code as i32)) } else { ProcProbe::Gone };
        let _ = CloseHandle(h);
        out
    }
}
#[cfg(not(windows))]
fn probe_process(pid: u32, expect_created: Option<u64>) -> ProcProbe {
    if pid == 0 {
        return ProcProbe::Gone;
    }
    #[cfg(target_os = "linux")]
    {
        // /proc/<pid>/stat 能同时给出「还在不在」「是不是僵尸」「启动时间对不对」。
        if let Ok(raw) = fs::read_to_string(format!("/proc/{pid}/stat")) {
            if let Some(close) = raw.rfind(')') {
                let rest = raw.get(close + 1..).unwrap_or("").trim();
                let mut it = rest.split_whitespace();
                let state = it.next().unwrap_or("");
                // 字段 22（starttime）是 rest 的第 19 项（从 0 数）。
                if let (Some(expect), Some(real)) = (expect_created, rest.split_whitespace().nth(19).and_then(|s| s.parse::<u64>().ok())) {
                    if expect != real {
                        return ProcProbe::Gone;
                    }
                }
                if state == "Z" || state == "X" || state == "x" {
                    // 已退出、等父进程收尸的僵尸：不是还在跑。
                    return ProcProbe::Exited(None);
                }
                return ProcProbe::Running;
            }
        }
        // 读不到：退回 kill(0) 判断在不在（权限不足 EPERM 也算在）。
        let alive = unsafe { libc::kill(pid as libc::pid_t, 0) } == 0
            || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM);
        return if alive { ProcProbe::Running } else { ProcProbe::Gone };
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = expect_created;
        let alive = unsafe { libc::kill(pid as libc::pid_t, 0) } == 0
            || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM);
        if alive { ProcProbe::Running } else { ProcProbe::Gone }
    }
}

/// 把重启前留下的 jobs/<id>.json 认回内存表（只在本次进程还没见过它时加进去）。
/// 顺带清掉 14 天前且进程已经不在的旧任务（meta + 日志）。
fn load_jobs(db: &Db) {
    let Ok(jdir) = jobs_dir(db) else {
        return;
    };
    let Ok(rd) = fs::read_dir(&jdir) else {
        return;
    };
    let now = now_ms();
    let mut map = match jobs().lock() {
        Ok(m) => m,
        Err(_) => return,
    };
    for ent in rd.flatten() {
        let path = ent.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Some(meta) = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<JobMeta>(&s).ok())
        else {
            continue;
        };
        if map.contains_key(&meta.id) {
            continue;
        }
        let stale = meta.start_ms < now - JOB_KEEP_MS;
        if stale && !matches!(probe_process(meta.pid, meta.pid_created), ProcProbe::Running) {
            // 14 天前且进程已经不在：meta 和日志一起清掉。
            let _ = fs::remove_file(&path);
            let _ = fs::remove_file(&meta.log_path);
            continue;
        }
        map.insert(
            meta.id.clone(),
            Arc::new(Job {
                id: meta.id,
                cmd: meta.cmd,
                cwd: meta.cwd,
                pid: meta.pid,
                log_path: PathBuf::from(meta.log_path),
                child: None,
                exit: Arc::new(Mutex::new(None)),
                killed: Arc::new(Mutex::new(meta.killed)),
                start_ms: meta.start_ms,
                pid_created: meta.pid_created,
                meta_path: path,
                done: Arc::new(Mutex::new(false)),
            }),
        );
    }
}

/// 当前状态：running / exited / killed。内存里的有 Child 走 try_wait；
/// 重启后认回来的没有 Child，靠 probe_process 看系统里的进程。
fn job_state(job: &Job) -> (&'static str, Option<i32>) {
    if let Some(child_arc) = &job.child {
        if let Ok(mut child) = child_arc.lock() {
            if let Ok(Some(st)) = child.try_wait() {
                let c = st.code();
                if let Ok(mut e) = job.exit.lock() {
                    if e.is_none() {
                        *e = Some(c.unwrap_or(-1));
                    }
                }
            }
        }
    } else {
        let known_exit = job.exit.lock().map(|e| *e).unwrap_or(None);
        let is_done = job.done.lock().map(|d| *d).unwrap_or(false);
        if known_exit.is_none() && !is_done {
            match probe_process(job.pid, job.pid_created) {
                ProcProbe::Running => {}
                ProcProbe::Exited(code) => {
                    if let Ok(mut e) = job.exit.lock() {
                        if e.is_none() {
                            *e = Some(code.unwrap_or(-1));
                        }
                    }
                }
                ProcProbe::Gone => {
                    if let Ok(mut d) = job.done.lock() {
                        *d = true;
                    }
                }
            }
        }
    }
    let exit = job.exit.lock().map(|e| *e).unwrap_or(None);
    let killed = job.killed.lock().map(|k| *k).unwrap_or(false);
    let done = job.done.lock().map(|d| *d).unwrap_or(false);
    if killed {
        ("killed", exit)
    } else if exit.is_some() || done {
        ("exited", exit)
    } else {
        ("running", None)
    }
}

pub fn job(db: &Db, args: &Value) -> Result<FileOk, FileErr> {
    let op = arg_str(args, "op")
        .ok_or_else(|| bad("要传 op：start / status / log / kill", "后台任务的操作"))?;
    match op.as_str() {
        "start" => job_start(db, args),
        "status" => {
            load_jobs(db);
            job_status(args)
        }
        "log" => {
            load_jobs(db);
            job_log(args)
        }
        "kill" => {
            load_jobs(db);
            job_kill(args)
        }
        other => Err(bad(
            format!("op 只能是 start / status / log / kill，收到 {other}"),
            "用 op=start 启动，status 查状态，log 读日志，kill 停下",
        )),
    }
}

// ---------------------------------------------------------------- 干跑（v0.95，TOOLS §16.3）
//
// 审批前先算「将跑什么 / 会起什么进程」：只做与真正执行同一套校验（允许列表、cwd、op、jobId），
// 不执行命令、不起后台进程、不建 jobs/ 目录、不碰 meta 与日志。失败也返回 FileErr，
// 由 agent 统一收口成 §16.1 契约。

/// shell.run 的干跑：过同一套允许列表 / cwd / 超时校验，只列将跑的命令与超时，不执行。
pub fn dry_run(db: &Db, args: &Value) -> Result<FileOk, FileErr> {
    let cmd = arg_str(args, "cmd")
        .ok_or_else(|| bad("要传 cmd", "传要执行的命令，如 git status --short"))?;
    check_command(db, &cmd)?;
    let cwd = check_cwd(db, arg_str(args, "cwd"))?;
    let max_secs = (RUN_TIMEOUT_MS / 1000) as i64;
    let secs = arg_i64(args, "timeout").unwrap_or(max_secs).clamp(1, max_secs) as u64;
    let lines = vec![
        format!("运行：{}", trunc_chars_owned(&cmd, 120)),
        format!("目录：{}", cwd.display()),
        format!("限时 {} 秒，超时会连同子进程树一起结束", secs),
        "命令输出会原样进时间线；不可撤销，改不了的文件也会留下".to_string(),
    ];
    Ok(FileOk::ok(
        format!("将运行命令「{}」", trunc_chars_owned(&cmd, 40)),
        json!({ "dry": true, "cmd": cmd, "cwd": cwd.display().to_string(), "timeout_secs": secs, "lines": lines }),
    ))
}

/// shell.job 的干跑：start 过同一套校验后列命令/目录/日志去处；status/log/kill 只查内存表，
/// 不 load_jobs（它会清 14 天前的旧任务），不建目录、不起进程、不杀进程。
pub fn dry_job(db: &Db, args: &Value) -> Result<FileOk, FileErr> {
    let op = arg_str(args, "op")
        .ok_or_else(|| bad("要传 op：start / status / log / kill", "后台任务的操作"))?;
    match op.as_str() {
        "start" => {
            let cmd = arg_str(args, "cmd")
                .ok_or_else(|| bad("start 要传 cmd", "传要后台跑的命令，如 npm run build"))?;
            check_command(db, &cmd)?;
            let cwd = check_cwd(db, arg_str(args, "cwd"))?;
            let data = crate::files::data_dir(db).map_err(|e| FileErr {
                code: "no_data_dir",
                message: e,
                hint: "数据目录不可用",
                extra: None,
            })?;
            let jdir = data.join("jobs");
            let lines = vec![
                format!("后台运行：{}", trunc_chars_owned(&cmd, 120)),
                format!("目录：{}", cwd.display()),
                format!("输出两个流一起追加到 {}", jdir.join("<jobId>.log").display()),
                format!("不阻塞，马上返回 jobId；之后用 shell.job 的 status / log / kill 跟进（最多留 {} 天）", JOB_KEEP_MS / 86_400_000),
                "不可撤销：起了进程就记一次".to_string(),
            ];
            Ok(FileOk::ok(
                format!("将启动后台任务「{}」", trunc_chars_owned(&cmd, 40)),
                json!({ "dry": true, "op": "start", "cmd": cmd, "cwd": cwd.display().to_string(), "jobs_dir": jdir.display().to_string(), "lines": lines }),
            ))
        }
        "status" | "log" | "kill" => {
            let job = get_job(args)?;
            let (state, exit) = job_state(&job);
            let state_txt = match state {
                "running" => "还在跑".to_string(),
                "killed" => "已经被停下了".to_string(),
                _ => match exit {
                    Some(0) => "已跑完，退出码 0".to_string(),
                    Some(c) => format!("已退出，退出码 {c}"),
                    None => "已结束".to_string(),
                },
            };
            let mut lines = vec![
                format!("后台任务 {} · {} · {}", job.id, trunc_chars_owned(&job.cmd, 80), state_txt),
                format!("目录：{} · 进程 {}", job.cwd, job.pid),
            ];
            let summary = match op.as_str() {
                "status" => {
                    lines.push("只读：看它现在的状态，不会动进程".to_string());
                    format!("看后台任务 {} 的状态（现在{}）", job.id, state_txt)
                }
                "log" => {
                    let offset = arg_i64(args, "offset").unwrap_or(0).max(0) as u64;
                    let total = fs::metadata(&job.log_path).map(|m| m.len()).unwrap_or(0);
                    let from = offset.min(total);
                    let remain = total.saturating_sub(from);
                    lines.push(format!("按 offset={from} 往后读最多 {} KB，还有 {remain} 字节可读", MAX_LOG_CHUNK / 1024));
                    lines.push("只读：只是再读一遍日志里的字节，不写文件".to_string());
                    format!("读后台任务 {} 的日志（从第 {from} 字节起）", job.id)
                }
                _ => {
                    if state == "running" {
                        lines.push(format!("会结束进程树（含子进程，pid {}），之后 state=killed", job.pid));
                        lines.push("不可撤销：停下的进程不会自己回来".to_string());
                        format!("将停下后台任务 {}", job.id)
                    } else {
                        lines.push("它已经结束了，这一步什么都不会动".to_string());
                        format!("后台任务 {} 已经结束了，kill 不会再动它", job.id)
                    }
                }
            };
            Ok(FileOk::ok(
                summary,
                json!({ "dry": true, "op": op, "jobId": job.id, "state": state, "exit_code": exit, "cmd": job.cmd, "cwd": job.cwd, "pid": job.pid, "lines": lines }),
            ))
        }
        other => Err(bad(
            format!("op 只能是 start / status / log / kill，收到 {other}"),
            "用 op=start 启动，status 查状态，log 读日志，kill 停下",
        )),
    }
}

/// 按字符数截短（避免把多字节中文切坏）；超长才加省略号。
fn trunc_chars_owned(s: &str, max: usize) -> String {
    let c: Vec<char> = s.chars().collect();
    if c.len() <= max {
        s.to_string()
    } else {
        format!("{}…", c[..max].iter().collect::<String>())
    }
}

fn job_start(db: &Db, args: &Value) -> Result<FileOk, FileErr> {
    let cmd = arg_str(args, "cmd")
        .ok_or_else(|| bad("start 要传 cmd", "传要后台跑的命令，如 npm run build"))?;
    check_command(db, &cmd)?;
    let cwd = check_cwd(db, arg_str(args, "cwd"))?;
    let data = crate::files::data_dir(db).map_err(|e| FileErr {
        code: "no_data_dir",
        message: e,
        hint: "数据目录不可用",
        extra: None,
    })?;
    let jdir = data.join("jobs");
    fs::create_dir_all(&jdir).map_err(|e| FileErr {
        code: "io",
        message: format!("建任务日志目录失败：{e}"),
        hint: "检查数据目录权限",
        extra: None,
    })?;
    let seq = JOB_SEQ.fetch_add(1, Ordering::SeqCst);
    let id = format!("job-{}-{}", now_ms(), seq);
    let log_path = jdir.join(format!("{id}.log"));
    // 先把日志文件建出来：读线程是等子进程有输出才创建它的，若命令还没吐字（或
    // 缓冲着），紧接着读日志会报「找不到文件」。空日志也是合法的日志。
    let _ = OpenOptions::new().create(true).append(true).open(&log_path);
    let meta_path = meta_path_of(&jdir, &id);
    let mut child = base_command(&cmd)
        .current_dir(&cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| FileErr {
            code: "spawn_failed",
            message: format!("起不了后台进程：{e}"),
            hint: "确认命令存在、cwd 可访问",
            extra: None,
        })?;
    let pid = child.id();
    let pid_created = process_created(pid);
    let started_at = now_ms();
    let meta = JobMeta {
        id: id.clone(),
        cmd: cmd.clone(),
        cwd: cwd.display().to_string(),
        pid,
        log_path: log_path.display().to_string(),
        start_ms: started_at,
        pid_created,
        killed: false,
    };
    write_meta(&meta_path, &meta);
    // 先把管道取出来交给读线程，再包 child——ChildStdout 没有 try_clone，
    // 之后看状态/杀进程只用 child 本身，不再碰管道。
    let out_pipe = child.stdout.take();
    let err_pipe = child.stderr.take();
    let child = Arc::new(Mutex::new(child));
    let exit = Arc::new(Mutex::new(None));
    let killed = Arc::new(Mutex::new(false));
    // 两条输出线程都追加到同一个日志文件：stderr 也不丢。
    let spawn_reader = |mut r: Box<dyn Read + Send>, path: PathBuf| {
        std::thread::spawn(move || {
            let mut f = match OpenOptions::new().create(true).append(true).open(&path) {
                Ok(f) => f,
                Err(_) => return,
            };
            let mut chunk = [0u8; 8192];
            loop {
                match r.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        let _ = f.write_all(&chunk[..n]);
                        let _ = f.flush();
                    }
                    Err(_) => break,
                }
            }
        })
    };
    if let Some(out) = out_pipe {
        spawn_reader(Box::new(out), log_path.clone());
    }
    if let Some(err) = err_pipe {
        spawn_reader(Box::new(err), log_path.clone());
    }
    let j = Arc::new(Job {
        id: id.clone(),
        cmd: cmd.clone(),
        cwd: cwd.display().to_string(),
        pid,
        log_path,
        child: Some(child),
        exit,
        killed,
        start_ms: started_at,
        pid_created,
        meta_path,
        done: Arc::new(Mutex::new(false)),
    });
    jobs()
        .lock()
        .map_err(|e| bad(format!("锁失败：{e}"), "重试"))?
        .insert(id.clone(), j);
    Ok(FileOk {
        summary: format!("后台任务 {id} 已启动"),
        data: json!({
            "jobId": id,
            "state": "running",
            "cmd": cmd,
            "cwd": cwd.display().to_string(),
            "pid": pid,
            "irreversible": true
        }),
    })
}

fn get_job(args: &Value) -> Result<Arc<Job>, FileErr> {
    let jid = arg_str(args, "jobId")
        .or_else(|| arg_str(args, "job_id"))
        .ok_or_else(|| bad("要传 jobId", "用 start 返回的 jobId"))?;
    let map = jobs().lock().map_err(|e| bad(format!("锁失败：{e}"), "重试"))?;
    map.get(&jid).cloned().ok_or_else(|| FileErr {
        code: "not_found",
        message: format!("没有这个后台任务：{jid}"),
        hint: "jobId 在 jobs/ 里保留 14 天；过期了就用 start 重新起",
        extra: None,
    })
}

fn job_status(args: &Value) -> Result<FileOk, FileErr> {
    let job = get_job(args)?;
    let (state, exit) = job_state(&job);
    let summary = match state {
        "running" => format!("后台任务 {} 还在跑", job.id),
        "killed" => format!("后台任务 {} 被停下了", job.id),
        _ => match exit {
            Some(0) => format!("后台任务 {} 跑完了，退出码 0", job.id),
            Some(c) => format!("后台任务 {} 退出了，退出码 {c}", job.id),
            None => format!("后台任务 {} 结束了", job.id),
        },
    };
    Ok(FileOk {
        summary: summary.clone(),
        data: json!({
            "jobId": job.id,
            "state": state,
            "code": exit,
            "cmd": job.cmd,
            "cwd": job.cwd,
            "pid": job.pid,
            "started_at": job.start_ms,
            "log_path": job.log_path.display().to_string(),
            "restarted": job.child.is_none(),
            "summary": summary
        }),
    })
}

fn job_log(args: &Value) -> Result<FileOk, FileErr> {
    let job = get_job(args)?;
    let offset = arg_i64(args, "offset").unwrap_or(0).max(0) as u64;
    let mut f = fs::File::open(&job.log_path).map_err(|e| FileErr {
        code: "io",
        message: format!("读不到任务日志：{e}"),
        hint: "任务可能刚起，还没有输出；稍后再读",
        extra: None,
    })?;
    let total = f.metadata().map(|m| m.len()).unwrap_or(0);
    if offset >= total {
        let (state, exit) = job_state(&job);
        return Ok(FileOk {
            summary: format!("后台任务 {} 没有新日志（offset={offset}）", job.id),
            data: json!({
                "jobId": job.id,
                "state": state,
                "code": exit,
                "offset": offset,
                "next_offset": offset,
                "total": total,
                "log": "",
                "truncated": false,
                "summary": format!("后台任务 {} 没有新日志", job.id)
            }),
        });
    }
    f.seek(SeekFrom::Start(offset)).map_err(|e| FileErr {
        code: "io",
        message: format!("定位日志失败：{e}"),
        hint: "重试",
        extra: None,
    })?;
    let mut buf = vec![0u8; MAX_LOG_CHUNK];
    let n = f.read(&mut buf).map_err(|e| FileErr {
        code: "io",
        message: format!("读日志失败：{e}"),
        hint: "重试",
        extra: None,
    })?;
    buf.truncate(n);
    let next = offset + n as u64;
    let truncated = next < total;
    let log = decode_output(&buf);
    let (state, exit) = job_state(&job);
    Ok(FileOk {
        summary: format!("后台任务 {} 的日志（{n} 字节，offset {offset} → {next}）", job.id),
        data: json!({
            "jobId": job.id,
            "state": state,
            "code": exit,
            "offset": offset,
            "next_offset": next,
            "total": total,
            "log": log,
            "truncated": truncated,
            "summary": format!("后台任务 {} 的日志", job.id)
        }),
    })
}

fn job_kill(args: &Value) -> Result<FileOk, FileErr> {
    let job = get_job(args)?;
    let (state, exit) = job_state(&job);
    if state != "running" {
        return Ok(FileOk {
            summary: format!("后台任务 {} 已经结束了", job.id),
            data: json!({ "jobId": job.id, "state": state, "code": exit }),
        });
    }
    if let Ok(mut k) = job.killed.lock() {
        *k = true;
    }
    kill_tree(job.pid);
    if let Some(child_arc) = &job.child {
        if let Ok(mut child) = child_arc.lock() {
            let _ = child.kill();
            let st = child.wait().ok();
            if let Ok(mut e) = job.exit.lock() {
                if e.is_none() {
                    *e = Some(st.and_then(|s| s.code()).unwrap_or(-1));
                }
            }
        }
    } else if let Ok(mut d) = job.done.lock() {
        *d = true;
    }
    // 把 killed 写回 meta，重启后读回来也知道这是被停下的。
    if let Ok(mut meta) = fs::read_to_string(&job.meta_path)
        .map_err(|e| e.to_string())
        .and_then(|s| serde_json::from_str::<JobMeta>(&s).map_err(|e| e.to_string()))
    {
        meta.killed = true;
        write_meta(&job.meta_path, &meta);
    }
    let exit = job.exit.lock().map(|e| *e).unwrap_or(None);
    Ok(FileOk {
        summary: format!("后台任务 {} 已停下（进程树已结束）", job.id),
        data: json!({ "jobId": job.id, "state": "killed", "code": exit }),
    })
}

/// 启动时调一次：把重启前留在 jobs/ 里的后台任务认回内存表。
pub fn restore(db: &Db) {
    load_jobs(db);
}

/// 把当前内存表里的任务数报出来（真机/单测用）。
#[allow(dead_code)]
pub fn job_count() -> usize {
    jobs().lock().map(|m| m.len()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn tmp(name: &str) -> (Db, PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("helm_shell_{name}_{}", now_ms()));
        let _ = fs::remove_dir_all(&dir);
        let db = db::open_at(&dir, true).unwrap();
        let work = dir.join("work");
        fs::create_dir_all(&work).unwrap();
        (db, dir, work)
    }

    #[test]
    fn run_allows_listed_and_blocks_others() {
        let (db, dir, work) = tmp("run_allow");
        let out = run(&db, &json!({ "cmd": "echo hello-shell" })).unwrap();
        assert!(out.data["stdout"].as_str().unwrap().contains("hello-shell"), "{}", out.data);
        assert_eq!(out.data["code"], json!(0));
        assert_eq!(out.data["timed_out"], json!(false));
        assert_eq!(out.data["truncated"], json!(false));
        // cwd 在授权根里：授权目录内可用
        let out = run(&db, &json!({ "cmd": "echo hi", "cwd": work.display().to_string() })).unwrap();
        assert!(out.data["cwd"].as_str().unwrap().ends_with("work"));
        // cwd 越界拒绝（Windows 用 C:/Windows；Unix 上绝对路径直接当系统目录）
        #[cfg(windows)]
        let outside = "C:/Windows";
        #[cfg(not(windows))]
        let outside = "/etc";
        let err = run(&db, &json!({ "cmd": "echo hi", "cwd": outside })).unwrap_err();
        assert_eq!(err.code, "not_allowed", "{}", err.message);
        // 不在允许列表
        let err = run(&db, &json!({ "cmd": "certutil -hashfile foo" })).unwrap_err();
        assert_eq!(err.code, "not_allowed");
        // 危险命令（第二段旁路）
        let err = run(&db, &json!({ "cmd": "echo hi && format c:" })).unwrap_err();
        assert_eq!(err.code, "forbidden");
        // 重定向
        let err = run(&db, &json!({ "cmd": "echo hi > x.txt" })).unwrap_err();
        assert_eq!(err.code, "forbidden");
        // 删除类走 file.trash
        let err = run(&db, &json!({ "cmd": "del x.txt" })).unwrap_err();
        assert_eq!(err.code, "forbidden");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn split_and_forbidden_helpers() {
        assert_eq!(split_segments("git status && git diff").len(), 2);
        assert_eq!(split_segments("echo \"a && b\"").len(), 1);
        assert!(forbidden_reason("del /s /q C:\\").is_some());
        assert!(forbidden_reason("powershell -Command ok").is_some());
        assert!(forbidden_reason("git status").is_none());
        assert!(forbidden_entry("git log").is_none());
        assert!(forbidden_entry("format c:").is_some());
    }

    #[test]
    fn allowlist_management_refuses_dangerous_entries() {
        let (db, dir, _) = tmp("allow_mgmt");
        let list = add_allow(&db, "certutil -hashfile").unwrap();
        assert!(list.iter().any(|a| !a.builtin && a.expr == "certutil -hashfile"));
        // 默认项重复与非法项
        assert!(add_allow(&db, "git status").is_err());
        assert!(add_allow(&db, "format").is_err());
        let list = remove_allow(&db, "certutil -hashfile").unwrap();
        assert!(!list.iter().any(|a| a.expr == "certutil -hashfile"));
        assert!(remove_allow(&db, "git status").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(windows)]
    fn run_times_out_and_marks_timed_out() {
        let (db, dir, _) = tmp("timeout");
        // v0.78：超时不再是一个「成功的 Ok」，而是 TIMEOUT 失败契约：可重试性由工具声明（shell 不可重试）、
        // partial 带上已经抓到的输出。
        let err = run(&db, &json!({ "cmd": "ping -n 6 127.0.0.1", "timeout": 1 })).unwrap_err();
        assert_eq!(err.code, "TIMEOUT");
        assert!(err.message.contains("超时"), "{}", err.message);
        let extra = err.extra.unwrap();
        assert_eq!(extra["retryable"], json!(false));
        assert_eq!(extra["cause"], json!("timeout"));
        assert_eq!(extra["partial"]["timed_out"], json!(true));
        assert!(extra["partial"]["cmd"].as_str().unwrap().contains("ping"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(windows)]
    fn job_start_status_log_kill() {
        let (db, dir, _) = tmp("jobs");
        let started = job(&db, &json!({ "op": "start", "cmd": "ping -n 2 127.0.0.1" })).unwrap();
        let jid = started.data["jobId"].as_str().unwrap().to_string();
        assert_eq!(started.data["state"], json!("running"));
        // 等它自己退出
        let mut done = None;
        for _ in 0..80 {
            let st = job(&db, &json!({ "op": "status", "jobId": jid })).unwrap();
            if st.data["state"] != "running" {
                done = Some(st);
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let done = done.expect("ping -n 2 应该在几秒内退出");
        assert_eq!(done.data["state"], json!("exited"), "{}", done.summary);
        let first = job(&db, &json!({ "op": "log", "jobId": jid })).unwrap();
        let off = first.data["next_offset"].as_u64().unwrap();
        assert!(off > 0, "日志应该有内容：{}", first.data);
        let again = job(&db, &json!({ "op": "log", "jobId": jid, "offset": off })).unwrap();
        assert_eq!(again.data["log"], json!(""));
        // 长任务：kill 停掉
        let long = job(&db, &json!({ "op": "start", "cmd": "ping -n 30 127.0.0.1" })).unwrap();
        let lid = long.data["jobId"].as_str().unwrap().to_string();
        let k = job(&db, &json!({ "op": "kill", "jobId": lid })).unwrap();
        assert_eq!(k.data["state"], json!("killed"));
        let st = job(&db, &json!({ "op": "status", "jobId": lid })).unwrap();
        assert_ne!(st.data["state"], json!("running"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(windows)]
    fn jobs_survive_a_restart_and_can_still_be_killed() {
        let (db, dir, _) = tmp("job_restart");
        // 起一个长任务，记下 meta 文件落在 jobs/ 里。
        let started = job(&db, &json!({ "op": "start", "cmd": "ping -n 30 127.0.0.1" })).unwrap();
        let jid = started.data["jobId"].as_str().unwrap().to_string();
        let meta = dir.join("jobs").join(format!("{jid}.json"));
        assert!(meta.exists(), "start 应该把 meta 写到 {}", meta.display());
        let saved: JobMeta = serde_json::from_str(&fs::read_to_string(&meta).unwrap()).unwrap();
        assert_eq!(saved.pid, started.data["pid"].as_u64().unwrap() as u32);
        assert!(saved.pid_created.is_some(), "Windows 上应该拿到进程创建时间");

        // 模拟进程重启：内存表里把这个任务忘掉，但磁盘不动。
        jobs().lock().unwrap().remove(&jid);
        assert!(!jobs().lock().unwrap().contains_key(&jid));

        // 重启后 status 能把它认回来，并看到它还在跑。
        let st = job(&db, &json!({ "op": "status", "jobId": jid })).unwrap();
        assert_eq!(st.data["state"], json!("running"), "{}", st.data);
        assert_eq!(st.data["restarted"], json!(true), "重启后认回来的任务应标 restarted：{}", st.data);

        // log 也能读（进程还活着，日志文件在磁盘上）。
        let lg = job(&db, &json!({ "op": "log", "jobId": jid })).unwrap();
        assert_eq!(lg.data["state"], json!("running"));
        assert_eq!(lg.data["jobId"], json!(jid));

        // 重启后照样能 kill 掉真实进程。
        let k = job(&db, &json!({ "op": "kill", "jobId": jid })).unwrap();
        assert_eq!(k.data["state"], json!("killed"), "{}", k.data);
        let saved_after: JobMeta =
            serde_json::from_str(&fs::read_to_string(&meta).unwrap()).unwrap();
        assert!(saved_after.killed, "kill 后应把 killed 写回 meta");
        // 再忘一次，重启后读回来仍知道这是被停下的任务。
        jobs().lock().unwrap().remove(&jid);
        let st2 = job(&db, &json!({ "op": "status", "jobId": jid })).unwrap();
        assert_eq!(st2.data["state"], json!("killed"), "{}", st2.data);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[cfg(windows)]
    fn a_job_that_exited_while_helm_was_down_reads_as_exited() {
        let (db, dir, _) = tmp("job_gone");
        let started = job(&db, &json!({ "op": "start", "cmd": "ping -n 1 127.0.0.1" })).unwrap();
        let jid = started.data["jobId"].as_str().unwrap().to_string();
        // 等它自己退出，再从内存表里忘掉（模拟重启）。
        for _ in 0..80 {
            if jobs()
                .lock()
                .unwrap()
                .get(&jid)
                .map(|j| job_state(j).0 != "running")
                .unwrap_or(true)
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        jobs().lock().unwrap().remove(&jid);
        let st = job(&db, &json!({ "op": "status", "jobId": jid })).unwrap();
        assert_ne!(st.data["state"], json!("running"), "退出过的进程不该显示还在跑：{}", st.data);
        assert_eq!(st.data["jobId"], json!(jid));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_jobs_are_cleaned_up_after_fourteen_days() {
        let (db, dir, _) = tmp("job_stale");
        let jdir = dir.join("jobs");
        fs::create_dir_all(&jdir).unwrap();
        let old = JobMeta {
            id: "job-old".into(),
            cmd: "echo hi".into(),
            cwd: dir.display().to_string(),
            pid: 999999,
            log_path: jdir.join("job-old.log").display().to_string(),
            start_ms: now_ms() - JOB_KEEP_MS - 1000,
            pid_created: None,
            killed: false,
        };
        let mp = meta_path_of(&jdir, "job-old");
        write_meta(&mp, &old);
        fs::write(jdir.join("job-old.log"), "hi").unwrap();
        load_jobs(&db);
        assert!(!mp.exists(), "14 天前且进程不在的 meta 应被清掉");
        assert!(!jdir.join("job-old.log").exists());
        assert!(!jobs().lock().unwrap().contains_key("job-old"));
        let _ = fs::remove_dir_all(&dir);
    }
}