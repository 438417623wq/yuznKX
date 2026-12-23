package com.rusttavern.ui.screens

import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import com.rusttavern.core.Repository
import com.rusttavern.ui.components.*
import com.rusttavern.ui.optId
import com.rusttavern.ui.theme.LocalRtColors
import com.rusttavern.ui.theme.LocalRtDark
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.roundToInt

@Composable
fun SettingsScreen(
    initialDark: Boolean,
    initialFontSize: Float,
    initialAvatarBackground: Boolean,
    onThemeChanged: (Boolean, Float) -> Unit,
    onAvatarBackgroundChanged: (Boolean) -> Unit,
    onDataChanged: () -> Unit,
    onToast: (String) -> Unit,
    onPushChanged: (Boolean) -> Unit,
    onOpenDrawer: () -> Unit,
) {
    val c = LocalRtColors.current
    val dark = LocalRtDark.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()

    var subPage by remember { mutableStateOf("root") }
    var openedKey by remember { mutableStateOf("") }
    fun openSub(key: String) {
        openedKey = key
        subPage = key
    }

    // ── Theme / typography state ────────────────────────────────────────────────
    var isDark by remember { mutableStateOf(initialDark) }
    var fontSize by remember { mutableStateOf(initialFontSize) }
    var avatarBg by remember { mutableStateOf(initialAvatarBackground) }

    // ── Remote data ─────────────────────────────────────────────────────────────
    var connections by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var personas by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var regexList by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var activeConn by remember { mutableStateOf("") }
    var activePersona by remember { mutableStateOf("") }
    var infoText by remember { mutableStateOf("") }

    suspend fun reload() {
        withContext(Dispatchers.IO) {
            val conns = runCatching { Repository.listConnections() }.getOrDefault(emptyList())
            val pers = runCatching { Repository.listPersonas() }.getOrDefault(emptyList())
            val regs = runCatching { Repository.listRegex() }.getOrDefault(emptyList())
            val settings = runCatching { Repository.getSettings() }.getOrNull()
            val storedActive = settings?.optId("active_connection_id").orEmpty()
            val resolvedActive = if (conns.any { it.optString("id") == storedActive }) {
                storedActive
            } else {
                conns.firstOrNull()?.optString("id").orEmpty()
            }
            val activeSave = if (settings != null && resolvedActive != storedActive) {
                runCatching {
                    settings.put("active_connection_id", resolvedActive.ifEmpty { JSONObject.NULL })
                    Repository.saveSettings(settings)
                }
            } else Result.success(Unit)
            val info = runCatching { Repository.info().toString(2) }.getOrDefault("")
            withContext(Dispatchers.Main) {
                connections = conns
                personas = pers
                regexList = regs
                activeConn = resolvedActive
                activePersona = settings?.optId("active_persona_id").orEmpty()
                infoText = info
                activeSave.onFailure { onToast("当前连接设置保存失败: ${it.message}") }
            }
        }
    }
    LaunchedEffect(Unit) { reload() }

    fun updateSettings(mutator: (JSONObject) -> Unit) {
        scope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching {
                    val s = Repository.getSettings()
                    mutator(s)
                    Repository.saveSettings(s)
                }
            }
            result.onFailure { onToast("设置保存失败: ${it.message}") }
        }
    }

    // ── Backup launchers ────────────────────────────────────────────────────────
    val exportBackupLauncher = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching {
                    val backup = Repository.exportBackup()
                    context.contentResolver.openOutputStream(uri)!!.use { it.write(backup.getString("json").toByteArray()) }
                }
            }
            res.onSuccess { onToast("已导出备份") }.onFailure { onToast("导出失败: ${it.message}") }
        }
    }
    val importBackupLauncher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching {
                    val text = context.contentResolver.openInputStream(uri)!!.use { it.bufferedReader().readText() }
                    Repository.importBackup(text, "merge")
                }
            }
            res.onSuccess { onToast("已导入备份"); onDataChanged(); reload() }
                .onFailure { onToast("导入失败: ${it.message}") }
        }
    }

    val pushed = subPage != "root"
    DisposableEffect(pushed) {
        if (pushed) onPushChanged(true)
        onDispose { if (pushed) onPushChanged(false) }
    }

    IosPushStack(
        visible = pushed,
        onBack = { subPage = "root" },
        onExitFinished = { if (subPage == "root") openedKey = "" },
        root = {
            Box(Modifier.fillMaxSize()) {
                LazyColumn(
                    modifier = Modifier.fillMaxSize().optionalHazeSource(LocalHazeState.current),
                    contentPadding = PaddingValues(
                        start = 14.dp,
                        end = 14.dp,
                        top = headerTopPadding() + 4.dp,
                        bottom = 112.dp,
                    ),
                    verticalArrangement = Arrangement.spacedBy(14.dp),
                ) {
                    // ── 外观 ────────────────────────────────────────────────────
                    item { SectionLabel("外观") }
                    item {
                        GlassGroup {
                            // Theme row
                            Row(
                                Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 11.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                IconTile(if (dark) IosIcon.Moon else IosIcon.Sun, c.secondary, size = 30.dp)
                                Spacer(Modifier.width(11.dp))
                                Column(Modifier.weight(1f)) {
                                    Text("深色模式", color = c.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                                    Text(if (dark) "午夜极光玻璃" else "冰雾珍珠玻璃", color = c.muted, fontSize = 11.sp)
                                }
                                IosSwitch(
                                    checked = isDark,
                                    onCheckedChange = { checked ->
                                        isDark = checked
                                        onThemeChanged(isDark, fontSize)
                                        updateSettings { s -> s.put("theme", if (checked) "dark" else "light") }
                                    },
                                )
                            }
                            GroupDivider()
                            // Font size row
                            Column(Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 11.dp)) {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    IconTile(IosIcon.Sliders, c.accent, size = 30.dp)
                                    Spacer(Modifier.width(11.dp))
                                    Text("字号", color = c.text, fontSize = 14.sp, fontWeight = FontWeight.Medium, modifier = Modifier.weight(1f))
                                    GlassPill("${fontSize.roundToInt()}", tint = c.accent, fontSize = 11)
                                }
                                Spacer(Modifier.height(6.dp))
                                IosSlider(
                                    value = fontSize,
                                    onValueChange = { v ->
                                        fontSize = v.coerceIn(12f, 24f)
                                        onThemeChanged(isDark, fontSize)
                                    },
                                    valueRange = 12f..24f,
                                    onValueChangeFinished = { updateSettings { s -> s.put("font_size", fontSize.toDouble()) } },
                                )
                                Text(
                                    "示例：星光照进了古老的酒馆，对话与叙述将按此字号渲染。",
                                    color = c.text,
                                    fontSize = fontSize.sp,
                                    lineHeight = (fontSize * 1.45f).sp,
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            GroupDivider()
                            // Avatar backdrop toggle
                            Row(
                                Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 11.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                IconTile(IosIcon.Sparkles, c.success, size = 30.dp)
                                Spacer(Modifier.width(11.dp))
                                Column(Modifier.weight(1f)) {
                                    Text("角色立绘背景", color = c.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                                    Text("聊天页用当前角色头像柔焦模糊作为玻璃底图", color = c.muted, fontSize = 11.sp)
                                }
                                IosSwitch(
                                    checked = avatarBg,
                                    accent = c.success,
                                    onCheckedChange = { checked ->
                                        avatarBg = checked
                                        onAvatarBackgroundChanged(checked)
                                        updateSettings { s ->
                                            val extra = s.optJSONObject("extra") ?: JSONObject()
                                            extra.put("avatar_background", checked)
                                            s.put("extra", extra)
                                        }
                                    },
                                )
                            }
                        }
                    }

                    // ── 模型连接 ────────────────────────────────────────────────
                    item { SectionLabel("模型连接") }
                    if (connections.isEmpty()) {
                        item {
                            GlassGroup {
                                Row(
                                    Modifier.fillMaxWidth().bouncyClickable { openSub("conn:new") }.padding(14.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    IconTile(IosIcon.Server, c.accent.copy(alpha = 0.75f), size = 30.dp)
                                    Spacer(Modifier.width(11.dp))
                                    Column(Modifier.weight(1f)) {
                                        Text("添加模型连接", color = c.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                                        Text("支持 OpenAI / Anthropic 兼容接口", color = c.muted, fontSize = 11.sp)
                                    }
                                    IosIconView(IosIcon.Plus, null, tint = c.accent, size = 16.dp, strokeWidth = 2.2f)
                                }
                            }
                        }
                    } else {
                        items(connections, key = { it.optString("id") }) { conn ->
                            val id = conn.optString("id")
                            val selected = activeConn == id
                            Row(
                                Modifier
                                    .fillMaxWidth()
                                    .glassCard(RoundedCornerShape(20.dp), tintAlpha = if (selected) 1f else 0.78f)
                                    .border(
                                        if (selected) 1.1.dp else 0.dp,
                                        if (selected) c.accent.copy(alpha = 0.7f) else Color.Transparent,
                                        RoundedCornerShape(20.dp),
                                    )
                                    .bouncyClickable { openSub("conn:$id") }
                                    .padding(horizontal = 13.dp, vertical = 11.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                IconTile(IosIcon.Server, if (selected) c.accent else c.muted, size = 32.dp)
                                Spacer(Modifier.width(11.dp))
                                Column(Modifier.weight(1f)) {
                                    Row(verticalAlignment = Alignment.CenterVertically) {
                                        Text(
                                            conn.optString("name").ifEmpty { "未命名连接" },
                                            color = c.text,
                                            fontWeight = FontWeight.SemiBold,
                                            fontSize = 14.sp,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                            modifier = Modifier.weight(1f, fill = false),
                                        )
                                        if (selected) {
                                            Spacer(Modifier.width(6.dp))
                                            GlassPill("当前", tint = c.accent, filled = true, fontSize = 9)
                                        }
                                    }
                                    Text(
                                        "${when (conn.optString("api_type")) {
                                            "anthropic" -> "Anthropic"
                                            "custom" -> "自定义兼容"
                                            else -> "OpenAI 兼容"
                                        }} · ${conn.optString("model").ifEmpty { "未指定模型" }}",
                                        color = c.muted,
                                        fontSize = 11.sp,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                                Spacer(Modifier.width(4.dp))
                                Row(horizontalArrangement = Arrangement.spacedBy(3.dp), verticalAlignment = Alignment.CenterVertically) {
                                    GlassIconButton(
                                        icon = if (selected) IosIcon.Check else IosIcon.Play,
                                        contentDescription = if (selected) "当前连接" else "设为当前连接",
                                        size = 30.dp,
                                        iconSize = 14.dp,
                                        tint = if (selected) c.accent else c.muted,
                                        onClick = {
                                            activeConn = id
                                            updateSettings { s -> s.put("active_connection_id", id) }
                                        },
                                    )
                                    GlassIconButton(
                                        icon = IosIcon.ChevronRight,
                                        contentDescription = "编辑连接",
                                        size = 30.dp,
                                        iconSize = 14.dp,
                                        tint = c.muted,
                                        onClick = { openSub("conn:$id") },
                                    )
                                }
                            }
                        }
                        item {
                            GlassSecondaryButton(
                                text = "＋ 添加模型连接",
                                onClick = { openSub("conn:new") },
                                modifier = Modifier.fillMaxWidth(),
                                tint = c.accent,
                            )
                        }
                    }

                    // ── 用户人设 ────────────────────────────────────────────────
                    item { SectionLabel("用户人设") }
                    item {
                        GlassGroup {
                            if (personas.isEmpty()) {
                                Row(
                                    Modifier.fillMaxWidth().bouncyClickable { openSub("persona:new") }.padding(14.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    IconTile(IosIcon.PersonCircle, c.success.copy(alpha = 0.82f), size = 30.dp)
                                    Spacer(Modifier.width(11.dp))
                                    Text("添加用户人设", color = c.text, fontSize = 14.sp, fontWeight = FontWeight.Medium, modifier = Modifier.weight(1f))
                                    IosIconView(IosIcon.Plus, null, tint = c.accent, size = 16.dp, strokeWidth = 2.2f)
                                }
                            } else {
                                personas.forEachIndexed { index, p ->
                                    val id = p.optString("id")
                                    val selected = activePersona == id
                                    if (index > 0) GroupDivider()
                                    Row(
                                        Modifier.fillMaxWidth().bouncyClickable { openSub("persona:$id") }.padding(horizontal = 14.dp, vertical = 10.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        IconTile(IosIcon.PersonCircle, if (selected) c.accent else c.muted, size = 30.dp)
                                        Spacer(Modifier.width(11.dp))
                                        Column(Modifier.weight(1f)) {
                                            Text(p.optString("name").ifEmpty { "未命名" }, color = c.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                                            Text(
                                                p.optString("description").ifEmpty { "暂无描述" }.take(40),
                                                color = c.muted,
                                                fontSize = 11.sp,
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                        }
                                        Row(horizontalArrangement = Arrangement.spacedBy(3.dp), verticalAlignment = Alignment.CenterVertically) {
                                            GlassIconButton(
                                                icon = if (selected) IosIcon.Check else IosIcon.Play,
                                                contentDescription = if (selected) "当前人设" else "设为当前人设",
                                                size = 30.dp,
                                                iconSize = 14.dp,
                                                tint = if (selected) c.accent else c.muted,
                                                onClick = {
                                                    activePersona = id
                                                    updateSettings { s -> s.put("active_persona_id", id) }
                                                },
                                            )
                                            GlassIconButton(
                                                icon = IosIcon.ChevronRight,
                                                contentDescription = "编辑人设",
                                                size = 30.dp,
                                                iconSize = 14.dp,
                                                tint = c.muted,
                                                onClick = { openSub("persona:$id") },
                                            )
                                        }
                                    }
                                }
                                GroupDivider()
                                Row(
                                    Modifier.fillMaxWidth().bouncyClickable { openSub("persona:new") }.padding(horizontal = 14.dp, vertical = 11.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    IosIconView(IosIcon.Plus, null, tint = c.accent, size = 16.dp, strokeWidth = 2.2f)
                                    Spacer(Modifier.width(8.dp))
                                    Text("添加人设", color = c.accent, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                                }
                            }
                        }
                    }

                    // ── 全局正则 ────────────────────────────────────────────────
                    item { SectionLabel("全局正则") }
                    item {
                        GlassGroup {
                            if (regexList.isEmpty()) {
                                Row(
                                    Modifier.fillMaxWidth().bouncyClickable { openSub("regex:new") }.padding(14.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    IconTile(IosIcon.Code, c.secondary, size = 30.dp)
                                    Spacer(Modifier.width(11.dp))
                                    Text("添加全局正则", color = c.text, fontSize = 14.sp, fontWeight = FontWeight.Medium, modifier = Modifier.weight(1f))
                                    IosIconView(IosIcon.Plus, null, tint = c.accent, size = 16.dp, strokeWidth = 2.2f)
                                }
                            } else {
                                regexList.forEachIndexed { index, r ->
                                    val id = r.optString("id")
                                    if (index > 0) GroupDivider()
                                    Row(
                                        Modifier.fillMaxWidth().bouncyClickable { openSub("regex:$id") }.padding(horizontal = 14.dp, vertical = 10.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        IconTile(IosIcon.Code, c.secondary, size = 30.dp)
                                        Spacer(Modifier.width(11.dp))
                                        Column(Modifier.weight(1f)) {
                                            Text(r.optString("name").ifEmpty { "未命名正则" }, color = c.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                                            Text(
                                                "${r.optString("find_regex")} → ${r.optString("replace_string")}",
                                                color = c.muted,
                                                fontSize = 11.sp,
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                        }
                                        GlassPill(
                                            text = if (r.optBoolean("disabled")) "停用" else "启用",
                                            tint = if (r.optBoolean("disabled")) c.muted else c.success,
                                            fontSize = 9,
                                        )
                                    }
                                }
                                GroupDivider()
                                Row(
                                    Modifier.fillMaxWidth().bouncyClickable { openSub("regex:new") }.padding(horizontal = 14.dp, vertical = 11.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    IosIconView(IosIcon.Plus, null, tint = c.accent, size = 16.dp, strokeWidth = 2.2f)
                                    Spacer(Modifier.width(8.dp))
                                    Text("添加正则", color = c.accent, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                                }
                            }
                        }
                    }

                    // ── 深度兼容宿主 ────────────────────────────────────────────
                    item { SectionLabel("深度兼容") }
                    item {
                        GlassGroup {
                            Row(
                                Modifier.fillMaxWidth().bouncyClickable {
                                    context.startActivity(
                                        Intent(context, Class.forName("com.rusttavern.CompatHostActivity")).apply {
                                            putExtra("mode", "compat")
                                        },
                                    )
                                }.padding(horizontal = 14.dp, vertical = 12.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                IconTile(IosIcon.Globe, c.accent, size = 30.dp)
                                Spacer(Modifier.width(11.dp))
                                Column(Modifier.weight(1f)) {
                                    Text("深度兼容宿主", color = c.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                                    Text("WebView + 脚本运行环境", color = c.muted, fontSize = 11.sp)
                                }
                                IosIconView(IosIcon.ChevronRight, null, tint = c.muted.copy(alpha = 0.7f), size = 15.dp)
                            }
                        }
                    }

                    // ── 数据管理 ────────────────────────────────────────────────
                    item { SectionLabel("数据管理") }
                    item {
                        GlassGroup {
                            Row(
                                Modifier.fillMaxWidth().bouncyClickable {
                                    exportBackupLauncher.launch("rusttavern-backup-${System.currentTimeMillis()}.json")
                                }.padding(horizontal = 14.dp, vertical = 12.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                IconTile(IosIcon.Export, c.success, size = 30.dp)
                                Spacer(Modifier.width(11.dp))
                                Text("导出全部数据备份", color = c.text, fontSize = 14.sp, fontWeight = FontWeight.Medium, modifier = Modifier.weight(1f))
                                IosIconView(IosIcon.ChevronRight, null, tint = c.muted.copy(alpha = 0.7f), size = 15.dp)
                            }
                            GroupDivider()
                            Row(
                                Modifier.fillMaxWidth().bouncyClickable {
                                    importBackupLauncher.launch(arrayOf("application/json", "*/*"))
                                }.padding(horizontal = 14.dp, vertical = 12.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                IconTile(IosIcon.Import, c.accent, size = 30.dp)
                                Spacer(Modifier.width(11.dp))
                                Text("导入数据备份（合并）", color = c.text, fontSize = 14.sp, fontWeight = FontWeight.Medium, modifier = Modifier.weight(1f))
                                IosIconView(IosIcon.ChevronRight, null, tint = c.muted.copy(alpha = 0.7f), size = 15.dp)
                            }
                        }
                    }

                    // ── 关于 ────────────────────────────────────────────────────
                    item { SectionLabel("关于") }
                    item {
                        GlassGroup {
                            Column(Modifier.fillMaxWidth().padding(14.dp)) {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    IconTile(IosIcon.Info, c.muted, size = 30.dp)
                                    Spacer(Modifier.width(11.dp))
                                    Column {
                                        Text("RustTavern", color = c.text, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
                                        Text("Liquid Glass Edition", color = c.muted, fontSize = 11.sp)
                                    }
                                }
                                if (infoText.isNotEmpty()) {
                                    Spacer(Modifier.height(10.dp))
                                    Text(infoText, color = c.muted, fontSize = 10.sp, lineHeight = 14.sp)
                                }
                            }
                        }
                    }
                }

                TavernTopBar(
                    title = "设置",
                    onOpenDrawer = onOpenDrawer,
                    avatar = { IconTile(IosIcon.Gear, c.muted, size = 32.dp) },
                )
            }
        },
        child = {
            // Keep rendering the last opened editor while the push page slides out; it is
            // cleared in onExitFinished once the pop animation completes.
            val parts = openedKey.split(":")
            val kind = parts.getOrNull(0).orEmpty()
            val id = parts.getOrNull(1).orEmpty()
            val isNew = id == "new"
            when (kind) {
                "conn" -> {
                    val existing = connections.firstOrNull { it.optString("id") == id }
                    ConnectionEditorPage(
                        initial = existing ?: JSONObject(),
                        isNew = isNew,
                        activeConnectionId = activeConn,
                        onBack = { subPage = "root" },
                        onSaved = { scope.launch { reload() } },
                        onToast = onToast,
                    )
                }
                "persona" -> {
                    val existing = personas.firstOrNull { it.optString("id") == id }
                    PersonaEditorPage(
                        initial = existing ?: JSONObject(),
                        isNew = isNew,
                        onBack = { subPage = "root" },
                        onSaved = { scope.launch { reload() } },
                    )
                }
                "regex" -> {
                    val existing = regexList.firstOrNull { it.optString("id") == id }
                    RegexEditorPage(
                        initial = existing ?: JSONObject(),
                        isNew = isNew,
                        onBack = { subPage = "root" },
                        onSaved = { scope.launch { reload() } },
                    )
                }
                else -> {
                    LaunchedEffect(Unit) { subPage = "root"; openedKey = "" }
                }
            }
        },
    )
}

@Composable
private fun SectionLabel(text: String) {
    val c = LocalRtColors.current
    Text(
        text = text,
        color = c.muted,
        fontWeight = FontWeight.SemiBold,
        fontSize = 12.sp,
        modifier = Modifier.padding(start = 6.dp, top = 2.dp),
    )
}

@Composable
private fun GroupDivider() {
    val c = LocalRtColors.current
    Box(
        Modifier
            .fillMaxWidth()
            .padding(start = 55.dp, end = 12.dp)
            .height(0.6.dp)
            .background(c.glassStrokeBottom),
    )
}

@Composable
private fun EditorScaffold(
    title: String,
    onBack: () -> Unit,
    content: @Composable ColumnScope.() -> Unit,
) {
    val c = LocalRtColors.current
    Box(Modifier.fillMaxSize().background(c.backdropBase.copy(alpha = 0.82f))) {
        Column(
            Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .optionalHazeSource(LocalHazeState.current)
                .padding(start = 14.dp, end = 14.dp, top = headerTopPadding() + 4.dp, bottom = 40.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
            content = content,
        )
        GlassHeader(modifier = Modifier.align(Alignment.TopCenter).zIndex(3f)) {
            GlassIconButton(
                icon = IosIcon.ChevronLeft,
                contentDescription = "返回",
                size = 36.dp,
                iconSize = 18.dp,
                onClick = onBack,
            )
            Text(
                text = title,
                color = c.text,
                fontWeight = FontWeight.Bold,
                fontSize = 16.sp,
                modifier = Modifier.weight(1f),
            )
        }
    }
}

@Composable
private fun ConnectionEditorPage(
    initial: JSONObject,
    isNew: Boolean,
    activeConnectionId: String,
    onBack: () -> Unit,
    onSaved: () -> Unit,
    onToast: (String) -> Unit,
) {
    val c = LocalRtColors.current
    val scope = rememberCoroutineScope()
    var name by remember { mutableStateOf(initial.optString("name").ifEmpty { if (isNew) "新连接" else "" }) }
    var apiType by remember { mutableStateOf(initial.optString("api_type").ifEmpty { "openai" }) }
    var baseUrl by remember {
        mutableStateOf(
            initial.optString("base_url").ifEmpty {
                if (apiType == "anthropic") "https://api.anthropic.com" else "https://api.openai.com/v1"
            },
        )
    }
    var apiKey by remember { mutableStateOf(initial.optString("api_key")) }
    var model by remember { mutableStateOf(initial.optString("model")) }
    var modelOptions by remember { mutableStateOf<List<String>>(emptyList()) }
    var modelQuery by remember { mutableStateOf("") }
    var modelsError by remember { mutableStateOf("") }
    var fetchingModels by remember { mutableStateOf(false) }
    var showModelPicker by remember { mutableStateOf(false) }
    var temperature by remember { mutableStateOf(initial.optDouble("temperature", 0.8).toString()) }
    var topP by remember { mutableStateOf(initial.optDouble("top_p", 1.0).toString()) }
    var maxTokens by remember { mutableStateOf(initial.optInt("max_tokens", 1024).toString()) }
    var contextSize by remember { mutableStateOf(initial.optInt("context_size", 8192).toString()) }
    var stream by remember { mutableStateOf(if (initial.has("stream")) initial.optBoolean("stream", true) else true) }
    var testResult by remember { mutableStateOf("") }
    var testOk by remember { mutableStateOf<Boolean?>(null) }
    var testing by remember { mutableStateOf(false) }
    var saving by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf(false) }
    var showDeleteConfirm by remember { mutableStateOf(false) }

    fun buildObj(): JSONObject {
        val o = JSONObject(initial.toString())
        o.put("name", name)
        o.put("api_type", apiType)
        o.put("base_url", baseUrl)
        o.put("api_key", apiKey)
        o.put("model", model)
        o.put("temperature", temperature.toDoubleOrNull() ?: 0.8)
        o.put("top_p", topP.toDoubleOrNull() ?: 1.0)
        o.put("max_tokens", maxTokens.toIntOrNull() ?: 1024)
        o.put("context_size", contextSize.toIntOrNull() ?: 8192)
        o.put("stream", stream)
        return o
    }

    fun fetchModels() {
        if (fetchingModels) return
        fetchingModels = true
        modelsError = ""
        modelQuery = ""
        val profile = buildObj()
        scope.launch {
            val result = withContext(Dispatchers.IO) {
                runCatching { Repository.listModels(profile) }
            }
            fetchingModels = false
            result.fold(
                { response ->
                    val arr = response.optJSONArray("models") ?: JSONArray()
                    val ids = (0 until arr.length()).map { arr.optString(it).trim() }.filter { it.isNotEmpty() }.distinct()
                    modelOptions = ids
                    if (ids.isEmpty()) {
                        modelsError = "接口返回了空模型列表。可手动输入模型 ID，或检查 Base URL 与 API Key。"
                    } else {
                        showModelPicker = true
                    }
                },
                { error ->
                    modelsError = error.message ?: "获取模型失败"
                    onToast("获取模型失败: $modelsError")
                },
            )
        }
    }

    EditorScaffold(title = if (isNew) "新建连接" else "编辑连接", onBack = onBack) {
        GlassGroup {
            Column(Modifier.padding(14.dp)) {
                GlassField("名称", name) { name = it }
                Text("协议适配", color = c.muted, fontSize = 12.sp, modifier = Modifier.padding(start = 4.dp, bottom = 6.dp))
                val typeIndex = when (apiType) {
                    "anthropic" -> 2
                    "custom" -> 1
                    else -> 0
                }
                IosChipGrid(
                    options = listOf("OpenAI 兼容", "自定义兼容", "Anthropic"),
                    selectedIndex = typeIndex,
                    columns = 3,
                    onSelect = { index ->
                        val oldDefault = if (apiType == "anthropic") "https://api.anthropic.com" else "https://api.openai.com/v1"
                        val nextType = when (index) {
                            2 -> "anthropic"
                            1 -> "custom"
                            else -> "openai"
                        }
                        val nextDefault = if (nextType == "anthropic") "https://api.anthropic.com" else "https://api.openai.com/v1"
                        if (baseUrl.trimEnd('/') == oldDefault.trimEnd('/')) baseUrl = nextDefault
                        apiType = nextType
                        modelsError = ""
                        modelOptions = emptyList()
                    },
                )
                Spacer(Modifier.height(10.dp))
                GlassField("Base URL", baseUrl, keyboardType = androidx.compose.ui.text.input.KeyboardType.Uri) { baseUrl = it }
                GlassField("API Key", apiKey, password = true) { apiKey = it }
                GlassField("模型 ID", model) { model = it }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    GlassPrimaryButton(
                        text = if (fetchingModels) "获取中…" else "获取模型",
                        enabled = !fetchingModels && baseUrl.isNotBlank(),
                        modifier = Modifier.weight(1f),
                        leadingIcon = if (fetchingModels) null else IosIcon.Refresh,
                        onClick = { fetchModels() },
                    )
                    GlassSecondaryButton(
                        text = if (modelOptions.isEmpty()) "选择模型" else "选择模型 · ${modelOptions.size}",
                        enabled = modelOptions.isNotEmpty() && !fetchingModels,
                        modifier = Modifier.weight(1f),
                        tint = c.accent,
                        onClick = { modelQuery = ""; showModelPicker = true },
                    )
                }
                if (modelsError.isNotEmpty()) {
                    Spacer(Modifier.height(6.dp))
                    Text(modelsError, color = c.danger, fontSize = 11.sp, lineHeight = 16.sp)
                }
            }
        }
        GlassGroup {
            Column(Modifier.padding(14.dp)) {
                Text("采样参数", color = c.text, fontWeight = FontWeight.SemiBold, fontSize = 14.sp)
                Spacer(Modifier.height(6.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Box(Modifier.weight(1f)) {
                        GlassField("温度", temperature, keyboardType = androidx.compose.ui.text.input.KeyboardType.Decimal) { temperature = it }
                    }
                    Box(Modifier.weight(1f)) {
                        GlassField("top_p", topP, keyboardType = androidx.compose.ui.text.input.KeyboardType.Decimal) { topP = it }
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Box(Modifier.weight(1f)) {
                        GlassField("max_tokens", maxTokens, keyboardType = androidx.compose.ui.text.input.KeyboardType.Number) { maxTokens = it }
                    }
                    Box(Modifier.weight(1f)) {
                        GlassField("context_size", contextSize, keyboardType = androidx.compose.ui.text.input.KeyboardType.Number) { contextSize = it }
                    }
                }
                Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("流式输出", color = c.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                        Text("逐字显示生成内容", color = c.muted, fontSize = 11.sp)
                    }
                    IosSwitch(checked = stream, onCheckedChange = { stream = it })
                }
            }
        }

        // Connection test
        GlassGroup {
            Column(Modifier.padding(14.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    GlassPrimaryButton(
                        text = if (testing) "测试中…" else "测试连接",
                        enabled = !testing,
                        leadingIcon = if (testing) null else IosIcon.Sparkles,
                        onClick = {
                            testing = true
                            testResult = ""
                            testOk = null
                            scope.launch {
                                val res = withContext(Dispatchers.IO) {
                                    runCatching { Repository.testConnection(buildObj()) }
                                }
                                testing = false
                                res.fold(
                                    { r ->
                                        val ok = r.optBoolean("ok")
                                        val modelCount = if (r.isNull("modelCount")) null else r.optInt("modelCount")
                                        testOk = ok
                                        testResult = buildString {
                                            append(if (ok) "✓" else "✗")
                                            append(' ')
                                            append(r.optString("message"))
                                            append(" (${r.optLong("latencyMs")}ms)")
                                            if (modelCount != null) append(" · $modelCount 个模型")
                                        }
                                    },
                                    { e ->
                                        testOk = false
                                        testResult = "失败: ${e.message}"
                                    },
                                )
                            }
                        },
                    )
                    if (testing) {
                        val transition = rememberInfiniteTransition(label = "connSpin")
                        val angle by transition.animateFloat(
                            initialValue = 0f,
                            targetValue = 360f,
                            animationSpec = infiniteRepeatable(tween(900), RepeatMode.Restart),
                            label = "connSpinAngle",
                        )
                        Box(Modifier.graphicsLayer { rotationZ = angle }) {
                            IosIconView(IosIcon.Refresh, null, tint = c.accent, size = 20.dp)
                        }
                    }
                }
                if (testResult.isNotEmpty()) {
                    Spacer(Modifier.height(10.dp))
                    val tint = if (testOk == true) c.success else if (testOk == false) c.danger else c.muted
                    Box(
                        Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(tint.copy(alpha = 0.12f))
                            .border(0.8.dp, tint.copy(alpha = 0.4f), RoundedCornerShape(12.dp))
                            .padding(horizontal = 12.dp, vertical = 9.dp),
                    ) {
                        Text(testResult, color = tint, fontSize = 12.sp, lineHeight = 17.sp)
                    }
                }
            }
        }

        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            GlassPrimaryButton(
                text = if (saving) "保存中…" else "保存连接",
                enabled = name.isNotBlank() && !saving && !deleting,
                onClick = {
                    if (saving) return@GlassPrimaryButton
                    saving = true
                    val profile = buildObj()
                    scope.launch {
                        val saveResult = withContext(Dispatchers.IO) {
                            runCatching { Repository.saveConnection(profile) }
                        }
                        saving = false
                        saveResult.fold(
                            { saved ->
                                val selectedResult = if (activeConnectionId.isEmpty()) {
                                    withContext(Dispatchers.IO) {
                                        runCatching {
                                            val s = Repository.getSettings()
                                            s.put("active_connection_id", saved.optString("id"))
                                            Repository.saveSettings(s)
                                        }
                                    }
                                } else Result.success(JSONObject())
                                if (selectedResult.isFailure) {
                                    onToast("连接已保存，但无法设为当前连接: ${selectedResult.exceptionOrNull()?.message}")
                                } else {
                                    onToast("连接方案已保存")
                                }
                                onSaved()
                                onBack()
                            },
                            { error -> onToast("保存失败: ${error.message}") },
                        )
                    }
                },
            )
            if (!isNew) {
                GlassSecondaryButton(
                    text = "删除方案",
                    enabled = !saving && !deleting,
                    tint = c.danger,
                    onClick = { showDeleteConfirm = true },
                )
            }
        }
    }

    GlassBottomSheet(
        visible = showModelPicker,
        onDismiss = { showModelPicker = false },
        title = "选择模型 · ${modelOptions.size}",
        maxHeightFraction = 0.82f,
    ) {
        GlassField("筛选模型", modelQuery) { modelQuery = it }
        val filteredModels = remember(modelOptions, modelQuery) {
            if (modelQuery.isBlank()) modelOptions
            else modelOptions.filter { it.contains(modelQuery, ignoreCase = true) }
        }
        if (filteredModels.isEmpty()) {
            GlassEmptyState(
                icon = IosIcon.Sparkles,
                title = "没有匹配的模型",
                subtitle = "修改筛选内容，或清空筛选查看全部模型。",
            )
        } else {
            LazyColumn(
                Modifier.fillMaxWidth().heightIn(max = 480.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
                contentPadding = PaddingValues(bottom = 8.dp),
            ) {
                items(filteredModels, key = { it }) { modelId ->
                    val selected = model == modelId
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .glassCard(RoundedCornerShape(14.dp), tintAlpha = if (selected) 1f else 0.76f, elevated = false)
                            .bouncyClickable {
                                model = modelId
                                modelsError = ""
                                showModelPicker = false
                                onToast("已选择模型: $modelId")
                            }
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        IconTile(IosIcon.Sparkles, if (selected) c.accent else c.secondary, size = 28.dp)
                        Spacer(Modifier.width(10.dp))
                        Text(
                            modelId,
                            color = c.text,
                            fontSize = 13.sp,
                            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                            modifier = Modifier.weight(1f),
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                        if (selected) IosIconView(IosIcon.Check, "已选择", tint = c.accent, size = 17.dp)
                    }
                }
            }
        }
    }

    GlassBottomSheet(
        visible = showDeleteConfirm,
        onDismiss = { if (!deleting) showDeleteConfirm = false },
        title = "删除连接方案？",
        maxHeightFraction = 0.38f,
        footer = { dismiss ->
            GlassSecondaryButton(
                text = "取消",
                enabled = !deleting,
                tint = c.text,
                onClick = { dismiss() },
            )
            GlassPrimaryButton(
                text = if (deleting) "删除中…" else "确认删除",
                enabled = !deleting,
                accent = c.danger,
                leadingIcon = if (deleting) null else IosIcon.Trash,
                onClick = {
                    if (deleting) return@GlassPrimaryButton
                    deleting = true
                    scope.launch {
                        val result = withContext(Dispatchers.IO) {
                            runCatching { Repository.deleteConnection(initial.optString("id")) }
                        }
                        deleting = false
                        result.fold(
                            {
                                showDeleteConfirm = false
                                onToast("连接方案已删除")
                                onSaved()
                                onBack()
                            },
                            { error -> onToast("删除失败: ${error.message}") },
                        )
                    }
                },
            )
        },
    ) {
        Text("删除后无法恢复该配置。删除当前连接时，将自动切换到另一条已保存的连接方案。", color = c.muted, fontSize = 13.sp, lineHeight = 19.sp)
    }
}

@Composable
private fun PersonaEditorPage(
    initial: JSONObject,
    isNew: Boolean,
    onBack: () -> Unit,
    onSaved: () -> Unit,
) {
    val c = LocalRtColors.current
    val scope = rememberCoroutineScope()
    var name by remember { mutableStateOf(initial.optString("name")) }
    var description by remember { mutableStateOf(initial.optString("description")) }

    EditorScaffold(title = if (isNew) "新建人设" else "编辑人设", onBack = onBack) {
        GlassGroup {
            Column(Modifier.padding(14.dp)) {
                GlassField("名称", name) { name = it }
                GlassField("描述", description, minLines = 6) { description = it }
            }
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            GlassPrimaryButton(
                text = "保存人设",
                enabled = name.isNotBlank(),
                onClick = {
                    scope.launch {
                        withContext(Dispatchers.IO) {
                            runCatching {
                                val o = JSONObject(initial.toString())
                                o.put("name", name)
                                o.put("description", description)
                                Repository.savePersona(o)
                            }
                        }
                        onSaved()
                        onBack()
                    }
                },
            )
            if (!isNew) {
                GlassSecondaryButton(
                    text = "删除",
                    tint = c.danger,
                    onClick = {
                        scope.launch {
                            withContext(Dispatchers.IO) { runCatching { Repository.deletePersona(initial.optString("id")) } }
                            onSaved()
                            onBack()
                        }
                    },
                )
            }
        }
    }
}

@Composable
private fun RegexEditorPage(
    initial: JSONObject,
    isNew: Boolean,
    onBack: () -> Unit,
    onSaved: () -> Unit,
) {
    val c = LocalRtColors.current
    val scope = rememberCoroutineScope()
    var name by remember { mutableStateOf(initial.optString("name")) }
    var findRegex by remember { mutableStateOf(initial.optString("find_regex")) }
    var replaceString by remember { mutableStateOf(initial.optString("replace_string")) }
    var disabled by remember { mutableStateOf(initial.optBoolean("disabled")) }
    val initialPlacement = remember {
        val arr = initial.optJSONArray("placement")
        if (arr != null && arr.length() > 0) (0 until arr.length()).map { arr.optInt(it) }.toSet() else setOf(2)
    }
    var placement by remember { mutableStateOf(initialPlacement) }

    EditorScaffold(title = if (isNew) "新建正则" else "编辑正则", onBack = onBack) {
        GlassGroup {
            Column(Modifier.padding(14.dp)) {
                GlassField("名称", name) { name = it }
                GlassField("查找 /pattern/flags", findRegex) { findRegex = it }
                GlassField("替换", replaceString, minLines = 3) { replaceString = it }
            }
        }
        GlassGroup {
            Column(Modifier.padding(14.dp)) {
                Text("作用范围", color = c.muted, fontSize = 12.sp, modifier = Modifier.padding(start = 4.dp, bottom = 8.dp))
                val places = listOf(
                    1 to "用户输入",
                    2 to "AI 输出",
                    3 to "斜杠命令",
                    5 to "世界书",
                    6 to "Markdown 显示",
                )
                places.forEachIndexed { index, (code, label) ->
                    if (index > 0) GroupDivider()
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .bouncyClickable(pressedScale = 0.98f, haptic = false) {
                                placement = if (placement.contains(code)) placement - code else placement + code
                            }
                            .padding(vertical = 9.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(label, color = c.text, fontSize = 13.5.sp, modifier = Modifier.weight(1f))
                        val checked = placement.contains(code)
                        Box(
                            Modifier
                                .size(22.dp)
                                .clip(RoundedCornerShape(7.dp))
                                .background(if (checked) c.accent else Color.Transparent)
                                .border(
                                    1.2.dp,
                                    if (checked) c.accent else c.muted.copy(alpha = 0.5f),
                                    RoundedCornerShape(7.dp),
                                ),
                            contentAlignment = Alignment.Center,
                        ) {
                            if (checked) {
                                IosIconView(IosIcon.Check, null, tint = Color.White, size = 13.dp, strokeWidth = 2.4f)
                            }
                        }
                    }
                }
                GroupDivider()
                Row(Modifier.fillMaxWidth().padding(vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text("停用", color = c.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                        Text("暂时忽略此正则规则", color = c.muted, fontSize = 11.sp)
                    }
                    IosSwitch(checked = disabled, onCheckedChange = { disabled = it })
                }
            }
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            GlassPrimaryButton(
                text = "保存正则",
                enabled = name.isNotBlank() && findRegex.isNotBlank(),
                onClick = {
                    scope.launch {
                        withContext(Dispatchers.IO) {
                            runCatching {
                                val o = JSONObject(initial.toString())
                                o.put("name", name)
                                o.put("find_regex", findRegex)
                                o.put("replace_string", replaceString)
                                o.put("disabled", disabled)
                                o.put("placement", JSONArray(placement.toList()))
                                Repository.saveRegex(o)
                            }
                        }
                        onSaved()
                        onBack()
                    }
                },
            )
            if (!isNew) {
                GlassSecondaryButton(
                    text = "删除",
                    tint = c.danger,
                    onClick = {
                        scope.launch {
                            withContext(Dispatchers.IO) { runCatching { Repository.deleteRegex(initial.optString("id")) } }
                            onSaved()
                            onBack()
                        }
                    },
                )
            }
        }
    }
}
