//! Character card parsing and exporting: PNG tEXt/iTXt (chara/ccv3), JSON (V1/V2/V3),
//! and CHARX archives. Unknown fields and nested extensions are preserved verbatim.

use base64::Engine;
use rt_core::{now_ms, AppError, AppResult, CardScript, Character, RegexScript, Worldbook, WorldbookEntry};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::io::{Cursor, Read};

pub const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

/// Kind detected from an imported payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardFormat {
    Png,
    Json,
    Charx,
}

#[derive(Debug, Clone)]
pub struct ImportedCard {
    pub format: CardFormat,
    pub character: Character,
    /// Original source JSON (the card object) for lossless re-export.
    pub raw: Value,
    pub avatar_png: Option<Vec<u8>>,
}

fn b64_decode(s: &str) -> AppResult<Vec<u8>> {
    let trimmed: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    base64::engine::general_purpose::STANDARD
        .decode(trimmed.as_bytes())
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(trimmed.as_bytes()))
        .map_err(|e| AppError::Invalid(format!("base64 decode failed: {e}")))
}

fn b64_encode(data: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(data)
}

fn read_u32_be(data: &[u8], off: usize) -> Option<u32> {
    data.get(off..off + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// Extracts tEXt/iTXt text chunks from a PNG.
pub fn png_text_chunks(png: &[u8]) -> AppResult<Vec<(String, String)>> {
    if png.len() < 8 || png[..8] != PNG_SIGNATURE {
        return Err(AppError::Invalid("not a PNG file".into()));
    }
    let mut out = Vec::new();
    let mut off = 8usize;
    while off + 8 <= png.len() {
        let len = read_u32_be(png, off).ok_or_else(|| AppError::Invalid("truncated PNG".into()))? as usize;
        let kind = &png[off + 4..off + 8];
        let data_start = off + 8;
        let data_end = data_start
            .checked_add(len)
            .filter(|e| *e + 4 <= png.len())
            .ok_or_else(|| AppError::Invalid("truncated PNG chunk".into()))?;
        let data = &png[data_start..data_end];
        let crc = read_u32_be(png, data_end).unwrap_or(0);
        let expected = crc32fast::hash(&png[off + 4..data_end]);
        if crc != expected {
            return Err(AppError::Invalid("PNG chunk CRC mismatch".into()));
        }
        match kind {
            b"tEXt" => {
                if let Some(sep) = data.iter().position(|b| *b == 0) {
                    let key = String::from_utf8_lossy(&data[..sep]).to_string();
                    let value = String::from_utf8_lossy(&data[sep + 1..]).to_string();
                    out.push((key, value));
                }
            }
            b"iTXt" => {
                // keyword\0 compression_flag compression_method language\0 translated\0 text
                if let Some(sep) = data.iter().position(|b| *b == 0) {
                    let key = String::from_utf8_lossy(&data[..sep]).to_string();
                    let mut p = sep + 1;
                    if p + 2 <= data.len() {
                        let comp_flag = data[p];
                        p += 2;
                        // language tag
                        if let Some(lang_end) = data[p..].iter().position(|b| *b == 0) {
                            p += lang_end + 1;
                        }
                        // translated keyword
                        if let Some(tr_end) = data[p..].iter().position(|b| *b == 0) {
                            p += tr_end + 1;
                        }
                        if comp_flag == 0 {
                            let value = String::from_utf8_lossy(&data[p..]).to_string();
                            out.push((key, value));
                        }
                    }
                }
            }
            _ => {}
        }
        off = data_end + 4;
        if kind == b"IEND" {
            break;
        }
    }
    Ok(out)
}

fn png_make_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 12);
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(data);
    out.extend_from_slice(&crc32fast::hash(&crc_input).to_be_bytes());
    out
}

fn png_text_chunk(keyword: &str, text: &str) -> Vec<u8> {
    let mut data = Vec::with_capacity(keyword.len() + 1 + text.len());
    data.extend_from_slice(keyword.as_bytes());
    data.push(0);
    data.extend_from_slice(text.as_bytes());
    png_make_chunk(b"tEXt", &data)
}

