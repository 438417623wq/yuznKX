package com.rusttavern.ui

import android.content.Intent
import android.widget.Toast
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import com.rusttavern.core.Repository
import com.rusttavern.ui.components.*
import com.rusttavern.ui.screens.*
import com.rusttavern.ui.theme.AmbientGlassBackdrop
import com.rusttavern.ui.theme.LocalRtColors
import com.rusttavern.ui.theme.LocalRtDark
import dev.chrisbanes.haze.HazeState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.roundToInt

enum class Tab(val label: String, val icon: IosIcon) {
    CHAT("聊天", IosIcon.Chat),
    CHARACTERS("角色", IosIcon.Person),
    PRESETS("预设", IosIcon.Sliders),
    WORLDBOOKS("世界书", IosIcon.Book),
    SETTINGS("设置", IosIcon.Gear),
}

@Composable
fun InitErrorScreen(message: String) {
    val c = LocalRtColors.current
    Box(
        Modifier.fillMaxSize().background(c.ink).padding(24.dp),
        contentAlignment = Alignment.Center,
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Text("RustTavern 无法启动", color = c.danger, fontSize = 20.sp, fontWeight = FontWeight.Bold)
            Spacer(Modifier.height(12.dp))
            Text(message, color = c.text, fontSize = 14.sp)
        }
    }
}

