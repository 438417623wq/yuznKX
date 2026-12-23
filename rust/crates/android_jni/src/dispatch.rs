use crate::AppState;
use base64::Engine;
use rt_chat::GenerateOptions;
use rt_core::{
    AppError, AppResult, AppSettings, Character, ChatMessage, ConnectionProfile, Persona, Preset,
    RegexScript, Worldbook, WorldbookEntry,
};
use rt_prompt::Injection;
use rt_storage::ImportMode;
use serde_json::{json, Map, Value};

type Handler = fn(&AppState, Value) -> AppResult<Value>;

pub fn call(st: &AppState, method: &str, payload: Value) -> AppResult<Value> {
    // Sync methods handled directly; async ones block on the runtime (called from IO threads).
    match method {
        "connections.test" => return async_block(st, || async_connections_test(st, payload)),
        "chat.generateRaw" => return async_block(st, || async_generate_raw(st, payload)),
        "messages.generateRaw" => return async_block(st, || async_generate_raw(st, payload)),
        "compat.models.list" => return async_block(st, || async_models_list(st, payload)),
        _ => {}
    }
    let handler: Handler = match method {
        // System
        "system.info" => sys_info,
        "system.checkpoint" => sys_checkpoint,
        "system.wipe" => sys_wipe,
        // Characters
        "characters.list" => characters_list,
        "characters.search" => characters_search,
        "characters.get" => characters_get,
        "characters.save" => characters_save,
        "characters.delete" => characters_delete,
        "characters.import" => characters_import,
        "characters.export" => characters_export,
        // Sessions
        "sessions.list" => sessions_list,
        "sessions.create" => sessions_create,
        "sessions.get" => sessions_get,
        "sessions.update" => sessions_update,
        "sessions.delete" => sessions_delete,
        "sessions.branches" => sessions_branches,
        "sessions.createBranch" => sessions_create_branch,
        "sessions.switchBranch" => sessions_switch_branch,
        "sessions.deleteBranch" => sessions_delete_branch,
        // Messages
        "messages.page" => messages_page,
        "messages.all" => messages_all,
        "messages.get" => messages_get,
        "messages.edit" => messages_edit,
        "messages.delete" => messages_delete,
        "messages.append" => messages_append,
        "messages.create" => messages_append,
        "messages.stopGeneration" => messages_stop_generation,
        "messages.deleteFrom" => messages_delete_from,
        "messages.switchSwipe" => messages_switch_swipe,
        "messages.deleteSwipe" => messages_delete_swipe,
        "messages.addSwipe" => messages_add_swipe,
        "messages.setVariables" => messages_set_variables,
        "messages.variables" => messages_variables,
        // Prompt preview
        "preview.build" => preview_build,
        // Presets
        "presets.list" => presets_list,
        "presets.get" => presets_get,
        "presets.save" => presets_save,
        "presets.import" => presets_import,
        "presets.delete" => presets_delete,
        "presets.export" => presets_export,
        // Worldbooks
        "worldbooks.list" => worldbooks_list,
        "worldbooks.get" => worldbooks_get,
        "worldbooks.save" => worldbooks_save,
        "worldbooks.import" => worldbooks_import,
        "worldbooks.delete" => worldbooks_delete,
        "worldbooks.export" => worldbooks_export,
        // Regex
        "regex.list" => regex_list,
        "regex.save" => regex_save,
        "regex.delete" => regex_delete,
        "regex.apply" => regex_apply,
        // Personas
        "personas.list" => personas_list,
        "personas.save" => personas_save,
        "personas.delete" => personas_delete,
        // Connections
        "connections.list" => connections_list,
        "connections.get" => connections_get,
        "connections.save" => connections_save,
        "connections.delete" => connections_delete,
        // Settings
        "settings.get" => settings_get,
        "settings.save" => settings_save,
        // Variables
        "variables.global.list" => variables_global_list,
        "variables.global.get" => variables_global_get,
        "variables.global.set" => variables_global_set,
        "variables.global.delete" => variables_global_delete,
        "variables.scoped.list" => variables_scoped_list,
        "variables.scoped.get" => variables_scoped_get,
        "variables.scoped.set" => variables_scoped_set,
        "variables.scoped.delete" => variables_scoped_delete,
        // Backup
        "backup.export" => backup_export,
        "backup.import" => backup_import,
        // Compat context for script runtime
        "compat.snapshot" => compat_snapshot,
        _ => return Err(AppError::Unsupported(format!("unknown method: {method}"))),
    };
    handler(st, payload)
}

fn async_block<F, Fut, T>(st: &AppState, f: F) -> AppResult<T>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = AppResult<T>>,
{
    // Sync JNI callers run on Java threads outside the Tokio runtime context, so blocking
    // on the shared runtime is safe. (Generation tasks never call dispatch::call.)
    st.runtime.block_on(f())
}

fn req_str(p: &Value, key: &str) -> AppResult<String> {
    p.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| AppError::Invalid(format!("missing string field: {key}")))
}

fn opt_str(p: &Value, key: &str) -> Option<String> {
    p.get(key).and_then(|v| v.as_str()).map(|s| s.to_string())
}

fn req_i64(p: &Value, key: &str) -> Option<i64> {
    p.get(key).and_then(|v| v.as_i64())
}

fn b64_decode(s: &str) -> AppResult<Vec<u8>> {
    base64::engine::general_purpose::STANDARD
        .decode(s.as_bytes())
        .map_err(|e| AppError::Invalid(format!("base64 decode failed: {e}")))
}