/// Inserts a tEXt chunk right after IHDR.
fn png_insert_text(png: &[u8], keyword: &str, text: &str) -> AppResult<Vec<u8>> {
    if png.len() < 33 || png[..8] != PNG_SIGNATURE {
        return Err(AppError::Invalid("not a PNG file".into()));
    }
    let ihdr_len = read_u32_be(png, 8).ok_or_else(|| AppError::Invalid("bad PNG".into()))? as usize;
    let insert_at = 8 + 12 + ihdr_len;
    if insert_at > png.len() {
        return Err(AppError::Invalid("bad PNG IHDR".into()));
    }
    let mut out = Vec::with_capacity(png.len() + text.len() + 32);
    out.extend_from_slice(&png[..insert_at]);
    out.extend_from_slice(&png_text_chunk(keyword, text));
    out.extend_from_slice(&png[insert_at..]);
    Ok(out)
}

/// Decodes a card JSON object into a Character while retaining unknown fields.
pub fn character_from_value(value: &Value) -> AppResult<Character> {
    let obj = value
        .as_object()
        .ok_or_else(|| AppError::Invalid("card JSON must be an object".into()))?;
    // V1: fields are at top level. V2/V3: { spec, spec_version, data: {...}, extensions? }
    let (card_obj, spec, spec_version, top_extensions) = if let Some(data) = obj.get("data").and_then(|v| v.as_object()) {
        let spec = obj.get("spec").and_then(|v| v.as_str()).unwrap_or("chara_card_v2").to_string();
        let spec_version = obj.get("spec_version").and_then(|v| v.as_str()).unwrap_or("2.0").to_string();
        let top_ext = obj.get("extensions").and_then(|v| v.as_object()).cloned().unwrap_or_default();
        (data, spec, spec_version, top_ext)
    } else {
        ("v1".to_string().as_str(), "".to_string(), "".to_string(), Map::new());
        // handled below via separate path
        (obj, String::new(), String::new(), Map::new())
    };

    let get_str = |k: &str| -> String {
        card_obj
            .get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let get_strs = |k: &str| -> Vec<String> {
        card_obj
            .get(k)
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default()
    };

    let mut extensions: Map<String, Value> = top_extensions;
    if let Some(ext) = card_obj.get("extensions").and_then(|v| v.as_object()) {
        for (k, v) in ext {
            extensions.insert(k.clone(), v.clone());
        }
    }

    let character_book = card_obj
        .get("character_book")
        .cloned()
        .or_else(|| extensions.get("character_book").cloned());

    // V3 assets / nickname etc. are retained via extensions + unknown_fields.
    let regex_scripts = parse_regex_scripts(&extensions);
    let scripts = parse_card_scripts(&extensions, &card_obj);

    let mut unknown_fields = Map::new();
    let known: &[&str] = &[
        "name", "description", "personality", "scenario", "first_mes", "mes_example",
        "system_prompt", "post_history_instructions", "alternate_greetings", "tags", "creator",
        "character_version", "creator_notes", "avatar", "character_book", "extensions", "spec",
        "spec_version", "data", "talkativeness", "fav", "create_date", "chat", "date_added",
        "date_last_chat", "chat_size", "world", "character_avatar", "personality_summary",
    ];
    if let Some(orig_obj) = value.as_object() {
        if orig_obj.get("data").is_some() {
            // For V2/V3 keep top-level unknown fields (e.g. custom keys outside data).
            for (k, v) in orig_obj {
                if !matches!(
                    k.as_str(),
                    "spec" | "spec_version" | "data" | "extensions" | "name" | "description"
                        | "personality" | "scenario" | "first_mes" | "mes_example"
                ) {
                    unknown_fields.insert(k.clone(), v.clone());
                }
            }
        }
    }
    for (k, v) in card_obj {
        if !known.contains(&k.as_str()) {
            unknown_fields.insert(k.clone(), v.clone());
        }
    }

    let character = Character {
        id: String::new(),
        name: get_str("name"),
        description: get_str("description"),
        personality: get_str("personality"),
        scenario: get_str("scenario"),
        first_mes: get_str("first_mes"),
        mes_example: get_str("mes_example"),
        system_prompt: get_str("system_prompt"),
        post_history_instructions: get_str("post_history_instructions"),
        alternate_greetings: get_strs("alternate_greetings"),
        tags: get_strs("tags"),
        creator: get_str("creator"),
        character_version: get_str("character_version"),
        creator_notes: get_str("creator_notes"),
        avatar: card_obj.get("avatar").and_then(|v| v.as_str()).map(|s| s.to_string()),
        character_book,
        regex_scripts,
        scripts,
        extensions,
        unknown_fields,
        spec,
        spec_version,
        created_at: 0,
        updated_at: 0,
    };
    if character.name.trim().is_empty() {
        return Err(AppError::Invalid("character card has no name".into()));
    }
    Ok(character)
}

fn parse_regex_scripts(extensions: &Map<String, Value>) -> Vec<RegexScript> {
    let mut out = Vec::new();
    let candidates = ["regex_scripts", "regex"];
    for key in candidates {
        if let Some(arr) = extensions.get(key).and_then(|v| v.as_array()) {
            for item in arr {
                let mut s = RegexScript::default();
                s.name = item.get("scriptName").or_else(|| item.get("name")).and_then(|v| v.as_str()).unwrap_or("").to_string();
                s.find_regex = item.get("findRegex").or_else(|| item.get("find_regex")).and_then(|v| v.as_str()).unwrap_or("").to_string();
                s.replace_string = item.get("replaceString").or_else(|| item.get("replace_string")).and_then(|v| v.as_str()).unwrap_or("").to_string();
                s.placement = item
                    .get("placement")
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_u64().map(|n| n as u8)).collect())
                    .unwrap_or_default();
                s.disabled = item.get("disabled").and_then(|v| v.as_bool()).unwrap_or(false);
                s.run_on_edit = item.get("runOnEdit").and_then(|v| v.as_bool()).unwrap_or(false);
                s.substitute_regex = item.get("substituteRegex").and_then(|v| v.as_bool()).unwrap_or(false);
                s.min_depth = item.get("minDepth").and_then(|v| v.as_i64());
                s.max_depth = item.get("maxDepth").and_then(|v| v.as_i64());
                s.trim_strings = item
                    .get("trimStrings")
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                    .unwrap_or_default();
                s.raw = item.clone();
                out.push(s);
            }
        }
    }
    out
}

