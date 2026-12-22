//! 最小的 LLM 客户端：/chat/completions，带 tools，支持 SSE 流式（v0.86）。
//!
//! 三个决定：
//! 1. **界面不演打字机**（DESIGN §14.5：「不使用打字机效果；Agent 的输出是状态与结果」）。
//!    流式读进来只用来两件事：让慢模型「已经在回话」可见（收了几字），
//!    以及第一段到了以后不再被 15 秒的等待上限误杀——最后仍是一次性把整段回复交给时间线。
//!    服务商不认 stream 直接回整包 JSON（或没标 event-stream）也照常解析，旧的 mock 不用改。
//! 2. **错误映射成人话**，与 modeltest 同一套口径——用户不该在两个地方
//!    看到两种「连不上」。
//! 3. **请求在 Rust 侧发**：WebView 的跨域策略和企业代理跟系统不一样，
//!    流式也必须在能读响应体的地方。

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

/// 模型回一次。tool_calls 与 content 可能同时为空——那是服务商抽风，当失败处理。
pub struct Reply {
    pub content: String,
    /// 思维链。只进日志，不进时间线。
    pub reasoning: String,
    pub calls: Vec<Call>,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub finish: String,
}

pub struct Call {
    pub id: String,
    pub name: String,
    /// 原始参数字符串。解析失败时原样回给模型，让它自己改。
    pub args: String,
}

/// 流式进度（v0.86）：模型回到一半时的三个计数。只给界面看「它还活着、收到多少」，
/// 半句话不是结论——不进时间线、也不当回复用。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tick {
    pub content_chars: usize,
    pub reasoning_chars: usize,
    pub tool_chars: usize,
}

impl Tick {
    /// 收到过任何可见内容（正文 / 思考 / 工具参数）。为真时这趟等待不再是「一个字都没回」。
    pub fn visible(&self) -> bool {
        self.content_chars + self.reasoning_chars + self.tool_chars > 0
    }
}

fn url_of(base_url: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return String::new();
    }
    if base.ends_with("/chat/completions") {
        base.to_string()
    } else if base.ends_with("/v1") {
        format!("{base}/chat/completions")
    } else {
        format!("{base}/v1/chat/completions")
    }
}

fn http(timeout: Duration) -> Result<ureq::Agent, String> {
    // 与 modeltest 同一个理由：ureq 关掉默认特性后自己没有 TLS 后端，
    // 显式挂上 schannel；顺带用系统证书库。
    let tls = ureq::native_tls::TlsConnector::new()
        .map_err(|e| format!("https 起不来：{e}"))?;
    Ok(ureq::builder()
        .timeout(timeout)
        .tls_connector(Arc::new(tls))
        .build())
}

fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut out: String = s.chars().take(n).collect();
    out.push('…');
    out
}

fn body_of(model: &str, messages: &Value, tools: &Value, stream: bool) -> Value {
    let mdl = if model.trim().is_empty() { "deepseek-chat" } else { model.trim() };
    let mut body = json!({
        "model": mdl,
        "messages": messages,
        "temperature": 0.2,
        "max_tokens": 1200,
    });
    if let Some(arr) = tools.as_array() {
        if !arr.is_empty() {
            body["tools"] = tools.clone();
            body["tool_choice"] = json!("auto");
        }
    }
    if stream {
        body["stream"] = json!(true);
        // 要服务商在最后一个 chunk 里带上用量；不支持这一项的服务商多半直接忽略，
        // 真没有用量时由 estimate_usage 兜底（下面），预算不会一直是 0。
        body["stream_options"] = json!({ "include_usage": true });
    }
    body
}

