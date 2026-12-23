//! Prompt assembly: combines character card, preset prompt manager, worldbook,
//! persona, chat history, macros, regex and token budgeting into a provider message list.

pub mod macros;

use macros::{expand, MacroContext, MacroFields};
use rt_core::{
    AppResult, Character, ChatMessage, Persona, RegexScript, Worldbook,
};
use rt_preset::{is_marker_identifier, ParsedPreset, PromptManagerItem, SamplingParams};
use rt_regex_engine::RegexEngine;
use rt_tokenizer::Tokenizer;
use rt_worldbook::{ActivatedEntry, ScanOptions, WorldbookEngine, WorldbookState};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptSegment {
    /// main | worldInfoBefore | charDescription | charPersonality | scenario |
    /// personaDescription | dialogueExamples | chatHistory | worldInfoAfter | jailbreak |
    /// authorNote | exampleMessages | injection | chat
    pub source: String,
    pub role: String,
    pub content: String,
    pub tokens: usize,
    pub truncated: bool,
    pub depth: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptPreview {
    pub segments: Vec<PromptSegment>,
    pub messages: Vec<PromptMessage>,
    pub activated_entries: Vec<ActivatedEntry>,
    pub total_tokens: usize,
    pub budget: usize,
    pub dropped_messages: usize,
    pub worldbook_tokens: usize,
    pub worldbook_truncated: usize,
    pub sampling: SamplingParams,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Injection {
    /// Optional identifier used for dedupe.
    pub id: String,
    pub role: String,
    pub content: String,
    /// None = appended to prompt near end; Some(n) = inject at chat depth n (0 = after last message).
    pub depth: Option<i64>,
    /// Where in relative order (lower first), only for non-depth injections.
    pub order: i64,
}

impl Default for Injection {
    fn default() -> Self {
        Injection {
            id: String::new(),
            role: "system".into(),
            content: String::new(),
            depth: None,
            order: 100,
        }
    }
}

pub struct PromptBuildInput<'a> {
    pub character: &'a Character,
    pub preset: Option<&'a ParsedPreset>,
    pub persona: Option<&'a Persona>,
    pub books: &'a [(String, Worldbook)],
    pub chat: &'a [ChatMessage],
    pub user_name: &'a str,
    pub model: &'a str,
    pub sampling: &'a SamplingParams,
    pub regex: Option<&'a RegexEngine>,
    pub regex_scripts: &'a [RegexScript],
    /// Worldbook runtime state (sticky/cooldown/delay); updated in place via Mutex.
    pub worldbook_state: &'a std::sync::Mutex<WorldbookState>,
    pub scan_options: &'a ScanOptions,
    pub injections: &'a [Injection],
    pub ctx: &'a dyn MacroContext,
}

pub struct PromptBuilder {
    tokenizer: Tokenizer,
    worldbook: WorldbookEngine,
}

impl Default for PromptBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl PromptBuilder {
    pub fn new() -> Self {
        PromptBuilder {
            tokenizer: Tokenizer::new(),
            worldbook: WorldbookEngine::new(),
        }
    }

    pub fn build(&self, input: &PromptBuildInput<'_>) -> AppResult<PromptPreview> {
        let mut wb_state = input
            .worldbook_state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let activation = self.worldbook.scan(input.books, input.chat, input.scan_options, &mut wb_state);
        *input
            .worldbook_state
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = wb_state;

        let mut fields = MacroFields {
            user: input.user_name.to_string(),
            char: input.character.name.clone(),
            description: input.character.description.clone(),
            personality: input.character.personality.clone(),
            scenario: input.character.scenario.clone(),
            persona: input
                .persona
                .map(|p| p.description.clone())
                .unwrap_or_default(),
            mes_examples: input.character.mes_example.clone(),
            last_message: input
                .chat
                .iter()
                .rev()
                .find(|m| !m.hidden)
                .map(|m| m.content.clone())
                .unwrap_or_default(),
            last_user_message: input
                .chat
                .iter()
                .rev()
                .find(|m| m.role == "user" && !m.hidden)
                .map(|m| m.content.clone())
                .unwrap_or_default(),
            input: String::new(),
            char_version: input.character.character_version.clone(),
            model: input.model.to_string(),
        };
        // The user's pending input is the last non-hidden message if it is a user message
        // and not yet answered; use it for {{input}}.
        if let Some(last) = input.chat.iter().rev().find(|m| !m.hidden) {
            if last.role == "user" {
                fields.input = last.content.clone();
            }
        }

        let budget = input.sampling.context_size.max(512) as usize;
        let reserve = input.sampling.max_tokens.max(64) as usize;
        let usable = budget.saturating_sub(reserve);

        let regex = input.regex;
        let apply_regex = |text: &str, placement: u8| -> String {
            if let Some(engine) = regex {
                match engine.apply_scripts(text, input.regex_scripts, placement, None) {
                    Ok((out, _deferred)) => out,
                    Err(_) => text.to_string(),
                }
            } else {
                text.to_string()
            }
        };

        // ---------------- Worldbook text by position ----------------
        let mut wb_before: Vec<String> = Vec::new();
        let mut wb_after: Vec<String> = Vec::new();
        let mut wb_an_top: Vec<String> = Vec::new();
        let mut wb_an_bottom: Vec<String> = Vec::new();
        let mut wb_em_top: Vec<String> = Vec::new();
        let mut wb_em_bottom: Vec<String> = Vec::new();
        // (depth, order, content)
        let mut wb_at_depth: Vec<(i64, i64, String)> = Vec::new();
        let mut worldbook_tokens = 0usize;
        for e in &activation.entries {
            let content = apply_regex(&e.content, RegexScript::PLACE_WORLD_INFO);
            let content = expand(&content, &fields, input.ctx);
            worldbook_tokens += e.tokens;
            match e.position {
                0 => wb_before.push(content),
                1 => wb_after.push(content),
                2 => wb_an_top.push(content),
                3 => wb_an_bottom.push(content),
                4 => wb_em_top.push(content),
                5 => wb_em_bottom.push(content),
                _ => wb_at_depth.push((e.depth, e.order, content)),
            }
        }
        let join = |v: &Vec<String>| v.join("\n");

        // ---------------- Prompt manager segments ----------------
        let default_prompts: Vec<PromptManagerItem> = default_prompt_items();
        let prompts: &[PromptManagerItem] = input
            .preset
            .map(|p| p.prompts.as_slice())
            .filter(|p| !p.is_empty())
            .unwrap_or(&default_prompts);
        let order: Vec<(String, bool)> = input
            .preset
            .filter(|p| !p.prompt_order.is_empty())
            .map(|p| {
                p.prompt_order
                    .iter()
                    .map(|o| (o.identifier.clone(), o.enabled))
                    .collect()
            })
            .unwrap_or_else(|| {
                prompts
                    .iter()
                    .map(|p| (p.identifier.clone(), p.enabled))
                    .collect()
            });

        // Marker values.
        let marker_content = |id: &str| -> String {
            match id {
                "worldInfoBefore" => join(&wb_before),
                "worldInfoAfter" => join(&wb_after),
                "charDescription" => {
                    if input.character.description.is_empty() {
                        String::new()
                    } else {
                        input.character.description.clone()
                    }
                }
                "charPersonality" => {
                    if input.character.personality.is_empty() {
                        String::new()
                    } else {
                        input.character.personality.clone()
                    }
                }
                "scenario" => {
                    if input.character.scenario.is_empty() {
                        String::new()
                    } else {
                        input.character.scenario.clone()
                    }
                }
                "personaDescription" => input
                    .persona
                    .map(|p| p.description.clone())
                    .unwrap_or_default(),
                "dialogueExamples" => {
                    if input.character.mes_example.is_empty() {
                        String::new()
                    } else {
                        input.character.mes_example.clone()
                    }
                }
                _ => String::new(),
            }
        };

        // Prefix stack (system-side segments before chat history), ordered.
        struct SysSeg {
            source: String,
            role: String,
            content: String,
            order_key: i64,
            seq: usize,
        }
        let mut prefix: Vec<SysSeg> = Vec::new();
        let mut suffix_after_history: Vec<SysSeg> = Vec::new();
        let mut example_block: Vec<SysSeg> = Vec::new();
        let mut seq = 0usize;
        let mut has_wi_before = false;
        let mut has_wi_after = false;

        for (pos, (identifier, enabled)) in order.iter().enumerate() {
            if !enabled {
                continue;
            }
            if identifier == "chatHistory" {
                continue;
            }
            // Find the prompt item definition.
            let item = prompts.iter().find(|p| &p.identifier == identifier);
            if let Some(item) = item {
                if !item.enabled && !item.marker {
                    continue;
                }
                if item.injection_position == 1 {
                    // Absolute depth injection; handled later against chat history.
                    let content = if item.marker {
                        marker_content(identifier)
                    } else {
                        item.content.clone()
                    };
                    if content.trim().is_empty() {
                        continue;
                    }
                    let content = expand(&apply_regex(&content, RegexScript::PLACE_SLASH_COMMAND), &fields, input.ctx);
                    wb_at_depth.push((item.injection_depth, item.injection_order, content));
                    continue;
                }
            }
            let (source, role, raw_content) = if let Some(item) = item {
                if is_marker_identifier(identifier) {
                    if identifier == "worldInfoBefore" {
                        has_wi_before = true;
                    } else if identifier == "worldInfoAfter" {
                        has_wi_after = true;
                    }
                    let content = marker_content(identifier);
                    if content.trim().is_empty() {
                        continue;
                    }
                    (identifier.clone(), item.role.clone(), content)
                } else if item.marker {
                    continue;
                } else {
                    if item.content.trim().is_empty() {
                        continue;
                    }
                    (
                        item.name.clone().if_empty(identifier),
                        item.role.clone(),
                        item.content.clone(),
                    )
                }
            } else if is_marker_identifier(identifier) {
                if identifier == "worldInfoBefore" {
                    has_wi_before = true;
                } else if identifier == "worldInfoAfter" {
                    has_wi_after = true;
                }
                let content = marker_content(identifier);
                if content.trim().is_empty() {
                    continue;
                }
                ("marker".into(), "system".into(), content)
            } else {
                continue;
            };
            let expanded = expand(&raw_content, &fields, input.ctx);
            let seg = SysSeg {
                source,
                role: if role.is_empty() { "system".into() } else { role },
                content: expanded,
                order_key: pos as i64,
                seq,
            };
            seq += 1;
            match identifier.as_str() {
                "worldInfoAfter" => suffix_after_history.push(seg),
                "dialogueExamples" => example_block.push(seg),
                _ => prefix.push(seg),
            }
        }

        // Ensure character fields are present even with custom presets missing markers.
        let has_char_desc = prefix.iter().any(|s| s.source == "charDescription")
            || prefix.iter().any(|s| s.content.contains(&input.character.description) && !input.character.description.is_empty());
        if !has_char_desc && !input.character.description.trim().is_empty() {
            let content = expand(&input.character.description, &fields, input.ctx);
            prefix.insert(
                prefix.len().min(2),
                SysSeg {
                    source: "charDescription".into(),
                    role: "system".into(),
                    content,
                    order_key: -1,
                    seq,
                },
            );
            seq += 1;
        }
        // Fallback: presets without worldInfo markers still include activated lorebook content.
        if !has_wi_before && !wb_before.is_empty() {
            prefix.push(SysSeg {
                source: "worldInfoBefore".into(),
                role: "system".into(),
                content: join(&wb_before),
                order_key: 1,
                seq,
            });
            seq += 1;
        }
        if !has_wi_after && !wb_after.is_empty() {
            suffix_after_history.push(SysSeg {
                source: "worldInfoAfter".into(),
                role: "system".into(),
                content: join(&wb_after),
                order_key: 1,
                seq,
            });
            seq += 1;
        }
        // Injections from scripts: non-depth appended to prefix (after main system).
        let mut script_injections: Vec<&Injection> = input
            .injections
            .iter()
            .filter(|i| i.depth.is_none() && !i.content.trim().is_empty())
            .collect();
        script_injections.sort_by_key(|i| i.order);
        for inj in script_injections {
            let content = expand(&inj.content, &fields, input.ctx);
            prefix.push(SysSeg {
                source: format!("injection:{}", inj.id),
                role: if inj.role.is_empty() { "system".into() } else { inj.role.clone() },
                content,
                order_key: i64::MAX - 1,
                seq,
            });
            seq += 1;
        }
        // Absolute depth script injections.
        for inj in input.injections.iter().filter(|i| i.depth.is_some() && !i.content.trim().is_empty()) {
            let content = expand(&inj.content, &fields, input.ctx);
            wb_at_depth.push((inj.depth.unwrap_or(0), inj.order, content));
        }

        prefix.sort_by_key(|s| (s.order_key, s.seq));
        suffix_after_history.sort_by_key(|s| (s.order_key, s.seq));
        example_block.sort_by_key(|s| (s.order_key, s.seq));

        let mut segments: Vec<PromptSegment> = Vec::new();
        let mut used_tokens = 0usize;
        let mut truncated_any = false;

        // Helper to push a prefix/suffix segment with budget enforcement.
        let push_segment = |segments: &mut Vec<PromptSegment>,
                                used: &mut usize,
                                source: &str,
                                role: &str,
                                content: String,
                                depth: Option<i64>,
                                allow_truncate: bool|
         -> bool {
            let mut content = content;
            let mut tokens = self.tokenizer.count(&content);
            let mut was_truncated = false;
            let remaining = usable.saturating_sub(*used);
            if tokens > remaining {
                if !allow_truncate || remaining == 0 {
                    return false;
                }
                content = self.tokenizer.truncate_end_to_budget(&content, remaining);
                tokens = self.tokenizer.count(&content);
                was_truncated = true;
            }
            *used += tokens;
            segments.push(PromptSegment {
                source: source.to_string(),
                role: role.to_string(),
                content,
                tokens,
                truncated: was_truncated,
                depth,
            });
            true
        };

        // 1. Prefix segments (system prompt + character + world info before etc.)
        for s in &prefix {
            if !push_segment(&mut segments, &mut used_tokens, &s.source, &s.role, s.content.clone(), None, true) {
                truncated_any = true;
            }
        }

        // Example messages (EMTop / EMBottom + dialogueExamples) are folded into prefix for chat models
        // where messages must alternate; they're inserted before history as a single system or example block.
        let mut example_text = String::new();
        for e in &wb_em_top {
            example_text.push_str(e);
            example_text.push('\n');
        }
        for s in &example_block {
            example_text.push_str(&s.content);
            example_text.push('\n');
        }

        // 2. Chat history: keep newest messages that fit budget.
        let visible_history: Vec<&ChatMessage> = input.chat.iter().filter(|m| !m.hidden).collect();
        // Reserve tokens for suffix (jailbreak / worldInfoAfter) so they aren't dropped first.
        let suffix_est: usize = suffix_after_history
            .iter()
            .map(|s| self.tokenizer.count(&s.content))
            .sum::<usize>()
            + wb_an_bottom.iter().map(|t| self.tokenizer.count(t)).sum::<usize>()
            + wb_an_top.iter().map(|t| self.tokenizer.count(t)).sum::<usize>();
        let history_budget = usable.saturating_sub(used_tokens).saturating_sub(suffix_est.min(usable / 4));

        // Determine the start index of history that fits.
        let mut kept: Vec<&ChatMessage> = Vec::new();
        let mut history_tokens = 0usize;
        for m in visible_history.iter().rev() {
            let tokens = self.tokenizer.count(&m.content) + 4; // per-message overhead
            if history_tokens + tokens > history_budget && !kept.is_empty() {
                break;
            }
            if tokens > history_budget && kept.is_empty() {
                // Single oversized message: truncate it.
                kept.push(m);
                break;
            }
            kept.push(m);
            history_tokens += tokens;
        }
        kept.reverse();
        let dropped_messages = visible_history.len().saturating_sub(kept.len());

        // 3. Absolute depth injections & wb_at_depth: build final ordered chat entries with depth markers.
        // Depth 0 = after the last history message, depth 1 = before the last message, etc.
        // Sort ascending by depth so deeper insertions are placed earlier.
        let mut depth_items: Vec<(i64, i64, String)> = wb_at_depth.clone();
        if !wb_an_top.is_empty() {
            depth_items.push((1, 0, join(&wb_an_top)));
        }
        if !wb_an_bottom.is_empty() {
            depth_items.push((0, 0, join(&wb_an_bottom)));
        }
        depth_items.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));

        // Build per-message insertion lists: key = number of messages that come AFTER the insertion.
        // depth 0 => after all messages; depth 1 => before last message (after N-1 messages).
        let history_len = kept.len();
        let mut after_count_map: std::collections::BTreeMap<i64, Vec<(i64, String)>> = std::collections::BTreeMap::new();
        for (depth, order, content) in depth_items {
            let after_count = depth.clamp(0, history_len as i64);
            after_count_map.entry(after_count).or_default().push((order, content));
        }

        // Emit examples first if any.
        if !example_text.trim().is_empty() {
            if !push_segment(&mut segments, &mut used_tokens, "dialogueExamples", "system", example_text.trim().to_string(), None, true) {
                truncated_any = true;
            }
        }

        // Emit history with injections.
        let mut used_history_budget = 0usize;
        let total_hist = kept.len();
        for (i, m) in kept.iter().enumerate() {
            // Insert items that go after this message: after_count == total_hist - 1 - i
            let after_count = (total_hist - 1 - i) as i64;
            if let Some(items) = after_count_map.remove(&(after_count + 1)) {
                // These are placed immediately before message i (i.e., after i messages preceding).
                for (_, content) in sort_items(items) {
                    let _ = push_segment(
                        &mut segments,
                        &mut used_tokens,
                        "injection",
                        "system",
                        content,
                        Some(after_count + 1),
                        true,
                    );
                }
            }
            let mut content = m.content.clone();
            let tokens = self.tokenizer.count(&content) + 4;
            let remaining = usable.saturating_sub(used_tokens);
            let mut was_truncated = false;
            if tokens > remaining {
                // Truncate tail of message if needed.
                let allowance = remaining.saturating_sub(4);
                content = self.tokenizer.truncate_front_to_budget(&content, allowance);
                if content.is_empty() && used_history_budget > 0 {
                    // Skip if fully exhausted.
                    continue;
                }
                was_truncated = true;
                truncated_any = true;
            }
            let final_tokens = self.tokenizer.count(&content);
            used_tokens += final_tokens + 4;
            used_history_budget += final_tokens;
            segments.push(PromptSegment {
                source: format!("chat:{}:{}", i, m.role),
                role: m.role.clone(),
                content,
                tokens: final_tokens,
                truncated: was_truncated,
                depth: None,
            });
        }
        // Any injections after the last message (depth 0).
        if let Some(items) = after_count_map.remove(&0) {
            for (_, content) in sort_items(items) {
                let _ = push_segment(&mut segments, &mut used_tokens, "injection", "system", content, Some(0), true);
            }
        }

        // 4. Suffix: worldInfoAfter, example bottom, jailbreak.
        for s in &suffix_after_history {
            if !push_segment(&mut segments, &mut used_tokens, &s.source, &s.role, s.content.clone(), None, true) {
                truncated_any = true;
            }
        }
        let mut em_bottom_text = String::new();
        for e in &wb_em_bottom {
            em_bottom_text.push_str(e);
            em_bottom_text.push('\n');
        }
        if !em_bottom_text.trim().is_empty() {
            let _ = push_segment(&mut segments, &mut used_tokens, "exampleMessages", "system", em_bottom_text.trim().to_string(), None, true);
        }

        // 5. Convert segments to provider messages; merge consecutive same-role segments.
        let mut messages: Vec<PromptMessage> = Vec::new();
        for seg in &segments {
            let role = normalize_role(&seg.role);
            if let Some(last) = messages.last_mut() {
                if last.role == role {
                    if !last.content.is_empty() {
                        last.content.push('\n');
                    }
                    last.content.push_str(&seg.content);
                    continue;
                }
            }
            messages.push(PromptMessage {
                role,
                content: seg.content.clone(),
            });
        }

        let _ = truncated_any;
        Ok(PromptPreview {
            total_tokens: used_tokens,
            budget,
            dropped_messages,
            worldbook_tokens,
            worldbook_truncated: activation.truncated_count,
            activated_entries: activation.entries,
            segments,
            messages,
            sampling: input.sampling.clone(),
        })
    }
}