fn b64_encode(data: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(data)
}

// ---------------- System ----------------
fn sys_info(st: &AppState, _p: Value) -> AppResult<Value> {
    Ok(json!({
        "stats": st.store.stats()?,
        "schemaVersion": st.store.schema_version()?,
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

fn sys_checkpoint(st: &AppState, _p: Value) -> AppResult<Value> {
    st.store.checkpoint()?;
    Ok(json!({"ok": true}))
}

fn sys_wipe(st: &AppState, _p: Value) -> AppResult<Value> {
    st.store.wipe_all()?;
    Ok(json!({"ok": true}))
}

// ---------------- Characters ----------------
fn characters_list(st: &AppState, p: Value) -> AppResult<Value> {
    match opt_str(&p, "query") {
        Some(q) if !q.trim().is_empty() => Ok(json!(st.store.search_characters(&q)?)),
        _ => Ok(json!(st.store.list_characters()?)),
    }
}

fn characters_search(st: &AppState, p: Value) -> AppResult<Value> {
    let q = opt_str(&p, "query").unwrap_or_default();
    Ok(json!(st.store.search_characters(&q)?))
}

fn characters_get(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    Ok(json!(st.store.get_character(&id)?))
}

fn characters_save(st: &AppState, p: Value) -> AppResult<Value> {
    let c: Character = serde_json::from_value(p.get("character").cloned().unwrap_or(Value::Null))
        .map_err(|e| AppError::Invalid(format!("invalid character: {e}")))?;
    Ok(json!(st.store.save_character(&c)?))
}

fn characters_delete(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    st.store.delete_character(&id)?;
    Ok(json!({"ok": true}))
}

fn characters_import(st: &AppState, p: Value) -> AppResult<Value> {
    let data_b64 = req_str(&p, "data")?;
    let bytes = b64_decode(&data_b64)?;
    let imported = rt_character::import_card_bytes(&bytes)?;
    let mut c = imported.character;
    if let Some(avatar_b64) = imported.avatar_png.as_ref() {
        c.avatar = Some(b64_encode(avatar_b64));
    }
    let saved = st.store.save_character(&c)?;
    // Embedded worldbook: import as a linked worldbook by default (name = character name or book name).
    let mut imported_book = None;
    if let Some(book) = rt_character::embedded_worldbook(&saved) {
        if !book.entries.is_empty() {
            let name = if book.name.trim().is_empty() { saved.name.clone() } else { book.name.clone() };
            let stored_book = st.store.save_worldbook(&Worldbook { name, ..book })?;
            imported_book = Some(stored_book.id.clone());
        }
    }
    Ok(json!({
        "character": saved,
        "format": format!("{:?}", imported.format).to_lowercase(),
        "worldbookId": imported_book,
        "scriptCount": saved.scripts.len(),
        "regexCount": saved.regex_scripts.len(),
    }))
}

fn characters_export(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    let format = opt_str(&p, "format").unwrap_or_else(|| "png".into());
    let c = st.store.get_character(&id)?;
    let avatar = c.avatar.as_ref().and_then(|b| b64_decode(b).ok());
    let bytes = match format.as_str() {
        "json" => serde_json::to_vec_pretty(&rt_character::character_to_card_value(&c))?,
        "charx" => rt_character::export_charx(&c, avatar.as_deref())?,
        _ => rt_character::export_card_png(&c, avatar.as_deref())?,
    };
    Ok(json!({
        "format": format,
        "data": b64_encode(&bytes),
        "fileName": format!("{}.{}", sanitize_filename(&c.name), match format.as_str() { "json" => "json", "charx" => "charx", _ => "png" }),
    }))
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() { "character".into() } else { cleaned }
}

// ---------------- Sessions ----------------
fn sessions_list(st: &AppState, p: Value) -> AppResult<Value> {
    let cid = opt_str(&p, "characterId");
    Ok(json!(st.store.list_sessions(cid.as_deref())?))
}

fn sessions_create(st: &AppState, p: Value) -> AppResult<Value> {
    let cid = req_str(&p, "characterId")?;
    let title = opt_str(&p, "title");
    let session = st.store.create_session(&cid, title.as_deref())?;
    // Seed the character's opening greeting (first_mes or first alternate) as the first assistant message.
    if let Ok(character) = st.store.get_character(&cid) {
        let greeting = if !character.first_mes.trim().is_empty() {
            Some(character.first_mes.clone())
        } else {
            character
                .alternate_greetings
                .iter()
                .find(|g| !g.trim().is_empty())
                .cloned()
        };
        if let (Some(text), Some(branch_id)) = (greeting, session.active_branch_id.clone()) {
            let mut msg = ChatMessage {
                role: "assistant".into(),
                content: text.clone(),
                swipes: vec![text],
                ..Default::default()
            };
            let _ = st.store.append_message(&session.id, &branch_id, &mut msg);
        }
    }
    Ok(json!(st.store.get_session(&session.id)?))
}

fn sessions_get(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    Ok(json!(st.store.get_session(&id)?))
}

fn sessions_update(st: &AppState, p: Value) -> AppResult<Value> {
    let s: rt_core::ChatSession = serde_json::from_value(p.get("session").cloned().unwrap_or(Value::Null))
        .map_err(|e| AppError::Invalid(format!("invalid session: {e}")))?;
    Ok(json!(st.store.save_session(&s)?))
}

fn sessions_delete(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    st.store.delete_session(&id)?;
    Ok(json!({"ok": true}))
}

fn sessions_branches(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "sessionId")?;
    Ok(json!(st.store.list_branches(&id)?))
}

fn sessions_create_branch(st: &AppState, p: Value) -> AppResult<Value> {
    let sid = req_str(&p, "sessionId")?;
    let name = opt_str(&p, "name").unwrap_or_default();
    let branch = st.store.create_branch(&sid, &name)?;
    // Optionally copy messages from the active branch.
    let copy = p.get("copyMessages").and_then(|v| v.as_bool()).unwrap_or(false);
    if copy {
        let session = st.store.get_session(&sid)?;
        if let Some(src_branch) = session.active_branch_id {
            let msgs = st.store.list_messages_with_seq(&sid, &src_branch)?;
            for (_seq, mut m) in msgs {
                m.id = String::new();
                m.branch_id = branch.id.clone();
                st.store.append_message(&sid, &branch.id, &mut m)?;
            }
        }
    }
    Ok(json!(branch))
}

fn sessions_switch_branch(st: &AppState, p: Value) -> AppResult<Value> {
    let sid = req_str(&p, "sessionId")?;
    let bid = req_str(&p, "branchId")?;
    let branches = st.store.list_branches(&sid)?;
    if !branches.iter().any(|b| b.id == bid) {
        return Err(AppError::NotFound(format!("branch {bid}")));
    }
    let mut s = st.store.get_session(&sid)?;
    s.active_branch_id = Some(bid);
    let saved = st.store.save_session(&s)?;
    st.store.refresh_session_summary(&sid)?;
    Ok(json!(saved))
}

fn sessions_delete_branch(st: &AppState, p: Value) -> AppResult<Value> {
    let sid = req_str(&p, "sessionId")?;
    let bid = req_str(&p, "branchId")?;
    let branches = st.store.list_branches(&sid)?;
    if branches.len() <= 1 {
        return Err(AppError::Invalid("cannot delete the only branch".into()));
    }
    // Prevent deleting the active branch.
    let session = st.store.get_session(&sid)?;
    if session.active_branch_id.as_deref() == Some(bid.as_str()) {
        return Err(AppError::Conflict("switch to another branch before deleting the active one".into()));
    }
    st.store.delete_branch(&bid)?;
    Ok(json!({"ok": true}))
}

// ---------------- Messages ----------------
fn messages_page(st: &AppState, p: Value) -> AppResult<Value> {
    let sid = req_str(&p, "sessionId")?;
    let branch_id = match opt_str(&p, "branchId") {
        Some(b) => b,
        None => st
            .store
            .get_session(&sid)?
            .active_branch_id
            .ok_or_else(|| AppError::Invalid("no active branch".into()))?,
    };
    let before_seq = req_i64(&p, "beforeSeq");
    let limit = req_i64(&p, "limit").unwrap_or(50);
    // Convert "before message id" if supplied.
    let before_seq = if before_seq.is_none() {
        if let Some(mid) = opt_str(&p, "beforeMessageId") {
            let list = st.store.list_messages_with_seq(&sid, &branch_id)?;
            list.iter().find(|(_, m)| m.id == mid).map(|(seq, _)| *seq)
        } else {
            None
        }
    } else {
        before_seq
    };
    let page = st.store.list_messages(&sid, &branch_id, before_seq, limit)?;
    // Also return seq values by looking them up is unnecessary for UI paging when using beforeMessageId;
    // include branchId for clarity.
    Ok(json!({
        "branchId": branch_id,
        "messages": page.messages,
        "total": page.total,
        "hasMore": page.has_more,
    }))
}

fn messages_all(st: &AppState, p: Value) -> AppResult<Value> {
    let sid = req_str(&p, "sessionId")?;
    let branch_id = match opt_str(&p, "branchId") {
        Some(b) => b,
        None => st
            .store
            .get_session(&sid)?
            .active_branch_id
            .ok_or_else(|| AppError::Invalid("no active branch".into()))?,
    };
    let list = st.store.list_messages_with_seq(&sid, &branch_id)?;
    let seqs: Vec<i64> = list.iter().map(|(s, _)| *s).collect();
    let msgs: Vec<ChatMessage> = list.into_iter().map(|(_, m)| m).collect();
    Ok(json!({"branchId": branch_id, "messages": msgs, "seqs": seqs}))
}

fn messages_get(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    Ok(json!(st.store.get_message(&id)?))
}

fn messages_append(st: &AppState, p: Value) -> AppResult<Value> {
    let session_id = req_str(&p, "sessionId").or_else(|_| {
        // Fall back to the most recently updated session when the caller omitted it.
        st.store
            .list_sessions(None)?
            .into_iter()
            .next()
            .map(|s| s.id)
            .ok_or_else(|| AppError::Invalid("no session available".into()))
    })?;
    let branch_id = match opt_str(&p, "branchId") {
        Some(b) => b,
        None => st
            .store
            .get_session(&session_id)?
            .active_branch_id
            .ok_or_else(|| AppError::Invalid("no active branch".into()))?,
    };
    let role = opt_str(&p, "role").unwrap_or_else(|| "user".into());
    let content = req_str(&p, "content")?;
    let mut msg = ChatMessage {
        role,
        content: content.clone(),
        swipes: vec![content],
        ..Default::default()
    };
    let saved = st.store.append_message(&session_id, &branch_id, &mut msg)?;
    Ok(json!(saved))
}

fn messages_stop_generation(st: &AppState, _p: Value) -> AppResult<Value> {
    // Cancel in-flight chat generations for every session known to the store.
    if let Ok(sessions) = st.store.list_sessions(None) {
        for s in sessions {
            st.service.cancel_all_for_session(&s.id);
        }
    }
    Ok(json!({"ok": true}))
}

fn messages_edit(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    let content = req_str(&p, "content")?;
    let mut msg = st.store.get_message(&id)?;
    if msg.swipes.is_empty() {
        msg.swipes = vec![content.clone()];
        msg.swipe_id = 0;
    } else {
        if msg.swipe_id >= msg.swipes.len() {
            msg.swipe_id = msg.swipes.len() - 1;
        }
        msg.swipes[msg.swipe_id] = content.clone();
    }
    msg.content = content;
    let saved = st.store.update_message(&msg)?;
    Ok(json!(saved))
}

fn messages_delete(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    st.store.delete_message(&id)?;
    Ok(json!({"ok": true}))
}

fn messages_delete_from(st: &AppState, p: Value) -> AppResult<Value> {
    let sid = req_str(&p, "sessionId")?;
    let branch_id = match opt_str(&p, "branchId") {
        Some(b) => b,
        None => st.store.get_session(&sid)?.active_branch_id.ok_or_else(|| AppError::Invalid("no active branch".into()))?,
    };
    let from_id = req_str(&p, "messageId")?;
    let list = st.store.list_messages_with_seq(&sid, &branch_id)?;
    let seq = list
        .iter()
        .find(|(_, m)| m.id == from_id)
        .map(|(s, _)| *s)
        .ok_or_else(|| AppError::NotFound(format!("message {from_id}")))?;
    let deleted = st.store.delete_messages_from(&sid, &branch_id, seq)?;
    Ok(json!({"deleted": deleted}))
}

fn messages_switch_swipe(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    let index = p.get("index").and_then(|v| v.as_i64()).unwrap_or(0).max(0) as usize;
    let mut msg = st.store.get_message(&id)?;
    if index >= msg.swipes.len() {
        return Err(AppError::Invalid("swipe index out of range".into()));
    }
    msg.swipe_id = index;
    msg.content = msg.swipes[index].clone();
    if msg.variables_by_swipe.len() > index {
        msg.variables = msg.variables_by_swipe[index].clone();
    }
    let saved = st.store.update_message(&msg)?;
    Ok(json!(saved))
}

fn messages_delete_swipe(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    let index = p.get("index").and_then(|v| v.as_i64()).unwrap_or(0).max(0) as usize;
    let mut msg = st.store.get_message(&id)?;
    if msg.swipes.len() <= 1 {
        return Err(AppError::Invalid("cannot delete the last swipe".into()));
    }
    if index >= msg.swipes.len() {
        return Err(AppError::Invalid("swipe index out of range".into()));
    }
    // Delete the swipe along with its branch-isolated variables.
    msg.swipes.remove(index);
    if index < msg.variables_by_swipe.len() {
        msg.variables_by_swipe.remove(index);
    }
    if msg.swipe_id >= msg.swipes.len() {
        msg.swipe_id = msg.swipes.len() - 1;
    } else if msg.swipe_id > index {
        msg.swipe_id -= 1;
    }
    msg.content = msg.swipes[msg.swipe_id].clone();
    if msg.swipe_id < msg.variables_by_swipe.len() {
        msg.variables = msg.variables_by_swipe[msg.swipe_id].clone();
    }
    let saved = st.store.update_message(&msg)?;
    Ok(json!(saved))
}

fn messages_add_swipe(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    let content = opt_str(&p, "content").unwrap_or_default();
    let mut msg = st.store.get_message(&id)?;
    msg.swipes.push(content);
    msg.swipe_id = msg.swipes.len() - 1;
    msg.variables_by_swipe.push(Value::Object(Default::default()));
    msg.content = msg.swipes[msg.swipe_id].clone();
    msg.variables = msg.variables_by_swipe[msg.swipe_id].clone();
    let saved = st.store.update_message(&msg)?;
    Ok(json!(saved))
}

fn messages_set_variables(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    let vars = p.get("variables").cloned().unwrap_or_else(|| json!({}));
    let mut msg = st.store.get_message(&id)?;
    let idx = msg.swipe_id.min(msg.swipes.len().saturating_sub(1));
    if msg.variables_by_swipe.len() <= idx {
        msg.variables_by_swipe.resize(idx + 1, Value::Object(Default::default()));
    }
    msg.variables_by_swipe[idx] = vars.clone();
    msg.variables = vars;
    let saved = st.store.update_message(&msg)?;
    Ok(json!(saved))
}

fn messages_variables(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    let msg = st.store.get_message(&id)?;
    Ok(json!({
        "messageId": msg.id,
        "swipeId": msg.swipe_id,
        "variables": msg.variables,
        "swipeCount": msg.swipes.len(),
    }))
}

// ---------------- Preview ----------------
fn preview_build(st: &AppState, p: Value) -> AppResult<Value> {
    let sid = req_str(&p, "sessionId")?;
    let injections: Vec<Injection> = p
        .get("injections")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    // If the caller passes pending user text, build a temporary preview without persisting by
    // using the last message as-is when absent. For simplicity, previews operate on stored history.
    let preview = st.service.build_preview(&sid, &injections)?;
    Ok(json!(preview))
}

// ---------------- Presets ----------------
fn presets_list(st: &AppState, _p: Value) -> AppResult<Value> {
    Ok(json!(st.store.list_presets()?))
}

fn presets_get(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    Ok(json!(st.store.get_preset(&id)?))
}

fn presets_save(st: &AppState, p: Value) -> AppResult<Value> {
    let preset: Preset = serde_json::from_value(p.get("preset").cloned().unwrap_or(Value::Null))
        .map_err(|e| AppError::Invalid(format!("invalid preset: {e}")))?;
    Ok(json!(st.store.save_preset(&preset)?))
}

fn presets_import(st: &AppState, p: Value) -> AppResult<Value> {
    let value: Value = p
        .get("value")
        .cloned()
        .or_else(|| p.get("data").and_then(|d| serde_json::from_str(d.as_str()?).ok()))
        .ok_or_else(|| AppError::Invalid("missing preset value".into()))?;
    let name = opt_str(&p, "name").unwrap_or_else(|| "导入预设".into());
    let mut preset = rt_preset::preset_from_import(&value, &name)?;
    if preset.name.trim().is_empty() {
        preset.name = name;
    }
    let saved = st.store.save_preset(&preset)?;
    Ok(json!(saved))
}

fn presets_delete(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    st.store.delete_preset(&id)?;
    Ok(json!({"ok": true}))
}

fn presets_export(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    let preset = st.store.get_preset(&id)?;
    let value = if preset.raw.is_object() && preset.raw.get("prompts").is_some() {
        preset.raw.clone()
    } else {
        preset.data.clone()
    };
    Ok(json!({
        "name": preset.name,
        "value": value,
        "json": serde_json::to_string_pretty(&value)?,
    }))
}

// ---------------- Worldbooks ----------------
fn worldbooks_list(st: &AppState, _p: Value) -> AppResult<Value> {
    Ok(json!(st.store.list_worldbooks()?))
}

fn worldbooks_get(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    Ok(json!(st.store.get_worldbook(&id)?))
}

fn worldbooks_save(st: &AppState, p: Value) -> AppResult<Value> {
    let wb: Worldbook = serde_json::from_value(p.get("worldbook").cloned().unwrap_or(Value::Null))
        .map_err(|e| AppError::Invalid(format!("invalid worldbook: {e}")))?;
    Ok(json!(st.store.save_worldbook(&wb)?))
}

fn worldbooks_import(st: &AppState, p: Value) -> AppResult<Value> {
    let value = p.get("value").cloned().ok_or_else(|| AppError::Invalid("missing worldbook value".into()))?;
    let fallback = opt_str(&p, "name").unwrap_or_else(|| "导入世界书".into());
    let wb = worldbook_from_value(&value, &fallback)?;
    let saved = st.store.save_worldbook(&wb)?;
    Ok(json!(saved))
}

pub fn worldbook_from_value(value: &Value, fallback_name: &str) -> AppResult<Worldbook> {
    // SillyTavern worldbook shape: { entries: { "0": { uid, key: [...], content, ... } } }
    // or { entries: [ ... ] } or a single entry object.
    let obj = value.as_object().ok_or_else(|| AppError::Invalid("worldbook must be an object".into()))?;
    let name = obj
        .get("name")
        .or_else(|| obj.get("originalData").and_then(|o| o.get("name")))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(fallback_name)
        .to_string();
    let description = obj.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let mut entries = Vec::new();
    let root_entries = obj.get("entries");
    let (arr, use_map) = match root_entries {
        Some(Value::Array(a)) => (a.clone(), false),
        Some(Value::Object(m)) => (m.values().cloned().collect::<Vec<_>>(), true),
        _ => (Vec::new(), false),
    };
    for (i, item) in arr.iter().enumerate() {
        if !item.is_object() {
            continue;
        }
        let mut e = WorldbookEntry::default();
        let uid_parsed = item.get("uid").and_then(|v| v.as_i64());
        e.uid = uid_parsed.unwrap_or_else(|| {
            if use_map {
                i as i64
            } else {
                i as i64
            }
        });
        if e.uid == 0 && uid_parsed.is_none() && !use_map {
            e.uid = i as i64;
        }
        let key_val = item.get("key").or_else(|| item.get("keys"));
        match key_val {
            Some(Value::Array(a)) => {
                e.key = a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect();
            }
            Some(Value::String(s)) => {
                e.key = s.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
            }
            _ => {}
        }
        let sec_val = item.get("keysecondary").or_else(|| item.get("secondary_keys"));
        match sec_val {
            Some(Value::Array(a)) => {
                e.keysecondary = a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect();
            }
            Some(Value::String(s)) => {
                e.keysecondary = s.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
            }
            _ => {}
        }
        e.comment = item.get("comment").and_then(|v| v.as_str()).unwrap_or("").to_string();
        e.content = item.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string();
        e.constant = item.get("constant").and_then(|v| v.as_bool()).unwrap_or(false);
        e.selective = item.get("selective").and_then(|v| v.as_bool()).unwrap_or(false);
        e.selective_logic = item.get("selectiveLogic").or_else(|| item.get("selective_logic")).and_then(|v| v.as_i64()).unwrap_or(0);
        e.order = item
            .get("order")
            .or_else(|| item.get("insertion_order"))
            .and_then(|v| v.as_i64())
            .unwrap_or(100);
        e.position = item.get("position").and_then(|v| v.as_i64()).unwrap_or(0);
        e.depth = item.get("depth").and_then(|v| v.as_i64()).unwrap_or(4);
        e.probability = item.get("probability").and_then(|v| v.as_i64()).unwrap_or(100);
        e.use_probability = item.get("useProbability").or_else(|| item.get("use_probability")).and_then(|v| v.as_bool()).unwrap_or(true);
        e.group = item.get("group").and_then(|v| v.as_str()).unwrap_or("").to_string();
        e.group_override = item.get("groupOverride").or_else(|| item.get("group_override")).and_then(|v| v.as_bool()).unwrap_or(false);
        e.group_weight = item.get("groupWeight").or_else(|| item.get("group_weight")).and_then(|v| v.as_i64()).unwrap_or(100);
        e.sticky = item.get("sticky").and_then(|v| v.as_i64()).unwrap_or(0);
        e.cooldown = item.get("cooldown").and_then(|v| v.as_i64()).unwrap_or(0);
        e.delay = item.get("delay").and_then(|v| v.as_i64()).unwrap_or(0);
        e.disable = item
            .get("disable")
            .and_then(|v| v.as_bool())
            .or_else(|| item.get("enabled").and_then(|v| v.as_bool()).map(|b| !b))
            .unwrap_or(false);
        e.exclude_recursion = item.get("excludeRecursion").or_else(|| item.get("exclude_recursion")).and_then(|v| v.as_bool()).unwrap_or(false);
        e.prevent_recursion = item.get("preventRecursion").or_else(|| item.get("prevent_recursion")).and_then(|v| v.as_bool()).unwrap_or(false);
        e.delay_until_recursion = item.get("delayUntilRecursion").or_else(|| item.get("delay_until_recursion")).and_then(|v| v.as_bool()).unwrap_or(false);
        e.scan_depth = item.get("scanDepth").or_else(|| item.get("scan_depth")).and_then(|v| v.as_i64());
        e.case_sensitive = item.get("caseSensitive").or_else(|| item.get("case_sensitive")).and_then(|v| v.as_bool());
        e.match_whole_words = item.get("matchWholeWords").or_else(|| item.get("match_whole_words")).and_then(|v| v.as_bool());
        e.use_regex = item.get("useRegex").or_else(|| item.get("use_regex")).and_then(|v| v.as_bool()).unwrap_or(false);
        e.role = item.get("role").and_then(|v| v.as_i64()).unwrap_or(0);
        e.display_index = item.get("displayIndex").or_else(|| item.get("display_index")).and_then(|v| v.as_i64()).unwrap_or(i as i64);
        // Retain extra keys for lossless editing.
        if let Some(io) = item.as_object() {
            for (k, v) in io {
                let known = [
                    "uid", "key", "keys", "keysecondary", "secondary_keys", "comment", "content",
                    "constant", "selective", "selectiveLogic", "order", "insertion_order", "position",
                    "depth", "probability", "useProbability", "group", "groupOverride", "groupWeight",
                    "sticky", "cooldown", "delay", "disable", "enabled", "excludeRecursion",
                    "preventRecursion", "scanDepth", "caseSensitive", "matchWholeWords", "useRegex",
                    "role", "displayIndex",
                ];
                if !known.contains(&k.as_str()) {
                    e.extra.insert(k.clone(), v.clone());
                }
            }
        }
        entries.push(e);
    }
    Ok(Worldbook {
        id: String::new(),
        name,
        description,
        entries,
        raw: value.clone(),
        created_at: 0,
        updated_at: 0,
    })
}

fn worldbooks_delete(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    st.store.delete_worldbook(&id)?;
    Ok(json!({"ok": true}))
}

fn worldbooks_export(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    let wb = st.store.get_worldbook(&id)?;
    // Export in SillyTavern-compatible "entries" map shape.
    let mut entries = Map::new();
    for (i, e) in wb.entries.iter().enumerate() {
        let key = e.uid.to_string();
        entries.insert(
            key,
            json!({
                "uid": e.uid,
                "key": e.key,
                "keysecondary": e.keysecondary,
                "comment": e.comment,
                "content": e.content,
                "constant": e.constant,
                "selective": e.selective,
                "selectiveLogic": e.selective_logic,
                "order": e.order,
                "position": e.position,
                "depth": e.depth,
                "probability": e.probability,
                "useProbability": e.use_probability,
                "group": e.group,
                "groupOverride": e.group_override,
                "groupWeight": e.group_weight,
                "sticky": e.sticky,
                "cooldown": e.cooldown,
                "delay": e.delay,
                "disable": e.disable,
                "excludeRecursion": e.exclude_recursion,
                "preventRecursion": e.prevent_recursion,
                "scanDepth": e.scan_depth,
                "caseSensitive": e.case_sensitive,
                "matchWholeWords": e.match_whole_words,
                "useRegex": e.use_regex,
                "role": e.role,
                "displayIndex": if e.display_index == 0 { i as i64 } else { e.display_index },
            }),
        );
    }
    Ok(json!({
        "name": wb.name,
        "value": { "name": wb.name, "entries": entries },
        "json": serde_json::to_string_pretty(&json!({"name": wb.name, "entries": entries}))?,
    }))
}

// ---------------- Regex ----------------
fn regex_list(st: &AppState, _p: Value) -> AppResult<Value> {
    Ok(json!(st.store.list_regex_scripts()?))
}

fn regex_save(st: &AppState, p: Value) -> AppResult<Value> {
    let r: RegexScript = serde_json::from_value(p.get("script").cloned().unwrap_or(Value::Null))
        .map_err(|e| AppError::Invalid(format!("invalid regex script: {e}")))?;
    Ok(json!(st.store.save_regex_script(&r)?))
}

fn regex_delete(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    st.store.delete_regex_script(&id)?;
    Ok(json!({"ok": true}))
}

fn regex_apply(st: &AppState, p: Value) -> AppResult<Value> {
    let text = req_str(&p, "text")?;
    let placement = p.get("placement").and_then(|v| v.as_i64()).unwrap_or(2) as u8;
    let depth = req_i64(&p, "depth");
    let scripts: Vec<RegexScript> = match p.get("scripts") {
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| AppError::Invalid(e.to_string()))?,
        None => st.store.list_regex_scripts()?,
    };
    let (out, deferred) = st.service.regex_engine().apply_scripts(&text, &scripts, placement, depth)?;
    Ok(json!({
        "text": out,
        "deferred": deferred,
        "needsJs": !deferred.is_empty(),
    }))
}

// ---------------- Personas ----------------
fn personas_list(st: &AppState, _p: Value) -> AppResult<Value> {
    Ok(json!(st.store.list_personas()?))
}

fn personas_save(st: &AppState, p: Value) -> AppResult<Value> {
    let persona: Persona = serde_json::from_value(p.get("persona").cloned().unwrap_or(Value::Null))
        .map_err(|e| AppError::Invalid(format!("invalid persona: {e}")))?;
    Ok(json!(st.store.save_persona(&persona)?))
}

fn personas_delete(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    st.store.delete_persona(&id)?;
    Ok(json!({"ok": true}))
}

// ---------------- Connections ----------------
fn connections_list(st: &AppState, _p: Value) -> AppResult<Value> {
    Ok(json!(st.store.list_connections()?))
}

fn connections_get(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    Ok(json!(st.store.get_connection(&id)?))
}

fn connections_save(st: &AppState, p: Value) -> AppResult<Value> {
    let conn: ConnectionProfile = serde_json::from_value(p.get("connection").cloned().unwrap_or(Value::Null))
        .map_err(|e| AppError::Invalid(format!("invalid connection: {e}")))?;
    Ok(json!(st.store.save_connection(&conn)?))
}

fn connections_delete(st: &AppState, p: Value) -> AppResult<Value> {
    let id = req_str(&p, "id")?;
    st.store.delete_connection(&id)?;
    Ok(json!({"ok": true}))
}

async fn async_connections_test(st: &AppState, p: Value) -> AppResult<Value> {
    let conn: ConnectionProfile = match p.get("connection") {
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| AppError::Invalid(e.to_string()))?,
        None => st.store.get_connection(&req_str(&p, "id")?)?,
    };
    let (ok, message, latency_ms, model_count) = rt_network::test_connection(st.service.client(), &conn).await;
    Ok(json!({
        "ok": ok,
        "message": message,
        "latencyMs": latency_ms,
        "modelCount": model_count,
    }))
}

async fn async_models_list(st: &AppState, p: Value) -> AppResult<Value> {
    let conn: ConnectionProfile = match p.get("connection") {
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| AppError::Invalid(e.to_string()))?,
        None => {
            let id = req_str(&p, "id")?;
            st.store.get_connection(&id)?
        }
    };
    let models = rt_network::list_models(st.service.client(), &conn).await?;
    Ok(json!({"models": models}))
}

