//! Regex scheduling, caching, scope resolution, and Rust-native execution.
//!
//! The Rust engine handles standard regular expression semantics with a cache
//! and JS-style replacement expansion. Expressions that require JavaScript
//! lookaround or backreferences are flagged via [`RegexPlan::needs_js`] so the
//! WebView JavaScript engine can execute them with full fidelity.

use regex::Regex;
use rt_core::{AppError, AppResult, RegexScript};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParsedRegex {
    pub source: String,
    pub flags: String,
    pub global: bool,
}

impl ParsedRegex {
    /// Parses `/pattern/flags` form or bare pattern.
    pub fn parse(raw: &str) -> Self {
        let trimmed = raw.trim();
        if trimmed.starts_with('/') {
            // Find the last unescaped '/'.
            let bytes: Vec<char> = trimmed.chars().collect();
            let mut last_slash = None;
            for i in (1..bytes.len()).rev() {
                if bytes[i] == '/' && bytes[i - 1] != '\\' {
                    last_slash = Some(i);
                    break;
                }
            }
            if let Some(idx) = last_slash {
                let source: String = bytes[1..idx].iter().collect();
                let flags: String = bytes[idx + 1..].iter().collect();
                let global = flags.contains('g');
                return ParsedRegex { source, flags, global };
            }
        }
        ParsedRegex {
            source: trimmed.to_string(),
            flags: String::new(),
            global: false,
        }
    }

    pub fn needs_js(&self) -> bool {
        js_syntax_required(&self.source)
    }

    pub fn rust_flags(&self) -> String {
        let mut out = String::new();
        for f in self.flags.chars() {
            match f {
                'i' | 'm' | 's' | 'x' => out.push(f),
                'u' => out.push('u'),
                'g' => {}
                _ => {}
            }
        }
        out
    }
}