fn sort_items(mut items: Vec<(i64, String)>) -> Vec<(i64, String)> {
    items.sort_by_key(|(o, _)| *o);
    items
}

fn normalize_role(role: &str) -> String {
    match role.trim().to_lowercase().as_str() {
        "user" | "human" => "user".into(),
        "assistant" | "ai" | "char" => "assistant".into(),
        _ => "system".into(),
    }
}

trait IfEmpty {
    fn if_empty(self, fallback: &str) -> String;
}
impl IfEmpty for String {
    fn if_empty(self, fallback: &str) -> String {
        if self.trim().is_empty() {
            fallback.to_string()
        } else {
            self
        }
    }
}

/// SillyTavern-like default prompt stack when no preset is selected.
pub fn default_prompt_items() -> Vec<PromptManagerItem> {
    let item = |id: &str, name: &str, role: &str, content: &str, marker: bool| PromptManagerItem {
        identifier: id.into(),
        name: name.into(),
        role: role.into(),
        content: content.into(),
        marker,
        enabled: true,
        ..Default::default()
    };
    vec![
        item("main", "Main Prompt", "system", "Write {{char}}'s next reply in a fictional chat between {{char}} and {{user}}. Write 1 reply only in internet RP style, italicize actions, and avoid quotation marks. Use markdown. Be proactive, creative, and drive the plot and conversation forward. Write at least 1 paragraph, up to 4. Always stay in character and avoid repetition.", false),
        item("worldInfoBefore", "World Info (before)", "system", "", true),
        item("charDescription", "Char Description", "system", "", true),
        item("charPersonality", "Char Personality", "system", "", true),
        item("scenario", "Scenario", "system", "", true),
        item("personaDescription", "Persona Description", "system", "", true),
        item("dialogueExamples", "Chat Examples", "system", "", true),
        item("chatHistory", "Chat History", "system", "", true),
        item("worldInfoAfter", "World Info (after)", "system", "", true),
        item("jailbreak", "Post-History Instructions", "system", "{{post_history_instructions}}", false),
    ]
}

