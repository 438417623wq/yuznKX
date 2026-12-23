//! Lightweight token estimation with a bounded cache.
//!
//! Exact tokenizer vocabularies are large; for budget enforcement we use a
//! CJK-aware heuristic that stays within a few percent for mixed text, while
//! keeping memory flat via a bounded LRU-style cache.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

const CACHE_CAP: usize = 4096;

#[derive(Default)]
struct Cache {
    map: HashMap<u64, usize>,
    order: Vec<u64>,
}

pub struct Tokenizer {
    cache: Mutex<Cache>,
}

impl Default for Tokenizer {
    fn default() -> Self {
        Self::new()
    }
}

impl Tokenizer {
    pub fn new() -> Self {
        Tokenizer {
            cache: Mutex::new(Cache::default()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Cache> {
        match self.cache.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }

    pub fn count(&self, text: &str) -> usize {
        if text.is_empty() {
            return 0;
        }
        let hash = fnv1a(text.as_bytes());
        {
            let cache = self.lock();
            if let Some(v) = cache.map.get(&hash) {
                return *v;
            }
        }
        let value = estimate_uncached(text);
        let mut cache = self.lock();
        if cache.map.len() >= CACHE_CAP {
            if let Some(oldest) = cache.order.first().copied() {
                cache.map.remove(&oldest);
                cache.order.remove(0);
            }
        }
        cache.map.insert(hash, value);
        cache.order.push(hash);
        value
    }

    pub fn clear_cache(&self) {
        let mut cache = self.lock();
        cache.map.clear();
        cache.order.clear();
    }

    /// Truncate `text` from the beginning so that it fits `budget` tokens.
    /// Returns the tail of the text (most recent content is kept).
    pub fn truncate_front_to_budget(&self, text: &str, budget: usize) -> String {
        if budget == 0 || text.is_empty() {
            return String::new();
        }
        if self.count(text) <= budget {
            return text.to_string();
        }
        // Binary search on char boundary from the front.
        let chars: Vec<char> = text.chars().collect();
        let mut lo = 0usize;
        let mut hi = chars.len();
        while lo < hi {
            let mid = (lo + hi) / 2;
            let candidate: String = chars[mid..].iter().collect();
            if self.count(&candidate) <= budget {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        chars[lo.min(chars.len())..].iter().collect()
    }

    /// Truncate `text` from the end so that it fits `budget` tokens.
    pub fn truncate_end_to_budget(&self, text: &str, budget: usize) -> String {
        if budget == 0 || text.is_empty() {
            return String::new();
        }
        if self.count(text) <= budget {
            return text.to_string();
        }
        let chars: Vec<char> = text.chars().collect();
        let mut lo = 0usize;
        let mut hi = chars.len();
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            let candidate: String = chars[..mid].iter().collect();
            if self.count(&candidate) <= budget {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        chars[..lo].iter().collect()
    }
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in bytes {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn estimate_uncached(text: &str) -> usize {
    let mut tokens = 0usize;
    let mut ascii_run = 0usize;
    let mut prev: Option<char> = None;
    for c in text.chars() {
        if c.is_ascii() {
            if c.is_whitespace() {
                if ascii_run > 0 {
                    tokens += (ascii_run + 3) / 4;
                    ascii_run = 0;
                }
                tokens += 1;
            } else {
                ascii_run += 1;
            }
        } else {
            if ascii_run > 0 {
                tokens += (ascii_run + 3) / 4;
                ascii_run = 0;
            }
            // CJK characters are roughly 1 token each; other non-ASCII 1.5.
            if is_cjk(c) {
                tokens += 1;
            } else {
                tokens += if c.is_whitespace() { 1 } else { 2 };
            }
        }
        prev = Some(c);
    }
    if ascii_run > 0 {
        tokens += (ascii_run + 3) / 4;
    }
    let _ = prev;
    tokens.max(if text.is_empty() { 0 } else { 1 })
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3000..=0x303F | 0x3040..=0x30FF |
        0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_ascii_and_cjk() {
        let t = Tokenizer::new();
        assert_eq!(t.count(""), 0);
        assert!(t.count("hello world") >= 2);
        assert_eq!(t.count("你好世界"), 4);
    }

    #[test]
    fn truncation_keeps_tail_within_budget() {
        let t = Tokenizer::new();
        let text = "one two three four five six seven eight nine ten";
        let out = t.truncate_front_to_budget(text, 4);
        assert!(t.count(&out) <= 4);
        assert!(text.ends_with(&out));
    }

    #[test]
    fn cache_returns_same_value() {
        let t = Tokenizer::new();
        let a = t.count("repeated text");
        let b = t.count("repeated text");
        assert_eq!(a, b);
    }
}
