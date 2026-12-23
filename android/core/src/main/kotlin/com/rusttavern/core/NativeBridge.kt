package com.rusttavern.core

import android.content.Context
import android.util.Log
import org.json.JSONObject
import java.io.File

/**
 * Thin synchronous JNI wrapper over the Rust core.
 * Every call returns the parsed JSON `data` payload, or throws [NativeException].
 */
object NativeBridge {
    private const val TAG = "RustTavern"
    enum class Status { UNINITIALIZED, READY, FAILED }

    init {
        try {
            System.loadLibrary("rusttavern")
        } catch (t: Throwable) {
            Log.e(TAG, "loadLibrary(rusttavern) failed", t)
        }
    }

    @Volatile var status: Status = Status.UNINITIALIZED
        private set
    @Volatile var initError: String? = null
        private set

    private external fun nativeInit(dataDir: String): String
    private external fun nativeCall(method: String, payload: String): String
    private external fun nativeStartGeneration(payload: String, callback: GenerationCallback): String
    private external fun nativeCancelGeneration(requestId: String): String
    private external fun nativeCancelSession(sessionId: String): String

    class NativeException(val code: String, message: String) : RuntimeException(message)

    fun interface GenerationCallback {
        fun onEvent(json: String)
    }

    fun init(context: Context) : Boolean {
        if (status == Status.READY) return true
        synchronized(this) {
            if (status == Status.READY) return true
            return try {
                val dir = File(context.filesDir, "rusttavern").apply { mkdirs() }
                val result = JSONObject(nativeInit(dir.absolutePath))
                if (result.optBoolean("ok")) {
                    status = Status.READY
                    initError = null
                    true
                } else {
                    status = Status.FAILED
                    initError = result.optJSONObject("error")?.optString("message") ?: "native init failed"
                    false
                }
            } catch (t: Throwable) {
                status = Status.FAILED
                initError = t.message ?: t.javaClass.simpleName
                Log.e(TAG, "native init failed", t)
                false
            }
        }
    }

    fun callRaw(method: String, payload: JSONObject = JSONObject()): JSONObject {
        if (status != Status.READY) {
            throw NativeException("not_initialized", initError ?: "native core is not initialized")
        }
        val raw = nativeCall(method, payload.toString())
        val root = JSONObject(raw)
        if (!root.optBoolean("ok")) {
            val err = root.optJSONObject("error")
            throw NativeException(
                err?.optString("code") ?: "error",
                err?.optString("message") ?: "native call failed",
            )
        }
        return root.optJSONObject("data") ?: JSONObject()
    }

    /** Like [callRaw] but returns a JSON array payload (list endpoints). */
    fun callArray(method: String, payload: JSONObject = JSONObject()): org.json.JSONArray {
        if (status != Status.READY) {
            throw NativeException("not_initialized", initError ?: "native core is not initialized")
        }
        val raw = nativeCall(method, payload.toString())
        val root = JSONObject(raw)
        if (!root.optBoolean("ok")) {
            val err = root.optJSONObject("error")
            throw NativeException(
                err?.optString("code") ?: "error",
                err?.optString("message") ?: "native call failed",
            )
        }
        return root.optJSONArray("data") ?: org.json.JSONArray()
    }

    fun call(method: String, payload: JSONObject = JSONObject()): JSONObject = callRaw(method, payload)

    fun startGeneration(payload: JSONObject, callback: (JSONObject) -> Unit): JSONObject {
        if (status != Status.READY) throw NativeException("not_initialized", "native core is not initialized")
        val raw = nativeStartGeneration(payload.toString(), GenerationCallback { json ->
            try {
                callback(JSONObject(json))
            } catch (t: Throwable) {
                Log.e(TAG, "generation callback failed", t)
            }
        })
        val root = JSONObject(raw)
        if (!root.optBoolean("ok")) {
            val err = root.optJSONObject("error")
            throw NativeException(err?.optString("code") ?: "error", err?.optString("message") ?: "generation start failed")
        }
        return root.optJSONObject("data") ?: JSONObject()
    }

    fun cancelGeneration(requestId: String) {
        try { nativeCancelGeneration(requestId) } catch (_: Throwable) {}
    }

    fun cancelSession(sessionId: String) {
        try { nativeCancelSession(sessionId) } catch (_: Throwable) {}
    }

    /** Runs work on a background thread and delivers result on main. */
    fun <T> background(block: () -> T, onResult: (Result<T>) -> Unit) {
        Thread {
            val r = runCatching(block)
            android.os.Handler(android.os.Looper.getMainLooper()).post { onResult(r) }
        }.start()
    }
}
