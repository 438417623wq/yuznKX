package com.rusttavern.core

import android.content.Context
import android.content.SharedPreferences
import org.json.JSONArray
import org.json.JSONObject

/**
 * High-level typed access to the Rust core. All methods are blocking and must be
 * invoked off the main thread (the Rust bridge uses synchronous JNI calls).
 */
object Repository {
    private lateinit var appContext: Context
    private lateinit var prefs: SharedPreferences

    fun init(context: Context): Boolean {
        appContext = context.applicationContext
        prefs = appContext.getSharedPreferences("rusttavern_ui", Context.MODE_PRIVATE)
        return NativeBridge.init(appContext)
    }

    fun uiPrefs(): SharedPreferences = prefs

    // ---------------- System ----------------
    fun info(): JSONObject = NativeBridge.call("system.info")
    fun checkpoint(): JSONObject = NativeBridge.call("system.checkpoint")

    // ---------------- Characters ----------------
    data class Character(
        val id: String,
        val name: String,
        val description: String,
        val personality: String,
        val scenario: String,
        val firstMes: String,
        val avatar: String?,
        val tags: List<String>,
        val alternateGreetings: List<String>,
        val raw: JSONObject,
    )

    fun parseCharacter(o: JSONObject): Character = Character(
        id = o.optString("id"),
        name = o.optString("name"),
        description = o.optString("description"),
        personality = o.optString("personality"),
        scenario = o.optString("scenario"),
        firstMes = o.optString("first_mes"),
        avatar = if (o.has("avatar") && !o.isNull("avatar")) o.optString("avatar") else null,
        tags = o.optJSONArray("tags")?.let { arr -> (0 until arr.length()).map { arr.optString(it) } } ?: emptyList(),
        alternateGreetings = o.optJSONArray("alternate_greetings")?.let { arr ->
            (0 until arr.length()).map { arr.optString(it) }
        } ?: emptyList(),
        raw = o,
    )

    fun listCharacters(): List<Character> {
        val arr = NativeBridge.callArray("characters.list")
        return (0 until arr.length()).map { parseCharacter(arr.getJSONObject(it)) }
    }

    fun getCharacter(id: String): Character =
        parseCharacter(NativeBridge.call("characters.get", JSONObject().put("id", id)))

    fun saveCharacter(character: JSONObject): JSONObject =
        NativeBridge.call("characters.save", JSONObject().put("character", character))

    fun deleteCharacter(id: String) {
        NativeBridge.call("characters.delete", JSONObject().put("id", id))
    }

    fun importCharacter(bytes: ByteArray): JSONObject {
        val b64 = android.util.Base64.encodeToString(bytes, android.util.Base64.NO_WRAP)
        return NativeBridge.call("characters.import", JSONObject().put("data", b64))
    }

    fun exportCharacter(id: String, format: String): Pair<String, ByteArray> {
        val res = NativeBridge.call("characters.export", JSONObject().put("id", id).put("format", format))
        val bytes = android.util.Base64.decode(res.getString("data"), android.util.Base64.NO_WRAP)
        return res.getString("fileName") to bytes
    }

    // ---------------- Sessions ----------------
    fun listSessions(characterId: String? = null): List<JSONObject> {
        val payload = JSONObject()
        if (characterId != null) payload.put("characterId", characterId)
        val res = NativeBridge.callArray("sessions.list", payload)
        val arr = res
        return (0 until arr.length()).map { arr.getJSONObject(it) }
    }

    fun createSession(characterId: String, title: String? = null): JSONObject {
        val p = JSONObject().put("characterId", characterId)
        if (!title.isNullOrBlank()) p.put("title", title)
        return NativeBridge.call("sessions.create", p)
    }

    fun getSession(id: String): JSONObject = NativeBridge.call("sessions.get", JSONObject().put("id", id))

    fun updateSession(session: JSONObject): JSONObject =
        NativeBridge.call("sessions.update", JSONObject().put("session", session))

    fun deleteSession(id: String) {
        NativeBridge.call("sessions.delete", JSONObject().put("id", id))
    }

    fun listBranches(sessionId: String): List<JSONObject> {
        val arr = NativeBridge.callArray("sessions.branches", JSONObject().put("sessionId", sessionId))
        return (0 until arr.length()).map { arr.getJSONObject(it) }
    }

    fun createBranch(sessionId: String, name: String, copyMessages: Boolean): JSONObject =
        NativeBridge.call(
            "sessions.createBranch",
            JSONObject().put("sessionId", sessionId).put("name", name).put("copyMessages", copyMessages),
        )