/// 把 HTTP 状态码翻成人话（与旧 chat 完全同一套口径）。
fn status_error(code: u16, detail: &str) -> String {
    let hint = match code {
        401 | 403 => "Key 不对或过期了。设置 → 通用 → 重新跑一遍引导，或者直接改模型配置。",
        404 => "地址或模型名不对。检查 Base URL 末尾是不是多了 /v1。",
        429 => "被限流了。等十几秒再让它试。",
        s if s >= 500 => "服务商那边出错了，稍后再试。",
        _ => "请求没被接受。",
    };
    if detail.is_empty() {
        format!("{hint}（HTTP {code}）")
    } else {
        format!("{hint}（HTTP {code} · {}）", short(detail, 100))
    }
}

/// 把 ureq 的响应错误（含状态码体里的 error.message）翻成字符串。
fn resp_error(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, r) => {
            let detail = r
                .into_json::<Value>()
                .ok()
                .and_then(|j| {
                    j.get("error")
                        .and_then(|e| e.get("message"))
                        .and_then(|m| m.as_str())
                        .map(|s| s.to_string())
                })
                .unwrap_or_default();
            status_error(code, &detail)
        }
        ureq::Error::Transport(t) => format!("连不上模型：{}", short(&t.to_string(), 140)),
    }
}

/// 非流式整包 JSON → Reply（旧路径，也被「服务商忽略 stream」的兜底复用）。
fn parse_reply(v: &Value) -> Result<Reply, String> {
    let choice = v
        .get("choices")
        .and_then(|c| c.get(0))
        .ok_or_else(|| "模型没有返回 choices（Base URL 是不是指到了别的接口）".to_string())?;
    let msg = choice.get("message").cloned().unwrap_or(Value::Null);

    let content = msg.get("content").and_then(|c| c.as_str()).unwrap_or("").to_string();
    let reasoning = msg
        .get("reasoning_content")
        .or_else(|| msg.get("reasoning"))
        .and_then(|c| c.as_str())
        .unwrap_or("")
        .to_string();
    let mut calls = Vec::new();
    if let Some(arr) = msg.get("tool_calls").and_then(|c| c.as_array()) {
        for c in arr {
            let name = c
                .get("function")
                .and_then(|f| f.get("name"))
                .and_then(|n| n.as_str())
                .unwrap_or("")
                .to_string();
            if name.is_empty() {
                continue;
            }
            calls.push(Call {
                id: c.get("id").and_then(|i| i.as_str()).unwrap_or("").to_string(),
                name,
                args: c
                    .get("function")
                    .and_then(|f| f.get("arguments"))
                    .map(|a| match a {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    })
                    .unwrap_or_else(|| "{}".to_string()),
            });
        }
    }

    let usage = v.get("usage").cloned().unwrap_or(Value::Null);
    Ok(Reply {
        content,
        reasoning,
        calls,
        prompt_tokens: usage.get("prompt_tokens").and_then(|x| x.as_i64()).unwrap_or(0),
        completion_tokens: usage.get("completion_tokens").and_then(|x| x.as_i64()).unwrap_or(0),
        finish: choice
            .get("finish_reason")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
    })
}

/// 发一轮（非流式）。messages 是完整的对话数组（含之前的 assistant 与 tool 消息）。
/// 子代理的只读子循环走这条；主循环走 chat_stream。
pub fn chat(
    base_url: &str,
    model: &str,
    key: &str,
    messages: &Value,
    tools: &Value,
    timeout: Duration,
) -> Result<Reply, String> {
    let url = url_of(base_url);
    if url.is_empty() {
        return Err("还没接模型。去设置里填一个 Base URL。".into());
    }
    let body = body_of(model, messages, tools, false);

    let agent = http(timeout).map_err(|e| short(&e, 160))?;
    let resp = agent
        .post(&url)
        .set("Content-Type", "application/json")
        .set("Authorization", &format!("Bearer {key}"))
        .send_string(&body.to_string())
        .map_err(resp_error)?;
    let text = resp.into_string().map_err(|e| format!("读回复失败：{e}"))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("模型返回的不是 JSON：{e}"))?;
    parse_reply(&v)
}

