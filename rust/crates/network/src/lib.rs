//! LLM provider protocol: request building, SSE incremental parsing,
//! streaming cancellation and connection testing.

use futures_util::StreamExt;
use rt_core::{AppError, AppResult, ConnectionProfile};
use rt_prompt::PromptMessage;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Instant;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<PromptMessage>,
    pub temperature: f64,
    pub top_p: f64,
    pub max_tokens: i64,
    pub stop: Vec<String>,
    pub stream: bool,
    pub seed: Option<i64>,
}

impl ChatRequest {
    pub fn from_prompt_messages(
        model: &str,
        messages: &[PromptMessage],
        temperature: f64,
        top_p: f64,
        max_tokens: i64,
        stop: Vec<String>,
        stream: bool,
        seed: Option<i64>,
    ) -> Self {
        ChatRequest {
            model: model.to_string(),
            messages: messages.to_vec(),
            temperature,
            top_p,
            max_tokens,
            stop,
            stream,
            seed,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StreamChunk {
    /// Incremental text delta (may be empty for role-only chunks).
    pub delta: String,
    /// Reasoning/thinking delta when the provider sends one.
    pub reasoning: Option<String>,
    pub finish_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamOutcome {
    pub content: String,
    pub reasoning: String,
    pub finish_reason: String,
    pub cancelled: bool,
    pub prompt_tokens: Option<i64>,
    pub completion_tokens: Option<i64>,
}

pub use reqwest::Client as HttpClient;

fn join_url(base: &str, path: &str) -> String {
    let b = base.trim_end_matches('/');
    if b.ends_with(path.trim_start_matches('/')) {
        b.to_string()
    } else {
        format!("{b}/{}", path.trim_start_matches('/'))
    }
}

fn anthropic_api_root(base: &str) -> &str {
    let base = base.trim_end_matches('/');
    ["/v1/models", "/v1/messages", "/models", "/messages", "/v1"]
        .iter()
        .find_map(|suffix| base.strip_suffix(suffix))
        .unwrap_or(base)
}

fn openai_api_root(base: &str) -> &str {
    let base = base.trim_end_matches('/');
    ["/chat/completions", "/models"]
        .iter()
        .find_map(|suffix| base.strip_suffix(suffix))
        .unwrap_or(base)
}

pub fn endpoint_for(profile: &ConnectionProfile) -> String {
    let base = profile.base_url.trim().trim_end_matches('/');
    if profile.api_type == "anthropic" {
        let base = if base.is_empty() { "https://api.anthropic.com" } else { base };
        if base.ends_with("/v1/messages") {
            base.to_string()
        } else {
            join_url(anthropic_api_root(base), "v1/messages")
        }
    } else {
        let base = if base.is_empty() { "https://api.openai.com/v1" } else { base };
        if base.ends_with("/chat/completions") {
            base.to_string()
        } else {
            join_url(openai_api_root(base), "chat/completions")
        }
    }
}

/// Builds the provider's model-list endpoint from the configured API base URL.
pub fn models_endpoint_for(profile: &ConnectionProfile) -> String {
    let base = profile.base_url.trim().trim_end_matches('/');
    if profile.api_type == "anthropic" {
        let base = if base.is_empty() { "https://api.anthropic.com" } else { base };
        if base.ends_with("/v1/models") {
            base.to_string()
        } else {
            join_url(anthropic_api_root(base), "v1/models")
        }
    } else {
        let base = if base.is_empty() { "https://api.openai.com/v1" } else { base };
        join_url(openai_api_root(base), "models")
    }
}

/// Extracts provider model IDs from the OpenAI/Anthropic list-models response shape.
pub fn parse_model_ids(value: &Value) -> AppResult<Vec<String>> {
    let data = value
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| AppError::Network("模型列表响应缺少 data 数组".into()))?;
    let models = data
        .iter()
        .filter_map(|item| item.get("id").and_then(Value::as_str))
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect();
    Ok(models)
}

/// Fetches available model IDs using the selected provider's endpoint and auth headers.
pub async fn list_models(client: &reqwest::Client, profile: &ConnectionProfile) -> AppResult<Vec<String>> {
    let url = models_endpoint_for(profile);
    let builder = apply_headers(client.get(&url), profile).timeout(std::time::Duration::from_secs(20));
    let response = builder.send().await.map_err(|e| {
        if e.is_timeout() {
            AppError::Network("获取模型列表超时".into())
        } else {
            AppError::Network(format!("获取模型列表失败: {e}"))
        }
    })?;
    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(AppError::Network(format!(
            "HTTP {}: {}",
            status.as_u16(),
            rt_core::truncate_chars(&body, 300),
        )));
    }
    let value = response
        .json::<Value>()
        .await
        .map_err(|e| AppError::Network(format!("模型列表响应不是有效 JSON: {e}")))?;
    parse_model_ids(&value)
}

pub fn build_http_client() -> AppResult<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(15))
        .pool_max_idle_per_host(8)
        .pool_idle_timeout(std::time::Duration::from_secs(90))
        .build()
        .map_err(|e| AppError::Network(e.to_string()))
}