// ---------------- Settings ----------------
fn settings_get(st: &AppState, _p: Value) -> AppResult<Value> {
    Ok(json!(st.store.get_settings()?))
}

fn settings_save(st: &AppState, p: Value) -> AppResult<Value> {
    let settings: AppSettings = serde_json::from_value(p.get("settings").cloned().unwrap_or(Value::Null))
        .map_err(|e| AppError::Invalid(format!("invalid settings: {e}")))?;
    Ok(json!(st.store.save_settings(&settings)?))
}

// ---------------- Variables ----------------
fn variables_global_list(st: &AppState, _p: Value) -> AppResult<Value> {
    Ok(json!(st.store.get_global_variables()?))
}

fn variables_global_get(st: &AppState, p: Value) -> AppResult<Value> {
    let key = req_str(&p, "key")?;
    Ok(json!({"key": key, "value": st.store.get_global_variable(&key)?}))
}

fn variables_global_set(st: &AppState, p: Value) -> AppResult<Value> {
    let key = req_str(&p, "key")?;
    let value = p.get("value").cloned().unwrap_or(Value::Null);
    st.store.set_global_variable(&key, &value)?;
    Ok(json!({"ok": true}))
}

fn variables_global_delete(st: &AppState, p: Value) -> AppResult<Value> {
    let key = req_str(&p, "key")?;
    st.store.delete_global_variable(&key)?;
    Ok(json!({"ok": true}))
}

