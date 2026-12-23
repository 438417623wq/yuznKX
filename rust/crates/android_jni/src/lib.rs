//! JNI bridge for the Android app.
//!
//! The surface is intentionally generic:
//! - `nativeInit(dataDir)` initializes the runtime, SQLite store and chat service once.
//! - `nativeCall(method, payloadJson)` is a synchronous request/response dispatcher.
//! - `nativeStartGeneration(payloadJson, callback)` starts an async streaming task and
//!   delivers batched JSON events to the callback's `onEvent(String)` method.
//! - `nativeCancelGeneration(requestId)` cooperatively cancels an in-flight generation.

mod dispatch;

use jni::objects::{GlobalRef, JClass, JObject, JString};
use jni::sys::jstring;
use jni::{JNIEnv, JavaVM};
use rt_chat::{ChatService, GenerateOptions};
use rt_core::ConnectionProfile;
use rt_prompt::Injection;
use rt_storage::Store;
use serde_json::{json, Value};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;

pub struct AppState {
    pub runtime: Runtime,
    pub store: Arc<Store>,
    pub service: Arc<ChatService>,
}

static STATE: OnceLock<AppState> = OnceLock::new();
static VM: OnceLock<JavaVM> = OnceLock::new();

pub fn state() -> Option<&'static AppState> {
    STATE.get()
}

fn result_ok(data: Value) -> String {
    json!({"ok": true, "data": data}).to_string()
}

fn result_err(code: &str, message: &str) -> String {
    json!({"ok": false, "error": {"code": code, "message": message}}).to_string()
}

fn jstring_or_empty(mut env: JNIEnv, value: Option<jni::sys::jstring>) -> String {
    let Some(obj) = value else { return String::new() };
    let js = unsafe { JString::from_raw(obj) };
    env.get_string(&js).map(|s| s.into()).unwrap_or_default()
}