/// Builds provider-specific JSON request body.
pub fn build_request_body(profile: &ConnectionProfile, req: &ChatRequest) -> Value {
    match profile.api_type.as_str() {
        "anthropic" => {
            let mut system_parts: Vec<String> = Vec::new();
            let mut messages: Vec<Value> = Vec::new();
            for m in &req.messages {
                if m.role == "system" {
                    system_parts.push(m.content.clone());
                } else {
                    messages.push(json!({"role": if m.role == "assistant" {"assistant"} else {"user"}, "content": m.content}));
                }
            }
            let mut body = json!({
                "model": req.model,
                "max_tokens": req.max_tokens.max(1),
                "temperature": req.temperature,
                "top_p": req.top_p,
                "messages": messages,
                "stream": req.stream,
            });
            if !system_parts.is_empty() {
                body["system"] = json!(system_parts.join("\n\n"));
            }
            if !req.stop.is_empty() {
                body["stop_sequences"] = json!(req.stop);
            }
            body
        }
        _ => {
            let messages: Vec<Value> = req
                .messages
                .iter()
                .map(|m| json!({"role": m.role, "content": m.content}))
                .collect();
            let mut body = json!({
                "model": req.model,
                "messages": messages,
                "temperature": req.temperature,
                "top_p": req.top_p,
                "max_tokens": req.max_tokens.max(1),
                "stream": req.stream,
            });
            if !req.stop.is_empty() {
                body["stop"] = json!(req.stop);
            }
            if let Some(seed) = req.seed {
                body["seed"] = json!(seed);
            }
            body
        }
    }
}

fn apply_headers(
    mut builder: reqwest::RequestBuilder,
    profile: &ConnectionProfile,
) -> reqwest::RequestBuilder {
    match profile.api_type.as_str() {
        "anthropic" => {
            builder = builder
                .header("x-api-key", &profile.api_key)
                .header("anthropic-version", "2023-06-01");
        }
        _ => {
            if !profile.api_key.is_empty() {
                builder = builder.header("Authorization", format!("Bearer {}", profile.api_key));
            }
        }
    }
    for (k, v) in &profile.extra_headers {
        if let Some(s) = v.as_str() {
            builder = builder.header(k, s);
        }
    }
    builder
}

