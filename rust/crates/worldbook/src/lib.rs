//! Worldbook activation engine: keyword/regex matching, recursion, sticky/cooldown/delay,
//! group competition, probability, and token budgeting.

use rt_core::{deterministic_unit, ChatMessage, Worldbook, WorldbookEntry};
use rt_tokenizer::Tokenizer;
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const POS_BEFORE_CHAR: i64 = 0;
pub const POS_AFTER_CHAR: i64 = 1;
pub const POS_AN_TOP: i64 = 2;
pub const POS_AN_BOTTOM: i64 = 3;
pub const POS_EM_TOP: i64 = 4;
pub const POS_EM_BOTTOM: i64 = 5;
pub const POS_AT_DEPTH: i64 = 6;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanOptions {
    /// Number of recent messages scanned for keywords.
    pub scan_depth: usize,
    /// Maximum recursion passes (0 disables recursion).
    pub max_recursion_steps: usize,
    /// Total token budget for activated entries (0 = unlimited).
    pub token_budget: usize,
    /// Max number of activated entries (0 = unlimited).
    pub max_entries: usize,
    /// Deterministic seed for probability / group weighting.
    pub seed: u64,
    /// Current chat turn index (used for timed effects).
    pub turn: i64,
    /// If true, do not apply probability (used by preview/debug? default false).
    pub ignore_probability: bool,
}