fn variables_scoped_list(st: &AppState, p: Value) -> AppResult<Value> {
    let scope = req_str(&p, "scope")?;
    let owner = req_str(&p, "ownerId")?;
    Ok(json!(st.store.get_scoped_variables(&scope, &owner)?))
}

fn variables_scoped_get(st: &AppState, p: Value) -> AppResult<Value> {
    let scope = req_str(&p, "scope")?;
    let owner = req_str(&p, "ownerId")?;
    let key = req_str(&p, "key")?;
    Ok(json!({"key": key, "value": st.store.get_scoped_variable(&scope, &owner, &key)?}))
}

fn variables_scoped_set(st: &AppState, p: Value) -> AppResult<Value> {
    let scope = req_str(&p, "scope")?;
    let owner = req_str(&p, "ownerId")?;
    let key = req_str(&p, "key")?;
    let value = p.get("value").cloned().unwrap_or(Value::Null);
    st.store.set_scoped_variable(&scope, &owner, &key, &value)?;
    Ok(json!({"ok": true}))
}

fn variables_scoped_delete(st: &AppState, p: Value) -> AppResult<Value> {
    let scope = req_str(&p, "scope")?;
    let owner = req_str(&p, "ownerId")?;
    let key = req_str(&p, "key")?;
    st.store.delete_scoped_variable(&scope, &owner, &key)?;
    Ok(json!({"ok": true}))
}