/// Sends chat completion request and streams deltas to `on_chunk`.
/// Cancellation is cooperative via `CancellationToken`.
pub async fn stream_chat(
    client: &reqwest::Client,
    profile: &ConnectionProfile,
    req: &ChatRequest,
    cancel: &CancellationToken,
    mut on_chunk: impl FnMut(StreamChunk) + Send,
) -> AppResult<StreamOutcome> {
    let url = endpoint_for(profile);
    let mut body = build_request_body(profile, req);
    if let Some(obj) = body.as_object_mut() {
        for (k, v) in &profile.extra_body {
            obj.insert(k.clone(), v.clone());
        }
    }
    let mut builder = client.post(&url).json(&body);
    builder = apply_headers(builder, profile);
    let response = tokio::select! {
        biased;
        _ = cancel.cancelled() => {
            return Ok(StreamOutcome { content: String::new(), reasoning: String::new(), finish_reason: "cancelled".into(), cancelled: true, prompt_tokens: None, completion_tokens: None });
        }
        r = builder.send() => r.map_err(|e| AppError::Network(e.to_string()))?,
    };
    let status = response.status();
    if !status.is_success() {
        let text = response.text().await.unwrap_or_default();
        let brief = rt_core::truncate_chars(&text, 800);
        return Err(AppError::Network(format!("HTTP {}: {}", status.as_u16(), brief)));
    }

    let is_anthropic = profile.api_type == "anthropic";
    let is_stream = req.stream;
    let mut content = String::new();
    let mut reasoning = String::new();
    let mut finish_reason = String::new();
    let mut prompt_tokens = None;
    let mut completion_tokens = None;

    if !is_stream {
        let text = response.text().await.map_err(|e| AppError::Network(e.to_string()))?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| AppError::Network(format!("invalid JSON response: {e}")))?;
        let (text_out, reason_out) = parse_non_stream_body(&value, is_anthropic);
        if let Some(u) = value.get("usage") {
            prompt_tokens = u.get("prompt_tokens").or_else(|| u.get("input_tokens")).and_then(|v| v.as_i64());
            completion_tokens = u.get("completion_tokens").or_else(|| u.get("output_tokens")).and_then(|v| v.as_i64());
        }
        finish_reason = extract_finish_reason(&value, is_anthropic);
        if !text_out.is_empty() || !reason_out.is_empty() {
            on_chunk(StreamChunk { delta: text_out.clone(), reasoning: if reason_out.is_empty() { None } else { Some(reason_out.clone()) }, finish_reason: Some(finish_reason.clone()) });
        }
        content = text_out;
        reasoning = reason_out;
        return Ok(StreamOutcome { content, reasoning, finish_reason, cancelled: false, prompt_tokens, completion_tokens });
    }

    // SSE incremental parsing.
    let mut buffer = String::new();
    let mut stream = response.bytes_stream();
    loop {
        let next = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                return Ok(StreamOutcome { content, reasoning, finish_reason: "cancelled".into(), cancelled: true, prompt_tokens, completion_tokens });
            }
            n = stream.next() => n,
        };
        let bytes = match next {
            Some(Ok(b)) => b,
            Some(Err(e)) => return Err(AppError::Network(e.to_string())),
            None => break,
        };
        buffer.push_str(&String::from_utf8_lossy(&bytes));
        // Process complete SSE events separated by newline.
        loop {
            let Some(newline) = buffer.find('\n') else { break };
            let line = buffer[..newline].trim_end_matches('\r').to_string();
            buffer.drain(..=newline);
            if line.is_empty() || line.starts_with(':') {
                continue;
            }
            let Some(data) = line.strip_prefix("data:") else { continue };
            let data = data.trim();
            if data.is_empty() {
                continue;
            }
            if data == "[DONE]" {
                continue;
            }
            let value: Value = match serde_json::from_str(data) {
                Ok(v) => v,
                Err(_) => continue,
            };
            if let Some(chunk) = parse_stream_event(&value, is_anthropic) {
                if let Some(p) = chunk.prompt_tokens { prompt_tokens = Some(p); }
                if let Some(c) = chunk.completion_tokens { completion_tokens = Some(c); }
                if let Some(fr) = chunk.finish_reason.clone() {
                    if !fr.is_empty() {
                        finish_reason = fr;
                    }
                }
                if !chunk.delta.is_empty() {
                    content.push_str(&chunk.delta);
                }
                if let Some(r) = &chunk.reasoning {
                    reasoning.push_str(r);
                }
                if !chunk.delta.is_empty() || chunk.reasoning.is_some() || chunk.has_finish {
                    on_chunk(StreamChunk {
                        delta: chunk.delta,
                        reasoning: chunk.reasoning,
                        finish_reason: chunk.finish_reason,
                    });
                }
            }
        }
    }
    if finish_reason.is_empty() {
        finish_reason = "stop".into();
    }
    Ok(StreamOutcome { content, reasoning, finish_reason, cancelled: false, prompt_tokens, completion_tokens })
}

