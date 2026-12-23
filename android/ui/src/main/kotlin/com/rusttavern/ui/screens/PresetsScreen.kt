package com.rusttavern.ui.screens

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.rusttavern.core.Repository
import com.rusttavern.ui.components.*
import com.rusttavern.ui.optId
import com.rusttavern.ui.theme.LocalRtColors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.roundToInt

@Composable
fun PresetsScreen(
    onToast: (String) -> Unit,
    onPushChanged: (Boolean) -> Unit,
    onOpenDrawer: () -> Unit,
) {
    val c = LocalRtColors.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var presets by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var activeId by remember { mutableStateOf("") }
    var editing by remember { mutableStateOf<JSONObject?>(null) }
    var showEditor by remember { mutableStateOf(false) }

    suspend fun reload() {
        withContext(Dispatchers.IO) {
            val list = runCatching { Repository.listPresets() }.getOrDefault(emptyList())
            val settings = runCatching { Repository.getSettings() }.getOrNull()
            withContext(Dispatchers.Main) {
                presets = list
                activeId = settings?.optId("active_preset_id").orEmpty()
            }
        }
    }
    LaunchedEffect(Unit) { reload() }

    val importLauncher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching {
                    val text = context.contentResolver.openInputStream(uri)!!.use { it.bufferedReader().readText() }
                    Repository.importPreset(JSONObject(text))
                }
            }
            res.onSuccess { onToast("已导入预设: ${it.optString("name")}"); reload() }
                .onFailure { onToast("导入失败: ${it.message}") }
        }
    }

    val pushed = showEditor && editing != null
    DisposableEffect(pushed) {
        if (pushed) onPushChanged(true)
        onDispose { if (pushed) onPushChanged(false) }
    }

    IosPushStack(
        visible = pushed,
        onBack = { showEditor = false },
        onExitFinished = { if (!showEditor) editing = null },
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
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    items(presets, key = { it.optString("id") }) { p ->
                        val id = p.optString("id")
                        val active = id == activeId
                        val data = p.optJSONObject("data") ?: JSONObject()
                        val temp = data.optDouble("temperature", 1.0)
                        val ctx = data.optInt("openai_max_context", data.optInt("max_context", 8192))
                        val promptCount = data.optJSONArray("prompts")?.length() ?: 0
                        Column(
                            Modifier
                                .fillMaxWidth()
                                .then(
                                    if (active) {
                                        Modifier.border(
                                            1.2.dp,
                                            c.success.copy(alpha = 0.75f),
                                            RoundedCornerShape(20.dp),
                                        )
                                    } else Modifier
                                )
                                .glassCard(RoundedCornerShape(20.dp), tintAlpha = if (active) 1f else 0.78f)
                                .bouncyClickable {
                                    editing = p
                                    showEditor = true
                                }
                                .padding(horizontal = 14.dp, vertical = 12.dp),
                        ) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                IconTile(IosIcon.Sliders, if (active) c.success else c.accent, size = 34.dp)
                                Spacer(Modifier.width(11.dp))
                                Column(Modifier.weight(1f)) {
                                    Text(
                                        text = p.optString("name").ifEmpty { "未命名预设" },
                                        color = c.text,
                                        fontWeight = FontWeight.SemiBold,
                                        fontSize = 15.sp,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    Spacer(Modifier.height(2.dp))
                                    Text(
                                        text = "温度 ${"%.2f".format(temp)} · 上下文 $ctx · 提示词 $promptCount 条",
                                        color = c.muted,
                                        fontSize = 11.sp,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                                if (active) {
                                    GlassPill("当前", tint = c.success, filled = true, fontSize = 10)
                                }
                                Spacer(Modifier.width(4.dp))
                                IosIconView(IosIcon.ChevronRight, null, tint = c.muted.copy(alpha = 0.7f), size = 16.dp)
                            }
                        }
                    }
                    if (presets.isEmpty()) {
                        item {
                            GlassEmptyState(
                                icon = IosIcon.Sliders,
                                title = "暂无预设",
                                subtitle = "可导入 SillyTavern 预设 JSON 文件。",
                                action = {
                                    GlassPrimaryButton(
                                        text = "导入 JSON",
                                        onClick = { importLauncher.launch(arrayOf("application/json", "text/*", "*/*")) },
                                        leadingIcon = IosIcon.Import,
                                    )
                                },
                            )
                        }
                    }
                }
                TavernTopBar(
                    title = "预设",
                    onOpenDrawer = onOpenDrawer,
                    avatar = { IconTile(IosIcon.Sliders, c.accent, size = 32.dp) },
                    actions = {
                        GlassIconButton(
                            icon = IosIcon.Import,
                            contentDescription = "导入预设",
                            size = 36.dp,
                            iconSize = 17.dp,
                            onClick = { importLauncher.launch(arrayOf("application/json", "text/*", "*/*")) },
                        )
                    },
                )
            }
        },
        child = {
            val p = editing
            if (p != null) {
                PresetEditorPage(
                    preset = p,
                    onBack = { showEditor = false },
                    onSaved = {
                        showEditor = false
                        scope.launch { reload() }
                    },
                )
            }
        },
    )
}