/// 流式发一轮（v0.86）：POST 带 stream:true，按 SSE 逐行读。
///
/// - on_tick 在累计计数变化时被调用（界面据此刷新「已收到 N 字」）；这里不传半句话。
/// - cancel 为真时尽快收工（人点了中断 / 已超时收尾）：最多到下一行到达为止。
/// - 服务商回 application/json（忽略 stream）时读整包走 parse_reply。
/// - 流里出现 {"error": ...} 帧、或流空了 → Err，由调用方按失败处理。
pub fn chat_stream(
    base_url: &str,
    model: &str,
    key: &str,
    messages: &Value,
    tools: &Value,
    timeout: Duration,
    cancel: &AtomicBool,
    on_tick: &mut dyn FnMut(Tick),
) -> Result<Reply, String> {
    let url = url_of(base_url);
    if url.is_empty() {
        return Err("还没接模型。去设置里填一个 Base URL。".into());
    }
    let body = body_of(model, messages, tools, true);
    let agent = http(timeout).map_err(|e| short(&e, 160))?;
    let resp = agent
        .post(&url)
        .set("Content-Type", "application/json")
        .set("Accept", "text/event-stream, application/json")
        .set("Authorization", &format!("Bearer {key}"))
        .send_string(&body.to_string())
        .map_err(resp_error)?;

    let ctype = resp.header("content-type").unwrap_or("").to_ascii_lowercase();
    if ctype.contains("application/json") {
        let text = resp.into_string().map_err(|e| format!("读回复失败：{e}"))?;
        let v: Value = serde_json::from_str(&text).map_err(|e| format!("模型返回的不是 JSON：{e}"))?;
        return parse_reply(&v);
    }

    let mut br = BufReader::new(resp.into_reader());
    let mut content = String::new();
    let mut reasoning = String::new();
    let mut calls: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
    let mut finish = String::new();
    let mut prompt_tokens = 0i64;
    let mut completion_tokens = 0i64;
    let mut tick = Tick::default();
    let mut raw_json = String::new();
    let mut saw_frame = false;
    let mut line = String::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("已中断".into());
        }
        line.clear();
        let n = br.read_line(&mut line).map_err(|e| {
            let s = e.to_string();
            if s.contains("timed out") || s.contains("WouldBlock") || s.contains("超时") {
                format!("读模型流超时了：{}", short(&s, 100))
            } else {
                format!("模型流断了：{}", short(&s, 120))
            }
        })?;
        if n == 0 {
            break;
        }
        let l = line.trim_end_matches(['\r', '\n']);
        // 有的服务商标成 text/plain 或什么都不标、却直接把整包 JSON 吐回来：
        // 在收到第一个 SSE 帧之前，见到以 { 开头就当整包攒着。
        if !saw_frame && raw_json.is_empty() && l.trim_start().starts_with('{') {
            raw_json.push_str(l);
            raw_json.push('\n');
            continue;
        }
        if !raw_json.is_empty() {
            raw_json.push_str(l);
            raw_json.push('\n');
            continue;
        }
        if l.is_empty() || l.starts_with(':') || l.starts_with("event:") || l.starts_with("id:") || l.starts_with("retry:") {
            continue;
        }
        let Some(rest) = l.strip_prefix("data:") else {
            continue;
        };
        saw_frame = true;
        let d = rest.trim();
        if d.is_empty() {
            continue;
        }
        if d == "[DONE]" {
            break;
        }
        let v: Value = serde_json::from_str(d).map_err(|e| format!("模型流的不是 JSON：{e}"))?;
        if let Some(err) = v.get("error") {
            if !err.is_null() {
                let msg = err
                    .get("message")
                    .and_then(|m| m.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| err.to_string());
                return Err(format!("模型流里报错：{}", short(&msg, 120)));
            }
        }
        if let Some(u) = v.get("usage") {
            if u.is_object() {
                if let Some(x) = u.get("prompt_tokens").and_then(|x| x.as_i64()) {
                    prompt_tokens = x;
                }
                if let Some(x) = u.get("completion_tokens").and_then(|x| x.as_i64()) {
                    completion_tokens = x;
                }
            }
        }
        let Some(choice) = v.get("choices").and_then(|c| c.get(0)) else {
            continue;
        };
        if let Some(fr) = choice.get("finish_reason").and_then(|f| f.as_str()) {
            if !fr.is_empty() {
                finish = fr.to_string();
            }
        }
        let delta = choice.get("delta").cloned().unwrap_or(Value::Null);
        if let Some(s) = delta.get("content").and_then(|c| c.as_str()) {
            content.push_str(s);
        }
        if let Some(s) = delta
            .get("reasoning_content")
            .or_else(|| delta.get("reasoning"))
            .and_then(|c| c.as_str())
        {
            reasoning.push_str(s);
        }
        if let Some(arr) = delta.get("tool_calls").and_then(|t| t.as_array()) {
            for c in arr {
                let idx = c.get("index").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                let e = calls.entry(idx).or_insert_with(|| (String::new(), String::new(), String::new()));
                if let Some(id) = c.get("id").and_then(|x| x.as_str()) {
                    if !id.is_empty() {
                        e.0 = id.to_string();
                    }
                }
                if let Some(f) = c.get("function") {
                    if let Some(n) = f.get("name").and_then(|x| x.as_str()) {
                        if !n.is_empty() {
                            if e.1.is_empty() {
                                e.1 = n.to_string();
                            } else if e.1 != n {
                                // 名字也可能被拆成两段；整段重发的不重复接。
                                e.1.push_str(n);
                            }
                        }
                    }
                    match f.get("arguments") {
                        Some(Value::String(s)) => e.2.push_str(s),
                        Some(Value::Null) | None => {}
                        Some(other) => e.2.push_str(&other.to_string()),
                    }
                }
            }
        }
        let next = Tick {
            content_chars: content.chars().count(),
            reasoning_chars: reasoning.chars().count(),
            tool_chars: calls.values().map(|c| c.2.chars().count()).sum(),
        };
        if next != tick {
            tick = next;
            on_tick(tick);
        }
    }

    if !raw_json.is_empty() {
        let v: Value = serde_json::from_str(raw_json.trim()).map_err(|e| format!("模型返回的不是 JSON：{e}"))?;
        return parse_reply(&v);
    }
    if !saw_frame {
        return Err("模型流断了：一个字都没回".into());
    }
    let mut out_calls = Vec::new();
    for (_, (id, name, args)) in calls {
        if name.is_empty() {
            continue;
        }
        out_calls.push(Call {
            id,
            name,
            args: if args.trim().is_empty() { "{}".to_string() } else { args },
        });
    }
    let final_tick = Tick {
        content_chars: content.chars().count(),
        reasoning_chars: reasoning.chars().count(),
        tool_chars: out_calls.iter().map(|c| c.args.chars().count()).sum(),
    };
    if final_tick != tick {
        on_tick(final_tick);
    }
    let empty = content.trim().is_empty() && reasoning.trim().is_empty() && out_calls.is_empty();
    if empty {
        return Err(if finish.is_empty() {
            "模型流断了：没收到任何内容".into()
        } else {
            format!("模型流断了：回了空内容（finish_reason={finish}）")
        });
    }
    if prompt_tokens == 0 && completion_tokens == 0 {
        let (p, c) = estimate_usage(messages, &content, &reasoning, &out_calls);
        prompt_tokens = p;
        completion_tokens = c;
    }
    Ok(Reply {
        content,
        reasoning,
        calls: out_calls,
        prompt_tokens,
        completion_tokens,
        finish,
    })
}

