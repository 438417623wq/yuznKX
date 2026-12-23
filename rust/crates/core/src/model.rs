use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Preserve unknown top-level character card fields for round-trip export.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Character {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub personality: String,
    #[serde(default)]
    pub scenario: String,
    #[serde(default, rename = "first_mes")]
    pub first_mes: String,
    #[serde(default, rename = "mes_example")]
    pub mes_example: String,
    #[serde(default, rename = "system_prompt")]
    pub system_prompt: String,
    #[serde(default, rename = "post_history_instructions")]
    pub post_history_instructions: String,
    #[serde(default, rename = "alternate_greetings")]
    pub alternate_greetings: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub creator: String,
    #[serde(default, rename = "character_version")]
    pub character_version: String,
    #[serde(default, rename = "creator_notes")]
    pub creator_notes: String,
    #[serde(default)]
    pub avatar: Option<String>,
    /// Embedded lorebook payload (raw JSON from character_book or character_book extension).
    #[serde(default, rename = "character_book", skip_serializing_if = "Option::is_none")]
    pub character_book: Option<Value>,
    /// Embedded regex scripts from extensions.regex_scripts.
    #[serde(default, rename = "regex_scripts")]
    pub regex_scripts: Vec<RegexScript>,
    /// Embedded TavernHelper-style scripts from extensions.tavern_helper / scripts.
    #[serde(default)]
    pub scripts: Vec<CardScript>,
    /// Full extensions object as imported (unknown keys retained).
    #[serde(default)]
    pub extensions: Map<String, Value>,
    /// Unknown top-level fields retained verbatim.
    #[serde(default)]
    pub unknown_fields: Map<String, Value>,
    #[serde(default)]
    pub spec: String,
    #[serde(default)]
    pub spec_version: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CardScript {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub global: bool,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub info: String,
    #[serde(default)]
    pub extra: Map<String, Value>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ChatSession {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub character_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub user_persona_id: Option<String>,
    #[serde(default)]
    pub preset_id: Option<String>,
    #[serde(default)]
    pub worldbook_ids: Vec<String>,
    #[serde(default)]
    pub active_branch_id: Option<String>,
    #[serde(default)]
    pub preview: String,
    #[serde(default)]
    pub message_count: i32,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ChatMessage {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub branch_id: String,
    /// user | assistant | system
    #[serde(default)]
    pub role: String,
    /// Active swipe text (denormalized for fast list rendering).
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub swipes: Vec<String>,
    #[serde(default)]
    pub swipe_id: usize,
    /// Floor-scoped variables (JSON object), isolated per swipe.
    #[serde(default)]
    pub variables: Value,
    #[serde(default)]
    pub variables_by_swipe: Vec<Value>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ChatBranch {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub parent_message_id: Option<String>,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Persona {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Preset {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// Structured prompt manager prompts + sampling params.
    #[serde(default)]
    pub data: Value,
    /// Verbatim original JSON for lossless export.
    #[serde(default)]
    pub raw: Value,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Worldbook {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub entries: Vec<WorldbookEntry>,
    /// Verbatim source object for round-trip.
    #[serde(default)]
    pub raw: Value,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorldbookEntry {
    #[serde(default)]
    pub uid: i64,
    #[serde(default)]
    pub key: Vec<String>,
    #[serde(default)]
    pub keysecondary: Vec<String>,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub constant: bool,
    #[serde(default)]
    pub selective: bool,
    #[serde(default)]
    pub order: i64,
    #[serde(default)]
    pub position: i64,
    #[serde(default)]
    pub depth: i64,
    #[serde(default)]
    pub probability: i64,
    #[serde(default)]
    pub use_probability: bool,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub group_override: bool,
    #[serde(default)]
    pub group_weight: i64,
    #[serde(default)]
    pub sticky: i64,
    #[serde(default)]
    pub cooldown: i64,
    #[serde(default)]
    pub delay: i64,
    #[serde(default)]
    pub disable: bool,
    #[serde(default)]
    pub exclude_recursion: bool,
    #[serde(default)]
    pub prevent_recursion: bool,
    #[serde(default)]
    pub delay_until_recursion: bool,
    #[serde(default)]
    pub scan_depth: Option<i64>,
    #[serde(default)]
    pub case_sensitive: Option<bool>,
    #[serde(default)]
    pub match_whole_words: Option<bool>,
    #[serde(default)]
    pub use_regex: bool,
    #[serde(default)]
    pub selective_logic: i64,
    #[serde(default)]
    pub role: i64,
    #[serde(default)]
    pub vectorized: bool,
    #[serde(default)]
    pub display_index: i64,
    #[serde(default)]
    pub extra: Map<String, Value>,
}

impl WorldbookEntry {
    pub fn probability_percent(&self) -> i64 {
        if self.probability <= 0 {
            100
        } else {
            self.probability
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RegexScript {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub find_regex: String,
    #[serde(default)]
    pub replace_string: String,
    /// Array of placement codes: 1=user_input,2=ai_output,3=slash_command,5=world_info,6=markdown_display
    #[serde(default)]
    pub placement: Vec<u8>,
    /// 0=global, 1=character, 2=preset
    #[serde(default)]
    pub scope: u8,
    #[serde(default)]
    pub character_id: Option<String>,
    #[serde(default)]
    pub preset_id: Option<String>,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub run_on_edit: bool,
    #[serde(default)]
    pub substitute_regex: bool,
    #[serde(default)]
    pub min_depth: Option<i64>,
    #[serde(default)]
    pub max_depth: Option<i64>,
    #[serde(default)]
    pub trim_strings: Vec<String>,
    #[serde(default)]
    pub raw: Value,
}

impl RegexScript {
    pub const PLACE_USER_INPUT: u8 = 1;
    pub const PLACE_AI_OUTPUT: u8 = 2;
    pub const PLACE_SLASH_COMMAND: u8 = 3;
    pub const PLACE_WORLD_INFO: u8 = 5;
    pub const PLACE_MARKDOWN_DISPLAY: u8 = 6;

    pub fn has_placement(&self, place: u8) -> bool {
        self.placement.is_empty() || self.placement.contains(&place)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConnectionProfile {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// openai | anthropic | custom
    #[serde(default)]
    pub api_type: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub temperature: f64,
    #[serde(default)]
    pub top_p: f64,
    #[serde(default)]
    pub max_tokens: i64,
    #[serde(default)]
    pub context_size: i64,
    #[serde(default)]
    pub stream: bool,
    #[serde(default)]
    pub extra_headers: Map<String, Value>,
    #[serde(default)]
    pub extra_body: Map<String, Value>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppSettings {
    #[serde(default)]
    pub theme: String,
    #[serde(default)]
    pub font_size: f64,
    #[serde(default)]
    pub background: String,
    #[serde(default)]
    pub message_style: String,
    #[serde(default)]
    pub active_persona_id: Option<String>,
    #[serde(default)]
    pub active_preset_id: Option<String>,
    #[serde(default)]
    pub active_connection_id: Option<String>,
    #[serde(default)]
    pub active_worldbook_ids: Vec<String>,
    #[serde(default)]
    pub user_name: String,
    #[serde(default)]
    pub compat_mode: bool,
    #[serde(default)]
    pub extra: Map<String, Value>,
}

impl AppSettings {
    pub fn defaults() -> Self {
        AppSettings {
            theme: "dark".into(),
            font_size: 16.0,
            background: "".into(),
            message_style: "bubble".into(),
            user_name: crate::DEFAULT_USER_NAME.into(),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GlobalVariable {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub value: Value,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ScopedVariable {
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub owner_id: String,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub value: Value,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatListPage {
    pub messages: Vec<ChatMessage>,
    pub total: i64,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerationResult {
    pub session_id: String,
    pub message_id: String,
    pub content: String,
    pub finish_reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionTestResult {
    pub ok: bool,
    pub message: String,
    pub latency_ms: i64,
    pub model_count: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ImportReport {
    pub kind: String,
    pub imported: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
    pub details: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BackupPayload {
    pub version: u32,
    pub exported_at: i64,
    pub characters: Vec<Character>,
    pub sessions: Vec<ChatSession>,
    pub messages: Vec<ChatMessage>,
    pub branches: Vec<ChatBranch>,
    pub personas: Vec<Persona>,
    pub presets: Vec<Preset>,
    pub worldbooks: Vec<Worldbook>,
    pub regex_scripts: Vec<RegexScript>,
    pub connections: Vec<ConnectionProfile>,
    pub settings: AppSettings,
    pub global_variables: Vec<GlobalVariable>,
    pub scoped_variables: Vec<ScopedVariable>,
}