/// Convenience: builds prompt with a freshly defaulted worldbook state (for previews).
pub fn build_preview(input: &PromptBuildInput<'_>) -> AppResult<PromptPreview> {
    let builder = PromptBuilder::new();
    builder.build(input)
}

#[cfg(test)]
mod tests {
    use super::macros::MemoryMacroContext;
    use super::*;
    use rt_core::WorldbookEntry;
    use serde_json::json;

    fn character() -> Character {
        Character {
            name: "Nova".into(),
            description: "Nova is a cartographer.".into(),
            personality: "Curious".into(),
            scenario: "A forest camp".into(),
            first_mes: "Welcome, traveler.".into(),
            ..Default::default()
        }
    }

    fn chat(n: usize) -> Vec<ChatMessage> {
        let mut out = vec![ChatMessage {
            role: "assistant".into(),
            content: "Welcome, traveler.".into(),
            ..Default::default()
        }];
        for i in 0..n {
            out.push(ChatMessage {
                role: if i % 2 == 0 { "user".into() } else { "assistant".into() },
                content: format!("message {i}"),
                ..Default::default()
            });
        }
        out
    }

    #[test]
    fn default_stack_contains_character_and_history() {
        let ch = character();
        let msgs = chat(3);
        let wb_state = std::sync::Mutex::new(WorldbookState::default());
        let ctx = MemoryMacroContext::new(1);
        let sampling = SamplingParams::defaults();
        let scan = ScanOptions::default();
        let builder = PromptBuilder::new();
        let preview = builder
            .build(&PromptBuildInput {
                character: &ch,
                preset: None,
                persona: None,
                books: &[],
                chat: &msgs,
                user_name: "Alder",
                model: "test-model",
                sampling: &sampling,
                regex: None,
                regex_scripts: &[],
                worldbook_state: &wb_state,
                scan_options: &scan,
                injections: &[],
                ctx: &ctx,
            })
            .unwrap();
        assert!(preview.messages.len() >= 3);
        assert!(preview.messages.iter().any(|m| m.content.contains("Nova is a cartographer.")));
        assert!(preview.messages.iter().any(|m| m.role == "user" && m.content == "message 2"));
        assert_eq!(preview.dropped_messages, 0);
    }