fn parse_card_scripts(extensions: &Map<String, Value>, card_obj: &Map<String, Value>) -> Vec<CardScript> {
    let mut out = Vec::new();
    let mut push_from = |arr: &Vec<Value>| {
        for (idx, item) in arr.iter().enumerate() {
            let id = item
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("script_{idx}"));
            let name = item
                .get("name")
                .or_else(|| item.get("title"))
                .and_then(|v| v.as_str())
                .unwrap_or("未命名脚本")
                .to_string();
            let content = item
                .get("content")
                .or_else(|| item.get("script"))
                .or_else(|| item.get("code"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let enabled = item.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
            let kind = item
                .get("type")
                .or_else(|| item.get("kind"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let info = item.get("info").and_then(|v| v.as_str()).unwrap_or("").to_string();
            out.push(CardScript {
                id,
                name,
                content,
                enabled,
                global: item.get("global").and_then(|v| v.as_bool()).unwrap_or(true),
                kind,
                info,
                extra: item.as_object().cloned().unwrap_or_default(),
            });
        }
    };
    for key in ["tavern_helper", "TavernHelper", "scripts", "card_scripts"] {
        if let Some(v) = extensions.get(key) {
            if let Some(arr) = v.as_array() {
                push_from(arr);
            } else if let Some(arr) = v.get("scripts").and_then(|x| x.as_array()) {
                push_from(arr);
            }
        }
    }
    if let Some(arr) = card_obj.get("scripts").and_then(|v| v.as_array()) {
        push_from(arr);
    }
    out
}

/// Converts embedded character_book into a Worldbook with ST-style entries.
pub fn embedded_worldbook(c: &Character) -> Option<Worldbook> {
    let book = c.character_book.as_ref()?.as_object()?;
    let name = book
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&c.name)
        .to_string();
    let mut entries = Vec::new();
    if let Some(arr) = book.get("entries").and_then(|v| v.as_array()) {
        for (i, item) in arr.iter().enumerate() {
            let mut e = WorldbookEntry::default();
            e.uid = item.get("uid").or_else(|| item.get("id")).and_then(|v| v.as_i64()).unwrap_or(i as i64);
            e.key = item
                .get("keys")
                .or_else(|| item.get("key"))
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            e.keysecondary = item
                .get("secondary_keys")
                .or_else(|| item.get("keysecondary"))
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            e.comment = item.get("comment").and_then(|v| v.as_str()).unwrap_or("").to_string();
            e.content = item.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string();
            e.constant = item.get("constant").and_then(|v| v.as_bool()).unwrap_or(false);
            e.selective = item.get("selective").and_then(|v| v.as_bool()).unwrap_or(false);
            e.order = item.get("insertion_order").or_else(|| item.get("order")).and_then(|v| v.as_i64()).unwrap_or(100);
            let ext = item.get("extensions").and_then(|v| v.as_object());
            e.position = ext.and_then(|x| x.get("position")).and_then(|v| v.as_i64()).unwrap_or(0);
            e.depth = ext.and_then(|x| x.get("depth")).and_then(|v| v.as_i64()).unwrap_or(4);
            e.probability = ext.and_then(|x| x.get("probability")).and_then(|v| v.as_i64()).unwrap_or(100);
            e.use_probability = ext.and_then(|x| x.get("useProbability")).and_then(|v| v.as_bool()).unwrap_or(true);
            e.group = ext.and_then(|x| x.get("group")).and_then(|v| v.as_str()).unwrap_or("").to_string();
            e.group_override = ext.and_then(|x| x.get("group_override")).and_then(|v| v.as_bool()).unwrap_or(false);
            e.group_weight = ext.and_then(|x| x.get("group_weight")).and_then(|v| v.as_i64()).unwrap_or(100);
            e.sticky = ext.and_then(|x| x.get("sticky")).and_then(|v| v.as_i64()).unwrap_or(0);
            e.cooldown = ext.and_then(|x| x.get("cooldown")).and_then(|v| v.as_i64()).unwrap_or(0);
            e.delay = ext.and_then(|x| x.get("delay")).and_then(|v| v.as_i64()).unwrap_or(0);
            e.disable = item.get("enabled").and_then(|v| v.as_bool()).map(|b| !b).unwrap_or(false);
            e.exclude_recursion = ext.and_then(|x| x.get("exclude_recursion")).and_then(|v| v.as_bool()).unwrap_or(false);
            e.prevent_recursion = ext.and_then(|x| x.get("prevent_recursion")).and_then(|v| v.as_bool()).unwrap_or(false);
            e.scan_depth = ext.and_then(|x| x.get("scan_depth")).and_then(|v| v.as_i64());
            e.case_sensitive = ext.and_then(|x| x.get("case_sensitive")).and_then(|v| v.as_bool());
            e.match_whole_words = ext.and_then(|x| x.get("match_whole_words")).and_then(|v| v.as_bool());
            e.use_regex = ext.and_then(|x| x.get("use_regex")).and_then(|v| v.as_bool()).unwrap_or(false);
            e.extra = ext.cloned().unwrap_or_default();
            entries.push(e);
        }
    }
    Some(Worldbook {
        id: String::new(),
        name,
        description: "角色卡内嵌世界书".into(),
        entries,
        raw: Value::Object(book.clone()),
        created_at: 0,
        updated_at: 0,
    })
}

/// Imports a character card from raw bytes (PNG, JSON, or CHARX).
pub fn import_card_bytes(bytes: &[u8]) -> AppResult<ImportedCard> {
    if bytes.len() >= 8 && bytes[..8] == PNG_SIGNATURE {
        import_png(bytes).map(|(card, raw)| ImportedCard {
            format: CardFormat::Png,
            character: card,
            raw,
            avatar_png: Some(bytes.to_vec()),
        })
    } else if bytes.len() >= 4 && &bytes[..2] == b"PK" {
        import_charx(bytes)
    } else {
        let value: Value = serde_json::from_slice(bytes)
            .map_err(|e| AppError::Invalid(format!("not a valid JSON card: {e}")))?;
        import_card_value(&value, None).map(|(card, raw)| ImportedCard {
            format: CardFormat::Json,
            character: card,
            raw,
            avatar_png: None,
        })
    }
}

pub fn import_card_value(value: &Value, _avatar_png: Option<Vec<u8>>) -> AppResult<(Character, Value)> {
    let character = character_from_value(value)?;
    Ok((character, value.clone()))
}

fn import_png(png: &[u8]) -> AppResult<(Character, Value)> {
    let chunks = png_text_chunks(png)?;
    let mut map: HashMap<String, String> = HashMap::new();
    for (k, v) in chunks {
        map.insert(k, v);
    }
    // Prefer ccv3 over chara.
    let encoded = map
        .get("ccv3")
        .or_else(|| map.get("chara"))
        .ok_or_else(|| AppError::Invalid("PNG has no chara/ccv3 metadata chunk".into()))?;
    let decoded = b64_decode(encoded)?;
    let value: Value = serde_json::from_slice(&decoded)
        .map_err(|e| AppError::Invalid(format!("card metadata is not valid JSON: {e}")))?;
    let character = character_from_value(&value)?;
    Ok((character, value))
}

fn import_charx(bytes: &[u8]) -> AppResult<ImportedCard> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| AppError::Invalid(format!("invalid CHARX archive: {e}")))?;
    let mut card_json: Option<Value> = None;
    let mut avatar: Option<Vec<u8>> = None;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| AppError::Invalid(e.to_string()))?;
        let name = file.name().to_string();
        let lower = name.to_lowercase();
        if lower.ends_with("card.json") || lower == "card.json" {
            let mut buf = Vec::new();
            file.read_to_end(&mut buf).map_err(|e| AppError::Invalid(e.to_string()))?;
            card_json = Some(
                serde_json::from_slice(&buf)
                    .map_err(|e| AppError::Invalid(format!("invalid card.json in CHARX: {e}")))?,
            );
        } else if lower.ends_with(".png") && avatar.is_none() {
            // Prefer asset named icon/avatar.
            if lower.contains("icon") || lower.contains("avatar") || lower.ends_with("/main.png") {
                let mut buf = Vec::new();
                file.read_to_end(&mut buf).map_err(|e| AppError::Invalid(e.to_string()))?;
                avatar = Some(buf);
            }
        }
    }
    let value = card_json.ok_or_else(|| AppError::Invalid("CHARX archive has no card.json".into()))?;
    let character = character_from_value(&value)?;
    Ok(ImportedCard {
        format: CardFormat::Charx,
        character,
        raw: value,
        avatar_png: avatar,
    })
}