@Composable
fun RootScreen(
    initialDark: Boolean,
    initialFontSize: Float,
    initialAvatarBackground: Boolean = true,
    onThemeChanged: (Boolean, Float) -> Unit,
    onAvatarBackgroundChanged: (Boolean) -> Unit = {},
) {
    val c = LocalRtColors.current
    val dark = LocalRtDark.current
    val scope = rememberCoroutineScope()
    val context = LocalContext.current

    var characters by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var sessions by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var selectedSessionId by remember { mutableStateOf<String?>(null) }
    var avatarBackground by remember { mutableStateOf(initialAvatarBackground) }

    var activeTab by remember { mutableStateOf(Tab.CHAT) }
    var drawerOpen by remember { mutableStateOf(false) }
    var newSessionRequest by remember { mutableIntStateOf(0) }
    val hazeState = remember { HazeState() }
    val tabSwipeLock = remember { TabSwipeLock() }
    val modalController = remember { ModalController() }

    // When a nested sheet/detail page takes over, we dim/scale the main stack slightly (iOS depth).
    // Local nested state is reported upwards through this tiny flag holder.
    var pushedCount by remember { mutableIntStateOf(0) }
    val onPushChanged: (Boolean) -> Unit = { pushed ->
        if (pushed) drawerOpen = false
        pushedCount = (pushedCount + if (pushed) 1 else -1).coerceAtLeast(0)
    }

    suspend fun refreshAll() = withContext(Dispatchers.IO) {
        val chars = runCatching { Repository.listCharacters().map { it.raw } }.getOrDefault(emptyList())
        val sess = runCatching { Repository.listSessions(null) }.getOrDefault(emptyList())
        withContext(Dispatchers.Main) {
            characters = chars
            sessions = sess
            if (selectedSessionId == null || sess.none { it.optString("id") == selectedSessionId }) {
                selectedSessionId = sess.firstOrNull()?.optString("id")
            }
        }
    }
    LaunchedEffect(Unit) { refreshAll() }

    fun showToast(msg: String) {
        Toast.makeText(context, msg, Toast.LENGTH_SHORT).show()
    }

    val activeCharacterId = remember(selectedSessionId, sessions) {
        sessions.firstOrNull { it.optString("id") == selectedSessionId }?.let { s ->
            if (s.has("character_id") && !s.isNull("character_id")) s.optString("character_id") else ""
        }.orEmpty()
    }
    val activeAvatarB64 = remember(characters, activeCharacterId) {
        characters.firstOrNull { it.optString("id") == activeCharacterId && activeCharacterId.isNotEmpty() }
            ?.optString("avatar")
            ?.takeIf { it.isNotBlank() }
    }

    // Background stack scaling while any bottom sheet is open.
    val modalOpen = modalController.isOpen
    val rootScale by animateFloatAsState(
        targetValue = if (modalOpen) 0.955f else 1f,
        animationSpec = IosSpring.smooth(),
        label = "rootModalScale",
    )
    val rootCorner by animateDpAsState(
        targetValue = if (modalOpen) 26.dp else 0.dp,
        animationSpec = IosSpring.smooth(),
        label = "rootModalCorner",
    )

    CompositionLocalProvider(
        LocalHazeState provides hazeState,
        LocalTabSwipeLock provides tabSwipeLock,
        LocalModalController provides modalController,
    ) {
        Box(Modifier.fillMaxSize().background(c.backdropBase)) {
            // Dynamic ambient canvas: aurora mesh, or the active character's blurred portrait on chat.
            AmbientGlassBackdrop(
                useAvatar = avatarBackground && activeTab == Tab.CHAT,
                avatarB64 = activeAvatarB64,
                modifier = Modifier.fillMaxSize(),
            )

            // The Tavern shell keeps one primary stage on screen and exposes the other pages through the drawer.
            Box(
                Modifier
                    .fillMaxSize()
                    .graphicsLayer {
                        scaleX = rootScale
                        scaleY = rootScale
                        alpha = if (modalOpen) 0.92f else 1f
                    }
                    .clip(RoundedCornerShape(rootCorner)),
            ) {
                when (activeTab) {
                    Tab.CHAT -> ChatScreen(
                        sessions = sessions,
                        characters = characters,
                        selectedSessionId = selectedSessionId,
                        onSelectSession = { selectedSessionId = it },
                        onSessionsChanged = { scope.launch { refreshAll() } },
                        onToast = ::showToast,
                        onPushChanged = onPushChanged,
                        onOpenDrawer = { if (pushedCount == 0) drawerOpen = true },
                        onOpenCompat = {
                            val sid = selectedSessionId
                            if (sid.isNullOrBlank()) {
                                showToast("请先选择会话")
                            } else {
                                runCatching {
                                    context.startActivity(
                                        Intent(context, Class.forName("com.rusttavern.CompatHostActivity")).apply {
                                            putExtra("sessionId", sid)
                                            putExtra("characterId", activeCharacterId)
                                        },
                                    )
                                }.onFailure { showToast("兼容前端无法打开: ${it.message}") }
                            }
                        },
                        newSessionRequest = newSessionRequest,
                        onGoToTab = { target ->
                            activeTab = target
                            drawerOpen = false
                        },
                    )
                    Tab.CHARACTERS -> CharactersScreen(
                        characters = characters,
                        onChanged = { scope.launch { refreshAll() } },
                        onToast = ::showToast,
                        onPushChanged = onPushChanged,
                        onOpenDrawer = { if (pushedCount == 0) drawerOpen = true },
                        onOpenSession = { sessionId ->
                            selectedSessionId = sessionId
                            activeTab = Tab.CHAT
                            drawerOpen = false
                        },
                    )
                    Tab.PRESETS -> PresetsScreen(
                        onToast = ::showToast,
                        onPushChanged = onPushChanged,
                        onOpenDrawer = { if (pushedCount == 0) drawerOpen = true },
                    )
                    Tab.WORLDBOOKS -> WorldbooksScreen(
                        onToast = ::showToast,
                        onPushChanged = onPushChanged,
                        onOpenDrawer = { if (pushedCount == 0) drawerOpen = true },
                    )
                    Tab.SETTINGS -> SettingsScreen(
                        initialDark = initialDark,
                        initialFontSize = initialFontSize,
                        initialAvatarBackground = initialAvatarBackground,
                        onThemeChanged = onThemeChanged,
                        onAvatarBackgroundChanged = { enabled ->
                            avatarBackground = enabled
                            onAvatarBackgroundChanged(enabled)
                        },
                        onDataChanged = { scope.launch { refreshAll() } },
                        onToast = ::showToast,
                        onPushChanged = onPushChanged,
                        onOpenDrawer = { if (pushedCount == 0) drawerOpen = true },
                    )
                }
            }

            TavernDrawer(
                visible = drawerOpen && pushedCount == 0,
                activeTab = activeTab,
                sessions = sessions,
                characters = characters,
                selectedSessionId = selectedSessionId,
                onDismiss = { drawerOpen = false },
                onSelectTab = { target ->
                    activeTab = target
                    drawerOpen = false
                },
                onSelectSession = { sessionId ->
                    selectedSessionId = sessionId
                    activeTab = Tab.CHAT
                    drawerOpen = false
                },
                onNewSession = {
                    activeTab = Tab.CHAT
                    drawerOpen = false
                    newSessionRequest++
                },
            )
        }
    }
}