// ---------------- Backup ----------------
fn backup_export(st: &AppState, _p: Value) -> AppResult<Value> {
    let payload = st.store.export_backup()?;
    let json_text = serde_json::to_string(&payload)?;
    Ok(json!({
        "payload": payload,
        "json": json_text,
        "counts": {
            "characters": payload.characters.len(),
            "sessions": payload.sessions.len(),
            "messages": payload.messages.len(),
            "branches": payload.branches.len(),
            "worldbooks": payload.worldbooks.len(),
            "presets": payload.presets.len(),
        }
    }))
}

fn backup_import(st: &AppState, p: Value) -> AppResult<Value> {
    let payload: rt_core::BackupPayload = if let Some(v) = p.get("payload") {
        serde_json::from_value(v.clone()).map_err(|e| AppError::Invalid(format!("invalid backup payload: {e}")))?
    } else if let Some(s) = p.get("json").and_then(|v| v.as_str()) {
        serde_json::from_str(s).map_err(|e| AppError::Invalid(format!("invalid backup json: {e}")))?
    } else {
        return Err(AppError::Invalid("missing backup payload".into()));
    };
    let mode = match opt_str(&p, "mode").as_deref() {
        Some("merge") => ImportMode::Merge,
        _ => ImportMode::EmptyOnly,
    };
    st.store.import_backup(&payload, mode)?;
    Ok(json!({"ok": true, "stats": st.store.stats()?}))
}

