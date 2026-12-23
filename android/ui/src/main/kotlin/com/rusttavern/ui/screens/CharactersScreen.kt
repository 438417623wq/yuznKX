package com.rusttavern.ui.screens

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import com.rusttavern.core.Repository
import com.rusttavern.ui.Tab
import com.rusttavern.ui.components.*
import com.rusttavern.ui.optId
import com.rusttavern.ui.shareFile
import com.rusttavern.ui.theme.LocalRtColors
import com.rusttavern.ui.theme.LocalRtDark
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/**
 * Character gallery: a two-column grid of glass portrait cards with a floating header,
 * plus an iOS-style pushed detail/editor page.
 */
@Composable
fun CharactersScreen(
    characters: List<JSONObject>,
    onChanged: () -> Unit,
    onToast: (String) -> Unit,
    onPushChanged: (Boolean) -> Unit,
    onOpenDrawer: () -> Unit,
    onOpenSession: (String) -> Unit,
) {
    val c = LocalRtColors.current
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var editing by remember { mutableStateOf<JSONObject?>(null) }
    var showCreate by remember { mutableStateOf(false) }
    var showEditor by remember { mutableStateOf(false) }
    var creatingSessionFor by remember { mutableStateOf<String?>(null) }

    val importLauncher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    val bytes = context.contentResolver.openInputStream(uri)!!.use { it.readBytes() }
                    Repository.importCharacter(bytes)
                }
            }
            result.onSuccess {
                val name = it.optJSONObject("character")?.optString("name") ?: "角色"
                onToast("已导入: $name")
                onChanged()
            }.onFailure { onToast("导入失败: ${it.message}") }
        }
    }

    fun startChat(charId: String) {
        if (creatingSessionFor != null) return
        creatingSessionFor = charId
        scope.launch {
            val s = withContext(Dispatchers.IO) { runCatching { Repository.createSession(charId) }.getOrNull() }
            creatingSessionFor = null
            if (s != null) {
                onToast("已新建会话")
                onChanged()
                showEditor = false
                showCreate = false
                onOpenSession(s.optString("id"))
            } else onToast("创建会话失败")
        }
    }

    // Report whether a pushed child page is open so the dock can hide while editing.
    DisposableEffect(showEditor) {
        if (showEditor) onPushChanged(true)
        onDispose { if (showEditor) onPushChanged(false) }
    }
    // `editing` / `showCreate` stay populated while the pushed page slides out, then get cleared
    // in onExitFinished so the user never sees a blank child during the pop animation.
    IosPushStack(
        visible = showEditor,
        onBack = { showEditor = false },
        onExitFinished = { if (!showEditor) { editing = null; showCreate = false } },
        root = {
            Box(Modifier.fillMaxSize()) {
                LazyVerticalGrid(
                    columns = GridCells.Fixed(2),
                    modifier = Modifier.fillMaxSize().optionalHazeSource(LocalHazeState.current),
                    contentPadding = PaddingValues(
                        start = 14.dp,
                        end = 14.dp,
                        top = headerTopPadding() + 4.dp,
                        bottom = 112.dp,
                    ),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    items(characters, key = { it.optString("id") }) { ch ->
                        CharacterCard(
                            ch = ch,
                            busy = creatingSessionFor == ch.optString("id"),
                            onClick = { editing = ch; showCreate = false; showEditor = true },
                            onStartChat = { startChat(ch.optString("id")) },
                            onExport = {
                                scope.launch {
                                    val exp = withContext(Dispatchers.IO) {
                                        runCatching { Repository.exportCharacter(ch.optString("id"), "png") }.getOrNull()
                                    }
                                    if (exp != null) shareFile(context, exp.first, exp.second) else onToast("导出失败")
                                }
                            },
                        )
                    }
                    if (characters.isEmpty()) {
                        item(span = { androidx.compose.foundation.lazy.grid.GridItemSpan(maxLineSpan) }) {
                            Box(Modifier.fillMaxWidth().padding(top = 40.dp)) {
                                GlassEmptyState(
                                    icon = IosIcon.Person,
                                    title = "暂无角色卡",
                                    subtitle = "导入 PNG / JSON / CHARX 角色卡，或新建一个角色。",
                                    action = {
                                        GlassPrimaryButton(
                                            text = "新建角色",
                                            onClick = { editing = null; showCreate = true; showEditor = true },
                                            leadingIcon = IosIcon.Plus,
                                        )
                                    },
                                )
                            }
                        }
                    }
                }

                TavernTopBar(
                    title = "角色卡",
                    onOpenDrawer = onOpenDrawer,
                    avatar = { IconTile(IosIcon.Person, c.secondary, size = 32.dp) },
                    actions = {
                        GlassIconButton(
                            icon = IosIcon.Import,
                            contentDescription = "导入角色卡",
                            size = 36.dp,
                            iconSize = 17.dp,
                            onClick = { importLauncher.launch(arrayOf("*/*")) },
                        )
                        GlassIconButton(
                            icon = IosIcon.Plus,
                            contentDescription = "新建角色",
                            size = 36.dp,
                            iconSize = 17.dp,
                            onClick = { editing = null; showCreate = true; showEditor = true },
                        )
                    },
                )
            }
        },
        child = {
            // Render whichever editor is currently populated; onExitFinished clears them after
            // the slide-out finishes. If the user opens "new" while editing, editing wins until
            // it is cleared, so check showCreate first only when editing is null.
            val created = showCreate && editing == null
            if (!created) {
                val initial = editing
                if (initial != null) {
                    CharacterEditorPage(
                        initial = initial,
                        onBack = { showEditor = false },
                        onSave = { obj ->
                            scope.launch {
                                withContext(Dispatchers.IO) { runCatching { Repository.saveCharacter(obj) } }
                                showEditor = false
                                onChanged()
                            }
                        },
                        onDelete = {
                            scope.launch {
                                withContext(Dispatchers.IO) { runCatching { Repository.deleteCharacter(initial.optString("id")) } }
                                showEditor = false
                                onChanged()
                            }
                        },
                        onStartChat = { startChat(initial.optString("id")) },
                        onExport = {
                            scope.launch {
                                val exp = withContext(Dispatchers.IO) {
                                    runCatching { Repository.exportCharacter(initial.optString("id"), "png") }.getOrNull()
                                }
                                if (exp != null) shareFile(context, exp.first, exp.second) else onToast("导出失败")
                            }
                        },
                    )
                }
            } else {
                CharacterEditorPage(
                    initial = JSONObject()
                        .put("name", "")
                        .put("description", "")
                        .put("personality", "")
                        .put("scenario", "")
                        .put("first_mes", "")
                        .put("system_prompt", ""),
                    onBack = { showEditor = false },
                    onSave = { obj ->
                        scope.launch {
                            withContext(Dispatchers.IO) { runCatching { Repository.saveCharacter(obj) } }
                            showEditor = false
                            onChanged()
                        }
                    },
                    onDelete = null,
                    onStartChat = null,
                    onExport = null,
                )
            }
        },
    )
}