/**
 * iOS-style floating frosted capsule dock. A liquid highlight blob glides between icons 1:1 with
 * the HorizontalPager scroll position and springs into place on release.
 */
@Composable
private fun FloatingGlassDock(
    pagerState: androidx.compose.foundation.pager.PagerState,
    hazeState: HazeState,
    visible: Boolean,
    modifier: Modifier = Modifier,
    onSelect: (Tab) -> Unit,
) {
    val c = LocalRtColors.current
    val dark = LocalRtDark.current
    val tabs = Tab.entries
    // Continuous page position including drag offset: 0..4
    val pagePosition = pagerState.currentPage + pagerState.currentPageOffsetFraction
    val indicatorFraction = pagePosition.coerceIn(0f, (tabs.size - 1).toFloat())

    // Move the dock slightly down when the soft keyboard is visible (chat input focus).
    val density = androidx.compose.ui.platform.LocalDensity.current
    @OptIn(ExperimentalLayoutApi::class)
    val imeVisible = WindowInsets.isImeVisible
    val dockAlpha by animateFloatAsState(
        targetValue = if (imeVisible || !visible) 0f else 1f,
        animationSpec = IosSpring.smooth(),
        label = "dockAlpha",
    )
    val dockOffset by animateDpAsState(
        targetValue = if (imeVisible || !visible) 84.dp else 0.dp,
        animationSpec = IosSpring.smooth(),
        label = "dockOffset",
    )

    val shape = RoundedCornerShape(32.dp)
    Box(
        modifier
            .navigationBarsPadding()
            .padding(bottom = 12.dp, start = 20.dp, end = 20.dp)
            .graphicsLayer {
                alpha = dockAlpha
                translationY = with(density) { dockOffset.toPx() }
            }
            .glassSurface(
                hazeState = hazeState,
                shape = shape,
                blurRadius = 30.dp,
                tintAlpha = if (dark) 0.86f else 0.88f,
            )
            .height(66.dp)
            .widthIn(max = 460.dp),
    ) {
        BoxWithConstraints(Modifier.fillMaxSize().padding(horizontal = 8.dp)) {
            val itemWidth = maxWidth / tabs.size
            // Liquid selection blob
            Box(
                Modifier
                    .offset(x = itemWidth * indicatorFraction)
                    .padding(vertical = 7.dp)
                    .width(itemWidth)
                    .fillMaxHeight()
                    .clip(RoundedCornerShape(22.dp))
                    .background(
                        Brush.linearGradient(
                            listOf(
                                c.accent.copy(alpha = 0.26f),
                                c.secondary.copy(alpha = 0.20f),
                            ),
                        ),
                    )
                    .border(
                        0.9.dp,
                        Brush.linearGradient(listOf(c.glassStrokeTop.copy(alpha = 0.85f), Color.Transparent)),
                        RoundedCornerShape(22.dp),
                    ),
            )
            Row(Modifier.fillMaxSize()) {
                tabs.forEachIndexed { index, tab ->
                    val isSelected = pagePosition.roundToInt() == index
                    val scale by animateFloatAsState(
                        targetValue = if (isSelected) 1f else 0.94f,
                        animationSpec = IosSpring.bouncy(),
                        label = "dockIconScale$index",
                    )
                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .bouncyClickable(pressedScale = 0.92f) { onSelect(tab) },
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                    ) {
                        Box(Modifier.graphicsLayer { scaleX = scale; scaleY = scale }) {
                            IosIconView(
                                icon = tab.icon,
                                contentDescription = tab.label,
                                tint = if (isSelected) c.accent else c.muted,
                                size = 23.dp,
                                strokeWidth = if (isSelected) 2.0f else 1.7f,
                            )
                        }
                        Spacer(Modifier.height(3.dp))
                        Text(
                            text = tab.label,
                            color = if (isSelected) c.accent else c.muted,
                            fontSize = 10.sp,
                            fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Normal,
                            maxLines = 1,
                        )
                    }
                }
            }
        }
    }
}

/** Reads an optional string field, treating JSON null as absent (org.json returns "null" for null). */
internal fun JSONObject.optId(key: String): String {
    if (!has(key) || isNull(key)) return ""
    return optString(key, "")
}

/** Converts a JSON array of strings into a Kotlin list. */
internal fun JSONArray.toStringList(): List<String> {
    val out = ArrayList<String>(length())
    for (i in 0 until length()) out.add(optString(i))
    return out
}
