package com.rusttavern.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import com.rusttavern.ui.Tab
import com.rusttavern.ui.theme.LocalRtColors
import com.rusttavern.ui.theme.LocalRtDark
import dev.chrisbanes.haze.HazeState
import org.json.JSONObject

/** Full-width Tavern toolbar: menu, context, and page actions share one fixed row. */
@Composable
fun TavernTopBar(
    title: String,
    subtitle: String? = null,
    onOpenDrawer: (() -> Unit)? = null,
    avatar: (@Composable () -> Unit)? = null,
    modifier: Modifier = Modifier,
    actions: @Composable RowScope.() -> Unit = {},
) {
    val c = LocalRtColors.current
    val dark = LocalRtDark.current
    val haze = LocalHazeState.current
    val base = if (dark) Color(0xEE0A0F1C) else Color(0xF2FFFFFF)
    Column(
        modifier = modifier
            .fillMaxWidth()
            .statusBarsPadding()
            .then(
                if (haze != null) {
                    Modifier.glassBar(haze, tintAlpha = if (dark) 0.74f else 0.78f, blurRadius = 26.dp)
                } else {
                    Modifier.background(base)
                },
            )
            .zIndex(3f),
    ) {
        Row(
            Modifier
                .fillMaxWidth()
                .padding(horizontal = 10.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (onOpenDrawer != null) {
                GlassIconButton(
                    icon = IosIcon.Menu,
                    contentDescription = "打开导航",
                    size = 38.dp,
                    iconSize = 19.dp,
                    tint = c.text,
                    onClick = onOpenDrawer,
                )
            }
            if (avatar != null) {
                avatar()
            }
            Column(Modifier.weight(1f).padding(start = if (avatar == null) 2.dp else 0.dp)) {
                Text(
                    text = title.ifEmpty { "RustTavern" },
                    color = c.text,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (!subtitle.isNullOrBlank()) {
                    Text(
                        text = subtitle,
                        color = c.muted,
                        fontSize = 11.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp), content = actions)
        }
        Box(
            Modifier
                .fillMaxWidth()
                .height(0.8.dp)
                .background(c.glassStrokeBottom.copy(alpha = 0.8f)),
        )
    }
}

/** Mobile-first left drawer used as the single entry point to the Tavern workspace. */
@Composable
fun TavernDrawer(
    visible: Boolean,
    activeTab: Tab,
    sessions: List<JSONObject>,
    characters: List<JSONObject>,
    selectedSessionId: String?,
    onDismiss: () -> Unit,
    onSelectTab: (Tab) -> Unit,
    onSelectSession: (String) -> Unit,
    onNewSession: () -> Unit,
    modifier: Modifier = Modifier,
) {
    if (!visible) return
    val c = LocalRtColors.current
    val dark = LocalRtDark.current
    val panel = if (dark) Color(0xF20B1020) else Color(0xF7F8FAFF)
    val searchShape = RoundedCornerShape(12.dp)
    Box(modifier.fillMaxSize().zIndex(20f)) {
        Box(
            Modifier
                .fillMaxSize()
                .background(Color.Black.copy(alpha = if (dark) 0.62f else 0.42f))
                .clickable(onClick = onDismiss),
        )
        Column(
            Modifier
                .fillMaxHeight()
                .fillMaxWidth(0.84f)
                .widthIn(max = 340.dp)
                .windowInsetsPadding(WindowInsets.safeDrawing)
                .background(
                    Brush.verticalGradient(
                        listOf(panel, if (dark) Color(0xFA0B1020) else Color(0xFAF7F9FF)),
                    ),
                )
                .border(
                    0.8.dp,
                    Brush.verticalGradient(listOf(c.glassStrokeTop, Color.Transparent)),
                    RoundedCornerShape(topEnd = 24.dp, bottomEnd = 24.dp),
                )
                .padding(horizontal = 14.dp, vertical = 14.dp)
                .navigationBarsPadding(),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    Modifier
                        .size(40.dp)
                        .clip(RoundedCornerShape(13.dp))
                        .background(Brush.linearGradient(listOf(c.accent, c.secondary))),
                    contentAlignment = Alignment.Center,
                ) {
                    Text("RT", color = Color.White, fontSize = 13.sp, fontWeight = FontWeight.Bold)
                }
                Spacer(Modifier.width(10.dp))
                Column(Modifier.weight(1f)) {
                    Text("RustTavern", color = c.text, fontWeight = FontWeight.Bold, fontSize = 16.sp)
                    Text("酒馆式工作区", color = c.muted, fontSize = 11.sp)
                }
                GlassIconButton(
                    icon = IosIcon.Close,
                    contentDescription = "关闭导航",
                    size = 34.dp,
                    iconSize = 16.dp,
                    tint = c.muted,
                    onClick = onDismiss,
                )
            }

            Spacer(Modifier.height(14.dp))
            GlassPrimaryButton(
                text = "新建会话",
                leadingIcon = IosIcon.Plus,
                onClick = onNewSession,
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(10.dp))

            var query by remember { mutableStateOf("") }
            BasicTextField(
                value = query,
                onValueChange = { query = it },
                singleLine = true,
                textStyle = androidx.compose.ui.text.TextStyle(color = c.text, fontSize = 13.sp),
                cursorBrush = SolidColor(c.accent),
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(searchShape)
                    .background(c.chipBg)
                    .border(0.8.dp, c.glassStrokeTop.copy(alpha = 0.28f), searchShape)
                    .padding(horizontal = 12.dp, vertical = 10.dp),
                decorationBox = { inner ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("⌕", color = c.muted, fontSize = 17.sp)
                        Spacer(Modifier.width(7.dp))
                        Box(Modifier.weight(1f)) {
                            if (query.isEmpty()) Text("搜索会话 / 角色", color = c.muted.copy(alpha = 0.75f), fontSize = 12.sp)
                            inner()
                        }
                    }
                },
            )

            Spacer(Modifier.height(16.dp))
            Column(
                Modifier
                    .weight(1f)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Text(
                    "工作区",
                    color = c.muted,
                    fontSize = 10.sp,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.padding(start = 9.dp, bottom = 4.dp),
                )
                Tab.entries.forEach { tab ->
                    val selected = activeTab == tab
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(if (selected) c.accent.copy(alpha = 0.18f) else Color.Transparent)
                            .then(if (selected) Modifier.border(0.8.dp, c.accent.copy(alpha = 0.42f), RoundedCornerShape(12.dp)) else Modifier)
                            .bouncyClickable { onSelectTab(tab) }
                            .padding(horizontal = 11.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        IosIconView(tab.icon, tab.label, tint = if (selected) c.accent else c.muted, size = 18.dp)
                        Spacer(Modifier.width(10.dp))
                        Text(
                            tab.label,
                            color = if (selected) c.text else c.muted,
                            fontSize = 13.sp,
                            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                        )
                    }
                }

                Spacer(Modifier.height(16.dp))
                Row(
                    Modifier.fillMaxWidth().padding(horizontal = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("最近会话", color = c.muted, fontSize = 10.sp, fontWeight = FontWeight.Bold, modifier = Modifier.weight(1f))
                    Text("${sessions.size} 个", color = c.muted.copy(alpha = 0.8f), fontSize = 10.sp)
                }
                Spacer(Modifier.height(6.dp))
                val visibleSessions = sessions.filter { session ->
                    val characterName = characters.firstOrNull { it.optString("id") == session.optString("character_id") }?.optString("name").orEmpty()
                    val title = session.optString("title")
                    query.isBlank() || characterName.contains(query, true) || title.contains(query, true)
                }.take(12)
                visibleSessions.forEach { session ->
                    val sid = session.optString("id")
                    val character = characters.firstOrNull { it.optString("id") == session.optString("character_id") }
                    val name = character?.optString("name").orEmpty().ifEmpty { "角色" }
                    val title = session.optString("title").ifEmpty { "新会话" }
                    val active = sid == selectedSessionId
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(13.dp))
                            .background(if (active) c.accent.copy(alpha = 0.14f) else Color.Transparent)
                            .bouncyClickable { onSelectSession(sid) }
                            .padding(horizontal = 9.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        TavernAvatar(name = name, avatarB64 = character?.optString("avatar"), size = 34.dp)
                        Spacer(Modifier.width(9.dp))
                        Column(Modifier.weight(1f)) {
                            Text(name, color = if (active) c.text else c.muted, fontSize = 12.sp, fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(
                                "$title · ${session.optInt("message_count")} 条",
                                color = c.muted.copy(alpha = 0.75f),
                                fontSize = 10.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
                if (visibleSessions.isEmpty()) {
                    Text("没有匹配的会话", color = c.muted, fontSize = 12.sp, modifier = Modifier.padding(10.dp))
                }
            }

            Row(
                Modifier.fillMaxWidth().padding(top = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.size(7.dp).clip(RoundedCornerShape(99.dp)).background(c.success))
                Spacer(Modifier.width(7.dp))
                Text("模型连接正常 · Native Chat", color = c.muted, fontSize = 10.sp)
            }
        }
    }
}

/** Avatar used by the drawer and top bars; it shares the same cache as chat messages. */
@Composable
fun TavernAvatar(
    name: String,
    avatarB64: String?,
    size: Dp = 40.dp,
    modifier: Modifier = Modifier,
) {
    val c = LocalRtColors.current
    var bitmap by remember(avatarB64) { mutableStateOf(AvatarCache.peek(avatarB64)) }
    LaunchedEffect(avatarB64) {
        if (bitmap == null) bitmap = AvatarCache.load(avatarB64)
    }
    val (first, second) = remember(name) { placeholderGradient(name) }
    Box(
        modifier
            .size(size)
            .clip(RoundedCornerShape(size * 0.31f))
            .background(Brush.linearGradient(listOf(Color(first), Color(second))))
            .border(0.8.dp, Color.White.copy(alpha = 0.34f), RoundedCornerShape(size * 0.31f)),
        contentAlignment = Alignment.Center,
    ) {
        if (bitmap != null) {
            Image(bitmap = bitmap!!, contentDescription = name, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
        } else {
            Text(
                name.take(1).ifEmpty { "?" },
                color = Color.White,
                fontWeight = FontWeight.SemiBold,
                fontSize = (size.value * 0.38f).sp,
            )
        }
    }
}

/** Native placeholder for HTML/file cards that must be opened in the compatibility host. */
@Composable
fun TavernEmbeddedCard(
    kind: String,
    onOpen: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val c = LocalRtColors.current
    val isFile = kind == "file"
    Row(
        modifier
            .fillMaxWidth()
            .glassCard(RoundedCornerShape(14.dp), tintAlpha = 0.78f, elevated = false)
            .padding(horizontal = 12.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconTile(if (isFile) IosIcon.Folder else IosIcon.Code, if (isFile) c.secondary else c.accent, size = 32.dp)
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f)) {
            Text(if (isFile) "文件卡片" else "交互前端卡片", color = c.text, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
            Text(
                if (isFile) "附件预览、下载和表单操作在兼容宿主中打开" else "此消息包含 HTML / iframe / 脚本交互内容",
                color = c.muted,
                fontSize = 10.5.sp,
                lineHeight = 14.sp,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Spacer(Modifier.width(8.dp))
        GlassSecondaryButton(
            text = "打开",
            onClick = onOpen,
            tint = c.accent,
            modifier = Modifier.padding(start = 2.dp),
        )
    }
}
