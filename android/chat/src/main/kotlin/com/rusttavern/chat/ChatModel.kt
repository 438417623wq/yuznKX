package com.rusttavern.chat

import androidx.compose.runtime.MutableState
import androidx.compose.runtime.mutableStateOf
import org.json.JSONArray
import org.json.JSONObject

/**
 * In-memory model for one rendered chat message.
 *
 * [contentState] is a per-message observable cell: streaming deltas mutate only this cell so a
 * single bubble recomposes while the surrounding LazyColumn stays untouched.
 */
class UiMessage(
    val id: String,
    val role: String,
    initialContent: String,
    val swipes: MutableList<String>,
    val swipeId: Int,
    val hidden: Boolean,
    val variables: JSONObject,
) {
    val contentState: MutableState<String> = mutableStateOf(initialContent)
    val swipeState: MutableState<Int> = mutableStateOf(swipeId)
    val swipeCount: MutableState<Int> = mutableStateOf(swipes.size)

    val content: String get() = contentState.value

    fun copyWith(
        content: String = this.content,
        swipes: MutableList<String> = this.swipes,
        swipeId: Int = this.swipeId,
        hidden: Boolean = this.hidden,
        variables: JSONObject = this.variables,
    ): UiMessage = UiMessage(id, role, content, swipes, swipeId, hidden, variables)

    companion object {
        fun fromJson(o: JSONObject): UiMessage {
            val swipesArr = o.optJSONArray("swipes") ?: JSONArray()
            val swipes = (0 until swipesArr.length()).map { swipesArr.optString(it) }.toMutableList()
            if (swipes.isEmpty()) swipes.add(o.optString("content"))
            return UiMessage(
                id = o.optString("id"),
                role = o.optString("role"),
                initialContent = o.optString("content"),
                swipes = swipes,
                swipeId = o.optInt("swipe_id", 0),
                hidden = o.optBoolean("hidden", false),
                variables = o.optJSONObject("variables") ?: JSONObject(),
            )
        }
    }
}