    fun switchBranch(sessionId: String, branchId: String): JSONObject =
        NativeBridge.call("sessions.switchBranch", JSONObject().put("sessionId", sessionId).put("branchId", branchId))

    fun deleteBranch(sessionId: String, branchId: String) {
        NativeBridge.call("sessions.deleteBranch", JSONObject().put("sessionId", sessionId).put("branchId", branchId))
    }

    // ---------------- Messages ----------------
    fun pageMessages(sessionId: String, branchId: String?, limit: Int, beforeMessageId: String? = null): JSONObject {
        val p = JSONObject().put("sessionId", sessionId).put("limit", limit)
        if (branchId != null) p.put("branchId", branchId)
        if (beforeMessageId != null) p.put("beforeMessageId", beforeMessageId)
        return NativeBridge.call("messages.page", p)
    }

    fun allMessages(sessionId: String): JSONObject = NativeBridge.call("messages.all", JSONObject().put("sessionId", sessionId))

    fun editMessage(id: String, content: String): JSONObject =
        NativeBridge.call("messages.edit", JSONObject().put("id", id).put("content", content))

    fun deleteMessage(id: String) {
        NativeBridge.call("messages.delete", JSONObject().put("id", id))
    }

    fun deleteMessagesFrom(sessionId: String, messageId: String) {
        NativeBridge.call("messages.deleteFrom", JSONObject().put("sessionId", sessionId).put("messageId", messageId))
    }

    fun switchSwipe(id: String, index: Int): JSONObject =
        NativeBridge.call("messages.switchSwipe", JSONObject().put("id", id).put("index", index))

    fun deleteSwipe(id: String, index: Int): JSONObject =
        NativeBridge.call("messages.deleteSwipe", JSONObject().put("id", id).put("index", index))

    fun addSwipe(id: String, content: String): JSONObject =
        NativeBridge.call("messages.addSwipe", JSONObject().put("id", id).put("content", content))

    fun setMessageVariables(id: String, variables: JSONObject): JSONObject =
        NativeBridge.call("messages.setVariables", JSONObject().put("id", id).put("variables", variables))

    fun messageVariables(id: String): JSONObject =
        NativeBridge.call("messages.variables", JSONObject().put("id", id))

    // ---------------- Preview ----------------
    fun buildPreview(sessionId: String, injections: JSONArray = JSONArray()): JSONObject =
        NativeBridge.call("preview.build", JSONObject().put("sessionId", sessionId).put("injections", injections))

    // ---------------- Presets ----------------
    fun listPresets(): List<JSONObject> {
        val arr = NativeBridge.callArray("presets.list")
        return (0 until arr.length()).map { arr.getJSONObject(it) }
    }

    fun savePreset(preset: JSONObject): JSONObject =
        NativeBridge.call("presets.save", JSONObject().put("preset", preset))

    fun deletePreset(id: String) {
        NativeBridge.call("presets.delete", JSONObject().put("id", id))
    }

    fun importPreset(value: org.json.JSONObject, name: String? = null): JSONObject {
        val p = JSONObject().put("value", value)
        if (!name.isNullOrBlank()) p.put("name", name)
        return NativeBridge.call("presets.import", p)
    }

    fun exportPreset(id: String): JSONObject = NativeBridge.call("presets.export", JSONObject().put("id", id))

    // ---------------- Worldbooks ----------------
    fun listWorldbooks(): List<JSONObject> {
        val arr = NativeBridge.callArray("worldbooks.list")
        return (0 until arr.length()).map { arr.getJSONObject(it) }
    }

    fun getWorldbook(id: String): JSONObject = NativeBridge.call("worldbooks.get", JSONObject().put("id", id))
    fun saveWorldbook(worldbook: JSONObject): JSONObject =
        NativeBridge.call("worldbooks.save", JSONObject().put("worldbook", worldbook))
    fun deleteWorldbook(id: String) { NativeBridge.call("worldbooks.delete", JSONObject().put("id", id)) }
    fun importWorldbook(value: JSONObject, name: String? = null): JSONObject {
        val p = JSONObject().put("value", value)
        if (!name.isNullOrBlank()) p.put("name", name)
        return NativeBridge.call("worldbooks.import", p)
    }
    fun exportWorldbook(id: String): JSONObject = NativeBridge.call("worldbooks.export", JSONObject().put("id", id))

