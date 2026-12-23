package com.rusttavern.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import com.rusttavern.chat.UiMessage
import com.rusttavern.core.Repository
import com.rusttavern.ui.MarkdownMessage
import com.rusttavern.ui.Tab
import com.rusttavern.ui.components.*
import com.rusttavern.ui.optId
import com.rusttavern.ui.theme.LocalRtColors
import com.rusttavern.ui.theme.LocalRtDark
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/**
 * Pure-Compose liquid glass chat screen.
 *
 *  - Frosted floating header (character avatar, session title, actions)
 *  - LazyColumn message list scrolling behind the header and floating input capsule
 *  - Per-message [UiMessage.contentState] cells so streaming only recomposes one bubble
 *  - Swipe left/right on an AI bubble to cycle candidate swipes
 *  - All auxiliary surfaces (sessions, new session, branches, edit, preview) are glass bottom sheets
 */
@Composable
fun ChatScreen(
    sessions: List<JSONObject>,
    characters: List<JSONObject>,
    selectedSessionId: String?,
    onSelectSession: (String?) -> Unit,
    onSessionsChanged: () -> Unit,
    onToast: (String) -> Unit,
    onPushChanged: (Boolean) -> Unit,
    onOpenDrawer: () -> Unit,
    onOpenCompat: () -> Unit,
    newSessionRequest: Int,
    onGoToTab: (Tab) -> Unit,
) {
    val c = LocalRtColors.current
    val dark = LocalRtDark.current
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val listState = rememberLazyListState()

    var messages by remember { mutableStateOf<List<UiMessage>>(emptyList()) }
    var session by remember { mutableStateOf<JSONObject?>(null) }
    var character by remember { mutableStateOf<JSONObject?>(null) }
    var branches by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var activeBranchId by remember { mutableStateOf<String?>(null) }
    var input by remember { mutableStateOf("") }
    var generating by remember { mutableStateOf(false) }
    var activeRequestId by remember { mutableStateOf<String?>(null) }
    var activeMessageId by remember { mutableStateOf<String?>(null) }
    var showSessionPicker by remember { mutableStateOf(false) }
    var showNewSession by remember { mutableStateOf(false) }
    var showPreview by remember { mutableStateOf(false) }
    var previewJson by remember { mutableStateOf<JSONObject?>(null) }
    var showBranchMenu by remember { mutableStateOf(false) }
    var editTarget by remember { mutableStateOf<UiMessage?>(null) }
    var showJumpToBottom by remember { mutableStateOf(false) }
    val currentSessionId by rememberUpdatedState(selectedSessionId)

    /** Pins the list to the very bottom, even when the last bubble is taller than the viewport. */
    suspend fun scrollToBottom(animate: Boolean = true) {
        val last = messages.lastIndex
        if (last < 0) return
        runCatching {
            if (animate) listState.animateScrollToItem(last, Int.MAX_VALUE)
            else listState.scrollToItem(last, Int.MAX_VALUE)
        }
    }

    suspend fun loadMessages(sid: String, branchId: String?) {
        val res = withContext(Dispatchers.IO) {
            runCatching { Repository.pageMessages(sid, branchId, 200) }.getOrNull()
        } ?: return
        val arr = res.optJSONArray("messages") ?: JSONArray()
        messages = (0 until arr.length()).map { UiMessage.fromJson(arr.getJSONObject(it)) }
        delay(30)
        scrollToBottom(animate = false)
    }

    suspend fun loadSession(sid: String) {
        val data = withContext(Dispatchers.IO) {
            runCatching {
                val s = Repository.getSession(sid)
                val ch = runCatching { Repository.getCharacter(s.optId("character_id")) }.getOrNull()
                val br = Repository.listBranches(sid)
                Triple(s, ch, br)
            }.getOrNull()
        } ?: return
        session = data.first
        character = data.second?.raw
        branches = data.third
        activeBranchId = data.first.optId("active_branch_id").ifEmpty { data.third.firstOrNull()?.optString("id") }
        loadMessages(sid, activeBranchId)
    }

    suspend fun switchSwipe(msg: UiMessage, index: Int) {
        withContext(Dispatchers.IO) { runCatching { Repository.switchSwipe(msg.id, index) } }
        loadMessages(selectedSessionId ?: return, activeBranchId)
    }

    LaunchedEffect(selectedSessionId) {
        val sid = selectedSessionId
        if (sid != null) loadSession(sid) else {
            messages = emptyList()
            session = null
            character = null
        }
    }

    // Track whether the user is near the bottom (to show the "scroll to bottom" glass FAB).
    LaunchedEffect(listState) {
        snapshotFlow {
            val total = listState.layoutInfo.totalItemsCount
            val lastVisible = listState.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0
            total > 0 && lastVisible < total - 2
        }.collect { showJumpToBottom = it }
    }

    fun appendStreamingDelta(msgId: String, delta: String) {
        val idx = messages.indexOfFirst { it.id == msgId }
        if (idx < 0) return
        val msg = messages[idx]
        // Mutating only the message's own observable cell keeps the rest of the list untouched.
        msg.contentState.value = msg.contentState.value + delta
    }

    fun startGeneration(
        sid: String,
        regenerateId: String?,
        swipeId: String?,
        userText: String?,
    ): Boolean {
        if (generating) return false
        generating = true
        val payload = JSONObject()
            .put("session_id", sid)
            .put("connection_id", "")
            .put("regenerate_message_id", regenerateId ?: JSONObject.NULL)
            .put("swipe_message_id", swipeId ?: JSONObject.NULL)
            .put("continue_from_history", userText == null)
            .put("user_text", userText ?: JSONObject.NULL)
            .put("mode", "native")
            .put("seat", JSONObject.NULL)
        val started = runCatching {
            Repository.startGeneration(payload) { event ->
                val kind = event.optString("kind")
                val msgId = event.optString("messageId")
                scope.launch {
                    if (currentSessionId != sid) {
                        if (kind == "done" || kind == "cancelled" || kind == "error") onSessionsChanged()
                        return@launch
                    }
                    when (kind) {
                        "start" -> {
                            activeMessageId = msgId
                            if (regenerateId == null && swipeId == null) {
                                // Replace the optimistic user row with the server-confirmed one.
                                val placeholder = UiMessage(msgId, "assistant", "", mutableListOf(""), 0, false, JSONObject())
                                messages = messages + placeholder
                                delay(20)
                                scrollToBottom()
                            } else if (regenerateId != null) {
                                messages.firstOrNull { it.id == regenerateId }?.let { m ->
                                    m.contentState.value = ""
                                    m.swipeCount.value = m.swipeCount.value.coerceAtLeast(1)
                                }
                            } else if (swipeId != null) {
                                messages.firstOrNull { it.id == swipeId }?.let { m ->
                                    m.contentState.value = ""
                                    val nextSwipe = m.swipeCount.value
                                    m.swipeState.value = nextSwipe
                                    m.swipeCount.value = nextSwipe + 1
                                }
                            }
                        }
                        "delta" -> {
                            val delta = event.optString("delta")
                            if (delta.isNotEmpty()) appendStreamingDelta(msgId, delta)
                        }
                        "done", "cancelled" -> {
                            generating = false
                            activeRequestId = null
                            activeMessageId = null
                            val target = messages.firstOrNull { it.id == msgId }
                            val content = event.optString("content")
                            if (target != null) {
                                target.contentState.value = content
                                scrollToBottom()
                            }
                            scope.launch { loadSession(sid) }
                            onSessionsChanged()
                        }
                        "error" -> {
                            generating = false
                            activeRequestId = null
                            activeMessageId = null
                            onToast("生成失败: ${event.optString("message")}")
                            scope.launch { loadSession(sid) }
                        }
                    }
                }
            }
        }
        val startedOk = started.getOrNull()
        if (startedOk != null) {
            activeRequestId = startedOk.optString("requestId")
            activeMessageId = startedOk.optString("messageId")
            return true
        } else {
            generating = false
            val err = started.exceptionOrNull()
            onToast("发送失败: ${err?.message ?: "未知错误"}")
            return false
        }
    }

    LaunchedEffect(newSessionRequest) {
        if (newSessionRequest > 0) showNewSession = true
    }

    Column(Modifier.fillMaxSize()) {
        TavernTopBar(
            title = character?.optString("name")?.ifEmpty { null } ?: "未选择角色",
            subtitle = session?.optString("title")?.ifEmpty { "新会话" } ?: "选择或新建会话",
            onOpenDrawer = onOpenDrawer,
            avatar = {
                TavernAvatar(
                    name = character?.optString("name")?.ifEmpty { null } ?: "?",
                    avatarB64 = character?.optString("avatar")?.takeIf { it.isNotBlank() },
                    size = 40.dp,
                    modifier = Modifier.bouncyClickable(pressedScale = 0.96f, haptic = false) { showSessionPicker = true },
                )
            },
            actions = {
                GlassIconButton(
                    icon = IosIcon.Branch,
                    contentDescription = "分支",
                    size = 36.dp,
                    iconSize = 18.dp,
                    enabled = sessions.isNotEmpty(),
                    onClick = { showBranchMenu = true },
                )
                GlassIconButton(
                    icon = IosIcon.Eye,
                    contentDescription = "提示词预览",
                    size = 36.dp,
                    iconSize = 18.dp,
                    onClick = {
                        val sid = selectedSessionId
                        if (sid == null) { onToast("没有会话"); return@GlassIconButton }
                        scope.launch {
                            val p = withContext(Dispatchers.IO) { runCatching { Repository.buildPreview(sid) }.getOrNull() }
                            if (p != null) { previewJson = p; showPreview = true } else onToast("预览失败")
                        }
                    },
                )
                GlassIconButton(
                    icon = IosIcon.Code,
                    contentDescription = "打开兼容前端",
                    size = 36.dp,
                    iconSize = 18.dp,
                    onClick = onOpenCompat,
                )
                GlassIconButton(
                    icon = IosIcon.Plus,
                    contentDescription = "新建会话",
                    size = 36.dp,
                    iconSize = 18.dp,
                    onClick = { showNewSession = true },
                )
            },
        )

        Box(Modifier.fillMaxWidth().weight(1f)) {
            // ── Messages ─────────────────────────────────────────────────────────────
            if (selectedSessionId == null) {
                Column(
                    Modifier.fillMaxSize().padding(horizontal = 32.dp),
                    verticalArrangement = Arrangement.Center,
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    GlassEmptyState(
                        icon = IosIcon.Chat,
                        title = "还没有会话",
                        subtitle = "先到「角色」页创建一个角色并开聊，或导入角色卡。",
                        action = {
                            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                                GlassPrimaryButton("新建会话", onClick = { showNewSession = true }, accent = c.accent)
                                GlassSecondaryButton("去角色页", onClick = { onGoToTab(Tab.CHARACTERS) }, tint = c.text)
                            }
                        },
                    )
                }
            } else {
                LazyColumn(
                    state = listState,
                    modifier = Modifier.fillMaxSize().optionalHazeSource(LocalHazeState.current),
                    contentPadding = PaddingValues(top = 18.dp, bottom = 18.dp),
                ) {
                    items(messages, key = { it.id }) { msg ->
                        ChatBubbleRow(
                            msg = msg,
                            charName = character?.optString("name")?.ifEmpty { null } ?: "角色",
                            charAvatar = character?.optString("avatar")?.takeIf { it.isNotBlank() },
                            fontSize = 15.5f,
                            onEdit = { editTarget = msg },
                            onSwipeTo = { idx -> scope.launch { switchSwipe(msg, idx) } },
                            onRegenerate = {
                                val sid = currentSessionId ?: return@ChatBubbleRow
                                scope.launch {
                                    if (msg.role == "assistant") {
                                        startGeneration(sid, msg.id, null, null)
                                    }
                                }
                            },
                            onOpenCompat = onOpenCompat,
                        )
                    }
                    if (messages.isEmpty() && generating) {
                        item {
                            Row(
                                Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 16.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                TypingDots()
                                Text("正在思考…", color = c.muted, fontSize = 12.sp)
                            }
                        }
                    }
                }
            }

            androidx.compose.animation.AnimatedVisibility(
                visible = showJumpToBottom && selectedSessionId != null,
                enter = fadeIn() + slideInVertically { it / 2 },
                exit = fadeOut() + slideOutVertically { it / 2 },
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .padding(end = 14.dp, bottom = 14.dp)
                    .zIndex(2f),
            ) {
                GlassIconButton(
                    icon = IosIcon.ArrowDown,
                    contentDescription = "回到底部",
                    size = 40.dp,
                    iconSize = 18.dp,
                    onClick = { scope.launch { scrollToBottom() } },
                )
            }
        }

        if (selectedSessionId != null) {
            ChatInputCapsule(
                input = input,
                onInputChange = { input = it },
                generating = generating,
                onSend = {
                    val text = input.trim()
                    if (text.isEmpty()) { onToast("请输入内容"); return@ChatInputCapsule }
                    val sid = selectedSessionId
                    input = ""
                    val temp = UiMessage("tmp_${System.nanoTime()}", "user", text, mutableListOf(text), 0, false, JSONObject())
                    messages = messages + temp
                    scope.launch {
                        delay(30)
                        scrollToBottom()
                    }
                    if (!startGeneration(sid, null, null, text)) {
                        messages = messages.filterNot { it.id == temp.id }
                        input = text
                    }
                },
                onStop = {
                    activeRequestId?.let { Repository.cancelGeneration(it) } ?: onToast("无进行中的请求")
                },
            )
        }
    }

    // ── Session picker sheet ─────────────────────────────────────────────────────
    GlassBottomSheet(
        visible = showSessionPicker,
        onDismiss = { showSessionPicker = false },
        title = "会话列表",
    ) {
        LazyColumn(
            Modifier.fillMaxWidth().heightIn(max = 520.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
            contentPadding = PaddingValues(bottom = 10.dp),
        ) {
            items(sessions, key = { it.optString("id") }) { s ->
                val sid = s.optString("id")
                val char = characters.firstOrNull { it.optString("id") == s.optString("character_id") }
                val charName = char?.optString("name") ?: "?"
                val active = sid == selectedSessionId
                Row(
                    Modifier
                        .fillMaxWidth()
                        .glassCard(
                            RoundedCornerShape(18.dp),
                            tintAlpha = if (active) 0.95f else 0.72f,
                            elevated = false,
                        )
                        .bouncyClickable { onSelectSession(sid); showSessionPicker = false }
                        .padding(horizontal = 12.dp, vertical = 11.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    ChatAvatar(name = charName, avatarB64 = char?.optString("avatar")?.takeIf { it.isNotBlank() }, size = 40.dp)
                    Spacer(Modifier.width(11.dp))
                    Column(Modifier.weight(1f)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                text = charName,
                                color = c.text,
                                fontSize = 14.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f, fill = false),
                            )
                            Spacer(Modifier.width(6.dp))
                            GlassPill("${s.optInt("message_count")} 条", tint = if (active) c.accent else c.muted, fontSize = 10)
                        }
                        Spacer(Modifier.height(2.dp))
                        Text(
                            text = s.optString("title").ifEmpty { "新会话" } + " · " + s.optString("preview").take(28),
                            color = c.muted,
                            fontSize = 11.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Spacer(Modifier.width(6.dp))
                    GlassIconButton(
                        icon = IosIcon.Trash,
                        contentDescription = "删除会话",
                        size = 32.dp,
                        iconSize = 15.dp,
                        tint = c.danger,
                        onClick = {
                            scope.launch {
                                withContext(Dispatchers.IO) { runCatching { Repository.deleteSession(sid) } }
                                onSessionsChanged()
                                if (selectedSessionId == sid) onSelectSession(null)
                            }
                        },
                    )
                }
            }
            if (sessions.isEmpty()) {
                item {
                    GlassEmptyState(IosIcon.Chat, "暂无会话", "点击右上角 + 新建一个会话。")
                }
            }
        }
    }

    // ── New session sheet ────────────────────────────────────────────────────────
    if (showNewSession) {
        var pickedCharId by remember { mutableStateOf(characters.firstOrNull()?.optString("id") ?: "") }
        var creating by remember { mutableStateOf(false) }
        GlassBottomSheet(
            visible = showNewSession,
            onDismiss = { showNewSession = false },
            title = "新建会话",
            footer = { dismiss ->
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    GlassSecondaryButton("取消", onClick = { dismiss() }, modifier = Modifier.weight(1f), tint = c.text)
                    GlassPrimaryButton(
                        text = if (creating) "创建中…" else "创建会话",
                        enabled = pickedCharId.isNotEmpty() && !creating,
                        modifier = Modifier.weight(1.4f),
                        onClick = {
                            if (creating) return@GlassPrimaryButton
                            creating = true
                            scope.launch {
                                val s = withContext(Dispatchers.IO) { runCatching { Repository.createSession(pickedCharId) }.getOrNull() }
                                creating = false
                                if (s != null) {
                                    val sid = s.optString("id")
                                    onSessionsChanged()
                                    onSelectSession(sid)
                                    showNewSession = false
                                } else onToast("创建会话失败")
                            }
                        },
                    )
                }
            },
        ) {
            if (characters.isEmpty()) {
                GlassEmptyState(IosIcon.Person, "还没有角色", "请先到「角色」页创建或导入角色卡。")
            } else {
                LazyColumn(
                    Modifier.fillMaxWidth().heightIn(max = 420.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                    contentPadding = PaddingValues(bottom = 6.dp),
                ) {
                    items(characters, key = { it.optString("id") }) { ch ->
                        val cid = ch.optString("id")
                        val selected = pickedCharId == cid
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .glassCard(
                                    RoundedCornerShape(18.dp),
                                    tintAlpha = if (selected) 1f else 0.7f,
                                    elevated = false,
                                )
                                .border(
                                    if (selected) 1.2.dp else 0.dp,
                                    if (selected) c.accent.copy(alpha = 0.8f) else Color.Transparent,
                                    RoundedCornerShape(18.dp),
                                )
                                .bouncyClickable { pickedCharId = cid }
                                .padding(horizontal = 12.dp, vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            ChatAvatar(name = ch.optString("name"), avatarB64 = ch.optString("avatar").takeIf { it.isNotBlank() }, size = 40.dp)
                            Spacer(Modifier.width(11.dp))
                            Column(Modifier.weight(1f)) {
                                Text(ch.optString("name"), color = c.text, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
                                Text(
                                    ch.optString("description").ifEmpty { "暂无简介" }.take(42),
                                    color = c.muted,
                                    fontSize = 11.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            IosIconView(
                                icon = if (selected) IosIcon.Check else IosIcon.Plus,
                                contentDescription = null,
                                tint = if (selected) c.accent else c.muted.copy(alpha = 0.6f),
                                size = 18.dp,
                                strokeWidth = 2.2f,
                            )
                        }
                    }
                }
            }
        }
    }

    // ── Branch menu sheet ────────────────────────────────────────────────────────
    if (showBranchMenu) {
        GlassBottomSheet(
            visible = showBranchMenu,
            onDismiss = { showBranchMenu = false },
            title = "聊天分支",
        ) {
            LazyColumn(
                Modifier.fillMaxWidth().heightIn(max = 420.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
                contentPadding = PaddingValues(bottom = 8.dp),
            ) {
                items(branches, key = { it.optString("id") }) { b ->
                    val bid = b.optString("id")
                    val active = activeBranchId == bid
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .glassCard(RoundedCornerShape(18.dp), tintAlpha = if (active) 0.95f else 0.7f, elevated = false)
                            .bouncyClickable {
                                val sid = selectedSessionId ?: return@bouncyClickable
                                scope.launch {
                                    withContext(Dispatchers.IO) { runCatching { Repository.switchBranch(sid, bid) } }
                                    showBranchMenu = false
                                    loadSession(sid)
                                }
                            }
                            .padding(horizontal = 12.dp, vertical = 11.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        IosIconView(
                            icon = IosIcon.Branch,
                            contentDescription = null,
                            tint = if (active) c.accent else c.muted,
                            size = 18.dp,
                        )
                        Spacer(Modifier.width(10.dp))
                        Text(
                            text = b.optString("name").ifEmpty { "分支" },
                            color = c.text,
                            fontSize = 14.sp,
                            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                            modifier = Modifier.weight(1f),
                        )
                        if (active) {
                            GlassPill("当前", tint = c.accent, filled = true, fontSize = 10)
                        } else {
                            GlassIconButton(
                                icon = IosIcon.Trash,
                                contentDescription = "删除分支",
                                size = 30.dp,
                                iconSize = 14.dp,
                                tint = c.danger,
                                enabled = branches.size > 1,
                                onClick = {
                                    val sid = selectedSessionId ?: return@GlassIconButton
                                    scope.launch {
                                        withContext(Dispatchers.IO) { runCatching { Repository.deleteBranch(sid, bid) } }
                                        branches = withContext(Dispatchers.IO) { runCatching { Repository.listBranches(sid) }.getOrDefault(emptyList()) }
                                    }
                                },
                            )
                        }
                    }
                }
            }
            Spacer(Modifier.height(4.dp))
            GlassSecondaryButton(
                text = "＋ 复制当前分支",
                onClick = {
                    val sid = selectedSessionId ?: return@GlassSecondaryButton
                    scope.launch {
                        withContext(Dispatchers.IO) { runCatching { Repository.createBranch(sid, "分支 ${branches.size + 1}", true) } }
                        branches = withContext(Dispatchers.IO) { runCatching { Repository.listBranches(sid) }.getOrDefault(emptyList()) }
                    }
                },
                modifier = Modifier.fillMaxWidth(),
                tint = c.accent,
            )
        }
    }

    // ── Message edit sheet ───────────────────────────────────────────────────────
    val target = editTarget
    if (target != null) {
        var content by remember(target.id) { mutableStateOf(target.content) }
        GlassBottomSheet(
            visible = true,
            onDismiss = { editTarget = null },
            title = "编辑消息",
            footer = { dismiss ->
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    GlassIconButton(
                        icon = IosIcon.Trash,
                        contentDescription = "删除",
                        size = 44.dp,
                        tint = c.danger,
                        onClick = {
                            scope.launch {
                                withContext(Dispatchers.IO) { runCatching { Repository.deleteMessage(target.id) } }
                                editTarget = null
                                selectedSessionId?.let { loadSession(it) }
                            }
                        },
                    )
                    GlassSecondaryButton(
                        text = "新候选",
                        onClick = {
                            scope.launch {
                                withContext(Dispatchers.IO) { runCatching { Repository.addSwipe(target.id, "") } }
                                editTarget = null
                                selectedSessionId?.let { loadSession(it) }
                            }
                        },
                        tint = c.secondary,
                    )
                    Spacer(Modifier.weight(1f))
                    GlassPrimaryButton(
                        text = "保存",
                        onClick = {
                            scope.launch {
                                withContext(Dispatchers.IO) { runCatching { Repository.editMessage(target.id, content) } }
                                editTarget = null
                                selectedSessionId?.let { loadSession(it) }
                            }
                        },
                    )
                }
            },
        ) {
            GlassField("消息内容", content, minLines = 6) { content = it }
        }
    }

    // ── Prompt preview sheet ─────────────────────────────────────────────────────
    val pv = previewJson
    if (showPreview && pv != null) {
        val segs = pv.optJSONArray("segments") ?: JSONArray()
        GlassBottomSheet(
            visible = true,
            onDismiss = { showPreview = false },
            title = "提示词预览",
        ) {
            Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState())) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(bottom = 10.dp)) {
                    GlassPill("Token ${pv.optInt("total_tokens")}/${pv.optInt("budget")}", tint = c.accent, fontSize = 11)
                    GlassPill("丢弃 ${pv.optInt("dropped_messages")} 条", tint = c.muted, fontSize = 11)
                    GlassPill("世界书 ${pv.optInt("worldbook_tokens")}t", tint = c.secondary, fontSize = 11)
                }
                for (i in 0 until segs.length()) {
                    val s = segs.getJSONObject(i)
                    Column(
                        Modifier
                            .fillMaxWidth()
                            .padding(bottom = 8.dp)
                            .glassCard(RoundedCornerShape(16.dp), tintAlpha = 0.7f, elevated = false)
                            .padding(12.dp),
                    ) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            GlassPill(s.optString("source"), tint = c.accent, fontSize = 10)
                            Text(
                                text = "${s.optString("role")} · ${s.optInt("tokens")}t" + if (s.optBoolean("truncated")) " · 截断" else "",
                                color = c.muted,
                                fontSize = 11.sp,
                            )
                        }
                        Spacer(Modifier.height(6.dp))
                        Text(s.optString("content"), color = c.text, fontSize = 12.sp, lineHeight = 17.sp)
                    }
                }
                Spacer(Modifier.height(8.dp))
            }
        }
    }
}