    #[test]
    fn worldbook_positions_and_depth_injection() {
        let ch = character();
        let msgs = chat(2);
        let mut e = WorldbookEntry {
            uid: 1,
            key: vec!["traveler".into()],
            content: "World info before here.".into(),
            position: 0,
            order: 100,
            match_whole_words: Some(false),
            ..Default::default()
        };
        let e2 = WorldbookEntry {
            uid: 2,
            content: "Injected at depth 0.".into(),
            position: 6,
            depth: 0,
            order: 100,
            constant: true,
            ..Default::default()
        };
        e.constant = false;
        let book = Worldbook { id: "b".into(), name: "Lore".into(), entries: vec![e, e2], ..Default::default() };
        let wb_state = std::sync::Mutex::new(WorldbookState::default());
        let ctx = MemoryMacroContext::new(1);
        let sampling = SamplingParams::defaults();
        let scan = ScanOptions::default();
        let builder = PromptBuilder::new();
        let preview = builder
            .build(&PromptBuildInput {
                character: &ch,
                preset: None,
                persona: None,
                books: &[("b".into(), book)],
                chat: &msgs,
                user_name: "Alder",
                model: "m",
                sampling: &sampling,
                regex: None,
                regex_scripts: &[],
                worldbook_state: &wb_state,
                scan_options: &scan,
                injections: &[],
                ctx: &ctx,
            })
            .unwrap();
        assert_eq!(preview.activated_entries.len(), 2);
        let sys_text: String = preview.messages.iter().filter(|m| m.role == "system").map(|m| m.content.clone()).collect::<Vec<_>>().join("\n");
        assert!(sys_text.contains("World info before here."));
        let last = preview.messages.last().unwrap();
        assert!(last.content.contains("Injected at depth 0."));
    }