/// Builds a V2/V3-compatible card JSON object from a Character, retaining unknown fields.
pub fn character_to_card_value(c: &Character) -> Value {
    let mut data = Map::new();
    data.insert("name".into(), json!(c.name));
    data.insert("description".into(), json!(c.description));
    data.insert("personality".into(), json!(c.personality));
    data.insert("scenario".into(), json!(c.scenario));
    data.insert("first_mes".into(), json!(c.first_mes));
    data.insert("mes_example".into(), json!(c.mes_example));
    data.insert("creator_notes".into(), json!(c.creator_notes));
    data.insert("system_prompt".into(), json!(c.system_prompt));
    data.insert("post_history_instructions".into(), json!(c.post_history_instructions));
    data.insert("alternate_greetings".into(), json!(c.alternate_greetings));
    data.insert("tags".into(), json!(c.tags));
    data.insert("creator".into(), json!(c.creator));
    data.insert("character_version".into(), json!(c.character_version));
    data.insert("extensions".into(), Value::Object(c.extensions.clone()));
    if let Some(book) = &c.character_book {
        data.insert("character_book".into(), book.clone());
    }
    // Preserve unknown fields (e.g. from V1 or custom top-level fields).
    for (k, v) in &c.unknown_fields {
        data.entry(k.clone()).or_insert_with(|| v.clone());
    }
    let mut root = Map::new();
    root.insert("spec".into(), json!(if c.spec.is_empty() { "chara_card_v2" } else { c.spec.as_str() }));
    root.insert(
        "spec_version".into(),
        json!(if c.spec_version.is_empty() { "2.0" } else { c.spec_version.as_str() }),
    );
    root.insert("data".into(), Value::Object(data));
    // Retain top-level unknown fields that aren't part of the V2 envelope.
    for (k, v) in &c.unknown_fields {
        if !root.contains_key(k) && !crate::is_v2_known_top_level(k) {
            root.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    Value::Object(root)
}

pub fn is_v2_known_top_level(k: &str) -> bool {
    matches!(
        k,
        "name" | "description" | "personality" | "scenario" | "first_mes" | "mes_example"
            | "creator_notes" | "system_prompt" | "post_history_instructions"
            | "alternate_greetings" | "tags" | "creator" | "character_version" | "extensions"
            | "character_book" | "avatar"
    )
}

/// Minimal transparent 1x1 PNG for avatar placeholder.
fn placeholder_png() -> Vec<u8> {
    // 1x1 RGBA dark pixel.
    let mut out = Vec::new();
    out.extend_from_slice(&PNG_SIGNATURE);
    let ihdr = [0u8, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0];
    out.extend_from_slice(&png_make_chunk(b"IHDR", &ihdr));
    let idat = [0x78u8, 0x9c, 0x63, 0x60, 0x60, 0x60, 0x00, 0x00, 0x00, 0x05, 0x00, 0x01];
    out.extend_from_slice(&png_make_chunk(b"IDAT", &idat));
    out.extend_from_slice(&png_make_chunk(b"IEND", &[]));
    out
}

/// Exports a character as PNG with embedded chara (V2) and ccv3 (V3) metadata.
pub fn export_card_png(c: &Character, avatar_png: Option<&[u8]>) -> AppResult<Vec<u8>> {
    let card = character_to_card_value(c);
    let json = serde_json::to_string(&card)?;
    let b64 = b64_encode(json.as_bytes());
    let base = match avatar_png {
        Some(bytes) if bytes.len() >= 8 && bytes[..8] == PNG_SIGNATURE => bytes.to_vec(),
        _ => placeholder_png(),
    };
    // Strip any pre-existing chara/ccv3 chunks by re-inserting; simplest is to keep existing and add ours last.
    let with_chara = png_insert_text(&base, "chara", &b64)?;
    // Also write ccv3 chunk with V3 envelope for tools that prefer it.
    let mut v3 = card.clone();
    if let Some(obj) = v3.as_object_mut() {
        obj.insert("spec".into(), json!("chara_card_v3"));
        obj.insert("spec_version".into(), json!("3.0"));
    }
    let v3_b64 = b64_encode(serde_json::to_string(&v3)?.as_bytes());
    let out = png_insert_text(&with_chara, "ccv3", &v3_b64)?;
    Ok(out)
}

/// Exports a CHARX archive containing card.json and optional avatar asset.
pub fn export_charx(c: &Character, avatar_png: Option<&[u8]>) -> AppResult<Vec<u8>> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let card = character_to_card_value(c);
        zip.start_file("card.json", opts).map_err(|e| AppError::Invalid(e.to_string()))?;
        use std::io::Write;
        zip.write_all(serde_json::to_string(&card)?.as_bytes())
            .map_err(|e| AppError::Invalid(e.to_string()))?;
        if let Some(png) = avatar_png {
            zip.start_file("assets/icon.png", opts).map_err(|e| AppError::Invalid(e.to_string()))?;
            zip.write_all(png).map_err(|e| AppError::Invalid(e.to_string()))?;
        }
        zip.finish().map_err(|e| AppError::Invalid(e.to_string()))?;
    }
    Ok(cursor.into_inner())
}