// ----------------------------------------------------------------------------
// Chat bubble
// ----------------------------------------------------------------------------

private fun chatContentKind(text: String): String? {
    val lower = text.lowercase()
    return when {
        lower.contains("data-file") || lower.contains("[file:") ||
            (lower.contains("download") && lower.contains("<a")) -> "file"
        lower.contains("<iframe") || lower.contains("<script") || lower.contains("data-rt-") ||
            lower.contains("frontend") || lower.contains("tavernhelper") -> "frontend"
        else -> null
    }
}

@Composable
private fun ChatBubbleRow(
    msg: UiMessage,
    charName: String,
    charAvatar: String?,
    fontSize: Float,
    onEdit: () -> Unit,
    onSwipeTo: (Int) -> Unit,
    onRegenerate: () -> Unit,
    onOpenCompat: () -> Unit,
) {
    val c = LocalRtColors.current
    val dark = LocalRtDark.current
    val isUser = msg.role == "user"
    val isSystem = msg.role == "system"
    val content = msg.contentState.value
    val swipeIndex = msg.swipeState.value
    val swipeCount = msg.swipeCount.value
    val contentKind = remember(content) { chatContentKind(content) }
    var dragX by remember { mutableFloatStateOf(0f) }

    // A new message springs into place on first composition.
    var appeared by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { appeared = true }
    val appearScale by androidx.compose.animation.core.animateFloatAsState(
        targetValue = if (appeared) 1f else 0.92f,
        animationSpec = IosSpring.bouncy(),
        label = "bubbleAppear",
    )
    val appearAlpha by androidx.compose.animation.core.animateFloatAsState(
        targetValue = if (appeared) 1f else 0f,
        animationSpec = IosSpring.smooth(),
        label = "bubbleAlpha",
    )

    val messageShape = RoundedCornerShape(15.dp)

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .graphicsLayer {
                scaleX = appearScale
                scaleY = appearScale
                alpha = appearAlpha
            }
            .padding(horizontal = 10.dp, vertical = 5.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.Top,
        ) {
            ChatAvatar(
                name = if (isUser) "你" else if (isSystem) "系" else charName,
                avatarB64 = if (isUser || isSystem) null else charAvatar,
                size = if (isSystem) 32.dp else 36.dp,
            )
            Spacer(Modifier.width(9.dp))
            Column(Modifier.weight(1f)) {
                Row(
                    Modifier.fillMaxWidth().padding(horizontal = 2.dp, vertical = 1.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = if (isUser) "你" else if (isSystem) "系统" else charName,
                        color = if (isUser) c.accent else c.text,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    Spacer(Modifier.width(7.dp))
                    Text(
                        text = if (isUser) "user" else if (isSystem) "system" else "assistant",
                        color = c.muted.copy(alpha = 0.72f),
                        fontSize = 9.sp,
                        letterSpacing = 0.7.sp,
                    )
                }

                // Swipeable message body for assistant candidates.
                val swipeGesture = if (!isUser && swipeCount > 1) {
                    Modifier.pointerInput(msg.id, swipeCount, swipeIndex) {
                        detectHorizontalDragGestures(
                            onHorizontalDrag = { change, amount ->
                                dragX = (dragX + amount).coerceIn(-90f, 90f)
                                change.consume()
                            },
                            onDragEnd = {
                                when {
                                    dragX < -56f -> {
                                        val next = if (swipeIndex + 1 < swipeCount) swipeIndex + 1 else 0
                                        onSwipeTo(next)
                                    }
                                    dragX > 56f -> {
                                        val prev = if (swipeIndex > 0) swipeIndex - 1 else swipeCount - 1
                                        onSwipeTo(prev)
                                    }
                                }
                                dragX = 0f
                            },
                            onDragCancel = { dragX = 0f },
                        )
                    }
                } else Modifier

                if (isUser || contentKind == null) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .graphicsLayer {
                                translationX = dragX * 0.35f
                                alpha = 1f - (kotlin.math.abs(dragX) / 220f)
                            }
                            .clip(messageShape)
                            .then(
                                when {
                                    isUser -> Modifier.background(
                                        Brush.linearGradient(
                                            listOf(c.userBubble.copy(alpha = 0.28f), c.userBubbleEnd.copy(alpha = 0.16f)),
                                        ),
                                    )
                                    isSystem -> Modifier.background(c.chipBg)
                                    else -> Modifier.background(
                                        if (dark) {
                                            Brush.linearGradient(listOf(Color(0xB8141B2E), Color(0x99101728)))
                                        } else {
                                            Brush.linearGradient(listOf(Color(0xEBFFFFFF), Color(0xD9F7FAFF)))
                                        },
                                    )
                                },
                            )
                            .border(
                                width = 0.8.dp,
                                brush = if (isUser) {
                                    Brush.linearGradient(listOf(c.accent.copy(alpha = 0.50f), Color.Transparent))
                                } else {
                                    Brush.linearGradient(listOf(c.glassStrokeTop, c.glassStrokeBottom))
                                },
                                shape = messageShape,
                            )
                            .bouncyClickable(pressedScale = 0.985f, haptic = false) { onEdit() }
                            .then(swipeGesture)
                            .padding(horizontal = 13.dp, vertical = 10.dp),
                    ) {
                        if (content.isEmpty() && !isUser) {
                            TypingDots()
                        } else {
                            MarkdownMessage(
                                text = content,
                                textColor = c.text,
                                codeBackground = if (isUser) c.ink.copy(alpha = 0.35f) else c.ink.copy(alpha = 0.55f),
                                fontSize = fontSize,
                            )
                        }
                    }
                } else {
                    TavernEmbeddedCard(kind = contentKind, onOpen = onOpenCompat)
                }

                Row(
                    Modifier.fillMaxWidth().padding(top = 4.dp, start = 2.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    GlassPill(
                        text = "编辑",
                        tint = c.muted,
                        fontSize = 9,
                        modifier = Modifier.bouncyClickable(pressedScale = 0.92f, haptic = false) { onEdit() },
                    )
                    if (!isUser && !isSystem) {
                        Spacer(Modifier.width(5.dp))
                        if (swipeCount > 1) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(2.dp),
                                modifier = Modifier
                                    .clip(RoundedCornerShape(999.dp))
                                    .background(c.chipBg)
                                    .border(0.7.dp, c.glassStrokeTop.copy(alpha = 0.35f), RoundedCornerShape(999.dp))
                                    .padding(horizontal = 3.dp, vertical = 1.dp),
                            ) {
                                Box(
                                    Modifier
                                        .clip(CircleShape)
                                        .bouncyClickable(pressedScale = 0.88f) {
                                            onSwipeTo(if (swipeIndex > 0) swipeIndex - 1 else swipeCount - 1)
                                        }
                                        .padding(4.dp),
                                ) {
                                    IosIconView(IosIcon.ChevronLeft, "上一个候选", tint = c.accent, size = 12.dp, strokeWidth = 2.2f)
                                }
                                Text(
                                    "${swipeIndex + 1}/${swipeCount}",
                                    color = c.muted,
                                    fontSize = 9.sp,
                                    fontWeight = FontWeight.Medium,
                                )
                                Box(
                                    Modifier
                                        .clip(CircleShape)
                                        .bouncyClickable(pressedScale = 0.88f) {
                                            onSwipeTo(if (swipeIndex + 1 < swipeCount) swipeIndex + 1 else 0)
                                        }
                                        .padding(4.dp),
                                ) {
                                    IosIconView(IosIcon.ChevronRight, "下一个候选", tint = c.accent, size = 12.dp, strokeWidth = 2.2f)
                                }
                            }
                        }
                        Spacer(Modifier.weight(1f))
                        GlassPill(
                            text = "重新生成",
                            tint = c.muted,
                            fontSize = 9,
                            modifier = Modifier.bouncyClickable(pressedScale = 0.92f, haptic = false) { onRegenerate() },
                        )
                    }
                }
            }
        }
    }
}

