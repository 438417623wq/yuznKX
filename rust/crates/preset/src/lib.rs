//! SillyTavern preset (Prompt Manager) parsing and normalization.

use rt_core::{AppError, AppResult, Preset};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PromptManagerItem {
    pub identifier: String,
    pub name: String,
    pub role: String,
    pub content: String,
    pub marker: bool,
    pub system_prompt: bool,
    /// 0 = relative (inserted in prompt order), 1 = absolute (injected into chat at depth)
    pub injection_position: i64,
    pub injection_depth: i64,
    pub injection_order: i64,
    pub enabled: bool,
    pub forbid_overrides: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PromptOrderEntry {
    pub identifier: String,
    pub enabled: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SamplingParams {
    pub temperature: f64,
    pub top_p: f64,
    pub top_k: i64,
    pub frequency_penalty: f64,
    pub presence_penalty: f64,
    pub repetition_penalty: f64,
    pub max_tokens: i64,
    pub context_size: i64,
    pub seed: Option<i64>,
    pub stop: Vec<String>,
    pub stream: bool,
}

impl SamplingParams {
    pub fn defaults() -> Self {
        SamplingParams {
            temperature: 1.0,
            top_p: 1.0,
            top_k: 0,
            frequency_penalty: 0.0,
            presence_penalty: 0.0,
            repetition_penalty: 1.0,
            max_tokens: 1024,
            context_size: 8192,
            seed: None,
            stop: Vec::new(),
            stream: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ParsedPreset {
    pub name: String,
    pub prompts: Vec<PromptManagerItem>,
    pub prompt_order: Vec<PromptOrderEntry>,
    pub sampling: SamplingParams,
    /// Remaining top-level fields for round-trip.
    pub extras: Map<String, Value>,
}

fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(|x| x.as_f64())
}

/// Parses common SillyTavern preset shapes:
/// - top-level `{prompts:[], prompt_order:[{character_id, order:[]}], temperature:...}`
/// - chat-completion preset wrapped in `{ name, ... }` or `{ preset: {...} }`
pub fn parse_preset_value(value: &Value) -> AppResult<ParsedPreset> {
    let root = value
        .get("preset")
        .filter(|v| v.is_object())
        .unwrap_or(value);
    let obj = root
        .as_object()
        .ok_or_else(|| AppError::Invalid("preset must be a JSON object".into()))?;

    let mut prompts = Vec::new();
    if let Some(arr) = obj.get("prompts").and_then(|v| v.as_array()) {
        for p in arr {
            let identifier = p
                .get("identifier")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let mut extra = Map::new();
            if let Some(po) = p.as_object() {
                for (k, v) in po {
                    if !matches!(
                        k.as_str(),
                        "identifier"
                            | "name"
                            | "role"
                            | "content"
                            | "marker"
                            | "system_prompt"
                            | "injection_position"
                            | "injection_depth"
                            | "injection_order"
                            | "enabled"
                            | "forbid_overrides"
                    ) {
                        extra.insert(k.clone(), v.clone());
                    }
                }
            }
            prompts.push(PromptManagerItem {
                identifier,
                name: p.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                role: p
                    .get("role")
                    .and_then(|v| v.as_str())
                    .unwrap_or("system")
                    .to_string(),
                content: p.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                marker: p.get("marker").and_then(|v| v.as_bool()).unwrap_or(false),
                system_prompt: p.get("system_prompt").and_then(|v| v.as_bool()).unwrap_or(false),
                injection_position: p.get("injection_position").and_then(|v| v.as_i64()).unwrap_or(0),
                injection_depth: p.get("injection_depth").and_then(|v| v.as_i64()).unwrap_or(4),
                injection_order: p.get("injection_order").and_then(|v| v.as_i64()).unwrap_or(100),
                enabled: p.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                forbid_overrides: p.get("forbid_overrides").and_then(|v| v.as_bool()).unwrap_or(false),
                extra,
            });
        }
    }

    // prompt_order: prefer the order whose character_id is "100001" (global) or the first entry.
    let mut prompt_order = Vec::new();
    if let Some(arr) = obj.get("prompt_order").and_then(|v| v.as_array()) {
        let pick = arr
            .iter()
            .find(|o| o.get("character_id").and_then(|v| v.as_i64()) == Some(100001))
            .or_else(|| arr.first());
        if let Some(entry) = pick {
            if let Some(order) = entry.get("order").and_then(|v| v.as_array()) {
                for o in order {
                    prompt_order.push(PromptOrderEntry {
                        identifier: o
                            .get("identifier")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        enabled: o.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                        extra: o.as_object().cloned().unwrap_or_default(),
                    });
                }
            }
        }
    }

    let mut sampling = SamplingParams::defaults();
    if let Some(v) = num(root, "temperature") {
        sampling.temperature = v;
    }
    if let Some(v) = num(root, "top_p") {
        sampling.top_p = v;
    }
    if let Some(v) = num(root, "top_k") {
        sampling.top_k = v as i64;
    }
    if let Some(v) = num(root, "frequency_penalty") {
        sampling.frequency_penalty = v;
    }
    if let Some(v) = num(root, "presence_penalty") {
        sampling.presence_penalty = v;
    }
    if let Some(v) = num(root, "repetition_penalty") {
        sampling.repetition_penalty = v;
    }
    for key in ["openai_max_tokens", "max_tokens", "max_gen_len"] {
        if let Some(v) = num(root, key) {
            if v > 0.0 {
                sampling.max_tokens = v as i64;
                break;
            }
        }
    }
    for key in ["openai_max_context", "max_context", "context_size", "max_context_unlocked"] {
        if let Some(v) = num(root, key) {
            if v > 0.0 {
                sampling.context_size = v as i64;
                break;
            }
        }
    }
    if let Some(v) = root.get("seed").and_then(|v| v.as_i64()) {
        sampling.seed = Some(v);
    }
    if let Some(v) = root.get("stop").and_then(|v| v.as_array()) {
        sampling.stop = v
            .iter()
            .filter_map(|s| s.as_str().map(|s| s.to_string()))
            .collect();
    }
    if !sampling.stop.is_empty() {
        // keep
    }
    if let Some(b) = root.get("stream_openai").and_then(|v| v.as_bool()) {
        sampling.stream = b;
    }

    let mut extras = Map::new();
    for (k, v) in obj {
        extras.insert(k.clone(), v.clone());
    }

    let name = obj
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("未命名预设")
        .to_string();

    Ok(ParsedPreset {
        name,
        prompts,
        prompt_order,
        sampling,
        extras,
    })
}

/// Converts a stored Preset's JSON into a ParsedPreset.
pub fn from_stored(preset: &Preset) -> AppResult<ParsedPreset> {
    if preset.data.is_object() && (preset.data.get("prompts").is_some() || preset.data.get("temperature").is_some()) {
        let mut parsed = parse_preset_value(&preset.data)?;
        if parsed.name.trim().is_empty() || parsed.name == "未命名预设" {
            parsed.name = preset.name.clone();
        }
        Ok(parsed)
    } else {
        let mut parsed = parse_preset_value(&preset.raw)?;
        parsed.name = preset.name.clone();
        Ok(parsed)
    }
}

/// Builds a Preset record from an imported JSON value, preserving the raw payload.
pub fn preset_from_import(value: &Value, fallback_name: &str) -> AppResult<Preset> {
    let parsed = parse_preset_value(value)?;
    let name = if parsed.name.trim().is_empty() || parsed.name == "未命名预设" {
        fallback_name.to_string()
    } else {
        parsed.name.clone()
    };
    Ok(Preset {
        id: String::new(),
        name,
        data: value.clone(),
        raw: value.clone(),
        ..Default::default()
    })
}

/// Standard SillyTavern prompt-order defaults when a preset has prompts but no explicit order.
pub fn default_prompt_order() -> Vec<&'static str> {
    vec![
        "main",
        "worldInfoBefore",
        "charDescription",
        "charPersonality",
        "scenario",
        "personaDescription",
        "dialogueExamples",
        "chatHistory",
        "worldInfoAfter",
        "jailbreak",
    ]
}

pub fn marker_default_content(identifier: &str) -> &'static str {
    match identifier {
        "charDescription" => "{{description}}",
        "charPersonality" => "{{personality}}",
        "scenario" => "{{scenario}}",
        "personaDescription" => "{{persona}}",
        "dialogueExamples" => "{{mesExamples}}",
        "worldInfoBefore" | "worldInfoAfter" => "",
        _ => "",
    }
}

pub fn is_marker_identifier(identifier: &str) -> bool {
    matches!(
        identifier,
        "worldInfoBefore"
            | "worldInfoAfter"
            | "charDescription"
            | "charPersonality"
            | "scenario"
            | "personaDescription"
            | "dialogueExamples"
            | "chatHistory"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_standard_sillytavern_preset() {
        let raw = json!({
            "temperature": 0.85,
            "top_p": 0.95,
            "openai_max_tokens": 600,
            "openai_max_context": 16384,
            "prompts": [
                {"identifier": "main", "name": "Main", "role": "system", "content": "You are {{char}}.", "system_prompt": true, "enabled": true},
                {"identifier": "charDescription", "name": "Char Description", "marker": true, "enabled": true},
                {"identifier": "chatHistory", "name": "Chat History", "marker": true, "enabled": true},
                {"identifier": "jailbreak", "name": "Jailbreak", "role": "system", "content": "Stay in character.", "enabled": true}
            ],
            "prompt_order": [
                {"character_id": 100001, "order": [
                    {"identifier": "main", "enabled": true},
                    {"identifier": "charDescription", "enabled": true},
                    {"identifier": "chatHistory", "enabled": true},
                    {"identifier": "jailbreak", "enabled": true}
                ]}
            ],
            "vendor_extension": {"foo": 1}
        });
        let parsed = parse_preset_value(&raw).unwrap();
        assert_eq!(parsed.sampling.temperature, 0.85);
        assert_eq!(parsed.sampling.max_tokens, 600);
        assert_eq!(parsed.sampling.context_size, 16384);
        assert_eq!(parsed.prompts.len(), 4);
        assert_eq!(parsed.prompt_order.len(), 4);
        assert_eq!(parsed.extras["vendor_extension"]["foo"], 1);
    }

    #[test]
    fn import_preserves_raw_payload() {
        let raw = json!({"name": "Mine", "temperature": 0.5, "extra_field": [1, 2, 3]});
        let p = preset_from_import(&raw, "fallback").unwrap();
        assert_eq!(p.name, "Mine");
        assert_eq!(p.raw["extra_field"][2], 3);
        assert_eq!(p.data["temperature"], 0.5);
    }
}
