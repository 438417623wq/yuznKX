//! Chat orchestration: prompt assembly, streaming generation with cancellation,
//! regex application, and message persistence. All business mutations flow through here.

use rt_core::{
    AppError, AppResult, Character, ChatMessage, ConnectionProfile, Persona, Preset, RegexScript,
    Worldbook,
};
use rt_network::{ChatRequest, HttpClient, StreamChunk, StreamOutcome};
use rt_prompt::macros::MemoryMacroContext;
use rt_prompt::{Injection, PromptBuildInput, PromptBuilder, PromptPreview};
use rt_regex_engine::RegexEngine;
use rt_storage::Store;
use rt_worldbook::{ScanOptions, WorldbookState};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerateOptions {
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub connection_id: String,
    /// If provided, replace the last assistant message's active swipe (regenerate).
    #[serde(default)]
    pub regenerate_message_id: Option<String>,
    /// If provided, create a new swipe on this assistant message.
    #[serde(default)]
    pub swipe_message_id: Option<String>,
    /// If true, the last user message is used as-is without adding a new one.
    #[serde(default)]
    pub continue_from_history: bool,
    /// Text of a new user message to append (mutually exclusive with continue_from_history).
    #[serde(default)]
    pub user_text: Option<String>,
    /// Force mode: "native" | "compat" (informational; scripts may hook).
    #[serde(default)]
    pub mode: String,
    /// Per-request injection override (from scripts).
    #[serde(default)]
    pub seat: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerateEvent {
    /// kind: start | delta | reasoning | done | error | cancelled
    pub kind: String,
    pub session_id: String,
    pub message_id: String,
    pub delta: String,
    pub content: String,
    pub finish_reason: String,
    pub request_id: String,
}

pub struct ChatService {
    store: Arc<Store>,
    regex: Arc<RegexEngine>,
    builder: PromptBuilder,
    client: HttpClient,
    worldbook_states: Mutex<HashMap<String, WorldbookState>>,
    cancels: Mutex<HashMap<String, CancellationToken>>,
}

impl ChatService {
    pub fn new(store: Arc<Store>) -> AppResult<Self> {
        Ok(ChatService {
            store,
            regex: Arc::new(RegexEngine::new()),
            builder: PromptBuilder::new(),
            client: rt_network::build_http_client()?,
            worldbook_states: Mutex::new(HashMap::new()),
            cancels: Mutex::new(HashMap::new()),
        })
    }

    pub fn store(&self) -> &Arc<Store> {
        &self.store
    }

    pub fn regex_engine(&self) -> &Arc<RegexEngine> {
        &self.regex
    }

    pub fn client(&self) -> &HttpClient {
        &self.client
    }

    /// Resolves the connection profile for a request. An empty id falls back to the
    /// active connection in settings, then to the most recently updated connection.
    pub fn resolve_connection(&self, connection_id: &str) -> AppResult<ConnectionProfile> {
        let mut id = connection_id.trim().to_string();
        if id.is_empty() {
            let settings = self.store.get_settings()?;
            id = settings.active_connection_id.unwrap_or_default();
        }
        if id.trim().is_empty() {
            if let Some(first) = self.store.list_connections()?.into_iter().next() {
                return Ok(first);
            }
            return Err(AppError::Invalid(
                "未配置模型连接，请先在「设置」中添加并选择模型连接".into(),
            ));
        }
        self.store.get_connection(&id)
    }

    pub fn cancel_generation(&self, request_id: &str) -> bool {
        let map = self.cancels.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(token) = map.get(request_id) {
            token.cancel();
            true
        } else {
            false
        }
    }

    pub fn cancel_all_for_session(&self, session_id: &str) {
        let map = self.cancels.lock().unwrap_or_else(|p| p.into_inner());
        for (key, token) in map.iter() {
            if key.starts_with(&format!("{session_id}:")) {
                token.cancel();
            }
        }
    }

    fn worldbook_state_for(&self, session_id: &str) -> WorldbookState {
        let map = self.worldbook_states.lock().unwrap_or_else(|p| p.into_inner());
        map.get(session_id).cloned().unwrap_or_default()
    }

    fn set_worldbook_state(&self, session_id: &str, state: WorldbookState) {
        let mut map = self.worldbook_states.lock().unwrap_or_else(|p| p.into_inner());
        if map.len() > 64 {
            map.clear();
        }
        map.insert(session_id.to_string(), state);
    }

    pub fn reset_worldbook_state(&self, session_id: &str) {
        let mut map = self.worldbook_states.lock().unwrap_or_else(|p| p.into_inner());
        map.remove(session_id);
    }

    /// Collects all relevant regex scripts for a session (global + character + preset scoped).
    pub fn collect_regex_scripts(
        &self,
        character: &Character,
        preset_id: Option<&str>,
    ) -> AppResult<Vec<RegexScript>> {
        let mut out = self.store.list_regex_scripts()?;
        for s in &character.regex_scripts {
            let mut owned = s.clone();
            owned.scope = 1;
            owned.character_id = Some(character.id.clone());
            out.push(owned);
        }
        // Filter by scope.
        out.retain(|s| match s.scope {
            0 => true,
            1 => s.character_id.as_deref() == Some(character.id.as_str()) || s.character_id.is_none(),
            2 => preset_id.map(|p| s.preset_id.as_deref() == Some(p) || s.preset_id.is_none()).unwrap_or(false),
            _ => true,
        });
        Ok(out)
    }

    /// Loads worldbooks bound to the character (embedded + by name) plus session-bound books.
    pub fn collect_worldbooks(
        &self,
        character: &Character,
        session: &rt_core::ChatSession,
    ) -> AppResult<Vec<(String, Worldbook)>> {
        let mut books: Vec<(String, Worldbook)> = Vec::new();
        let all = self.store.list_worldbooks()?;
        // Session-bound books.
        for id in &session.worldbook_ids {
            if let Some(w) = all.iter().find(|w| &w.id == id) {
                books.push((w.id.clone(), w.clone()));
            }
        }
        // Character-embedded book.
        if let Some(book) = rt_character::embedded_worldbook(character) {
            books.push((format!("__embedded_{}", character.id), book));
        }
        // Books whose name matches character.name or character.character_book name (ST convention).
        let embedded_name = character
            .character_book
            .as_ref()
            .and_then(|b| b.get("name"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        for w in &all {
            if session.worldbook_ids.contains(&w.id) {
                continue;
            }
            if w.name == character.name
                || embedded_name.as_deref() == Some(w.name.as_str())
            {
                books.push((w.id.clone(), w.clone()));
            }
        }
        Ok(books)
    }

    pub fn load_preset(&self, session: &rt_core::ChatSession) -> AppResult<Option<rt_preset::ParsedPreset>> {
        let settings = self.store.get_settings()?;
        let id = session
            .preset_id
            .clone()
            .or(settings.active_preset_id.clone());
        if let Some(id) = id {
            let preset: Preset = self.store.get_preset(&id)?;
            return Ok(Some(rt_preset::from_stored(&preset)?));
        }
        Ok(None)
    }

    pub fn load_persona(&self, session: &rt_core::ChatSession) -> AppResult<Option<Persona>> {
        let settings = self.store.get_settings()?;
        let id = session
            .user_persona_id
            .clone()
            .or(settings.active_persona_id.clone());
        if let Some(id) = id {
            for p in self.store.list_personas()? {
                if p.id == id {
                    return Ok(Some(p));
                }
            }
        }
        Ok(None)
    }

    fn macro_context(&self, session: &rt_core::ChatSession) -> MemoryMacroContext {
        let ctx = MemoryMacroContext::new(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(1),
        );
        if let Ok(vars) = self.store.get_scoped_variables("chat", &session.id) {
            let mut map = ctx.vars.borrow_mut();
            for v in vars {
                map.insert(v.key, v.value);
            }
        }
        if let Ok(vars) = self.store.get_global_variables() {
            let mut map = ctx.globals.borrow_mut();
            for v in vars {
                map.insert(v.key, v.value);
            }
        }
        ctx
    }

    /// Builds a full prompt preview for a session without generating.
    pub fn build_preview(&self, session_id: &str, injections: &[Injection]) -> AppResult<PromptPreview> {
        let (preview, _, _, _, _, _, _) = self.build_prompt_internal(session_id, None, injections, None)?;
        Ok(preview)
    }

    #[allow(clippy::type_complexity)]
    fn build_prompt_internal(
        &self,
        session_id: &str,
        extra_user_text: Option<&str>,
        injections: &[Injection],
        connection_override: Option<&ConnectionProfile>,
    ) -> AppResult<(
        PromptPreview,
        ConnectionProfile,
        rt_preset::SamplingParams,
        Character,
        String,
        String,
        Vec<RegexScript>,
    )> {
        let session = self.store.get_session(session_id)?;
        let character = self.store.get_character(&session.character_id)?;
        let preset = self.load_preset(&session)?;
        let persona = self.load_persona(&session)?;
        let settings = self.store.get_settings()?;
        let books = self.collect_worldbooks(&character, &session)?;
        let regex_scripts = self.collect_regex_scripts(&character, session.preset_id.as_deref())?;

        let connection = match connection_override {
            Some(c) => c.clone(),
            None => self.resolve_connection("")?,
        };

        let branch_id = session
            .active_branch_id
            .clone()
            .ok_or_else(|| AppError::Invalid("session has no active branch".into()))?;
        let mut chat: Vec<ChatMessage> = self
            .store
            .list_messages_with_seq(session_id, &branch_id)?
            .into_iter()
            .map(|(_, m)| m)
            .collect();
        if let Some(text) = extra_user_text {
            chat.push(ChatMessage {
                role: "user".into(),
                content: text.to_string(),
                swipes: vec![text.to_string()],
                ..Default::default()
            });
        }

        let mut sampling = preset
            .as_ref()
            .map(|p| p.sampling.clone())
            .unwrap_or_else(rt_preset::SamplingParams::defaults);
        // Connection-level overrides apply when non-default.
        if connection.temperature > 0.0 {
            sampling.temperature = connection.temperature;
        }
        if connection.top_p > 0.0 && connection.top_p <= 1.0 {
            sampling.top_p = connection.top_p;
        }
        if connection.max_tokens > 0 {
            sampling.max_tokens = connection.max_tokens;
        }
        if connection.context_size > 0 {
            sampling.context_size = connection.context_size;
        }
        sampling.stream = connection.stream;

        let mut wb_state = self.worldbook_state_for(session_id);
        let scan_options = ScanOptions {
            seed: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(1),
            turn: chat.len() as i64,
            ..Default::default()
        };
        let ctx = self.macro_context(&session);
        let model = connection.model.clone();
        let user_name = {
            let persona_name = persona.as_ref().map(|p| p.name.clone()).unwrap_or_default();
            if !persona_name.is_empty() {
                persona_name
            } else if !settings.user_name.is_empty() {
                settings.user_name.clone()
            } else {
                rt_core::DEFAULT_USER_NAME.to_string()
            }
        };
        let wb_state_cell = Mutex::new(wb_state);
        let regex_ref: Option<&RegexEngine> = Some(&self.regex);
        let preview = {
            let input = PromptBuildInput {
                character: &character,
                preset: preset.as_ref(),
                persona: persona.as_ref(),
                books: &books,
                chat: &chat,
                user_name: &user_name,
                model: &model,
                sampling: &sampling,
                regex: regex_ref,
                regex_scripts: &regex_scripts,
                worldbook_state: &wb_state_cell,
                scan_options: &scan_options,
                injections,
                ctx: &ctx,
            };
            self.builder.build(&input)?
        };
        wb_state = wb_state_cell.lock().unwrap_or_else(|p| p.into_inner()).clone();
        self.set_worldbook_state(session_id, wb_state);
        // Persist any macro side effects ({{setvar}}) back into chat variables.
        for (k, v) in ctx.snapshot_vars() {
            let stored_now = self.store.get_scoped_variable("chat", session_id, &k).ok().flatten();
            if stored_now.as_ref() != Some(&v) {
                let _ = self.store.set_scoped_variable("chat", session_id, &k, &v);
            }
        }
        Ok((preview, connection, sampling, character, branch_id, user_name, regex_scripts))
    }

    /// Creates the user message (if any) and an assistant placeholder message,
    /// then returns the request context.
    pub fn prepare_generation(
        &self,
        opts: &GenerateOptions,
        injections: &[Injection],
    ) -> AppResult<(String, ChatRequest, String, String, String)> {
        let session = self.store.get_session(&opts.session_id)?;
        let branch_id = session
            .active_branch_id
            .clone()
            .ok_or_else(|| AppError::Invalid("session has no active branch".into()))?;
        let character = self.store.get_character(&session.character_id)?;
        let regex_scripts = self.collect_regex_scripts(&character, session.preset_id.as_deref())?;
        let connection = self.resolve_connection(&opts.connection_id)?;

        // 1. Pre-process the outgoing user text (regex scripts may rewrite it before storage).
        let processed_user_text = if let Some(text) = &opts.user_text {
            let (out, _deferred) = self.regex.apply_scripts(
                text,
                &regex_scripts,
                RegexScript::PLACE_USER_INPUT,
                Some(0),
            )?;
            Some(out)
        } else {
            None
        };

        // 2. Build the prompt BEFORE persisting anything, so a prompt/connection failure
        // cannot leave a half-committed user message without an assistant reply.
        let (preview, _connection, sampling, _character, _branch, _user_name, _scripts) =
            self.build_prompt_internal(
                &opts.session_id,
                processed_user_text.as_deref(),
                injections,
                Some(&connection),
            )?;
        let request = ChatRequest::from_prompt_messages(
            &connection.model,
            &preview.messages,
            sampling.temperature,
            sampling.top_p,
            sampling.max_tokens,
            sampling.stop.clone(),
            sampling.stream,
            sampling.seed,
        );

        // 3. Commit the user message and the assistant placeholder together with the prompt.
        if let Some(processed) = processed_user_text {
            let mut user_msg = ChatMessage {
                role: "user".into(),
                content: processed.clone(),
                swipes: vec![processed],
                variables: Value::Object(Default::default()),
                variables_by_swipe: vec![Value::Object(Default::default())],
                ..Default::default()
            };
            self.store.append_message(&opts.session_id, &branch_id, &mut user_msg)?;
        }

        // 4. Target assistant message.
        let message_id = if let Some(target) = &opts.regenerate_message_id {
            let mut msg = self.store.get_message(target)?;
            // Truncate after this message? For regenerate we replace current swipe content.
            let empty = String::new();
            if msg.swipe_id < msg.swipes.len() {
                msg.swipes[msg.swipe_id] = empty;
            }
            if msg.variables_by_swipe.len() <= msg.swipe_id {
                msg.variables_by_swipe.resize(msg.swipe_id + 1, Value::Object(Default::default()));
            }
            msg.variables_by_swipe[msg.swipe_id] = Value::Object(Default::default());
            let saved = self.store.update_message(&msg)?;
            saved.id
        } else if let Some(target) = &opts.swipe_message_id {
            let mut msg = self.store.get_message(target)?;
            msg.swipes.push(String::new());
            msg.swipe_id = msg.swipes.len() - 1;
            msg.variables_by_swipe.push(Value::Object(Default::default()));
            let saved = self.store.update_message(&msg)?;
            saved.id
        } else {
            let mut msg = ChatMessage {
                role: "assistant".into(),
                content: String::new(),
                swipes: vec![String::new()],
                swipe_id: 0,
                variables: Value::Object(Default::default()),
                variables_by_swipe: vec![Value::Object(Default::default())],
                ..Default::default()
            };
            let saved = self.store.append_message(&opts.session_id, &branch_id, &mut msg)?;
            saved.id
        };

        let request_id = format!("{}:{}", opts.session_id, rt_core::new_id("gen"));
        Ok((message_id, request, request_id, branch_id, character.id))
    }

    /// Executes a streaming generation. Emits events through `on_event`.
    /// Returns the final outcome including regex-processed content.
    pub async fn run_generation(
        &self,
        opts: &GenerateOptions,
        injections: &[Injection],
        mut on_event: impl FnMut(GenerateEvent) + Send,
    ) -> AppResult<StreamOutcome> {
        let (message_id, request, request_id, _branch_id, _character_id) =
            self.prepare_generation(opts, injections)?;
        let connection = self.resolve_connection(&opts.connection_id)?;
        self.run_prepared(opts, &connection, &request, &message_id, &request_id, &mut on_event)
            .await
    }

    pub async fn run_prepared(
        &self,
        opts: &GenerateOptions,
        connection: &ConnectionProfile,
        request: &ChatRequest,
        message_id: &str,
        request_id: &str,
        on_event: &mut (impl FnMut(GenerateEvent) + Send),
    ) -> AppResult<StreamOutcome> {
        let session = self.store.get_session(&opts.session_id)?;
        let character = self.store.get_character(&session.character_id)?;
        let regex_scripts = self.collect_regex_scripts(&character, session.preset_id.as_deref())?;

        let token = CancellationToken::new();
        {
            let mut map = self.cancels.lock().unwrap_or_else(|p| p.into_inner());
            if map.len() > 32 {
                map.retain(|_, t| !t.is_cancelled());
            }
            map.insert(request_id.to_string(), token.clone());
        }
        let raw_accum = Arc::new(Mutex::new(String::new()));
        let last_emit = Arc::new(Mutex::new(std::time::Instant::now()));
        let started = AtomicBool::new(false);

        on_event(GenerateEvent {
            kind: "start".into(),
            session_id: opts.session_id.clone(),
            message_id: message_id.to_string(),
            delta: String::new(),
            content: String::new(),
            finish_reason: String::new(),
            request_id: request_id.to_string(),
        });
        started.store(true, Ordering::SeqCst);

        let _ = &last_emit;
        let outcome = {
            let raw_accum_ref = raw_accum.clone();
            let event_cb = |chunk: StreamChunk| {
                if !chunk.delta.is_empty() {
                    let mut acc = raw_accum_ref.lock().unwrap_or_else(|p| p.into_inner());
                    acc.push_str(&chunk.delta);
                }
                if !chunk.delta.is_empty() || chunk.reasoning.is_some() {
                    on_event(GenerateEvent {
                        kind: "delta".into(),
                        session_id: opts.session_id.clone(),
                        message_id: message_id.to_string(),
                        delta: chunk.delta,
                        content: String::new(),
                        finish_reason: chunk.finish_reason.clone().unwrap_or_default(),
                        request_id: request_id.to_string(),
                     });
                }
            };
            rt_network::stream_chat(self.client(), connection, request, &token, event_cb).await
        };

        {
            let mut map = self.cancels.lock().unwrap_or_else(|p| p.into_inner());
            map.remove(request_id);
        }

        let outcome = match outcome {
            Ok(o) => o,
            Err(e) => {
                // Keep whatever partial content was received? Remove placeholder on hard failure.
                let _ = self.store.delete_message(message_id);
                on_event(GenerateEvent {
                    kind: "error".into(),
                    session_id: opts.session_id.clone(),
                    message_id: message_id.to_string(),
                    delta: String::new(),
                    content: String::new(),
                    finish_reason: e.to_string(),
                    request_id: request_id.to_string(),
                });
                return Err(e);
            }
        };

        let raw = raw_accum.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let raw = if raw.is_empty() && !outcome.content.is_empty() {
            outcome.content.clone()
        } else {
            raw
        };
        let cleaned = rt_regex_engine::strip_think_blocks(&raw);
        let (final_text, _deferred) = self.regex.apply_scripts(
            &cleaned,
            &regex_scripts,
            RegexScript::PLACE_AI_OUTPUT,
            Some(0),
        )?;

        // Save final content into the placeholder/active swipe.
        let mut msg = self.store.get_message(message_id)?;
        if msg.swipes.is_empty() {
            msg.swipes = vec![final_text.clone()];
            msg.swipe_id = 0;
        } else {
            if msg.swipe_id >= msg.swipes.len() {
                msg.swipe_id = msg.swipes.len() - 1;
            }
            msg.swipes[msg.swipe_id] = final_text.clone();
        }
        msg.content = final_text.clone();
        if msg.variables_by_swipe.len() <= msg.swipe_id {
            msg.variables_by_swipe.resize(msg.swipe_id + 1, Value::Object(Default::default()));
        }
        if let Some(obj) = msg.variables_by_swipe[msg.swipe_id].as_object_mut() {
            if !outcome.reasoning.is_empty() {
                obj.insert("reasoning".into(), Value::String(outcome.reasoning.clone()));
            }
        }
        msg.variables = msg.variables_by_swipe[msg.swipe_id].clone();
        let saved = self.store.update_message(&msg)?;
        self.store.refresh_session_summary(&opts.session_id)?;

        on_event(GenerateEvent {
            kind: if outcome.cancelled { "cancelled".into() } else { "done".into() },
            session_id: opts.session_id.clone(),
            message_id: saved.id.clone(),
            delta: String::new(),
            content: saved.content.clone(),
            finish_reason: outcome.finish_reason.clone(),
            request_id: request_id.to_string(),
        });

        Ok(StreamOutcome { content: saved.content, ..outcome })
    }

    /// Runs a raw one-shot completion (used by `generateRaw` in scripts).
    pub async fn generate_raw(
        &self,
        connection: &ConnectionProfile,
        system_prompt: Option<&str>,
        user_prompt: &str,
        max_tokens_override: Option<i64>,
    ) -> AppResult<String> {
        let mut messages = Vec::new();
        if let Some(sys) = system_prompt {
            messages.push(rt_prompt::PromptMessage { role: "system".into(), content: sys.to_string() });
        }
        messages.push(rt_prompt::PromptMessage { role: "user".into(), content: user_prompt.to_string() });
        let request = ChatRequest {
            model: connection.model.clone(),
            messages,
            temperature: if connection.temperature > 0.0 { connection.temperature } else { 1.0 },
            top_p: if connection.top_p > 0.0 { connection.top_p } else { 1.0 },
            max_tokens: max_tokens_override.unwrap_or(if connection.max_tokens > 0 { connection.max_tokens } else { 512 }),
            stop: Vec::new(),
            stream: false,
            seed: None,
        };
        let token = CancellationToken::new();
        let outcome = rt_network::stream_chat(self.client(), connection, &request, &token, |_| {}).await?;
        Ok(rt_regex_engine::strip_think_blocks(&outcome.content))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rt_core::{Character, ConnectionProfile, WorldbookEntry};

    fn setup() -> (Arc<Store>, ChatService, String, String) {
        let store = Arc::new(Store::open_in_memory().unwrap());
        let ch = store
            .save_character(&Character {
                name: "Nova".into(),
                description: "Nova is a cartographer.".into(),
                first_mes: "Welcome.".into(),
                ..Default::default()
            })
            .unwrap();
        let session = store.create_session(&ch.id, None).unwrap();
        let mut msg = ChatMessage {
            role: "assistant".into(),
            content: "Welcome.".into(),
            swipes: vec!["Welcome.".into()],
            ..Default::default()
        };
        store
            .append_message(&session.id, session.active_branch_id.as_deref().unwrap(), &mut msg)
            .unwrap();
        let conn = store
            .save_connection(&ConnectionProfile {
                name: "Test".into(),
                api_type: "openai".into(),
                base_url: "http://127.0.0.1:1".into(),
                model: "test-model".into(),
                stream: true,
                ..Default::default()
            })
            .unwrap();
        let mut settings = store.get_settings().unwrap();
        settings.active_connection_id = Some(conn.id.clone());
        store.save_settings(&settings).unwrap();
        let service = ChatService::new(store.clone()).unwrap();
        (store, service, session.id, conn.id)
    }

    #[test]
    fn preview_includes_character_and_messages() {
        let (store, service, sid, _) = setup();
        // Add a user message directly.
        let s = store.get_session(&sid).unwrap();
        let mut u = ChatMessage {
            role: "user".into(),
            content: "hello".into(),
            swipes: vec!["hello".into()],
            ..Default::default()
        };
        store.append_message(&sid, s.active_branch_id.as_deref().unwrap(), &mut u).unwrap();
        let preview = service.build_preview(&sid, &[]).unwrap();
        assert!(preview.messages.iter().any(|m| m.content.contains("cartographer")));
        assert!(preview.messages.iter().any(|m| m.role == "user" && m.content == "hello"));
    }

    #[test]
    fn worldbook_and_preset_are_applied() {
        let (store, service, sid, _) = setup();
        let mut e = WorldbookEntry {
            uid: 1,
            key: vec!["dragon".into()],
            content: "Dragons are rare.".into(),
            match_whole_words: Some(false),
            ..Default::default()
        };
        e.constant = true;
        let wb = store
            .save_worldbook(&rt_core::Worldbook { name: "Lore".into(), entries: vec![e], ..Default::default() })
            .unwrap();
        let raw = serde_json::json!({
            "temperature": 0.3,
            "prompts": [
                {"identifier": "main", "name": "Main", "role": "system", "content": "CUSTOM SYSTEM", "enabled": true},
                {"identifier": "chatHistory", "name": "History", "marker": true, "enabled": true}
            ],
            "prompt_order": [{"character_id": 100001, "order": [
                {"identifier": "main", "enabled": true},
                {"identifier": "chatHistory", "enabled": true}
            ]}]
        });
        let preset = rt_preset::preset_from_import(&raw, "p").unwrap();
        let preset = store.save_preset(&preset).unwrap();
        let s = store.get_session(&sid).unwrap();
        let mut s = s;
        s.worldbook_ids = vec![wb.id.clone()];
        s.preset_id = Some(preset.id.clone());
        store.save_session(&s).unwrap();
        let preview = service.build_preview(&sid, &[]).unwrap();
        assert!(preview.messages.iter().any(|m| m.content.contains("CUSTOM SYSTEM")));
        assert!(preview.messages.iter().any(|m| m.content.contains("Dragons are rare.")));
        assert_eq!(preview.sampling.temperature, 0.3);
    }

    #[test]
    fn user_input_regex_applied_before_storage() {
        let (store, service, sid, _) = setup();
        let script = RegexScript {
            name: "replace foo".into(),
            find_regex: "/foo/g".into(),
            replace_string: "bar".into(),
            placement: vec![RegexScript::PLACE_USER_INPUT],
            ..Default::default()
        };
        store.save_regex_script(&script).unwrap();
        let opts = GenerateOptions {
            session_id: sid.clone(),
            connection_id: String::new(),
            regenerate_message_id: None,
            swipe_message_id: None,
            continue_from_history: false,
            user_text: Some("foo baz foo".into()),
            mode: "native".into(),
            seat: None,
        };
        // prepare_generation adds the user message and placeholder without network.
        let (msg_id, _req, _rid, _bid, _cid) = service.prepare_generation(&opts, &[]).unwrap();
        let s = store.get_session(&sid).unwrap();
        let list = store.list_messages_with_seq(&sid, s.active_branch_id.as_deref().unwrap()).unwrap();
        let last_user = list.iter().rev().find(|(_, m)| m.role == "user").unwrap();
        assert_eq!(last_user.1.content, "bar baz bar");
        let placeholder = store.get_message(&msg_id).unwrap();
        assert_eq!(placeholder.role, "assistant");
    }
}
