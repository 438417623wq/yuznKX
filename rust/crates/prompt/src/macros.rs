//! SillyTavern macro substitution.

use rt_core::deterministic_unit;
use rt_regex_engine::strip_think_blocks;
use serde_json::Value;

/// Runtime context available to macro expansion.
pub trait MacroContext {
    fn var(&self, name: &str) -> Option<Value>;
    fn set_var(&self, name: &str, value: &str);
    fn global_var(&self, name: &str) -> Option<Value>;
    fn set_global_var(&self, name: &str, value: &str);
    /// Returns the next deterministic pseudo-random value in [0, 1).
    fn next_random(&self) -> f64 {
        0.5
    }
}

/// Simple in-memory context used by tests and previews.
#[derive(Default)]
pub struct MemoryMacroContext {
    pub vars: std::cell::RefCell<std::collections::HashMap<String, Value>>,
    pub globals: std::cell::RefCell<std::collections::HashMap<String, Value>>,
    pub seed: u64,
    pub rng_counter: std::cell::Cell<u64>,
}

impl MemoryMacroContext {
    pub fn new(seed: u64) -> Self {
        MemoryMacroContext {
            seed,
            ..Default::default()
        }
    }
    pub fn with_vars(vars: std::collections::HashMap<String, Value>) -> Self {
        MemoryMacroContext {
            vars: std::cell::RefCell::new(vars),
            ..Default::default()
        }
    }
    pub fn snapshot_vars(&self) -> std::collections::HashMap<String, Value> {
        self.vars.borrow().clone()
    }
}

impl MacroContext for MemoryMacroContext {
    fn var(&self, name: &str) -> Option<Value> {
        self.vars.borrow().get(name).cloned()
    }
    fn set_var(&self, name: &str, value: &str) {
        self.vars
            .borrow_mut()
            .insert(name.to_string(), Value::String(value.to_string()));
    }
    fn global_var(&self, name: &str) -> Option<Value> {
        self.globals.borrow().get(name).cloned()
    }
    fn set_global_var(&self, name: &str, value: &str) {
        self.globals
            .borrow_mut()
            .insert(name.to_string(), Value::String(value.to_string()));
    }
    fn next_random(&self) -> f64 {
        let c = self.rng_counter.get();
        self.rng_counter.set(c + 1);
        deterministic_unit(self.seed, c, 7)
    }
}

#[derive(Debug, Clone, Default)]
pub struct MacroFields {
    pub user: String,
    pub char: String,
    pub description: String,
    pub personality: String,
    pub scenario: String,
    pub persona: String,
    pub mes_examples: String,
    pub last_message: String,
    pub last_user_message: String,
    pub input: String,
    pub char_version: String,
    pub model: String,
}