    // ---------------- Regex ----------------
    fun listRegex(): List<JSONObject> {
        val arr = NativeBridge.callArray("regex.list")
        return (0 until arr.length()).map { arr.getJSONObject(it) }
    }
    fun saveRegex(script: JSONObject): JSONObject =
        NativeBridge.call("regex.save", JSONObject().put("script", script))
    fun deleteRegex(id: String) { NativeBridge.call("regex.delete", JSONObject().put("id", id)) }
    fun applyRegex(text: String, placement: Int, scriptsJson: JSONArray? = null): JSONObject {
        val p = JSONObject().put("text", text).put("placement", placement)
        if (scriptsJson != null) p.put("scripts", scriptsJson)
        return NativeBridge.call("regex.apply", p)
    }

    // ---------------- Personas ----------------
    fun listPersonas(): List<JSONObject> {
        val arr = NativeBridge.callArray("personas.list")
        return (0 until arr.length()).map { arr.getJSONObject(it) }
    }
    fun savePersona(persona: JSONObject): JSONObject =
        NativeBridge.call("personas.save", JSONObject().put("persona", persona))
    fun deletePersona(id: String) { NativeBridge.call("personas.delete", JSONObject().put("id", id)) }

    // ---------------- Connections ----------------
    fun listConnections(): List<JSONObject> {
        val arr = NativeBridge.callArray("connections.list")
        return (0 until arr.length()).map { arr.getJSONObject(it) }
    }
    fun getConnection(id: String): JSONObject = NativeBridge.call("connections.get", JSONObject().put("id", id))
    fun saveConnection(conn: JSONObject): JSONObject =
        NativeBridge.call("connections.save", JSONObject().put("connection", conn))
    fun deleteConnection(id: String) { NativeBridge.call("connections.delete", JSONObject().put("id", id)) }
    fun testConnection(conn: JSONObject): JSONObject =
        NativeBridge.call("connections.test", JSONObject().put("connection", conn))
    fun listModels(connId: String): JSONObject =
        NativeBridge.call("compat.models.list", JSONObject().put("id", connId))
    fun listModels(connection: JSONObject): JSONObject =
        NativeBridge.call("compat.models.list", JSONObject().put("connection", JSONObject(connection.toString())))

    // ---------------- Settings ----------------
    fun getSettings(): JSONObject = NativeBridge.call("settings.get")
    fun saveSettings(settings: JSONObject): JSONObject =
        NativeBridge.call("settings.save", JSONObject().put("settings", settings))

    // ---------------- Variables ----------------
    fun listGlobalVariables(): List<JSONObject> {
        val arr = NativeBridge.callArray("variables.global.list")
        return (0 until arr.length()).map { arr.getJSONObject(it) }
    }
    fun setGlobalVariable(key: String, value: Any) {
        NativeBridge.call("variables.global.set", JSONObject().put("key", key).put("value", value))
    }
    fun deleteGlobalVariable(key: String) {
        NativeBridge.call("variables.global.delete", JSONObject().put("key", key))
    }
    fun listScopedVariables(scope: String, ownerId: String): List<JSONObject> {
        val arr = NativeBridge.callArray(
            "variables.scoped.list",
            JSONObject().put("scope", scope).put("ownerId", ownerId),
        )
        return (0 until arr.length()).map { arr.getJSONObject(it) }
    }
    fun setScopedVariable(scope: String, ownerId: String, key: String, value: Any) {
        NativeBridge.call(
            "variables.scoped.set",
            JSONObject().put("scope", scope).put("ownerId", ownerId).put("key", key).put("value", value),
        )
    }
    fun deleteScopedVariable(scope: String, ownerId: String, key: String) {
        NativeBridge.call(
            "variables.scoped.delete",
            JSONObject().put("scope", scope).put("ownerId", ownerId).put("key", key),
        )
    }

    // ---------------- Backup ----------------
    fun exportBackup(): JSONObject = NativeBridge.call("backup.export")
    fun importBackup(json: String, mode: String): JSONObject =
        NativeBridge.call("backup.import", JSONObject().put("json", json).put("mode", mode))

    // ---------------- Generation ----------------
    fun startGeneration(options: JSONObject, onEvent: (JSONObject) -> Unit): JSONObject =
        NativeBridge.startGeneration(options, onEvent)

    fun cancelGeneration(requestId: String) = NativeBridge.cancelGeneration(requestId)
    fun cancelSession(sessionId: String) = NativeBridge.cancelSession(sessionId)
}