/** Compact "AI is typing" pulsing dots. */
@Composable
private fun TypingDots() {
    val c = LocalRtColors.current
    val transition = rememberInfiniteTransition(label = "typingDots")
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        for (i in 0..2) {
            val phase by transition.animateFloat(
                initialValue = 0.32f,
                targetValue = 1f,
                animationSpec = infiniteRepeatable(
                    animation = tween(680, delayMillis = i * 150),
                    repeatMode = RepeatMode.Reverse,
                ),
                label = "dot$i",
            )
            Box(
                Modifier
                    .size(6.dp)
                    .graphicsLayer { alpha = phase }
                    .clip(CircleShape)
                    .background(c.accent),
            )
        }
    }
}

/** Tavern-style composer pinned under the chat timeline. */
@Composable
private fun ChatInputCapsule(
    input: String,
    onInputChange: (String) -> Unit,
    generating: Boolean,
    onSend: () -> Unit,
    onStop: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val c = LocalRtColors.current
    val dark = LocalRtDark.current
    val haze = LocalHazeState.current
    val inputShape = RoundedCornerShape(14.dp)
    val stopPulse = rememberInfiniteTransition(label = "stopPulse")
    val stopScale by stopPulse.animateFloat(
        initialValue = 0.94f,
        targetValue = 1.06f,
        animationSpec = infiniteRepeatable(tween(720), RepeatMode.Reverse),
        label = "stopPulseScale",
    )

    Column(
        modifier = modifier
            .fillMaxWidth()
            .imePadding()
            .navigationBarsPadding()
            .then(
                if (haze != null) {
                    Modifier.glassBar(haze, tintAlpha = if (dark) 0.72f else 0.78f, blurRadius = 26.dp)
                } else {
                    Modifier.background(if (dark) Color(0xEE090D19) else Color(0xF4F7F9FF))
                },
            )
            .padding(horizontal = 10.dp, vertical = 8.dp),
    ) {
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.Bottom,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            GlassIconButton(
                icon = IosIcon.Plus,
                contentDescription = "添加内容",
                size = 36.dp,
                iconSize = 18.dp,
                tint = c.muted,
                onClick = {},
            )
            GlassIconButton(
                icon = IosIcon.Code,
                contentDescription = "命令",
                size = 36.dp,
                iconSize = 17.dp,
                tint = c.muted,
                onClick = {},
            )
            Box(
                Modifier
                    .weight(1f)
                    .clip(inputShape)
                    .background(c.chipBg.copy(alpha = if (dark) 0.66f else 0.84f))
                    .border(0.8.dp, c.glassStrokeTop.copy(alpha = 0.28f), inputShape)
                    .padding(horizontal = 11.dp, vertical = 9.dp),
            ) {
                if (input.isEmpty()) {
                    Text(
                        "输入消息…",
                        color = c.muted.copy(alpha = 0.72f),
                        fontSize = 14.sp,
                        modifier = Modifier.padding(top = 1.dp),
                    )
                }
                BasicTextField(
                    value = input,
                    onValueChange = onInputChange,
                    modifier = Modifier.fillMaxWidth(),
                    maxLines = 5,
                    textStyle = androidx.compose.ui.text.TextStyle(
                        color = c.text,
                        fontSize = 14.sp,
                        lineHeight = 20.sp,
                    ),
                    cursorBrush = SolidColor(c.accent),
                )
            }
            if (generating) {
                Box(
                    modifier = Modifier
                        .size(42.dp)
                        .graphicsLayer { scaleX = stopScale; scaleY = stopScale }
                        .clip(RoundedCornerShape(13.dp))
                        .background(Brush.linearGradient(listOf(c.danger, Color(0xFFB8324A))))
                        .border(0.9.dp, Color.White.copy(alpha = 0.35f), RoundedCornerShape(13.dp))
                        .bouncyClickable(pressedScale = 0.9f) { onStop() },
                    contentAlignment = Alignment.Center,
                ) {
                    Box(Modifier.size(14.dp).clip(RoundedCornerShape(4.dp)).background(Color.White))
                }
            } else {
                val enabled = input.isNotBlank()
                Box(
                    modifier = Modifier
                        .size(42.dp)
                        .graphicsLayer { alpha = if (enabled) 1f else 0.45f }
                        .clip(RoundedCornerShape(13.dp))
                        .background(
                            Brush.linearGradient(
                                if (enabled) listOf(c.accent, c.userBubbleEnd)
                                else listOf(c.muted.copy(alpha = 0.5f), c.muted.copy(alpha = 0.4f)),
                            ),
                        )
                        .border(0.9.dp, Color.White.copy(alpha = 0.42f), RoundedCornerShape(13.dp))
                        .bouncyClickable(enabled = enabled, pressedScale = 0.9f) { onSend() },
                    contentAlignment = Alignment.Center,
                ) {
                    IosIconView(IosIcon.Send, "发送", tint = Color.White, size = 19.dp, strokeWidth = 2.2f)
                }
            }
        }
        Text(
            "Enter 发送 · Shift + Enter 换行",
            color = c.muted.copy(alpha = 0.68f),
            fontSize = 9.sp,
            modifier = Modifier.padding(start = 84.dp, top = 5.dp),
        )
    }
}

/** Circular character avatar with graceful initial-gradient fallback. */
@Composable
fun ChatAvatar(
    name: String,
    avatarB64: String?,
    size: androidx.compose.ui.unit.Dp,
    modifier: Modifier = Modifier,
) {
    val c = LocalRtColors.current
    var bitmap by remember(avatarB64) { mutableStateOf(AvatarCache.peek(avatarB64)) }
    LaunchedEffect(avatarB64) {
        if (bitmap == null) bitmap = AvatarCache.load(avatarB64)
    }
    val (first, second) = remember(name) { placeholderGradient(name) }
    Box(
        modifier = modifier
            .size(size)
            .clip(CircleShape)
            .background(
                Brush.linearGradient(listOf(Color(first), Color(second))),
            )
            .border(0.9.dp, Color.White.copy(alpha = 0.35f), CircleShape),
        contentAlignment = Alignment.Center,
    ) {
        if (bitmap != null) {
            Image(
                bitmap = bitmap!!,
                contentDescription = name,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
        } else {
            Text(
                text = name.take(1).ifEmpty { "?" },
                color = Color.White,
                fontWeight = FontWeight.SemiBold,
                fontSize = (size.value * 0.42f).sp,
            )
        }
    }
}