struct ParsedDelta {
    delta: String,
    reasoning: Option<String>,
    finish_reason: Option<String>,
    has_finish: bool,
    prompt_tokens: Option<i64>,
    completion_tokens: Option<i64>,
}

fn parse_stream_event(value: &Value, is_anthropic: bool) -> Option<ParsedDelta> {
    if is_anthropic {
        let kind = value.get("type").and_then(|v| v.as_str()).unwrap_or("");
        match kind {
            "content_block_delta" => {
                let d = value.get("delta")?;
                let dtype = d.get("type").and_then(|v| v.as_str()).unwrap_or("");
                let (delta, reasoning) = if dtype == "thinking_delta" {
                    (String::new(), d.get("thinking").and_then(|v| v.as_str()).map(|s| s.to_string()))
                } else {
                    (d.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string(), None)
                };
                return Some(ParsedDelta { delta, reasoning, finish_reason: None, has_finish: false, prompt_tokens: None, completion_tokens: None });
            }
            "message_delta" => {
                let fr = value.get("delta").and_then(|d| d.get("stop_reason")).and_then(|v| v.as_str()).map(|s| s.to_string());
                let out_tokens = value.get("usage").and_then(|u| u.get("output_tokens")).and_then(|v| v.as_i64());
                return Some(ParsedDelta { delta: String::new(), reasoning: None, finish_reason: fr, has_finish: true, prompt_tokens: None, completion_tokens: out_tokens });
            }
            "message_start" => {
                let in_tokens = value.get("message").and_then(|m| m.get("usage")).and_then(|u| u.get("input_tokens")).and_then(|v| v.as_i64());
                return Some(ParsedDelta { delta: String::new(), reasoning: None, finish_reason: None, has_finish: false, prompt_tokens: in_tokens, completion_tokens: None });
            }
            "error" => {
                let msg = value.get("error").and_then(|e| e.get("message")).and_then(|v| v.as_str()).unwrap_or("provider error").to_string();
                return Some(ParsedDelta { delta: format!("\n[error] {msg}"), reasoning: None, finish_reason: Some("error".into()), has_finish: true, prompt_tokens: None, completion_tokens: None });
            }
            _ => return None,
        }
    }
    // OpenAI-compatible chunk.
    let choice = value.get("choices").and_then(|c| c.as_array()).and_then(|a| a.first());
    let mut delta_text = String::new();
    let mut reasoning = None;
    let mut finish_reason = None;
    if let Some(choice) = choice {
        if let Some(delta) = choice.get("delta") {
            if let Some(s) = delta.get("content").and_then(|v| v.as_str()) {
                delta_text = s.to_string();
            }
            if let Some(s) = delta.get("reasoning_content").or_else(|| delta.get("reasoning")).and_then(|v| v.as_str()) {
                reasoning = Some(s.to_string());
            }
        }
        if let Some(fr) = choice.get("finish_reason").and_then(|v| v.as_str()) {
            finish_reason = Some(fr.to_string());
        }
    }
    let prompt_tokens = value.get("usage").and_then(|u| u.get("prompt_tokens")).and_then(|v| v.as_i64());
    let completion_tokens = value.get("usage").and_then(|u| u.get("completion_tokens")).and_then(|v| v.as_i64());
    let has_finish = finish_reason.is_some();
    if delta_text.is_empty() && reasoning.is_none() && finish_reason.is_none() {
        return None;
    }
    Some(ParsedDelta { delta: delta_text, reasoning, finish_reason, has_finish, prompt_tokens, completion_tokens })
}