/// Returns true when the pattern uses constructs unsupported by the Rust regex crate
/// and requires JavaScript execution (lookaround, backreferences, etc.).
pub fn js_syntax_required(source: &str) -> bool {
    let chars: Vec<char> = source.chars().collect();
    let mut i = 0;
    let mut in_class = false;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            // Backreference \1..\9 or \k<name>
            if i + 1 < chars.len() {
                let n = chars[i + 1];
                if !in_class && (n.is_ascii_digit() && n != '0' || n == 'k') {
                    return true;
                }
            }
            i += 2;
            continue;
        }
        if c == '[' {
            in_class = true;
        } else if c == ']' {
            in_class = false;
        } else if !in_class && c == '(' && i + 1 < chars.len() && chars[i + 1] == '?' {
            if let Some(next) = chars.get(i + 2) {
                match next {
                    '=' | '!' => return true,
                    '<' => {
                        if let Some(after) = chars.get(i + 3) {
                            if *after == '=' || *after == '!' {
                                return true;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        i += 1;
    }
    false
}

/// Expands a JavaScript-style replacement string for a regex match.
pub fn expand_replacement(template: &str, haystack: &str, m: &regex::Captures<'_>) -> String {
    let whole = m.get(0).unwrap();
    let mut out = String::new();
    let chars: Vec<char> = template.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '$' && i + 1 < chars.len() {
            let n = chars[i + 1];
            match n {
                '$' => {
                    out.push('$');
                    i += 2;
                    continue;
                }
                '&' => {
                    out.push_str(whole.as_str());
                    i += 2;
                    continue;
                }
                '`' => {
                    out.push_str(&haystack[..whole.start()]);
                    i += 2;
                    continue;
                }
                '\'' => {
                    out.push_str(&haystack[whole.end()..]);
                    i += 2;
                    continue;
                }
                '<' => {
                    // $<name>
                    if let Some(close) = chars[i + 2..].iter().position(|&ch| ch == '>') {
                        let name: String = chars[i + 2..i + 2 + close].iter().collect();
                        if let Some(cap) = m.name(&name) {
                            out.push_str(cap.as_str());
                        }
                        i += 3 + close;
                        continue;
                    }
                }
                d if d.is_ascii_digit() => {
                    let mut num = d.to_digit(10).unwrap() as usize;
                    let mut consumed = 2;
                    // Two-digit group reference support.
                    if i + 2 < chars.len() && chars[i + 2].is_ascii_digit() {
                        let candidate = num * 10 + chars[i + 2].to_digit(10).unwrap() as usize;
                        if candidate <= m.len() - 1 {
                            num = candidate;
                            consumed = 3;
                        }
                    }
                    if let Some(cap) = m.get(num) {
                        out.push_str(cap.as_str());
                    }
                    i += consumed;
                    continue;
                }
                _ => {}
            }
        }
        // {{match}} macro support.
        if c == '{' && i + 8 < chars.len() {
            let candidate: String = chars[i..i + 9].iter().collect();
            if candidate == "{{match}}" {
                out.push_str(whole.as_str());
                i += 9;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

pub struct RegexEngine {
    cache: Mutex<HashMap<String, Regex>>,
}

impl Default for RegexEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl RegexEngine {
    pub fn new() -> Self {
        RegexEngine {
            cache: Mutex::new(HashMap::new()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Regex>> {
        match self.cache.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }

    pub fn compile(&self, parsed: &ParsedRegex) -> AppResult<Regex> {
        let key = format!("\u{1}{}\u{1}{}", parsed.rust_flags(), parsed.source);
        {
            let cache = self.lock();
            if let Some(re) = cache.get(&key) {
                return Ok(re.clone());
            }
        }
        let pattern = if parsed.rust_flags().is_empty() {
            parsed.source.clone()
        } else {
            format!("(?{}){}", parsed.rust_flags(), parsed.source)
        };
        let compiled = regex::RegexBuilder::new(&pattern)
            .size_limit(4 * 1024 * 1024)
            .build()
            .map_err(|e| AppError::Invalid(format!("regex compile failed: {e}")))?;
        let mut cache = self.lock();
        if cache.len() > 512 {
            cache.clear();
        }
        cache.insert(key, compiled.clone());
        Ok(compiled)
    }

    /// Applies one regex script's find/replace to `input`.
    ///
    /// Returns `Ok(None)` when the expression requires JS execution (caller should
    /// delegate to the JavaScript engine) or when the script is disabled.
    pub fn apply_script_value(
        &self,
        input: &str,
        find: &str,
        replace: &str,
        trim_strings: &[String],
        global_override: Option<bool>,
    ) -> AppResult<Option<String>> {
        let parsed = ParsedRegex::parse(find);
        if parsed.source.is_empty() {
            return Ok(Some(input.to_string()));
        }
        if parsed.needs_js() {
            return Ok(None);
        }
        let re = self.compile(&parsed)?;
        let global = global_override.unwrap_or(parsed.global);
        let replaced = if global {
            re.replace_all(input, |caps: &regex::Captures<'_>| expand_replacement(replace, input, caps))
                .into_owned()
        } else {
            re.replace(input, |caps: &regex::Captures<'_>| expand_replacement(replace, input, caps))
                .into_owned()
        };
        let mut result = replaced;
        for trim in trim_strings {
            if !trim.is_empty() {
                result = result.replace(trim, "");
            }
        }
        Ok(Some(result))
    }

    /// Runs all applicable scripts in order. Scripts needing JS are reported in
    /// `deferred` for the WebView layer.
    pub fn apply_scripts(
        &self,
        input: &str,
        scripts: &[RegexScript],
        placement: u8,
        depth: Option<i64>,
    ) -> AppResult<(String, Vec<RegexScript>)> {
        let mut text = input.to_string();
        let mut deferred = Vec::new();
        for script in self.filter_scripts(scripts, placement, depth) {
            let parsed = ParsedRegex::parse(&script.find_regex);
            if parsed.source.is_empty() {
                continue;
            }
            if parsed.needs_js() {
                deferred.push(script.clone());
                continue;
            }
            let re = self.compile(&parsed)?;
            let global = parsed.global;
            let replaced = if global {
                re.replace_all(&text, |caps: &regex::Captures<'_>| {
                    expand_replacement(&script.replace_string, &text, caps)
                })
                .into_owned()
            } else {
                re.replace(&text, |caps: &regex::Captures<'_>| {
                    expand_replacement(&script.replace_string, &text, caps)
                })
                .into_owned()
            };
            text = replaced;
            for trim in &script.trim_strings {
                if !trim.is_empty() {
                    text = text.replace(trim, "");
                }
            }
        }
        Ok((text, deferred))
    }

    /// Selects applicable scripts by placement + message depth + enabled state.
    pub fn filter_scripts<'a>(
        &self,
        scripts: &'a [RegexScript],
        placement: u8,
        depth: Option<i64>,
    ) -> Vec<&'a RegexScript> {
        scripts
            .iter()
            .filter(|s| !s.disabled)
            .filter(|s| s.has_placement(placement))
            .filter(|s| match depth {
                Some(d) => {
                    let above_min = s.min_depth.map(|v| d >= v).unwrap_or(true);
                    let below_max = s.max_depth.map(|v| d <= v).unwrap_or(true);
                    above_min && below_max
                }
                None => true,
            })
            .collect()
    }

    pub fn cache_len(&self) -> usize {
        self.lock().len()
    }
}

/// Convenience wrapper applying the whole script set and surfacing a conflict-free outcome.
pub fn strip_think_blocks(input: &str) -> String {
    // Remove common reasoning blocks emitted by R1-style models.
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("<think>") {
        out.push_str(&rest[..start]);
        let after = &rest[start + "<think>".len()..];
        match after.find("</think>") {
            Some(end) => rest = &after[end + "</think>".len()..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(find: &str, replace: &str) -> RegexScript {
        RegexScript {
            name: "t".into(),
            find_regex: find.into(),
            replace_string: replace.into(),
            ..Default::default()
        }
    }

    #[test]
    fn parses_slash_form_and_flags() {
        let p = ParsedRegex::parse("/hello\\s+world/gi");
        assert_eq!(p.source, "hello\\s+world");
        assert_eq!(p.flags, "gi");
        assert!(p.global);
        assert!(!p.needs_js());
    }

    #[test]
    fn detects_js_only_constructs() {
        assert!(js_syntax_required("foo(?=bar)"));
        assert!(js_syntax_required("(?<=x)y"));
        assert!(js_syntax_required("(a)\\1"));
        assert!(!js_syntax_required("(a)b"));
        assert!(!js_syntax_required("[\\1]"));
    }

    #[test]
    fn applies_global_and_group_replacement() {
        let engine = RegexEngine::new();
        let out = engine
            .apply_script_value("a1 b2", "/([a-z])(\\d)/g", "$2$1", &[], None)
            .unwrap()
            .unwrap();
        assert_eq!(out, "1a 2b");
    }

    #[test]
    fn trims_and_exposes_js_delegation() {
        let engine = RegexEngine::new();
        let out = engine
            .apply_script_value("xxhelloxx", "/hello/", "-[{{match}}]-", &["xx".into()], None)
            .unwrap()
            .unwrap();
        assert_eq!(out, "-[hello]-");
        let deferred = engine
            .apply_script_value("abc", "/(?<=a)b/", "X", &[], None)
            .unwrap();
        assert!(deferred.is_none());
    }

    #[test]
    fn placement_and_depth_filtering() {
        let engine = RegexEngine::new();
        let mut s = script("/a/", "b");
        s.placement = vec![RegexScript::PLACE_AI_OUTPUT];
        s.max_depth = Some(2);
        let scripts = vec![s];
        assert_eq!(engine.filter_scripts(&scripts, RegexScript::PLACE_AI_OUTPUT, Some(1)).len(), 1);
        assert_eq!(engine.filter_scripts(&scripts, RegexScript::PLACE_AI_OUTPUT, Some(5)).len(), 0);
        assert_eq!(engine.filter_scripts(&scripts, RegexScript::PLACE_USER_INPUT, Some(1)).len(), 0);
    }

    #[test]
    fn think_blocks_are_stripped() {
        assert_eq!(strip_think_blocks("a<think>secret</think>b"), "ab");
        assert_eq!(strip_think_blocks("plain"), "plain");
    }
}
