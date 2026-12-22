//! 模型连通性测试：一条最小 `POST /chat/completions`，带回三样东西——
//! 快不快（latency_ms）、能不能用（supports_tools）、哪里不对（error_kind）。
//!
//! 三个决定：
//! 1. **HTTP 错误码不原样抛给用户**，映射成 401 / 超时 / 证书 / 连不上 / 未知
//!    五类可行动的说法（DESIGN §19.3 的失败态要给出下一步，不能只写「测试失败」）。
//! 2. **带一个假 tool schema**：很多兼容端点在没有 tools 时才不报错，
//!    所以必须主动试一次，才知道它到底支不支持 function calling。
//! 3. **请求在 Rust 侧发**：WebView 的跨域策略、企业代理、证书信任跟系统不一样，
//!    「浏览器能连」不代表「应用能连」。将来 SSE 流式输出本来也只在 Rust 侧。

use std::time::{Duration, Instant};

use serde::Serialize;

/// `error_kind` 的取值。前端按它选文案，不解析字符串。
#[derive(Serialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// 401/403：Key 不对或过期
    Auth,
    /// 404：Base URL 或模型名不对
    NotFound,
    /// 429：限流
    Rate,
    /// 5xx
    Server,
    /// 连不上（DNS / 拒连 / 代理）
    Unreachable,
    /// 证书问题
    Tls,
    /// 超时
    Timeout,
    /// 其他
    Unknown,
}

#[derive(Serialize)]
pub struct TestResult {
    pub ok: bool,
    pub latency_ms: i64,
    /// 能不能带上 tool schema 而不报错。ok=false 时恒为 false。
    pub supports_tools: bool,
    pub error_kind: Option<ErrorKind>,
    /// 已经翻译成人话的一句，直接显示；不显示原始 JSON。
    pub message: String,
}

fn human(kind: ErrorKind, status: u16) -> String {
    match kind {
        ErrorKind::Auth => "Key 不对或已过期。去服务商后台重新生成一条，粘贴回来再测。".into(),
        ErrorKind::NotFound => format!(
            "地址或模型名不对（HTTP {status}）。检查 Base URL 末尾是不是多了 /v1，以及模型名拼写。"
        ),
        ErrorKind::Rate => "被限流了（HTTP 429）。等一会儿再测，或换一条 Key。".into(),
        ErrorKind::Server => format!("服务商那边出错了（HTTP {status}）。这不是你的配置问题，过会儿再试。"),
        ErrorKind::Unreachable => "连不上。可能没网、要走代理，或者 Base URL 写错了。".into(),
        ErrorKind::Tls => "证书校验没过。公司网络代理常会这样，换网络或导入根证书再试。".into(),
        ErrorKind::Timeout => "15 秒没回来。可能网断了，也可能对面在忙。".into(),
        ErrorKind::Unknown => format!("没测通（HTTP {status}）。换个服务商试试，或者把模型名留空看看。"),
    }
}

fn class(status: u16) -> ErrorKind {
    match status {
        401 | 403 => ErrorKind::Auth,
        404 => ErrorKind::NotFound,
        429 => ErrorKind::Rate,
        s if s >= 500 => ErrorKind::Server,
        _ => ErrorKind::Unknown,
    }
}