fn parse_non_stream_body(value: &Value, is_anthropic: bool) -> (String, String) {
    if is_anthropic {
        let mut text = String::new();
        let mut think = String::new();
        if let Some(arr) = value.get("content").and_then(|v| v.as_array()) {
            for block in arr {
                match block.get("type").and_then(|v| v.as_str()) {
                    Some("thinking") => {
                        if let Some(t) = block.get("thinking").and_then(|v| v.as_str()) {
                            think.push_str(t);
                        }
                    }
                    _ => {
                        if let Some(t) = block.get("text").and_then(|v| v.as_str()) {
                            text.push_str(t);
                        }
                    }
                }
            }
        }
        return (text, think);
    }
    let choice = value.get("choices").and_then(|c| c.as_array()).and_then(|a| a.first());
    let message = choice.and_then(|c| c.get("message"));
    let text = message.and_then(|m| m.get("content")).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let think = message
        .and_then(|m| m.get("reasoning_content").or_else(|| m.get("reasoning")))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    (text, think)
}

fn extract_finish_reason(value: &Value, is_anthropic: bool) -> String {
    if is_anthropic {
        value.get("stop_reason").and_then(|v| v.as_str()).unwrap_or("stop").to_string()
    } else {
        value
            .get("choices")
            .and_then(|c| c.as_array())
            .and_then(|a| a.first())
            .and_then(|c| c.get("finish_reason"))
            .and_then(|v| v.as_str())
            .unwrap_or("stop")
            .to_string()
    }
}