@Composable
private fun CharacterCard(
    ch: JSONObject,
    busy: Boolean,
    onClick: () -> Unit,
    onStartChat: () -> Unit,
    onExport: () -> Unit,
) {
    val c = LocalRtColors.current
    val dark = LocalRtDark.current
    val name = ch.optString("name").ifEmpty { "未命名角色" }
    val avatarB64 = ch.optString("avatar").takeIf { it.isNotBlank() }
    var bitmap by remember(avatarB64) { mutableStateOf(AvatarCache.peek(avatarB64)) }
    LaunchedEffect(avatarB64) {
        if (bitmap == null) bitmap = AvatarCache.load(avatarB64)
    }
    val (g1, g2) = remember(name) { placeholderGradient(name) }
    val shape = RoundedCornerShape(22.dp)
    val description = ch.optString("description")
    val tags = ch.optJSONArray("tags")
    val tagTexts = remember(ch.optString("updated_at"), ch.optString("name"), tags?.length() ?: 0) {
        if (tags == null) emptyList()
        else (0 until minOf(tags.length(), 3)).map { tags.optString(it) }.filter { it.isNotBlank() }
    }

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .aspectRatio(0.76f)
            .shadowedGlass(shape)
            .clip(shape)
            .bouncyClickable(pressedScale = 0.972f) { onClick() },
    ) {
        // Portrait or gradient placeholder fills the card.
        if (bitmap != null) {
            Image(
                bitmap = bitmap!!,
                contentDescription = name,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
        } else {
            Box(
                Modifier.fillMaxSize().background(
                    Brush.linearGradient(
                        colors = listOf(Color(g1), Color(g2)),
                        start = androidx.compose.ui.geometry.Offset.Zero,
                        end = androidx.compose.ui.geometry.Offset(800f, 1400f),
                    ),
                ),
            ) {
                Text(
                    text = name.take(1),
                    color = Color.White.copy(alpha = 0.22f),
                    fontSize = 96.sp,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.align(Alignment.Center),
                )
            }
        }

        // Soft top scrim so the quick-action buttons stay legible over bright portraits.
        Box(
            Modifier.fillMaxWidth().height(64.dp).background(
                Brush.verticalGradient(listOf(Color.Black.copy(alpha = 0.28f), Color.Transparent)),
            ),
        )

        // Quick action buttons (top-right)
        Row(
            modifier = Modifier.align(Alignment.TopEnd).padding(8.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Box(
                Modifier
                    .size(32.dp)
                    .clip(RoundedCornerShape(999.dp))
                    .background(Color.Black.copy(alpha = 0.32f))
                    .border(0.8.dp, Color.White.copy(alpha = 0.28f), RoundedCornerShape(999.dp))
                    .bouncyClickable(pressedScale = 0.88f) { onExport() },
                contentAlignment = Alignment.Center,
            ) {
                IosIconView(IosIcon.Export, "导出角色卡", tint = Color.White, size = 15.dp)
            }
            Box(
                Modifier
                    .size(32.dp)
                    .clip(RoundedCornerShape(999.dp))
                    .background(if (busy) Color.Black.copy(alpha = 0.25f) else Color.Black.copy(alpha = 0.42f))
                    .border(0.8.dp, Color.White.copy(alpha = 0.38f), RoundedCornerShape(999.dp))
                    .bouncyClickable(pressedScale = 0.88f, enabled = !busy) { onStartChat() },
                contentAlignment = Alignment.Center,
            ) {
                IosIconView(IosIcon.Chat, "开聊", tint = Color.White, size = 15.dp)
            }
        }

        // Frosted info layer at the bottom of the card
        Column(
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .clip(RoundedCornerShape(topStart = 16.dp, topEnd = 16.dp))
                .background(
                    Brush.verticalGradient(
                        listOf(
                            (if (dark) Color(0xCC0A0F1C) else Color(0xE6FFFFFF)).copy(alpha = if (dark) 0.82f else 0.88f),
                            (if (dark) Color(0xFA0A0F1C) else Color(0xFAFFFFFF)),
                        ),
                    ),
                )
                .border(0.8.dp, Color.White.copy(alpha = 0.14f), RoundedCornerShape(topStart = 16.dp, topEnd = 16.dp))
                .padding(horizontal = 11.dp, vertical = 9.dp),
        ) {
            Text(
                text = name,
                color = c.text,
                fontWeight = FontWeight.SemiBold,
                fontSize = 13.5.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (description.isNotBlank()) {
                Spacer(Modifier.height(2.dp))
                Text(
                    text = description,
                    color = c.muted,
                    fontSize = 10.5.sp,
                    lineHeight = 14.sp,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (tagTexts.isNotEmpty()) {
                Spacer(Modifier.height(6.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    tagTexts.forEachIndexed { i, tag ->
                        GlassPill(
                            text = tag,
                            tint = if (i % 2 == 0) c.accent else c.secondary,
                            fontSize = 9,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun Modifier.shadowedGlass(shape: RoundedCornerShape): Modifier {
    val c = LocalRtColors.current
    return this
        .shadow(12.dp, shape, ambientColor = Color.Black.copy(alpha = 0.28f), spotColor = Color.Black.copy(alpha = 0.38f))
        .border(
            0.9.dp,
            Brush.linearGradient(listOf(c.glassStrokeTop, c.glassStrokeBottom)),
            shape,
        )
}

@Composable
private fun CharacterEditorPage(
    initial: JSONObject,
    onBack: () -> Unit,
    onSave: (JSONObject) -> Unit,
    onDelete: (() -> Unit)?,
    onStartChat: (() -> Unit)?,
    onExport: (() -> Unit)?,
) {
    val c = LocalRtColors.current
    val scope = rememberCoroutineScope()
    val isNew = initial.optString("id").isEmpty()
    var name by remember { mutableStateOf(initial.optString("name")) }
    var description by remember { mutableStateOf(initial.optString("description")) }
    var personality by remember { mutableStateOf(initial.optString("personality")) }
    var scenario by remember { mutableStateOf(initial.optString("scenario")) }
    var firstMes by remember { mutableStateOf(initial.optString("first_mes")) }
    var systemPrompt by remember { mutableStateOf(initial.optString("system_prompt")) }
    var confirmDelete by remember { mutableStateOf(false) }

    fun build(): JSONObject {
        val out = JSONObject(initial.toString())
        out.put("name", name)
        out.put("description", description)
        out.put("personality", personality)
        out.put("scenario", scenario)
        out.put("first_mes", firstMes)
        out.put("system_prompt", systemPrompt)
        return out
    }

    Box(Modifier.fillMaxSize().background(c.backdropBase.copy(alpha = 0.82f))) {
        Column(
            Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .optionalHazeSource(LocalHazeState.current)
                .padding(start = 14.dp, end = 14.dp, top = headerTopPadding() + 4.dp, bottom = 40.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            // Portrait hero header
            val avatarB64 = initial.optString("avatar").takeIf { it.isNotBlank() }
            var bitmap by remember(avatarB64) { mutableStateOf(AvatarCache.peek(avatarB64)) }
            LaunchedEffect(avatarB64) {
                if (bitmap == null) bitmap = AvatarCache.load(avatarB64)
            }
            val (g1, g2) = remember(name) { placeholderGradient(name) }
            Box(
                Modifier
                    .fillMaxWidth()
                    .height(176.dp)
                    .glassCard(RoundedCornerShape(24.dp), elevated = false)
                    .clip(RoundedCornerShape(24.dp)),
            ) {
                if (bitmap != null) {
                    Image(
                        bitmap = bitmap!!,
                        contentDescription = name,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize(),
                    )
                } else {
                    Box(
                        Modifier.fillMaxSize().background(
                            Brush.linearGradient(listOf(Color(g1), Color(g2))),
                        ),
                    )
                }
                Box(
                    Modifier.fillMaxSize().background(
                        Brush.verticalGradient(
                            listOf(Color.Transparent, Color.Black.copy(alpha = 0.62f)),
                        ),
                    ),
                )
                Column(
                    Modifier.align(Alignment.BottomStart).padding(16.dp),
                ) {
                    Text(
                        text = name.ifBlank { if (isNew) "新角色" else "未命名角色" },
                        color = Color.White,
                        fontSize = 20.sp,
                        fontWeight = FontWeight.Bold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (!isNew) {
                        Spacer(Modifier.height(4.dp))
                        Text(
                            text = "ID ${initial.optString("id").take(12)}",
                            color = Color.White.copy(alpha = 0.7f),
                            fontSize = 11.sp,
                        )
                    }
                }
                if (!isNew && onStartChat != null) {
                    Row(
                        Modifier.align(Alignment.TopEnd).padding(12.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        if (onExport != null) {
                            Box(
                                Modifier.size(36.dp).clip(RoundedCornerShape(999.dp))
                                    .background(Color.Black.copy(alpha = 0.36f))
                                    .border(0.8.dp, Color.White.copy(alpha = 0.3f), RoundedCornerShape(999.dp))
                                    .bouncyClickable { onExport() },
                                contentAlignment = Alignment.Center,
                            ) {
                                IosIconView(IosIcon.Export, "导出", tint = Color.White, size = 16.dp)
                            }
                        }
                        GlassPrimaryButton("开聊", onClick = onStartChat, leadingIcon = IosIcon.Chat)
                    }
                }
            }

            GlassGroup {
                Column(Modifier.padding(14.dp)) {
                    GlassField("名称", name) { name = it }
                    GlassField("描述", description, minLines = 3) { description = it }
                }
            }
            GlassGroup {
                Column(Modifier.padding(14.dp)) {
                    GlassField("性格", personality, minLines = 2) { personality = it }
                    GlassField("场景", scenario, minLines = 2) { scenario = it }
                }
            }
            GlassGroup {
                Column(Modifier.padding(14.dp)) {
                    GlassField("开场白", firstMes, minLines = 4) { firstMes = it }
                    GlassField("系统提示词（可选）", systemPrompt, minLines = 3) { systemPrompt = it }
                }
            }
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (onDelete != null) {
                    GlassSecondaryButton(
                        text = if (confirmDelete) "确认删除？" else "删除角色",
                        tint = c.danger,
                        onClick = {
                            if (confirmDelete) onDelete() else confirmDelete = true
                        },
                    )
                }
                Spacer(Modifier.weight(1f))
                GlassPrimaryButton(
                    text = if (isNew) "创建角色" else "保存修改",
                    enabled = name.isNotBlank(),
                    onClick = { onSave(build()) },
                )
            }
        }

        GlassHeader(modifier = Modifier.align(Alignment.TopCenter).zIndex(3f)) {
            GlassIconButton(
                icon = IosIcon.ChevronLeft,
                contentDescription = "返回",
                size = 36.dp,
                iconSize = 18.dp,
                tint = c.accent,
                onClick = onBack,
            )
            Text(
                text = if (isNew) "新建角色" else "编辑角色",
                color = c.text,
                fontWeight = FontWeight.Bold,
                fontSize = 16.sp,
                modifier = Modifier.weight(1f),
            )
        }
    }
}
