package com.rusttavern.webview

import android.annotation.SuppressLint
import android.content.Context
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import com.rusttavern.core.NativeBridge
import com.rusttavern.core.Repository
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.util.concurrent.ConcurrentHashMap

/**
 * JavaScript bridge exposed to the compatibility WebView.
 *
 * All methods run on the WebView's JavaBridge thread; synchronous calls into the Rust
 * core are safe there. Asynchronous generation results are pushed back with
 * `window.__rtEvent(json)` on the main thread.
 */
class CompatBridge(
    private val context: Context,
    private val webView: WebView,
    private val sessionId: String,
    private val ownerCharacterId: String,
) {
    private val mainHandler = android.os.Handler(android.os.Looper.getMainLooper())
    private val activeRequests = ConcurrentHashMap<String, String>() // requestId -> kind

    @JavascriptInterface
    fun call(method: String, payloadJson: String): String {
        return try {
            val payload = if (payloadJson.isBlank()) JSONObject() else JSONObject(payloadJson)
            val result = dispatch(method, payload)
            JSONObject().put("ok", true).put("data", result).toString()
        } catch (t: Throwable) {
            JSONObject().put("ok", false).put("error", JSONObject().put("message", t.message ?: t.javaClass.simpleName)).toString()
        }
    }

    @JavascriptInterface
    fun log(level: String, message: String) {
        android.util.Log.println(
            when (level.lowercase()) { "error" -> android.util.Log.ERROR; "warn" -> android.util.Log.WARN; else -> android.util.Log.DEBUG },
            "RustTavernJS",
            message,
        )
    }

    private fun dispatch(method: String, p: JSONObject): Any {
        return when (method) {
            // ---- Snapshot / context ----
            "snapshot" -> Repository.info()
            "compat.snapshot" -> {
                val req = JSONObject().put("sessionId", sessionId).put("ownerCharacterId", ownerCharacterId)
                NativeBridge.call("compat.snapshot", req)
            }
            // ---- Characters ----
            "characters.list" -> Repository.listCharacters().map { it.raw }
            "characters.get" -> Repository.getCharacter(p.optString("id")).raw
            // ---- Chat messages ----
            "messages.all" -> {
                val res = Repository.allMessages(sessionId)
                val msgs = res.optJSONArray("messages") ?: JSONArray()
                val out = JSONArray()
                for (i in 0 until msgs.length()) {
                    val m = msgs.getJSONObject(i)
                    out.put(
                        JSONObject()
                            .put("id", m.optString("id"))
                            .put("role", m.optString("role"))
                            .put("content", m.optString("content"))
                            .put("swipes", m.optJSONArray("swipes") ?: JSONArray())
                            .put("swipe_id", m.optInt("swipe_id"))
                            .put("variables", m.optJSONObject("variables") ?: JSONObject())
                            .put("hidden", m.optBoolean("hidden"))
                            .put("branch_id", m.optString("branch_id"))
                    )
                }
                out
            }
            "messages.edit" -> {
                val saved = Repository.editMessage(p.optString("id"), p.optString("content"))
                JSONObject().put("id", saved.optString("id")).put("content", saved.optString("content"))
            }
            "messages.create" -> {
                val role = p.optString("role", "user")
                val content = p.optString("content")
                NativeBridge.call(
                    "messages.append",
                    JSONObject().put("sessionId", sessionId).put("role", role).put("content", content),
                )
            }
            "messages.append" -> {
                val role = p.optString("role", "user")
                val content = p.optString("content")
                NativeBridge.call(
                    "messages.append",
                    JSONObject().put("sessionId", sessionId).put("role", role).put("content", content),
                )
            }
            "messages.stopGeneration" -> NativeBridge.call("messages.stopGeneration")
            "messages.delete" -> {
                Repository.deleteMessage(p.optString("id"))
                JSONObject().put("ok", true)
            }
            "messages.setVariables" -> {
                val vars = p.optJSONObject("variables") ?: JSONObject()
                val saved = Repository.setMessageVariables(p.optString("id"), vars)
                JSONObject().put("id", saved.optString("id")).put("variables", saved.optJSONObject("variables") ?: JSONObject())
            }
            "messages.variables" -> Repository.messageVariables(p.optString("id"))
            "messages.switchSwipe" -> {
                val saved = Repository.switchSwipe(p.optString("id"), p.optInt("index"))
                JSONObject().put("id", saved.optString("id")).put("content", saved.optString("content")).put("swipe_id", saved.optInt("swipe_id"))
            }
            "messages.addSwipe" -> {
                val saved = Repository.addSwipe(p.optString("id"), p.optString("content"))
                JSONObject().put("id", saved.optString("id")).put("swipes", saved.optJSONArray("swipes") ?: JSONArray()).put("swipe_id", saved.optInt("swipe_id"))
            }
            // ---- Variables ----
            "variables.get" -> {
                val scope = p.optString("scope", "chat")
                val key = p.optString("key")
                val value = when (scope) {
                    "global" -> NativeBridge.call("variables.global.get", JSONObject().put("key", key)).opt("value")
                    "character", "chat", "floor" -> {
                        val owner = when (scope) {
                            "character" -> ownerCharacterId
                            "floor" -> p.optString("ownerId").ifEmpty { p.optString("messageId") }
                            else -> sessionId
                        }
                        if (scope == "floor" && owner.isNotEmpty()) {
                            // Floor variables live on the message record, isolated per swipe.
                            val res = Repository.messageVariables(owner)
                            res.optJSONObject("variables")?.opt(key)
                        } else {
                            NativeBridge.call(
                                "variables.scoped.get",
                                JSONObject().put("scope", scope).put("ownerId", owner).put("key", key),
                            ).opt("value")
                        }
                    }
                    "branch" -> NativeBridge.call(
                        "variables.scoped.get",
                        JSONObject().put("scope", "branch").put("ownerId", p.optString("ownerId", sessionId)).put("key", key),
                    ).opt("value")
                    else -> null
                }
                JSONObject().put("key", key).put("value", if (value == null) JSONObject.NULL else value)
            }
            "variables.set" -> {
                val scope = p.optString("scope", "chat")
                val key = p.optString("key")
                val value: Any = p.opt("value") ?: JSONObject.NULL
                when (scope) {
                    "global" -> NativeBridge.call("variables.global.set", JSONObject().put("key", key).put("value", value))
                    "character" -> NativeBridge.call(
                        "variables.scoped.set",
                        JSONObject().put("scope", "character").put("ownerId", ownerCharacterId).put("key", key).put("value", value),
                    )
                    "floor" -> {
                        val msgId = p.optString("ownerId").ifEmpty { p.optString("messageId") }
                        if (msgId.isEmpty()) throw IllegalArgumentException("floor scope requires messageId")
                        val current = Repository.messageVariables(msgId).optJSONObject("variables") ?: JSONObject()
                        current.put(key, value)
                        Repository.setMessageVariables(msgId, current)
                    }
                    "branch" -> NativeBridge.call(
                        "variables.scoped.set",
                        JSONObject().put("scope", "branch").put("ownerId", p.optString("ownerId", sessionId)).put("key", key).put("value", value),
                    )
                    else -> NativeBridge.call(
                        "variables.scoped.set",
                        JSONObject().put("scope", "chat").put("ownerId", sessionId).put("key", key).put("value", value),
                    )
                }
                JSONObject().put("ok", true)
            }
            "variables.delete" -> {
                val scope = p.optString("scope", "chat")
                val key = p.optString("key")
                when (scope) {
                    "global" -> NativeBridge.call("variables.global.delete", JSONObject().put("key", key))
                    "floor" -> {
                        val msgId = p.optString("ownerId").ifEmpty { p.optString("messageId") }
                        val current = Repository.messageVariables(msgId).optJSONObject("variables") ?: JSONObject()
                        current.remove(key)
                        Repository.setMessageVariables(msgId, current)
                    }
                    "character" -> NativeBridge.call(
                        "variables.scoped.delete",
                        JSONObject().put("scope", "character").put("ownerId", ownerCharacterId).put("key", key),
                    )
                    else -> NativeBridge.call(
                        "variables.scoped.delete",
                        JSONObject().put("scope", "chat").put("ownerId", sessionId).put("key", key),
                    )
                }
                JSONObject().put("ok", true)
            }
            "variables.list" -> {
                val scope = p.optString("scope", "chat")
                when (scope) {
                    "global" -> NativeBridge.call("variables.global.list")
                    "character" -> NativeBridge.call(
                        "variables.scoped.list",
                        JSONObject().put("scope", "character").put("ownerId", ownerCharacterId),
                    )
                    "floor" -> {
                        val msgId = p.optString("ownerId").ifEmpty { p.optString("messageId") }
                        val vars = Repository.messageVariables(msgId).optJSONObject("variables") ?: JSONObject()
                        val out = JSONObject()
                        val it = vars.keys()
                        while (it.hasNext()) { val k = it.next(); out.put(k, vars.opt(k)) }
                        out
                    }
                    else -> NativeBridge.call(
                        "variables.scoped.list",
                        JSONObject().put("scope", "chat").put("ownerId", sessionId),
                    )
                }
            }
            // ---- Settings ----
            "settings.get" -> Repository.getSettings()
            "settings.save" -> Repository.saveSettings(p.optJSONObject("settings") ?: JSONObject())
            "preview.build" -> {
                val injections = p.optJSONArray("injections") ?: JSONArray()
                Repository.buildPreview(sessionId, injections)
            }
            "sessions.get" -> Repository.getSession(sessionId)
            "sessions.update" -> Repository.updateSession(p.optJSONObject("session") ?: Repository.getSession(sessionId))
            "branches.list" -> Repository.listBranches(sessionId).map { it }
            // ---- Worldbooks ----
            "worldbooks.list" -> Repository.listWorldbooks()
            "worldbooks.get" -> Repository.getWorldbook(p.optString("id"))
            "worldbooks.save" -> Repository.saveWorldbook(p.optJSONObject("worldbook") ?: JSONObject())
            "worldbooks.delete" -> { Repository.deleteWorldbook(p.optString("id")); JSONObject().put("ok", true) }
            "worldbooks.import" -> Repository.importWorldbook(p.optJSONObject("value") ?: JSONObject())
            // ---- Presets ----
            "presets.list" -> Repository.listPresets()
            "presets.get" -> NativeBridge.call("presets.get", JSONObject().put("id", p.optString("id")))
            "presets.setActive" -> {
                val s = Repository.getSettings()
                s.put("active_preset_id", if (p.optString("id").isEmpty()) JSONObject.NULL else p.optString("id"))
                Repository.saveSettings(s)
                JSONObject().put("ok", true)
            }
            // ---- Regex ----
            "regex.list" -> Repository.listRegex()
            "regex.save" -> Repository.saveRegex(p.optJSONObject("script") ?: JSONObject())
            "regex.delete" -> { Repository.deleteRegex(p.optString("id")); JSONObject().put("ok", true) }
            "regex.apply" -> Repository.applyRegex(
                p.optString("text"), p.optInt("placement", 2), p.optJSONArray("scripts"),
            )
            // ---- Personas ----
            "personas.list" -> Repository.listPersonas()
            "personas.save" -> Repository.savePersona(p.optJSONObject("persona") ?: JSONObject())
            // ---- Async generation ----
            "generate" -> startGenerate(p)
            "generateRaw" -> startGenerateRaw(p)
            "generate.cancel" -> {
                val rid = p.optString("requestId")
                if (rid.isNotEmpty()) Repository.cancelGeneration(rid) else Repository.cancelSession(sessionId)
                JSONObject().put("ok", true)
            }
            "macro.expand" -> Repository.buildPreview(sessionId)
            else -> throw IllegalArgumentException("unsupported compat method: $method")
        }
    }

    private fun startGenerate(p: JSONObject): JSONObject {
        val options = JSONObject()
            .put("session_id", sessionId)
            .put("connection_id", p.optString("connection_id", ""))
            .put("regenerate_message_id", p.opt("regenerate_message_id") ?: JSONObject.NULL)
            .put("swipe_message_id", p.opt("swipe_message_id") ?: JSONObject.NULL)
            .put("continue_from_history", p.optBoolean("continue_from_history", true))
            .put("user_text", p.opt("user_text") ?: JSONObject.NULL)
            .put("mode", "compat")
        val started = Repository.startGeneration(options) { event -> pushEvent(event) }
        activeRequests[started.optString("requestId")] = "chat"
        return started
    }

    private fun startGenerateRaw(p: JSONObject): JSONObject {
        // Raw generation bypasses chat history and does not add messages.
        val thread = Thread {
            try {
                val payload = JSONObject()
                    .put("prompt", p.optString("prompt"))
                    .put("system", p.opt("system") ?: JSONObject.NULL)
                    .put("connectionId", p.optString("connectionId"))
                    .put("maxTokens", p.optInt("maxTokens", 0))
                val res = withTimeout(120_000) { NativeBridge.call("chat.generateRaw", payload) }
                val ev = JSONObject()
                    .put("type", "GENERATION_ENDED")
                    .put("requestId", p.optString("requestId"))
                    .put("text", res.optString("text"))
                    .put("raw", res.optString("text"))
                    .put("success", true)
                pushEvent(ev)
            } catch (t: Throwable) {
                val ev = JSONObject()
                    .put("type", "GENERATION_ENDED")
                    .put("requestId", p.optString("requestId"))
                    .put("success", false)
                    .put("error", t.message ?: "generateRaw failed")
                pushEvent(ev)
            }
        }
        thread.start()
        return JSONObject().put("requestId", p.optString("requestId")).put("started", true)
    }

    private fun <T> withTimeout(ms: Long, block: () -> T): T {
        var result: Result<T>? = null
        val t = Thread {
            result = runCatching(block)
        }
        t.start()
        t.join(ms)
        if (t.isAlive) {
            t.interrupt()
            throw java.util.concurrent.TimeoutException("generateRaw timed out")
        }
        return result!!.getOrThrow()
    }

    private fun pushEvent(event: JSONObject) {
        val js = "window.__rtEvent && window.__rtEvent(${JSONObject.quote(event.toString())});"
        mainHandler.post {
            try {
                webView.evaluateJavascript(js, null)
            } catch (_: Throwable) {}
        }
    }

    /** Called by activity to release state when the page is destroyed. */
    fun release() {
        activeRequests.clear()
    }
}