// ---------------- Compat snapshot ----------------
fn compat_snapshot(st: &AppState, p: Value) -> AppResult<Value> {
    let session_id = opt_str(&p, "sessionId");
    let settings = st.store.get_settings()?;
    let characters = st.store.list_characters()?;
    let sessions = st.store.list_sessions(None)?;
    let persona = match &settings.active_persona_id {
        Some(id) => st.store.list_personas()?.into_iter().find(|x| &x.id == id),
        None => None,
    };
    let session = match session_id {
        Some(id) => Some(st.store.get_session(&id)?),
        None => sessions.first().cloned(),
    };
    let owner_char_id = opt_str(&p, "ownerCharacterId");
    let mut chat_messages = Vec::new();
    let mut branches = Vec::new();
    let mut chat_variables = Map::new();
    let mut chat_meta = Map::new();
    if let Some(s) = &session {
        branches = st.store.list_branches(&s.id)?;
        if let Some(bid) = &s.active_branch_id {
            chat_messages = st
                .store
                .list_messages_with_seq(&s.id, bid)?
                .into_iter()
                .map(|(_, m)| m)
                .collect();
        }
        for v in st.store.get_scoped_variables("chat", &s.id)? {
            chat_variables.insert(v.key, v.value);
        }
        if let Ok(Some(meta)) = st.store.get_scoped_variable("meta", &s.id, "chat_metadata") {
            if let Some(obj) = meta.as_object() {
                chat_meta = obj.clone();
            }
        }
    }
    let mut globals = Map::new();
    for v in st.store.get_global_variables()? {
        globals.insert(v.key, v.value);
    }
    Ok(json!({
        "settings": settings,
        "characters": characters,
        "sessions": sessions,
        "session": session,
        "persona": persona,
        "messages": chat_messages,
        "branches": branches,
        "chatVariables": chat_variables,
        "chatMetadata": chat_meta,
        "globalVariables": globals,
        "ownerCharacterId": owner_char_id,
    }))
}