#[no_mangle]
pub extern "system" fn Java_com_rusttavern_core_NativeBridge_nativeInit(
    mut env: JNIEnv,
    _class: JClass,
    data_dir: JString,
) -> jstring {
    let dir: String = match env.get_string(&data_dir) {
        Ok(s) => s.into(),
        Err(e) => {
            let out = result_err("invalid", &format!("invalid data dir: {e}"));
            return env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut());
        }
    };
    if let Ok(vm) = env.get_java_vm() {
        let _ = VM.set(vm);
    }
    if STATE.get().is_some() {
        let out = result_ok(json!({"alreadyInitialized": true}));
        return env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut());
    }
    let db_path = std::path::Path::new(&dir).join("rusttavern.db");
    let store = match Store::open(&db_path) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            let out = result_err(e.code(), &e.to_string());
            return env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut());
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .thread_name("rt-core")
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            let out = result_err("runtime", &format!("runtime init failed: {e}"));
            return env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut());
        }
    };
    let service = match ChatService::new(store.clone()) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            let out = result_err(e.code(), &e.to_string());
            return env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut());
        }
    };
    let stats = store.stats().unwrap_or(Value::Null);
    let schema = store.schema_version().unwrap_or(0);
    let _ = STATE.set(AppState {
        runtime,
        store,
        service,
    });
    let out = result_ok(json!({
        "dataDir": dir,
        "schemaVersion": schema,
        "stats": stats,
    }));
    env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_rusttavern_core_NativeBridge_nativeCall(
    mut env: JNIEnv,
    _class: JClass,
    method: JString,
    payload: JString,
) -> jstring {
    let method: String = env.get_string(&method).map(|s| s.into()).unwrap_or_default();
    let payload: String = env.get_string(&payload).map(|s| s.into()).unwrap_or_default();
    let out = match state() {
        None => result_err("not_initialized", "nativeInit has not been called"),
        Some(st) => {
            let value: Value = if payload.trim().is_empty() {
                json!({})
            } else {
                match serde_json::from_str(&payload) {
                    Ok(v) => v,
                    Err(e) => {
                        let out = result_err("invalid", &format!("invalid JSON payload: {e}"));
                        return env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut());
                    }
                }
            };
            match dispatch::call(st, &method, value) {
                Ok(data) => result_ok(data),
                Err(e) => result_err(e.code(), &e.to_string()),
            }
        }
    };
    env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_rusttavern_core_NativeBridge_nativeStartGeneration(
    mut env: JNIEnv,
    _class: JClass,
    payload: JString,
    callback: JObject,
) -> jstring {
    let payload_str: String = env.get_string(&payload).map(|s| s.into()).unwrap_or_default();
    let out = match state() {
        None => result_err("not_initialized", "nativeInit has not been called"),
        Some(st) => start_generation(st, &mut env, &payload_str, callback),
    };
    env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

fn start_generation(
    st: &'static AppState,
    env: &mut JNIEnv,
    payload_str: &str,
    callback: JObject,
) -> String {
    let payload: Value = match serde_json::from_str(payload_str) {
        Ok(v) => v,
        Err(e) => return result_err("invalid", &format!("invalid JSON payload: {e}")),
    };
    let opts: GenerateOptions = match serde_json::from_value(payload.clone()) {
        Ok(o) => o,
        Err(e) => return result_err("invalid", &format!("invalid options: {e}")),
    };
    let injections: Vec<Injection> = payload
        .get("injections")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();

    let connection: ConnectionProfile = match st.service.resolve_connection(&opts.connection_id) {
        Ok(c) => c,
        Err(e) => return result_err(e.code(), &e.to_string()),
    };

    let vm = match VM.get() {
        Some(vm) => vm,
        None => return result_err("not_initialized", "JavaVM not captured"),
    };
    let global_cb: GlobalRef = match env.new_global_ref(&callback) {
        Ok(g) => g,
        Err(e) => return result_err("jni", &format!("callback ref failed: {e}")),
    };

    // Prepare synchronously so the caller gets both request id and placeholder message id.
    let (message_id, request, request_id, _branch, _char) =
        match st.service.prepare_generation(&opts, &injections) {
            Ok(v) => v,
            Err(e) => return result_err(e.code(), &e.to_string()),
        };

    let session_id = opts.session_id.clone();
    let message_id_for_reply = message_id.clone();
    let request_id_for_reply = request_id.clone();
    let service = st.service.clone();
    let runtime_handle = st.runtime.handle().clone();
    runtime_handle.spawn(async move {
        let message_id = message_id_for_reply;
        let request_id = request_id_for_reply;
        let vm_for_task = vm;
        let cb_for_task = global_cb.clone();
        let send_event = move |event: rt_chat::GenerateEvent| {
            let json = match event.kind.as_str() {
                "error" => json!({
                    "kind": "error",
                    "sessionId": event.session_id,
                    "messageId": event.message_id,
                    "requestId": event.request_id,
                    "message": event.finish_reason,
                })
                .to_string(),
                _ => json!({
                    "kind": event.kind,
                    "sessionId": event.session_id,
                    "messageId": event.message_id,
                    "delta": event.delta,
                    "content": event.content,
                    "finishReason": event.finish_reason,
                    "requestId": event.request_id,
                })
                .to_string(),
            };
            if let Ok(mut guard) = vm_for_task.attach_current_thread() {
                if let Ok(jstr) = guard.new_string(&json) {
                    let _ = guard.call_method(
                        cb_for_task.as_obj(),
                        "onEvent",
                        "(Ljava/lang/String;)V",
                        &[jni::objects::JValue::Object(&jstr)],
                    );
                }
            }
        };

        // Batch deltas to reduce JNI crossings.
        let mut pending = String::new();
        let mut last_flush = Instant::now();
        let mut first_delta_sent = false;
        let session_for_events = session_id.clone();
        let mut on_event = |event: rt_chat::GenerateEvent| {
            if event.kind == "delta" {
                pending.push_str(&event.delta);
                let now = Instant::now();
                if pending.len() >= 512 || now.duration_since(last_flush) >= Duration::from_millis(33) {
                    first_delta_sent = true;
                    last_flush = now;
                    send_event(rt_chat::GenerateEvent {
                        kind: "delta".into(),
                        session_id: session_for_events.clone(),
                        message_id: message_id.clone(),
                        delta: std::mem::take(&mut pending),
                        content: String::new(),
                        finish_reason: String::new(),
                        request_id: request_id.clone(),
                    });
                }
            } else {
                if !pending.is_empty() {
                    send_event(rt_chat::GenerateEvent {
                        kind: "delta".into(),
                        session_id: session_for_events.clone(),
                        message_id: message_id.clone(),
                        delta: std::mem::take(&mut pending),
                        content: String::new(),
                        finish_reason: String::new(),
                        request_id: request_id.clone(),
                    });
                }
                let _ = first_delta_sent;
                send_event(rt_chat::GenerateEvent {
                    session_id: session_for_events.clone(),
                    message_id: message_id.clone(),
                    request_id: request_id.clone(),
                    ..event
                });
            }
        };

        let result = service
            .run_prepared(&opts, &connection, &request, &message_id, &request_id, &mut on_event)
            .await;
        if let Err(e) = result {
            // run_prepared already emitted an error event; nothing further to do.
            let _ = e;
        }
    });

    result_ok(json!({
        "requestId": request_id,
        "messageId": message_id,
    }))
}

#[no_mangle]
pub extern "system" fn Java_com_rusttavern_core_NativeBridge_nativeCancelGeneration(
    mut env: JNIEnv,
    _class: JClass,
    request_id: JString,
) -> jstring {
    let rid: String = env.get_string(&request_id).map(|s| s.into()).unwrap_or_default();
    let out = match state() {
        None => result_err("not_initialized", "nativeInit has not been called"),
        Some(st) => {
            let cancelled = st.service.cancel_generation(&rid);
            result_ok(json!({"cancelled": cancelled}))
        }
    };
    env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

/// Cancels every in-flight generation for a session (called when switching sessions or exiting chat).
#[no_mangle]
pub extern "system" fn Java_com_rusttavern_core_NativeBridge_nativeCancelSession(
    mut env: JNIEnv,
    _class: JClass,
    session_id: JString,
) -> jstring {
    let sid: String = env.get_string(&session_id).map(|s| s.into()).unwrap_or_default();
    let out = match state() {
        None => result_err("not_initialized", "nativeInit has not been called"),
        Some(st) => {
            st.service.cancel_all_for_session(&sid);
            result_ok(json!({"ok": true}))
        }
    };
    env.new_string(out).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[allow(dead_code)]
fn _unused_helpers(env: JNIEnv, raw: Option<jni::sys::jstring>) -> String {
    jstring_or_empty(env, raw)
}