    #[test]
    fn budget_drops_oldest_messages() {
        let ch = character();
        let long_msgs: Vec<ChatMessage> = (0..40)
            .map(|i| ChatMessage {
                role: if i % 2 == 0 { "user".into() } else { "assistant".into() },
                content: format!("message number {i} with a fairly long sentence to consume tokens quickly"),
                ..Default::default()
            })
            .collect();
        let wb_state = std::sync::Mutex::new(WorldbookState::default());
        let ctx = MemoryMacroContext::new(1);
        let mut sampling = SamplingParams::defaults();
        sampling.context_size = 1024;
        sampling.max_tokens = 128;
        let scan = ScanOptions::default();
        let builder = PromptBuilder::new();
        let preview = builder
            .build(&PromptBuildInput {
                character: &ch,
                preset: None,
                persona: None,
                books: &[],
                chat: &long_msgs,
                user_name: "Alder",
                model: "m",
                sampling: &sampling,
                regex: None,
                regex_scripts: &[],
                worldbook_state: &wb_state,
                scan_options: &scan,
                injections: &[],
                ctx: &ctx,
            })
            .unwrap();
        assert!(preview.dropped_messages > 0);
        assert!(preview.total_tokens <= preview.budget);
        assert!(preview.messages.iter().any(|m| m.content.contains("message number 39")));
    }

