//! Minimal OpenAI-compatible SSE mock server for end-to-end device testing.
//! Run with: cargo run --example mock_openai_server -p rt-network -- 18080

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

fn main() {
    let port: u16 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(18080);
    let listener = TcpListener::bind(("0.0.0.0", port)).expect("bind failed");
    println!("mock server listening on 0.0.0.0:{port}");
    for stream in listener.incoming().flatten() {
        thread::spawn(move || {
            let _ = handle(stream);
        });
    }
}

fn handle(mut stream: TcpStream) -> std::io::Result<()> {
    let mut buf = vec![0u8; 65536];
    let n = stream.read(&mut buf)?;
    if n == 0 {
        return Ok(());
    }
    let req = String::from_utf8_lossy(&buf[..n]).to_string();
    let first_line = req.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    if method == "GET" && path.ends_with("/models") {
        let body = r#"{"object":"list","data":[{"id":"mock-model","object":"model"}]}"#;
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        )?;
        return Ok(());
    }

    if method == "POST" {
        let body_start = req.find("\r\n\r\n").map(|i| i + 4).unwrap_or(req.len());
        let body_str = &req[body_start..];
        let last_user = extract_last_user(body_str);
        let is_stream = body_str.contains("\"stream\":true");
        if !is_stream {
            let text = format!("【Mock 回复】你好，Alder。我收到了你的消息：{last_user}。");
            let escaped = text.replace('"', "\\\"").replace('\n', "\\n");
            let body = format!(
                r#"{{"id":"chatcmpl-mock","object":"chat.completion","choices":[{{"index":0,"message":{{"role":"assistant","content":"{escaped}"}},"finish_reason":"stop"}}],"usage":{{"prompt_tokens":10,"completion_tokens":20}}}}"#
            );
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )?;
            return Ok(());
        }
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n"
        )?;
        let preview: String = last_user.chars().take(30).collect();
        let parts = [
            "【Mock 回复】你好，".to_string(),
            "Alder。".to_string(),
            "我收到了你的消息：".to_string(),
            format!("“{preview}”。"),
            "\n\n".to_string(),
            "**加粗文本** 和 *斜体文本* 以及 `行内代码`。".to_string(),
            "\n\n```python\nprint('hello from mock stream')\n```\n".to_string(),
            "这是一段用于验证流式渲染、停止生成和消息持久化的长回复。".repeat(4),
        ];
        for part in &parts {
            let escaped = json_escape(part);
            let chunk = format!(
                r#"{{"id":"chatcmpl-mock","object":"chat.completion.chunk","choices":[{{"index":0,"delta":{{"content":"{escaped}"}},"finish_reason":null}}]}}"#
            );
            if write!(stream, "data: {chunk}\n\n").is_err() {
                return Ok(());
            }
            let _ = stream.flush();
            thread::sleep(Duration::from_millis(60));
        }
        let end = r#"{"id":"chatcmpl-mock","object":"chat.completion.chunk","choices":[{"index":0,"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":40}}"#;
        let _ = write!(stream, "data: {end}\n\ndata: [DONE]\n\n");
        let _ = stream.flush();
        return Ok(());
    }

    let body = r#"{"error":{"message":"not found"}}"#;
    write!(
        stream,
        "HTTP/1.1 404 Not Found\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    )?;
    Ok(())
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Naively grabs the content of the last message with "role":"user".
fn extract_last_user(body: &str) -> String {
    let needle = "\"role\":\"user\"";
    let mut result = String::new();
    let mut search_from = 0usize;
    while let Some(pos) = body[search_from..].find(needle) {
        let abs = search_from + pos;
        if let Some(cpos) = body[abs..].find("\"content\":\"") {
            let start = abs + cpos + "\"content\":\"".len();
            let rest = &body[start..];
            let mut end = 0usize;
            let mut escaped = false;
            for (i, ch) in rest.char_indices() {
                if escaped {
                    escaped = false;
                    continue;
                }
                if ch == '\\' {
                    escaped = true;
                    continue;
                }
                if ch == '"' {
                    end = i;
                    break;
                }
            }
            result = rest[..end].replace("\\n", "\n").replace("\\\"", "\"");
        }
        search_from = abs + needle.len();
    }
    result
}