fn stringify(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Expands macros in `text`. Unknown macros are left untouched (SillyTavern behavior).
pub fn expand(text: &str, fields: &MacroFields, ctx: &dyn MacroContext) -> String {
    // Iterative expansion supports nested macro values with a bounded depth.
    let mut current = text.to_string();
    for _ in 0..4 {
        let next = expand_once(&current, fields, ctx);
        if next == current {
            break;
        }
        current = next;
    }
    current
}

fn expand_once(text: &str, fields: &MacroFields, ctx: &dyn MacroContext) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'{' && bytes[i + 1] == b'{' {
            if let Some(rel_end) = text[i + 2..].find("}}") {
                let end = i + 2 + rel_end;
                let inner = &text[i + 2..end];
                // Nested macro support: if there's another "{{" inside, skip the outer.
                if inner.contains("{{") {
                    out.push('{');
                    i += 1;
                    continue;
                }
                let trimmed = inner.trim();
                if let Some(expanded) = eval_macro(trimmed, fields, ctx) {
                    out.push_str(&expanded);
                } else {
                    out.push_str(&text[i..end + 2]);
                }
                i = end + 2;
                continue;
            }
        }
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn eval_macro(inner: &str, fields: &MacroFields, ctx: &dyn MacroContext) -> Option<String> {
    let lower = inner.to_lowercase();
    let parts: Vec<&str> = inner.splitn(2, "::").collect();
    let head = parts[0].trim();
    let tail = parts.get(1).map(|s| s.trim());
    match head {
        "user" => Some(fields.user.clone()),
        "char" => Some(fields.char.clone()),
        "description" => Some(fields.description.clone()),
        "personality" => Some(fields.personality.clone()),
        "scenario" => Some(fields.scenario.clone()),
        "persona" => Some(fields.persona.clone()),
        "mesExamples" | "mes_example" => Some(fields.mes_examples.clone()),
        "lastMessage" => Some(fields.last_message.clone()),
        "lastUserMessage" => Some(fields.last_user_message.clone()),
        "input" => Some(fields.input.clone()),
        "charVersion" | "char_version" => Some(fields.char_version.clone()),
        "model" => Some(fields.model.clone()),
        "newline" => Some("\n".into()),
        "trim" => Some(tail.unwrap_or("").trim().to_string()),
        "reverse" => Some(tail.unwrap_or("").chars().rev().collect()),
        "noop" => Some(String::new()),
        "getvar" | "getchatvar" => {
            let name = tail?;
            Some(ctx.var(name).map(|v| stringify(&v)).unwrap_or_default())
        }
        "setvar" | "setchatvar" => {
            let (name, value) = tail?.split_once("::")?;
            let expanded = expand(value, fields, ctx);
            ctx.set_var(name, &expanded);
            Some(String::new())
        }
        "getglobalvar" => {
            let name = tail?;
            Some(ctx.global_var(name).map(|v| stringify(&v)).unwrap_or_default())
        }
        "setglobalvar" => {
            let (name, value) = tail?.split_once("::")?;
            let expanded = expand(value, fields, ctx);
            ctx.set_global_var(name, &expanded);
            Some(String::new())
        }
        "addvar" | "addchatvar" => {
            let (name, value) = tail?.split_once("::")?;
            let delta = expand(value, fields, ctx).trim().parse::<f64>().unwrap_or(0.0);
            let current = ctx
                .var(name)
                .map(|v| match v {
                    Value::Number(n) => n.as_f64().unwrap_or(0.0),
                    Value::String(s) => s.parse::<f64>().unwrap_or(0.0),
                    _ => 0.0,
                })
                .unwrap_or(0.0);
            let new_val = current + delta;
            let formatted = if (new_val.fract()).abs() < f64::EPSILON {
                format!("{}", new_val as i64)
            } else {
                format!("{new_val}")
            };
            ctx.set_var(name, &formatted);
            Some(formatted)
        }
        "random" => {
            let rest = tail?;
            let options: Vec<String> = split_args(rest, "::");
            if options.is_empty() {
                return Some(String::new());
            }
            let r = ctx.next_random();
            let idx = ((r * options.len() as f64) as usize).min(options.len() - 1);
            Some(options[idx].clone())
        }
        "roll" => {
            let spec = tail?;
            Some(roll_dice(spec, ctx))
        }
        "pick" => {
            let rest = tail?;
            let options: Vec<String> = split_args(rest, "::");
            if options.is_empty() {
                return Some(String::new());
            }
            let r = ctx.next_random();
            let idx = ((r * options.len() as f64) as usize).min(options.len() - 1);
            Some(options[idx].clone())
        }
        _ => {
            // Support {{var::name}} alias and case-insensitive common macros.
            if lower.starts_with("getvar::") {
                let name = &inner[inner.find("::").unwrap() + 2..];
                return Some(ctx.var(name.trim()).map(|v| stringify(&v)).unwrap_or_default());
            }
            None
        }
    }
}

fn split_args(s: &str, sep: &str) -> Vec<String> {
    s.split(sep).map(|p| p.to_string()).collect()
}

/// Rolls standard dice notation: NdM, NdM+K, NdM-K, d100.
pub fn roll_dice(spec: &str, ctx: &dyn MacroContext) -> String {
    let spec = spec.trim().to_lowercase();
    let (dice_part, modifier) = if let Some(pos) = spec.find(|c| c == '+' || c == '-') {
        let (a, b) = spec.split_at(pos);
        let m: i64 = b.parse().unwrap_or(0);
        (a.to_string(), m)
    } else {
        (spec.clone(), 0)
    };
    let (n, sides) = if let Some((a, b)) = dice_part.split_once('d') {
        let n: usize = if a.is_empty() { 1 } else { a.parse().unwrap_or(1) };
        let sides: u64 = b.parse().unwrap_or(20);
        (n.clamp(1, 100), sides.clamp(1, 1_000_000))
    } else {
        (1, 20)
    };
    let mut total: i64 = 0;
    for _ in 0..n {
        let r = ctx.next_random();
        let v = ((r * sides as f64).floor() as i64) + 1;
        total += v;
    }
    total += modifier;
    total.to_string()
}

/// Evaluates simple arithmetic expressions used by STscript conditionals.
pub fn eval_arith(expr: &str, ctx: &dyn MacroContext) -> Option<f64> {
    let expanded = expr.trim().to_string();
    let tokens: Vec<String> = tokenize_arith(&expanded);
    if tokens.is_empty() {
        return None;
    }
    let mut pos = 0usize;
    let val = parse_expr(&tokens, &mut pos, ctx)?;
    if pos < tokens.len() {
        return None;
    }
    Some(val)
}

fn tokenize_arith(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_whitespace() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else if "+-*/()".contains(c) {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            out.push(c.to_string());
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn parse_expr(tokens: &[String], pos: &mut usize, ctx: &dyn MacroContext) -> Option<f64> {
    let mut left = parse_term(tokens, pos, ctx)?;
    while *pos < tokens.len() {
        match tokens[*pos].as_str() {
            "+" => {
                *pos += 1;
                left += parse_term(tokens, pos, ctx)?;
            }
            "-" => {
                *pos += 1;
                left -= parse_term(tokens, pos, ctx)?;
            }
            _ => break,
        }
    }
    Some(left)
}

fn parse_term(tokens: &[String], pos: &mut usize, ctx: &dyn MacroContext) -> Option<f64> {
    let mut left = parse_factor(tokens, pos, ctx)?;
    while *pos < tokens.len() {
        match tokens[*pos].as_str() {
            "*" => {
                *pos += 1;
                left *= parse_factor(tokens, pos, ctx)?;
            }
            "/" => {
                *pos += 1;
                left /= parse_factor(tokens, pos, ctx)?;
            }
            _ => break,
        }
    }
    Some(left)
}

fn parse_factor(tokens: &[String], pos: &mut usize, ctx: &dyn MacroContext) -> Option<f64> {
    let tok = tokens.get(*pos)?;
    if tok == "(" {
        *pos += 1;
        let v = parse_expr(tokens, pos, ctx)?;
        if tokens.get(*pos).map(|s| s.as_str()) != Some(")") {
            return None;
        }
        *pos += 1;
        return Some(v);
    }
    if tok == "-" {
        *pos += 1;
        return Some(-parse_factor(tokens, pos, ctx)?);
    }
    *pos += 1;
    if let Ok(v) = tok.parse::<f64>() {
        return Some(v);
    }
    // Variable reference by name.
    if let Some(v) = ctx.var(tok) {
        return match v {
            Value::Number(n) => n.as_f64(),
            Value::String(s) => s.parse::<f64>().ok(),
            _ => None,
        };
    }
    None
}

/// Convenience: strip hidden reasoning blocks before prompt assembly.
pub fn sanitize_model_output(text: &str) -> String {
    strip_think_blocks(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fields() -> MacroFields {
        MacroFields {
            user: "Alder".into(),
            char: "Nova".into(),
            description: "A cartographer".into(),
            personality: "Curious".into(),
            scenario: "Forest".into(),
            last_message: "Hello there".into(),
            ..Default::default()
        }
    }

    #[test]
    fn expands_core_macros() {
        let ctx = MemoryMacroContext::new(1);
        let out = expand(
            "{{user}} meets {{char}} who is {{personality}} in {{scenario}}. Last: {{lastMessage}}",
            &fields(),
            &ctx,
        );
        assert_eq!(out, "Alder meets Nova who is Curious in Forest. Last: Hello there");
        let nested = expand("{{trim::  hi  }}|{{reverse::abc}}|{{newline}}x", &fields(), &ctx);
        assert_eq!(nested, "hi|cba|\nx");
    }

    #[test]
    fn variables_get_set_and_global() {
        let ctx = MemoryMacroContext::new(1);
        let out = expand("{{setvar::mood::calm}}{{getvar::mood}}", &fields(), &ctx);
        assert_eq!(out, "calm");
        let out = expand("{{setglobalvar::flags::1}}{{getglobalvar::flags}}", &fields(), &ctx);
        assert_eq!(out, "1");
        assert_eq!(ctx.var("mood"), Some(json!("calm")));
    }

    #[test]
    fn addvar_does_numeric_addition() {
        let ctx = MemoryMacroContext::new(1);
        let out = expand("{{setvar::hp::10}}{{addvar::hp::5}}", &fields(), &ctx);
        assert_eq!(out, "15");
    }

    #[test]
    fn random_roll_are_within_ranges() {
        let ctx = MemoryMacroContext::new(42);
        let out = expand("{{random::A::B::C}}", &fields(), &ctx);
        assert!(["A", "B", "C"].contains(&out.as_str()));
        let roll = expand("{{roll::1d100}}", &fields(), &ctx);
        let n: i64 = roll.parse().unwrap();
        assert!((1..=100).contains(&n));
    }

    #[test]
    fn unknown_macro_left_intact() {
        let ctx = MemoryMacroContext::new(1);
        assert_eq!(expand("{{unknown_macro}}", &fields(), &ctx), "{{unknown_macro}}");
    }

    #[test]
    fn arithmetic_evaluator_handles_precedence_and_vars() {
        let mut vars = std::collections::HashMap::new();
        vars.insert("hp".to_string(), json!(10));
        let ctx = MemoryMacroContext::with_vars(vars);
        assert_eq!(eval_arith("1 + 2 * 3", &ctx), Some(7.0));
        assert_eq!(eval_arith("(hp - 2) / 2", &ctx), Some(4.0));
        assert_eq!(eval_arith("hp + 5", &ctx), Some(15.0));
    }
}