    #[test]
    fn custom_preset_order_is_respected() {
        let ch = character();
        let msgs = chat(1);
        let raw = json!({
            "temperature": 0.7,
            "prompts": [
                {"identifier": "main", "name": "Main", "role": "system", "content": "SYSTEM-A", "enabled": true},
                {"identifier": "custom1", "name": "Custom", "role": "system", "content": "SYSTEM-B {{char}}", "enabled": true},
                {"identifier": "chatHistory", "name": "History", "marker": true, "enabled": true}
            ],
            "prompt_order": [{"character_id": 100001, "order": [
                {"identifier": "main", "enabled": true},
                {"identifier": "custom1", "enabled": true},
                {"identifier": "chatHistory", "enabled": true}
            ]}]
        });
        let parsed = rt_preset::parse_preset_value(&raw).unwrap();
        let wb_state = std::sync::Mutex::new(WorldbookState::default());
        let ctx = MemoryMacroContext::new(1);
        let sampling = parsed.sampling.clone();
        let scan = ScanOptions::default();
        let builder = PromptBuilder::new();
        let preview = builder
            .build(&PromptBuildInput {
                character: &ch,
                preset: Some(&parsed),
                persona: None,
                books: &[],
                chat: &msgs,
                user_name: "Alder",
                model: "m",
                sampling: &sampling,
                regex: None,
                regex_scripts: &[],
                worldbook_state: &wb_state,
                scan_options: &scan,
                injections: &[],
                ctx: &ctx,
            })
            .unwrap();
        let sys = &preview.messages[0].content;
        let a = sys.find("SYSTEM-A").unwrap();
        let b = sys.find("SYSTEM-B Nova").unwrap();
        assert!(a < b);
    }
}