impl Default for ScanOptions {
    fn default() -> Self {
        ScanOptions {
            scan_depth: 4,
            max_recursion_steps: 2,
            token_budget: 0,
            max_entries: 0,
            seed: 0,
            turn: 0,
            ignore_probability: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EntryRuntimeState {
    #[serde(default)]
    pub sticky_until: Option<i64>,
    #[serde(default)]
    pub cooldown_until: Option<i64>,
    #[serde(default)]
    pub delay_until: Option<i64>,
    #[serde(default)]
    pub last_activated_turn: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorldbookState {
    /// key = "{book_id}:{uid}"
    #[serde(default)]
    pub entries: HashMap<String, EntryRuntimeState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivatedEntry {
    pub book_id: String,
    pub book_name: String,
    pub uid: i64,
    pub comment: String,
    pub content: String,
    pub position: i64,
    pub depth: i64,
    pub role: i64,
    pub order: i64,
    pub reason: String,
    pub recursive: bool,
    pub truncated: bool,
    pub tokens: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ActivationResult {
    pub entries: Vec<ActivatedEntry>,
    pub total_tokens: usize,
    pub budget: usize,
    pub truncated_count: usize,
    pub scanned_messages: usize,
    pub recursion_passes: usize,
    pub skipped_over_budget: usize,
}

pub struct WorldbookEngine {
    tokenizer: Tokenizer,
}

impl Default for WorldbookEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl WorldbookEngine {
    pub fn new() -> Self {
        WorldbookEngine {
            tokenizer: Tokenizer::new(),
        }
    }

    pub fn scan(
        &self,
        books: &[(String, Worldbook)],
        chat: &[ChatMessage],
        opts: &ScanOptions,
        state: &mut WorldbookState,
    ) -> ActivationResult {
        let mut result = ActivationResult {
            budget: opts.token_budget,
            ..Default::default()
        };
        // 1. Build scan buffer from the last `scan_depth` visible messages.
        let visible: Vec<&ChatMessage> = chat.iter().filter(|m| !m.hidden).collect();
        let start = visible.len().saturating_sub(opts.scan_depth);
        let window = &visible[start..];
        result.scanned_messages = window.len();
        let mut buffer = String::new();
        for m in window {
            buffer.push_str(&m.content);
            buffer.push('\n');
        }

        // 2. Flatten candidate entries.
        let mut candidates: Vec<(&str, &Worldbook, &WorldbookEntry)> = Vec::new();
        for (book_id, book) in books {
            for e in &book.entries {
                if e.disable || e.content.trim().is_empty() {
                    continue;
                }
                candidates.push((book_id.as_str(), book, e));
            }
        }

        let mut active_keys: HashSet<String> = HashSet::new();
        let mut active_groups: HashSet<String> = HashSet::new();
        let mut active: Vec<ActivatedEntry> = Vec::new();
        let mut recursion_seed_text = String::new();
        let mut pass = 0usize;

        loop {
            let mut triggered_now: Vec<(usize, String)> = Vec::new(); // candidate index, reason
            for (idx, (book_id, _book, entry)) in candidates.iter().enumerate() {
                let key = format!("{book_id}:{}", entry.uid);
                if active_keys.contains(&key) {
                    continue;
                }
                // Once a group has a winner, the remaining members stay inactive for this scan.
                if !entry.group.trim().is_empty() && !entry.group_override && active_groups.contains(&entry.group) {
                    continue;
                }
                let st = state.entries.get(&key).cloned().unwrap_or_default();
                // Timed effects.
                if let Some(until) = st.cooldown_until {
                    if opts.turn <= until {
                        continue;
                    }
                }
                if let Some(until) = st.delay_until {
                    if opts.turn <= until {
                        continue;
                    }
                }
                let sticky_active = st.sticky_until.map(|u| opts.turn <= u).unwrap_or(false);
                if sticky_active {
                    triggered_now.push((idx, "sticky".to_string()));
                    continue;
                }
                if entry.constant {
                    triggered_now.push((idx, "constant".to_string()));
                    continue;
                }
                if pass > 0 && entry.exclude_recursion {
                    continue;
                }
                let scan_text = if pass == 0 { buffer.as_str() } else { recursion_seed_text.as_str() };
                if matches_entry(entry, scan_text) {
                    triggered_now.push((idx, if pass == 0 { "keyword".to_string() } else { "recursion".to_string() }));
                }
            }

            if triggered_now.is_empty() {
                break;
            }

            // Group competition: entries sharing a non-empty group compete if group_override is set.
            let mut grouped: HashMap<String, Vec<(usize, String)>> = HashMap::new();
            let mut ungrouped: Vec<(usize, String)> = Vec::new();
            for item in triggered_now {
                let (_, _, entry) = candidates[item.0];
                if !entry.group.trim().is_empty() && !entry.group_override {
                    grouped.entry(entry.group.clone()).or_default().push(item);
                } else {
                    ungrouped.push(item);
                }
            }
            let mut chosen = ungrouped;
            for (group, members) in grouped {
                if members.len() == 1 {
                    chosen.extend(members);
                    continue;
                }
                // Weighted deterministic selection.
                let weights: Vec<i64> = members
                    .iter()
                    .map(|(i, _)| {
                        let w = candidates[*i].2.group_weight;
                        if w > 0 { w } else { 100 }
                    })
                    .collect();
                let total: i64 = weights.iter().sum();
                let pick_val = deterministic_unit(
                    opts.seed,
                    fnv1a(group.as_bytes()),
                    opts.turn as u64 + pass as u64,
                ) * total as f64;
                let mut acc = 0.0;
                let mut chosen_idx = 0usize;
                for (i, w) in weights.iter().enumerate() {
                    acc += *w as f64;
                    if pick_val < acc {
                        chosen_idx = i;
                        break;
                    }
                }
                chosen.push(members[chosen_idx].clone());
                let (_, _, win_entry) = candidates[members[chosen_idx].0];
                if !win_entry.group.trim().is_empty() {
                    active_groups.insert(win_entry.group.clone());
                }
            }

            for (idx, reason) in chosen {
                let (book_id, book, entry) = candidates[idx];
                let key = format!("{book_id}:{}", entry.uid);
                if !active_keys.insert(key.clone()) {
                    continue;
                }
                // Probability check.
                if !opts.ignore_probability && entry.use_probability {
                    let p = entry.probability_percent();
                    if p < 100 {
                        let roll = deterministic_unit(opts.seed, entry.uid as u64, opts.turn as u64) * 100.0;
                        if roll >= p as f64 {
                            // Failed probability roll: not activated this turn.
                            active_keys.remove(&key);
                            continue;
                        }
                    }
                }
                // Update runtime state.
                let st = state.entries.entry(key.clone()).or_default();
                st.last_activated_turn = Some(opts.turn);
                if entry.sticky > 0 {
                    st.sticky_until = Some(opts.turn + entry.sticky);
                }
                if entry.cooldown > 0 {
                    st.cooldown_until = Some(opts.turn + entry.cooldown);
                }
                if entry.delay > 0 {
                    st.delay_until = Some(opts.turn + entry.delay);
                }

                if !entry.prevent_recursion && !entry.exclude_recursion {
                    recursion_seed_text.push_str(&entry.content);
                    recursion_seed_text.push('\n');
                }
                active.push(ActivatedEntry {
                    book_id: book_id.to_string(),
                    book_name: book.name.clone(),
                    uid: entry.uid,
                    comment: entry.comment.clone(),
                    content: entry.content.clone(),
                    position: entry.position,
                    depth: entry.depth,
                    role: entry.role,
                    order: entry.order,
                    reason,
                    recursive: pass > 0,
                    truncated: false,
                    tokens: 0,
                });
            }

            pass += 1;
            if pass > opts.max_recursion_steps || recursion_seed_text.is_empty() {
                break;
            }
            // If no content contributed, stop after this pass.
            if pass == 1 {
                // Check whether there are any un-scanned entries that could match recursively.
                // Continue loop; it will exit naturally when triggered_now is empty.
            }
        }
        result.recursion_passes = pass.saturating_sub(1);

        // 3. Sort by order descending (higher order = included earlier, higher priority).
        active.sort_by(|a, b| b.order.cmp(&a.order).then(a.uid.cmp(&b.uid)));

        // 4. Max entries and token budget.
        let mut final_entries = Vec::new();
        let mut used = 0usize;
        for mut entry in active {
            if opts.max_entries > 0 && final_entries.len() >= opts.max_entries {
                result.skipped_over_budget += 1;
                continue;
            }
            let tokens = self.tokenizer.count(&entry.content);
            if opts.token_budget > 0 {
                let remaining = opts.token_budget.saturating_sub(used);
                if remaining == 0 {
                    result.skipped_over_budget += 1;
                    continue;
                }
                if tokens > remaining {
                    let truncated = self.tokenizer.truncate_end_to_budget(&entry.content, remaining);
                    if truncated.trim().is_empty() {
                        result.skipped_over_budget += 1;
                        continue;
                    }
                    entry.content = truncated;
                    entry.truncated = true;
                    entry.tokens = self.tokenizer.count(&entry.content);
                    used += entry.tokens;
                    result.truncated_count += 1;
                    final_entries.push(entry);
                    // Budget exhausted; remaining entries skipped.
                    continue;
                }
            }
            entry.tokens = tokens;
            used += tokens;
            final_entries.push(entry);
        }
        result.total_tokens = used;
        result.entries = final_entries;
        result
    }

    pub fn tokenizer(&self) -> &Tokenizer {
        &self.tokenizer
    }
}

pub fn matches_entry(entry: &WorldbookEntry, text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    let primary_keys: Vec<&str> = entry.key.iter().map(|s| s.as_str()).filter(|s| !s.trim().is_empty()).collect();
    if primary_keys.is_empty() {
        return false;
    }
    let primary_hit = primary_keys.iter().any(|k| key_matches(entry, k, text));
    if !primary_hit {
        return false;
    }
    if !entry.selective {
        return true;
    }
    let secondary: Vec<&str> = entry
        .keysecondary
        .iter()
        .map(|s| s.as_str())
        .filter(|s| !s.trim().is_empty())
        .collect();
    if secondary.is_empty() {
        return true;
    }
    let hits = secondary.iter().filter(|k| key_matches(entry, k, text)).count();
    match entry.selective_logic {
        0 => hits >= 1,               // AND ANY
        1 => hits < secondary.len(),  // NOT ALL
        2 => hits == 0,               // NOT ANY
        3 => hits == secondary.len(), // AND ALL
        _ => hits >= 1,
    }
}

pub fn key_matches(entry: &WorldbookEntry, key: &str, text: &str) -> bool {
    if entry.use_regex {
        let flags = if entry.case_sensitive.unwrap_or(false) { "" } else { "i" };
        let pattern = format!("(?{flags}){key}");
        if let Ok(re) = RegexBuilder::new(&pattern).size_limit(1024 * 1024).build() {
            return re.is_match(text);
        }
        return false;
    }
    let case_sensitive = entry.case_sensitive.unwrap_or(false);
    let whole_word = entry.match_whole_words.unwrap_or(true);
    let hay = if case_sensitive { text.to_string() } else { text.to_lowercase() };
    let needle = if case_sensitive { key.to_string() } else { key.to_lowercase() };
    if !whole_word || !needle.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c.is_whitespace()) {
        return hay.contains(&needle);
    }
    // ASCII word-boundary check for whole-word matching.
    let mut from = 0usize;
    while let Some(pos) = hay[from..].find(&needle) {
        let abs = from + pos;
        let before_ok = hay[..abs]
            .chars()
            .next_back()
            .map(|c| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(true);
        let end = abs + needle.len();
        let after_ok = hay[end..]
            .chars()
            .next()
            .map(|c| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(true);
        if before_ok && after_ok {
            return true;
        }
        from = abs + needle.len().max(1);
        if from >= hay.len() {
            break;
        }
    }
    false
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in bytes {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(uid: i64, keys: &[&str], content: &str) -> WorldbookEntry {
        WorldbookEntry {
            uid,
            key: keys.iter().map(|s| s.to_string()).collect(),
            content: content.into(),
            match_whole_words: Some(false),
            ..Default::default()
        }
    }

    fn msg(role: &str, content: &str) -> ChatMessage {
        ChatMessage {
            role: role.into(),
            content: content.into(),
            swipes: vec![content.into()],
            ..Default::default()
        }
    }

    #[test]
    fn keyword_and_constant_activation() {
        let engine = WorldbookEngine::new();
        let book = Worldbook {
            id: "b1".into(),
            name: "Lore".into(),
            entries: vec![
                entry(1, &["dragon"], "Dragons hoard gold."),
                WorldbookEntry {
                    uid: 2,
                    content: "Always here.".into(),
                    constant: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let chat = vec![msg("user", "I saw a dragon today")];
        let mut state = WorldbookState::default();
        let res = engine.scan(&[("b1".into(), book)], &chat, &ScanOptions::default(), &mut state);
        assert_eq!(res.entries.len(), 2);
        let ids: Vec<i64> = res.entries.iter().map(|e| e.uid).collect();
        assert!(ids.contains(&1) && ids.contains(&2));
    }

    #[test]
    fn selective_secondary_logic() {
        let mut e = entry(1, &["alpha"], "x");
        e.selective = true;
        e.keysecondary = vec!["beta".into()];
        e.selective_logic = 0; // AND ANY
        assert!(matches_entry(&e, "alpha beta"));
        assert!(!matches_entry(&e, "alpha only"));
        e.selective_logic = 2; // NOT ANY
        assert!(matches_entry(&e, "alpha only"));
        assert!(!matches_entry(&e, "alpha beta"));
        e.selective_logic = 3; // AND ALL
        e.keysecondary = vec!["beta".into(), "gamma".into()];
        assert!(matches_entry(&e, "alpha beta gamma"));
        assert!(!matches_entry(&e, "alpha beta"));
    }

    #[test]
    fn recursion_triggers_second_level_entries() {
        let engine = WorldbookEngine::new();
        let book = Worldbook {
            id: "b1".into(),
            name: "Lore".into(),
            entries: vec![
                entry(1, &["castle"], "The castle contains a hidden library."),
                entry(2, &["library"], "The library holds forbidden tomes."),
            ],
            ..Default::default()
        };
        let chat = vec![msg("user", "I approach the castle")];
        let mut state = WorldbookState::default();
        let res = engine.scan(
            &[("b1".into(), book)],
            &chat,
            &ScanOptions {
                max_recursion_steps: 2,
                ..Default::default()
            },
            &mut state,
        );
        assert_eq!(res.entries.len(), 2);
        assert!(res.entries.iter().any(|e| e.uid == 2 && e.recursive));
    }

    #[test]
    fn probability_is_deterministic() {
        let engine = WorldbookEngine::new();
        let mut e = entry(1, &["trigger"], "lucky");
        e.use_probability = true;
        e.probability = 50;
        let book = Worldbook { id: "b".into(), name: "b".into(), entries: vec![e], ..Default::default() };
        let chat = vec![msg("user", "trigger")];
        let mut hits = 0;
        for seed in 0..100u64 {
            let mut state = WorldbookState::default();
            let res = engine.scan(
                &[("b".into(), book.clone())],
                &chat,
                &ScanOptions { seed, ..Default::default() },
                &mut state,
            );
            if !res.entries.is_empty() {
                hits += 1;
            }
        }
        assert!(hits > 30 && hits < 70, "hits={hits}");
    }

    #[test]
    fn group_competition_selects_one_entry() {
        let engine = WorldbookEngine::new();
        let mut a = entry(1, &["rain"], "A rainy scene");
        a.group = "weather".into();
        a.group_weight = 100;
        let mut b = entry(2, &["rain"], "A sunny scene");
        b.group = "weather".into();
        b.group_weight = 100;
        let book = Worldbook { id: "b".into(), name: "b".into(), entries: vec![a, b], ..Default::default() };
        let chat = vec![msg("user", "rain")];
        for seed in 0..10 {
            let mut state = WorldbookState::default();
            let res = engine.scan(
                &[("b".into(), book.clone())],
                &chat,
                &ScanOptions { seed, ..Default::default() },
                &mut state,
            );
            assert_eq!(res.entries.len(), 1);
        }
    }

    #[test]
    fn sticky_keeps_entry_active_without_keywords() {
        let engine = WorldbookEngine::new();
        let mut e = entry(1, &["portal"], "A glowing portal remains open.");
        e.sticky = 3;
        let book = Worldbook { id: "b".into(), name: "b".into(), entries: vec![e], ..Default::default() };
        let mut state = WorldbookState::default();
        let chat1 = vec![msg("user", "I open the portal")];
        let r1 = engine.scan(&[("b".into(), book.clone())], &chat1, &ScanOptions { turn: 1, ..Default::default() }, &mut state);
        assert_eq!(r1.entries.len(), 1);
        let chat2 = vec![msg("user", "nothing relevant")];
        let r2 = engine.scan(&[("b".into(), book.clone())], &chat2, &ScanOptions { turn: 2, ..Default::default() }, &mut state);
        assert_eq!(r2.entries.len(), 1);
        assert_eq!(r2.entries[0].reason, "sticky");
        let r3 = engine.scan(&[("b".into(), book)], &chat2, &ScanOptions { turn: 6, ..Default::default() }, &mut state);
        assert_eq!(r3.entries.len(), 0);
    }

    #[test]
    fn token_budget_truncates_and_skips() {
        let engine = WorldbookEngine::new();
        let book = Worldbook {
            id: "b".into(),
            name: "b".into(),
            entries: vec![
                entry(1, &["a"], "one two three four five six seven eight nine ten"),
                entry(2, &["a"], "extra content"),
            ],
            ..Default::default()
        };
        let chat = vec![msg("user", "a")];
        let mut state = WorldbookState::default();
        let res = engine.scan(
            &[("b".into(), book)],
            &chat,
            &ScanOptions { token_budget: 5, ..Default::default() },
            &mut state,
        );
        assert!(res.total_tokens <= 5);
        assert!(res.entries.iter().any(|e| e.truncated));
    }

    #[test]
    fn whole_word_matching_respects_boundaries() {
        let mut e = entry(1, &["cat"], "meow");
        e.match_whole_words = Some(true);
        assert!(matches_entry(&e, "a cat sat"));
        assert!(!matches_entry(&e, "concatenate"));
    }
}