// ---------------- Async raw generation ----------------
async fn async_generate_raw(st: &AppState, p: Value) -> AppResult<Value> {
    let prompt = req_str(&p, "prompt")?;
    let system = opt_str(&p, "system");
    let connection = match p.get("connection").cloned() {
        Some(v) => serde_json::from_value::<ConnectionProfile>(v).map_err(|e| AppError::Invalid(e.to_string()))?,
        None => match opt_str(&p, "connectionId") {
            Some(id) if !id.trim().is_empty() => st.store.get_connection(&id)?,
            _ => {
                let settings = st.store.get_settings()?;
                let id = settings.active_connection_id.clone().unwrap_or_default();
                st.store.get_connection(&id)?
            }
        },
    };
    let max_tokens = req_i64(&p, "maxTokens");
    let text = st
        .service
        .generate_raw(&connection, system.as_deref(), &prompt, max_tokens)
        .await?;
    Ok(json!({"text": text}))
}

/// Builds default GenerateOptions JSON for script-initiated generation.
#[allow(dead_code)]
pub fn script_generate_options(session_id: &str) -> Value {
    serde_json::to_value(GenerateOptions {
        session_id: session_id.to_string(),
        connection_id: String::new(),
        regenerate_message_id: None,
        swipe_message_id: None,
        continue_from_history: true,
        user_text: None,
        mode: "compat".into(),
        seat: None,
    })
    .unwrap_or(Value::Null)
}