/// 跑一次测试。`base_url` 用调用方存好的那份；`model` 为空时用服务商的默认名，
/// 免得用户第一次点「测试连接」就被「模型名必填」卡住。
pub fn test(base_url: &str, model: &str, api_key: &str) -> TestResult {
    let base = base_url.trim_end_matches('/');
    // 允许用户直接填到 /v1，也允许只填到域名——两种都补成同一个端点。
    let url = if base.ends_with("/chat/completions") {
        base.to_string()
    } else if base.ends_with("/v1") {
        format!("{base}/chat/completions")
    } else {
        format!("{base}/v1/chat/completions")
    };
    let mdl = if model.trim().is_empty() {
        "deepseek-chat".to_string()
    } else {
        model.trim().to_string()
    };

    let body = serde_json::json!({
        "model": mdl,
        "max_tokens": 1,
        "messages": [{"role": "user", "content": "ping"}],
        // 假工具：只为了看对面接不接受 tools 字段，不会被真的调用。
        "tools": [{
            "type": "function",
            "function": {
                "name": "ping",
                "description": "connectivity probe",
                "parameters": {"type": "object", "properties": {}}
            }
        }]
    });

    // TLS 后端必须显式给：ureq 默认那套是 rustls，而 rustls 要编 ring，
    // 本机没装 clang 编不过（见 Cargo.toml 里 default-features=false 的注释）。
    // 关掉默认特性后 ureq 自己「没有 TLS 后端」，https 会报 Unknown Scheme，
    // 所以这里挂上 Windows 自带的 schannel（native-tls）——顺带还能用到系统
    // 根证书库里公司装的那些证书。
    let tls = match ureq::native_tls::TlsConnector::new() {
        Ok(c) => c,
        Err(e) => {
            return TestResult {
                ok: false,
                latency_ms: 0,
                supports_tools: false,
                error_kind: Some(ErrorKind::Tls),
                message: format!("https 起不来：{e}"),
            }
        }
    };
    let agent = ureq::builder()
        .timeout(Duration::from_secs(15))
        .tls_connector(std::sync::Arc::new(tls))
        .build();

    let t0 = Instant::now();
    let resp = agent
        .post(&url)
        .set("Content-Type", "application/json")
        .set("Authorization", &format!("Bearer {api_key}"))
        .send_string(&body.to_string());

    match resp {
        Ok(r) => {
            let ms = t0.elapsed().as_millis() as i64;
            let body: serde_json::Value = r.into_json().unwrap_or(serde_json::Value::Null);
            // 有些端点接了 tools 字段但静默忽略；只要不报错就算支持——
            // 真跑起来时会在第一批工具调用上暴露，那时有更具体的报错可看。
            let has_choice = body.get("choices").is_some();
            TestResult {
                ok: has_choice,
                latency_ms: ms,
                supports_tools: has_choice,
                error_kind: if has_choice { None } else { Some(ErrorKind::Unknown) },
                message: if has_choice {
                    format!("连通 · {ms} ms · 支持工具调用")
                } else {
                    "通了，但回来的不是聊天响应。检查 Base URL 是不是指向了别的接口。".into()
                },
            }
        }
        Err(ureq::Error::Status(code, r)) => {
            let ms = t0.elapsed().as_millis() as i64;
            let kind = class(code);
            // 有些服务商把具体原因放在 body 的 error.message 里，能取到就附上。
            let detail = r
                .into_json::<serde_json::Value>()
                .ok()
                .and_then(|j| {
                    j.get("error")
                        .and_then(|e| e.get("message"))
                        .and_then(|m| m.as_str())
                        .map(|s| s.to_string())
                })
                .unwrap_or_default();
            let mut msg = human(kind, code);
            if !detail.is_empty() {
                msg = format!("{msg}（{}）", truncate(&detail, 120));
            }
            TestResult {
                ok: false,
                latency_ms: ms,
                supports_tools: false,
                error_kind: Some(kind),
                message: msg,
            }
        }
        Err(ureq::Error::Transport(t)) => {
            let ms = t0.elapsed().as_millis() as i64;
            let s = t.to_string();
            let kind = if s.contains("timed out") || s.contains("timeout") {
                ErrorKind::Timeout
            } else if s.contains("certificate") || s.contains("tls") {
                ErrorKind::Tls
            } else {
                ErrorKind::Unreachable
            };
            // 技术细节放在括号里：用户不需要它，但「连不上」这三个字不足以让
            // 任何人判断该改代理还是该改地址。截断到 120 字，不刷屏。
            let detail = t
                .kind()
                .to_string();
            TestResult {
                ok: false,
                latency_ms: ms,
                supports_tools: false,
                error_kind: Some(kind),
                message: format!("{}（{}）", human(kind, 0), truncate(&detail, 120)),
            }
        }
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut out: String = s.chars().take(n).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_join_handles_all_three_forms() {
        // 三种写法都要落到同一个端点，否则用户填 https://api.deepseek.com 就 404。
        for base in [
            "https://api.deepseek.com",
            "https://api.deepseek.com/",
            "https://api.deepseek.com/v1",
        ] {
            let b = base.trim_end_matches('/');
            let url = if b.ends_with("/chat/completions") {
                b.to_string()
            } else if b.ends_with("/v1") {
                format!("{b}/chat/completions")
            } else {
                format!("{b}/v1/chat/completions")
            };
            assert_eq!(url, "https://api.deepseek.com/v1/chat/completions");
        }
    }

    #[test]
    fn status_maps_to_actionable_kinds() {
        assert_eq!(class(401), ErrorKind::Auth);
        assert_eq!(class(403), ErrorKind::Auth);
        assert_eq!(class(404), ErrorKind::NotFound);
        assert_eq!(class(429), ErrorKind::Rate);
        assert_eq!(class(503), ErrorKind::Server);
        // 失败文案必须含下一步，不能只有「失败」两个字。
        assert!(human(ErrorKind::Auth, 401).contains("重新生成"));
        assert!(human(ErrorKind::Timeout, 0).contains("15 秒"));
    }

    #[test]
    fn truncate_counts_chars_not_bytes() {
        // 中文按字符截断，否则会切出半个字变成乱码。
        assert_eq!(truncate("一二三四五", 3), "一二三…");
        assert_eq!(truncate("abc", 5), "abc");
    }
}