pub fn touch_character(c: &mut Character) {
    let now = now_ms();
    if c.created_at == 0 {
        c.created_at = now;
    }
    c.updated_at = now;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_v2_json_and_keeps_custom_fields() {
        let value = json!({
            "spec": "chara_card_v2",
            "spec_version": "2.0",
            "data": {
                "name": "Nova",
                "description": "A cartographer",
                "first_mes": "Hello",
                "alternate_greetings": ["Hi", "Yo"],
                "extensions": {
                    "regex_scripts": [{"scriptName": "fix", "findRegex": "/a/g", "replaceString": "b", "placement": [2]}],
                    "tavern_helper": {"scripts": [{"name": "counter", "content": "console.log(1)", "enabled": true}]},
                    "vendor_custom": {"nested": [1,2,3]}
                },
                "my_extra_field": "keep-me"
            },
            "top_extra": {"x": 1}
        });
        let c = character_from_value(&value).unwrap();
        assert_eq!(c.name, "Nova");
        assert_eq!(c.alternate_greetings.len(), 2);
        assert_eq!(c.regex_scripts.len(), 1);
        assert_eq!(c.scripts.len(), 1);
        assert_eq!(c.extensions["vendor_custom"]["nested"][2], 3);
        assert_eq!(c.unknown_fields["my_extra_field"], "keep-me");
        // Round trip
        let out = character_to_card_value(&c);
        assert_eq!(out["data"]["my_extra_field"], "keep-me");
        assert_eq!(out["data"]["extensions"]["vendor_custom"]["nested"][0], 1);
        assert_eq!(out["top_extra"]["x"], 1);
    }

    #[test]
    fn parses_v1_json() {
        let value = json!({"name": "Old", "description": "V1 card", "first_mes": "Hi"});
        let c = character_from_value(&value).unwrap();
        assert_eq!(c.name, "Old");
        assert_eq!(c.first_mes, "Hi");
    }

    #[test]
    fn png_roundtrip_and_chunk_crc() {
        let c = Character { name: "PNG Char".into(), description: "d".into(), ..Default::default() };
        let png = export_card_png(&c, None).unwrap();
        assert_eq!(png[..8], PNG_SIGNATURE);
        let imported = import_card_bytes(&png).unwrap();
        assert_eq!(imported.format, CardFormat::Png);
        assert_eq!(imported.character.name, "PNG Char");
    }

    #[test]
    fn charx_roundtrip() {
        let c = Character { name: "ZipChar".into(), ..Default::default() };
        let bytes = export_charx(&c, None).unwrap();
        let imported = import_card_bytes(&bytes).unwrap();
        assert_eq!(imported.format, CardFormat::Charx);
        assert_eq!(imported.character.name, "ZipChar");
    }

    #[test]
    fn embedded_book_converts_to_worldbook() {
        let value = json!({
            "spec": "chara_card_v2",
            "spec_version": "2.0",
            "data": {
                "name": "Lore Keeper",
                "character_book": {
                    "name": "Keepers Lore",
                    "entries": [{
                        "keys": ["tower"],
                        "content": "The tower is tall.",
                        "insertion_order": 50,
                        "enabled": true,
                        "extensions": {"position": 0, "depth": 4, "probability": 100, "useProbability": true}
                    }]
                }
            }
        });
        let c = character_from_value(&value).unwrap();
        let wb = embedded_worldbook(&c).unwrap();
        assert_eq!(wb.name, "Keepers Lore");
        assert_eq!(wb.entries[0].key[0], "tower");
        assert_eq!(wb.entries[0].order, 50);
    }
}