/// 流里没带 usage 时的粗估（v0.86）：按字符数 ÷ 3 折算，只保证预算记账不归零。
/// 有 usage 的服务商永远用真数；这把尺子不求准。
fn estimate_usage(messages: &Value, content: &str, reasoning: &str, calls: &[Call]) -> (i64, i64) {
    let n = |s: &str| ((s.chars().count() as i64) + 2) / 3;
    let p = n(&messages.to_string()).max(1);
    let args: usize = calls.iter().map(|c| c.args.chars().count()).sum();
    let c = (n(content) + n(reasoning) + n(&" ".repeat(args))).max(1);
    (p, c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    #[test]
    fn url_forms_are_equivalent() {
        for base in ["http://x:4000", "http://x:4000/", "http://x:4000/v1"] {
            assert_eq!(url_of(base), "http://x:4000/v1/chat/completions");
        }
        assert_eq!(url_of(""), "");
    }

    #[test]
    fn short_cuts_by_chars_not_bytes() {
        assert_eq!(short("一二三四五", 3), "一二三…");
        assert_eq!(short("abc", 9), "abc");
    }

    /// 起一个只回一次的假服务端：写完整段原始 HTTP 响应（按块带小停顿），返回 base url 与收到的请求体。
    fn one_shot(content_type: &str, pieces: Vec<String>, gap_ms: u64) -> (String, std::thread::JoinHandle<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let ct = content_type.to_string();
        let h = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut buf = Vec::new();
            let mut tmp = [0u8; 4096];
            // 读到请求头 + Content-Length 指定的 body。
            let mut head_end = None;
            let mut need = usize::MAX;
            loop {
                let n = std::io::Read::read(&mut s, &mut tmp).unwrap();
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
                if head_end.is_none() {
                    if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        head_end = Some(p + 4);
                        let head = String::from_utf8_lossy(&buf[..p]).to_ascii_lowercase();
                        let len = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0)))
                            .unwrap_or(0);
                        need = p + 4 + len;
                    }
                }
                if let Some(he) = head_end {
                    if buf.len() >= need && need != usize::MAX {
                        let body = String::from_utf8_lossy(&buf[he..need]).to_string();
                        let head = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nConnection: close\r\n\r\n"
                        );
                        s.write_all(head.as_bytes()).unwrap();
                        for p in pieces.clone() {
                            s.write_all(p.as_bytes()).unwrap();
                            s.flush().unwrap();
                            std::thread::sleep(Duration::from_millis(gap_ms));
                        }
                        drop(s);
                        return body;
                    }
                }
            }
            String::new()
        });
        (format!("http://127.0.0.1:{port}"), h)
    }

    fn sse(v: Value) -> String {
        format!("data: {}\n\n", v)
    }

    #[test]
    fn stream_accumulates_content_reasoning_usage_and_marks_ticks() {
        let pieces = vec![
            sse(json!({"choices":[{"index":0,"delta":{"role":"assistant","reasoning_content":"先想"},"finish_reason":null}]})),
            sse(json!({"choices":[{"index":0,"delta":{"reasoning_content":"一下"},"finish_reason":null}]})),
            sse(json!({"choices":[{"index":0,"delta":{"content":"你"},"finish_reason":null}]})),
            sse(json!({"choices":[{"index":0,"delta":{"content":"好"},"finish_reason":null}]})),
            sse(json!({"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]})),
            sse(json!({"choices":[],"usage":{"prompt_tokens":12,"completion_tokens":7}})),
            "data: [DONE]\n\n".to_string(),
        ];
        let (base, h) = one_shot("text/event-stream; charset=utf-8", pieces, 2);
        let mut ticks = Vec::new();
        let cancel = AtomicBool::new(false);
        let r = chat_stream(&base, "m", "k", &json!([{"role":"user","content":"hi"}]), &json!([]), Duration::from_secs(5), &cancel, &mut |t| ticks.push(t)).unwrap();
        assert_eq!(r.content, "你好");
        assert_eq!(r.reasoning, "先想一下");
        assert!(r.calls.is_empty());
        assert_eq!(r.finish, "stop");
        assert_eq!((r.prompt_tokens, r.completion_tokens), (12, 7));
        assert!(ticks.len() >= 4, "每个变化的帧都应报一次进度：{ticks:?}");
        assert_eq!(ticks.last().unwrap().content_chars, 2);
        assert_eq!(ticks.last().unwrap().reasoning_chars, 4);
        assert!(ticks[0].visible());
        let sent = h.join().unwrap();
        let v: Value = serde_json::from_str(&sent).unwrap();
        assert_eq!(v["stream"], true);
        assert_eq!(v["stream_options"]["include_usage"], true);
        assert_eq!(v["model"], "m");
    }

    #[test]
    fn stream_merges_tool_call_fragments_by_index_and_reports_tool_chars() {
        let pieces = vec![
            sse(json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"c1","type":"function","function":{"name":"todo.create","arguments":"{\"tit"}}]},"finish_reason":null}]})),
            sse(json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"le\":\"买奶\"}"}}]},"finish_reason":null}]})),
            sse(json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"name":"todo.create"}}]},"finish_reason":"tool_calls"}]})),
            "data: [DONE]\n\n".to_string(),
        ];
        let (base, _h) = one_shot("text/event-stream", pieces, 1);
        let mut last = Tick::default();
        let r = chat_stream(&base, "m", "k", &json!([]), &json!([]), Duration::from_secs(5), &AtomicBool::new(false), &mut |t| last = t).unwrap();
        assert_eq!(r.calls.len(), 1);
        assert_eq!(r.calls[0].id, "c1");
        assert_eq!(r.calls[0].name, "todo.create");
        assert_eq!(r.calls[0].args, "{\"title\":\"买奶\"}");
        assert_eq!(r.finish, "tool_calls");
        assert!(last.tool_chars > 0);
        assert!(last.visible());
        assert!(r.prompt_tokens > 0 && r.completion_tokens > 0, "流里没有 usage 时用估算兜底：{}", r.completion_tokens);
    }

    #[test]
    fn json_response_is_accepted_even_when_stream_was_requested() {
        let whole = json!({"choices":[{"message":{"content":"整包回来","tool_calls":[]},"finish_reason":"stop"}],"usage":{"prompt_tokens":3,"completion_tokens":4}}).to_string();
        let (base, h) = one_shot("application/json", vec![whole.clone()], 0);
        let r = chat_stream(&base, "m", "k", &json!([]), &json!([]), Duration::from_secs(5), &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert_eq!(r.content, "整包回来");
        assert_eq!(r.completion_tokens, 4);
        let sent: Value = serde_json::from_str(&h.join().unwrap()).unwrap();
        assert_eq!(sent["stream"], true);
        // 未标 content-type（text/plain）但整包 JSON：按 { 开头兜底。
        let (base2, _h) = one_shot("text/plain", vec![whole], 0);
        let r2 = chat_stream(&base2, "m", "k", &json!([]), &json!([]), Duration::from_secs(5), &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert_eq!(r2.content, "整包回来");
    }

    #[test]
    fn stream_error_frame_empty_stream_and_cancel_are_errors() {
        let (base, _h) = one_shot("text/event-stream", vec![sse(json!({"error":{"message":"overloaded"}}))], 1);
        let e = chat_stream(&base, "m", "k", &json!([]), &json!([]), Duration::from_secs(5), &AtomicBool::new(false), &mut |_| {}).err().unwrap();
        assert!(e.contains("模型流里报错") && e.contains("overloaded"), "{e}");
        let (base2, _h2) = one_shot("text/event-stream", vec!["data: [DONE]\n\n".to_string()], 1);
        let e2 = chat_stream(&base2, "m", "k", &json!([]), &json!([]), Duration::from_secs(5), &AtomicBool::new(false), &mut |_| {}).err().unwrap();
        assert!(e2.contains("模型流断了"), "{e2}");
        let (base3, _h3) = one_shot("text/event-stream", vec![sse(json!({"choices":[{"delta":{"content":"a"},"finish_reason":"stop"}]})), "data: [DONE]\n\n".into()], 1);
        let e3 = chat_stream(&base3, "m", "k", &json!([]), &json!([]), Duration::from_secs(5), &AtomicBool::new(true), &mut |_| {}).err().unwrap();
        assert_eq!(e3, "已中断");
    }
}