@Composable
private fun PresetEditorPage(
    preset: JSONObject,
    onBack: () -> Unit,
    onSaved: () -> Unit,
) {
    val c = LocalRtColors.current
    val scope = rememberCoroutineScope()
    val id = preset.optString("id")
    val data = preset.optJSONObject("data") ?: JSONObject()

    var name by remember(id) { mutableStateOf(preset.optString("name")) }
    var temperature by remember(id) { mutableFloatStateOf(data.optDouble("temperature", 1.0).toFloat()) }
    var tempText by remember(id) { mutableStateOf(data.optDouble("temperature", 1.0).toString()) }
    var topP by remember(id) { mutableFloatStateOf(data.optDouble("top_p", 1.0).toFloat()) }
    var maxTokens by remember(id) { mutableStateOf(data.optInt("openai_max_tokens", data.optInt("max_tokens", 1024)).toString()) }
    var contextSize by remember(id) { mutableStateOf(data.optInt("openai_max_context", data.optInt("max_context", 8192)).toString()) }
    var applied by remember(id) { mutableStateOf(false) }
    var confirmDelete by remember(id) { mutableStateOf(false) }

    LaunchedEffect(id) {
        applied = withContext(Dispatchers.IO) {
            runCatching {
                val s = Repository.getSettings()
                s.optId("active_preset_id") == id
            }.getOrDefault(false)
        }
    }

    fun savePreset() {
        scope.launch {
            withContext(Dispatchers.IO) {
                runCatching {
                    val updated = JSONObject(preset.toString())
                    updated.put("name", name)
                    val d = updated.optJSONObject("data") ?: JSONObject()
                    d.put("temperature", temperature.toDouble())
                    d.put("top_p", topP.toDouble())
                    d.put("openai_max_tokens", maxTokens.toIntOrNull() ?: 1024)
                    d.put("openai_max_context", contextSize.toIntOrNull() ?: 8192)
                    updated.put("data", d)
                    Repository.savePreset(updated)
                }
            }
            onSaved()
        }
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
            GlassGroup {
                Column(Modifier.padding(14.dp)) {
                    GlassField("预设名称", name) { name = it }
                }
            }

            GlassGroup {
                Column(Modifier.padding(14.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("采样参数", color = c.text, fontWeight = FontWeight.SemiBold, fontSize = 14.sp, modifier = Modifier.weight(1f))
                        GlassPill("${"%.2f".format(temperature)}", tint = c.accent, fontSize = 11)
                    }
                    Spacer(Modifier.height(10.dp))
                    Text("温度 temperature", color = c.muted, fontSize = 12.sp)
                    IosSlider(
                        value = temperature,
                        onValueChange = { v ->
                            temperature = ((v * 100f).roundToInt() / 100f).coerceIn(0f, 2f)
                            tempText = temperature.toString()
                        },
                        valueRange = 0f..2f,
                    )
                    Spacer(Modifier.height(6.dp))
                    Text("top_p", color = c.muted, fontSize = 12.sp)
                    IosSlider(
                        value = topP,
                        onValueChange = { v ->
                            topP = ((v * 100f).roundToInt() / 100f).coerceIn(0f, 1f)
                        },
                        valueRange = 0f..1f,
                    )
                    Spacer(Modifier.height(8.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Box(Modifier.weight(1f)) {
                            GlassField("温度精确值", tempText, keyboardType = androidx.compose.ui.text.input.KeyboardType.Decimal) { t ->
                                tempText = t
                                t.toFloatOrNull()?.let { temperature = it.coerceIn(0f, 2f) }
                            }
                        }
                        Box(Modifier.weight(1f)) {
                            GlassField("max_tokens", maxTokens, keyboardType = androidx.compose.ui.text.input.KeyboardType.Number) { maxTokens = it }
                        }
                    }
                    GlassField("context_size", contextSize, keyboardType = androidx.compose.ui.text.input.KeyboardType.Number) { contextSize = it }
                }
            }

            GlassGroup {
                Row(
                    Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    IconTile(IosIcon.Sparkles, c.secondary, size = 30.dp)
                    Spacer(Modifier.width(10.dp))
                    Column(Modifier.weight(1f)) {
                        Text("设为当前预设", color = c.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                        Text("新会话将使用此预设的采样与提示词", color = c.muted, fontSize = 11.sp)
                    }
                    IosSwitch(
                        checked = applied,
                        onCheckedChange = { checked ->
                            applied = checked
                            scope.launch {
                                withContext(Dispatchers.IO) {
                                    runCatching {
                                        val s = Repository.getSettings()
                                        s.put("active_preset_id", if (checked) id else JSONObject.NULL)
                                        Repository.saveSettings(s)
                                    }
                                }
                            }
                        },
                    )
                }
            }

            Spacer(Modifier.height(4.dp))
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                GlassSecondaryButton(
                    text = if (confirmDelete) "确认删除？" else "删除预设",
                    tint = c.danger,
                    onClick = {
                        if (confirmDelete) {
                            scope.launch {
                                withContext(Dispatchers.IO) { runCatching { Repository.deletePreset(id) } }
                                onSaved()
                            }
                        } else confirmDelete = true
                    },
                )
                Spacer(Modifier.weight(1f))
                GlassPrimaryButton(
                    text = "保存预设",
                    enabled = name.isNotBlank(),
                    onClick = { savePreset() },
                )
            }
        }

        GlassHeader(modifier = Modifier.align(Alignment.TopCenter)) {
            GlassIconButton(
                icon = IosIcon.ChevronLeft,
                contentDescription = "返回",
                size = 36.dp,
                iconSize = 18.dp,
                onClick = onBack,
            )
            Text(
                text = "预设设置",
                color = c.text,
                fontWeight = FontWeight.Bold,
                fontSize = 16.sp,
                modifier = Modifier.weight(1f),
            )
        }
    }
}