/// Tests a connection by calling `/models` (OpenAI-compatible) or a minimal message request (Anthropic).
pub async fn test_connection(client: &reqwest::Client, profile: &ConnectionProfile) -> (bool, String, i64, Option<usize>) {
    let started = Instant::now();
    let url = if profile.api_type == "anthropic" {
        endpoint_for(profile)
    } else {
        models_endpoint_for(profile)
    };
    let builder = if profile.api_type == "anthropic" {
        client.post(&url).json(&json!({
            "model": if profile.model.is_empty() { "claude-3-5-haiku-latest" } else { &profile.model },
            "max_tokens": 1,
            "messages": [{"role": "user", "content": "ping"}]
        }))
    } else {
        client.get(&url)
    };
    let builder = apply_headers(builder, profile);
    let result = tokio::time::timeout(std::time::Duration::from_secs(20), builder.send()).await;
    let latency = started.elapsed().as_millis() as i64;
    match result {
        Err(_) => (false, "请求超时".into(), latency, None),
        Ok(Err(e)) => (false, format!("连接失败: {e}"), latency, None),
        Ok(Ok(resp)) => {
            let status = resp.status();
            if !status.is_success() {
                let text = resp.text().await.unwrap_or_default();
                return (false, format!("HTTP {}: {}", status.as_u16(), rt_core::truncate_chars(&text, 200)), latency, None);
            }
            if profile.api_type == "anthropic" {
                return (true, "连接成功".into(), latency, None);
            }
            let count = resp
                .json::<Value>()
                .await
                .ok()
                .and_then(|v| v.get("data").and_then(|d| d.as_array()).map(|a| a.len()));
            (true, format!("连接成功，发现 {} 个模型", count.unwrap_or(0)), latency, count)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(api_type: &str) -> ConnectionProfile {
        ConnectionProfile {
            api_type: api_type.into(),
            base_url: "https://api.example.com/v1".into(),
            api_key: "sk-test".into(),
            model: "test-model".into(),
            stream: true,
            ..Default::default()
        }
    }

    #[test]
    fn builds_openai_and_anthropic_bodies() {
        let req = ChatRequest {
            model: "m".into(),
            messages: vec![
                PromptMessage { role: "system".into(), content: "sys".into() },
                PromptMessage { role: "user".into(), content: "hi".into() },
            ],
            temperature: 0.5,
            top_p: 1.0,
            max_tokens: 100,
            stop: vec!["END".into()],
            stream: true,
            seed: Some(42),
        };
        let openai = build_request_body(&profile("openai"), &req);
        assert_eq!(openai["messages"].as_array().unwrap().len(), 2);
        assert_eq!(openai["stop"][0], "END");
        assert_eq!(openai["seed"], 42);
        let anth = build_request_body(&profile("anthropic"), &req);
        assert_eq!(anth["system"], "sys");
        assert_eq!(anth["messages"].as_array().unwrap().len(), 1);
        assert_eq!(anth["stop_sequences"][0], "END");
    }

    #[test]
    fn parses_openai_sse_deltas() {
        let v = json!({"choices": [{"delta": {"content": "Hel"}, "finish_reason": null}]});
        let d = parse_stream_event(&v, false).unwrap();
        assert_eq!(d.delta, "Hel");
        assert!(!d.has_finish);
        let v = json!({"choices": [{"delta": {}, "finish_reason": "stop"}]});
        let d = parse_stream_event(&v, false).unwrap();
        assert_eq!(d.finish_reason.as_deref(), Some("stop"));
        let v = json!({"choices": [{"delta": {"reasoning_content": "think"}}]});
        let d = parse_stream_event(&v, false).unwrap();
        assert_eq!(d.reasoning.as_deref(), Some("think"));
    }

    #[test]
    fn parses_anthropic_events() {
        let v = json!({"type": "content_block_delta", "delta": {"type": "text_delta", "text": "hi"}});
        assert_eq!(parse_stream_event(&v, true).unwrap().delta, "hi");
        let v = json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"}, "usage": {"output_tokens": 5}});
        let d = parse_stream_event(&v, true).unwrap();
        assert_eq!(d.finish_reason.as_deref(), Some("end_turn"));
        assert_eq!(d.completion_tokens, Some(5));
    }

    #[test]
    fn model_list_endpoint_and_auth_are_provider_aware() {
        let mut openai = profile("openai");
        assert_eq!(models_endpoint_for(&openai), "https://api.example.com/v1/models");
        openai.base_url = "https://api.example.com/v1/chat/completions".into();
        assert_eq!(models_endpoint_for(&openai), "https://api.example.com/v1/models");
        let openai_request = apply_headers(HttpClient::new().get(models_endpoint_for(&openai)), &openai).build().unwrap();
        assert_eq!(openai_request.headers().get("authorization").unwrap(), "Bearer sk-test");

        let mut anthropic = profile("anthropic");
        anthropic.base_url = "https://api.anthropic.com/v1".into();
        assert_eq!(models_endpoint_for(&anthropic), "https://api.anthropic.com/v1/models");
        let anthropic_request = apply_headers(HttpClient::new().get(models_endpoint_for(&anthropic)), &anthropic).build().unwrap();
        assert_eq!(anthropic_request.headers().get("x-api-key").unwrap(), "sk-test");
        assert_eq!(anthropic_request.headers().get("anthropic-version").unwrap(), "2023-06-01");
        assert!(anthropic_request.headers().get("authorization").is_none());
    }

    #[test]
    fn parses_model_ids_and_rejects_incompatible_payloads() {
        let value = json!({
            "data": [
                {"id": "model-a"},
                {"id": "  "},
                {"name": "no-id"},
                {"id": "model-b"}
            ]
        });
        assert_eq!(parse_model_ids(&value).unwrap(), vec!["model-a", "model-b"]);
        assert!(parse_model_ids(&json!({"models": []})).is_err());
    }

    #[test]
    fn endpoint_resolution() {
        let mut p = profile("openai");
        assert_eq!(endpoint_for(&p), "https://api.example.com/v1/chat/completions");
        p.base_url = "https://api.example.com/v1/chat/completions".into();
        assert_eq!(endpoint_for(&p), "https://api.example.com/v1/chat/completions");
        p.api_type = "anthropic".into();
        p.base_url = "https://api.anthropic.com".into();
        assert_eq!(endpoint_for(&p), "https://api.anthropic.com/v1/messages");
    }
}
