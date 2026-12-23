package com.rusttavern.ui.screens

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.rusttavern.core.Repository
import com.rusttavern.ui.components.*
import com.rusttavern.ui.theme.LocalRtColors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

private val POSITION_LABELS = listOf("前置", "后置", "作者注顶", "作者注底", "示例顶", "示例底", "深度")

@Composable
fun WorldbooksScreen(
    onToast: (String) -> Unit,
    onPushChanged: (Boolean) -> Unit,
    onOpenDrawer: () -> Unit,
) {
    val c = LocalRtColors.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var books by remember { mutableStateOf<List<JSONObject>>(emptyList()) }
    var editing by remember { mutableStateOf<JSONObject?>(null) }
    var showEditor by remember { mutableStateOf(false) }

    suspend fun reload() {
        books = withContext(Dispatchers.IO) {
            runCatching { Repository.listWorldbooks() }.getOrDefault(emptyList())
        }
    }
    LaunchedEffect(Unit) { reload() }

    val importLauncher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val res = withContext(Dispatchers.IO) {
                runCatching {
                    val text = context.contentResolver.openInputStream(uri)!!.use { it.bufferedReader().readText() }
                    Repository.importWorldbook(JSONObject(text))
                }
            }
            res.onSuccess { onToast("已导入世界书: ${it.optString("name")}"); reload() }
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
                    items(books, key = { it.optString("id") }) { b ->
                        val entries = b.optJSONArray("entries")?.length() ?: 0
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .glassCard(RoundedCornerShape(20.dp), tintAlpha = 0.8f)
                                .bouncyClickable {
                                    editing = b
                                    showEditor = true
                                }
                                .padding(horizontal = 14.dp, vertical = 12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            IconTile(IosIcon.Book, c.secondary, size = 36.dp)
                            Spacer(Modifier.width(11.dp))
                            Column(Modifier.weight(1f)) {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Text(
                                        text = b.optString("name").ifEmpty { "未命名世界书" },
                                        color = c.text,
                                        fontWeight = FontWeight.SemiBold,
                                        fontSize = 15.sp,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                        modifier = Modifier.weight(1f, fill = false),
                                    )
                                    Spacer(Modifier.width(6.dp))
                                    GlassPill("$entries 词条", tint = c.accent, fontSize = 10)
                                }
                                Spacer(Modifier.height(2.dp))
                                Text(
                                    text = b.optString("description").ifEmpty { "暂无描述" },
                                    color = c.muted,
                                    fontSize = 11.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            Spacer(Modifier.width(4.dp))
                            IosIconView(IosIcon.ChevronRight, null, tint = c.muted.copy(alpha = 0.7f), size = 16.dp)
                        }
                    }
                    if (books.isEmpty()) {
                        item {
                            GlassEmptyState(
                                icon = IosIcon.Book,
                                title = "暂无世界书",
                                subtitle = "可导入 SillyTavern 世界书 JSON，或新建一本。",
                                action = {
                                    GlassPrimaryButton(
                                        text = "新建世界书",
                                        leadingIcon = IosIcon.Plus,
                                        onClick = {
                                            scope.launch {
                                                val created = withContext(Dispatchers.IO) {
                                                    runCatching {
                                                        Repository.saveWorldbook(
                                                            JSONObject().put("name", "新世界书").put("description", "").put("entries", JSONArray()),
                                                        )
                                                    }.getOrNull()
                                                }
                                                if (created != null) {
                                                    editing = created
                                                    showEditor = true
                                                    reload()
                                                }
                                            }
                                        },
                                    )
                                },
                            )
                        }
                    }
                }
                TavernTopBar(
                    title = "世界书",
                    onOpenDrawer = onOpenDrawer,
                    avatar = { IconTile(IosIcon.Book, c.secondary, size = 32.dp) },
                    actions = {
                        GlassIconButton(
                            icon = IosIcon.Import,
                            contentDescription = "导入世界书",
                            size = 36.dp,
                            iconSize = 17.dp,
                            onClick = { importLauncher.launch(arrayOf("application/json", "text/*", "*/*")) },
                        )
                        GlassIconButton(
                            icon = IosIcon.Plus,
                            contentDescription = "新建世界书",
                            size = 36.dp,
                            iconSize = 17.dp,
                            onClick = {
                                scope.launch {
                                    val created = withContext(Dispatchers.IO) {
                                        runCatching {
                                            Repository.saveWorldbook(
                                                JSONObject().put("name", "新世界书").put("description", "").put("entries", JSONArray()),
                                            )
                                        }.getOrNull()
                                    }
                                    if (created != null) {
                                        editing = created
                                        showEditor = true
                                        reload()
                                    }
                                }
                            },
                        )
                    },
                )
            }
        },
        child = {
            val wb = editing
            if (wb != null) {
                WorldbookEditorPage(
                    worldbook = wb,
                    onBack = { showEditor = false },
                    onSaved = {
                        showEditor = false
                        scope.launch { reload() }
                    },
                    onDeleted = {
                        showEditor = false
                        scope.launch { reload() }
                    },
                )
            }
        },
    )
}

@Composable
private fun WorldbookEditorPage(
    worldbook: JSONObject,
    onBack: () -> Unit,
    onSaved: () -> Unit,
    onDeleted: () -> Unit,
) {
    val c = LocalRtColors.current
    val scope = rememberCoroutineScope()
    val id = worldbook.optString("id")
    var name by remember(id) { mutableStateOf(worldbook.optString("name")) }
    val entries = remember(id) {
        mutableStateListOf<JSONObject>().apply {
            val arr = worldbook.optJSONArray("entries") ?: JSONArray()
            for (i in 0 until arr.length()) add(arr.getJSONObject(i))
        }
    }
    var editingIndex by remember { mutableStateOf<Int?>(null) }
    var confirmDelete by remember { mutableStateOf(false) }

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
                    GlassField("世界书名称", name) { name = it }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            "词条（${entries.size}）",
                            color = c.text,
                            fontWeight = FontWeight.SemiBold,
                            fontSize = 14.sp,
                            modifier = Modifier.weight(1f),
                        )
                        GlassSecondaryButton(
                            text = "＋ 添加词条",
                            tint = c.accent,
                            onClick = {
                                entries.add(
                                    JSONObject()
                                        .put("uid", (entries.maxOfOrNull { it.optLong("uid", 0) } ?: 0) + 1)
                                        .put("key", JSONArray())
                                        .put("content", "")
                                        .put("constant", false)
                                        .put("order", 100)
                                        .put("position", 0)
                                        .put("depth", 4),
                                )
                                editingIndex = entries.size - 1
                            },
                        )
                    }
                }
            }

            if (entries.isEmpty()) {
                GlassEmptyState(
                    icon = IosIcon.Book,
                    title = "还没有词条",
                    subtitle = "点击「添加词条」开始编写世界设定。",
                )
            } else {
                entries.forEachIndexed { idx, e ->
                    val keys = e.optJSONArray("key")?.let { a -> (0 until a.length()).joinToString(", ") { a.optString(it) } } ?: ""
                    val constant = e.optBoolean("constant")
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .glassCard(RoundedCornerShape(18.dp), tintAlpha = 0.78f, elevated = false)
                            .bouncyClickable { editingIndex = idx }
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                if (constant) {
                                    GlassPill("常驻", tint = c.accent, filled = true, fontSize = 10)
                                } else {
                                    GlassPill("关键词", tint = c.secondary, fontSize = 10)
                                }
                                Text(
                                    text = keys.ifEmpty { "(无关键词)" },
                                    color = c.text,
                                    fontSize = 13.sp,
                                    fontWeight = FontWeight.Medium,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f, fill = false),
                                )
                            }
                            Spacer(Modifier.height(3.dp))
                            Text(
                                text = e.optString("content").ifEmpty { "（空内容）" },
                                color = c.muted,
                                fontSize = 11.sp,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        GlassIconButton(
                            icon = IosIcon.Trash,
                            contentDescription = "删除词条",
                            size = 30.dp,
                            iconSize = 14.dp,
                            tint = c.danger,
                            onClick = {
                                entries.removeAt(idx)
                                if (editingIndex == idx) editingIndex = null
                            },
                        )
                    }
                }
            }

            Row(
                Modifier.fillMaxWidth().padding(top = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                GlassSecondaryButton(
                    text = if (confirmDelete) "确认删除？" else "删除世界书",
                    tint = c.danger,
                    onClick = {
                        if (confirmDelete) {
                            scope.launch {
                                withContext(Dispatchers.IO) { runCatching { Repository.deleteWorldbook(id) } }
                                onDeleted()
                            }
                        } else confirmDelete = true
                    },
                )
                Spacer(Modifier.weight(1f))
                GlassPrimaryButton(
                    text = "保存世界书",
                    onClick = {
                        scope.launch {
                            withContext(Dispatchers.IO) {
                                runCatching {
                                    val out = JSONObject(worldbook.toString())
                                    out.put("name", name)
                                    out.put("entries", JSONArray(entries.toList()))
                                    Repository.saveWorldbook(out)
                                }
                            }
                            onSaved()
                        }
                    },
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
                text = "世界书词条",
                color = c.text,
                fontWeight = FontWeight.Bold,
                fontSize = 16.sp,
                modifier = Modifier.weight(1f),
            )
            GlassPill("${entries.size} 条", tint = c.accent, fontSize = 10)
        }
    }

    val idx = editingIndex
    if (idx != null && idx in entries.indices) {
        EntryEditSheet(
            entry = entries[idx],
            onDismiss = { editingIndex = null },
            onSave = { updated ->
                entries[idx] = updated
                editingIndex = null
            },
        )
    }
}

@Composable
private fun EntryEditSheet(
    entry: JSONObject,
    onDismiss: () -> Unit,
    onSave: (JSONObject) -> Unit,
) {
    val c = LocalRtColors.current
    var keysText by remember(entry) {
        mutableStateOf(
            entry.optJSONArray("key")?.let { a -> (0 until a.length()).joinToString(", ") { a.optString(it) } } ?: "",
        )
    }
    var content by remember(entry) { mutableStateOf(entry.optString("content")) }
    var constant by remember(entry) { mutableStateOf(entry.optBoolean("constant")) }
    var order by remember(entry) { mutableStateOf(entry.optInt("order", 100).toString()) }
    var position by remember(entry) {
        mutableIntStateOf(entry.optInt("position", 0).coerceIn(0, POSITION_LABELS.size - 1))
    }
    var depth by remember(entry) { mutableStateOf(entry.optInt("depth", 4).toString()) }

    GlassBottomSheet(
        visible = true,
        onDismiss = onDismiss,
        title = "词条 #${entry.optInt("uid")}",
        footer = { dismiss ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                GlassSecondaryButton("取消", onClick = { dismiss() }, modifier = Modifier.weight(1f), tint = c.text)
                GlassPrimaryButton(
                    text = "保存词条",
                    modifier = Modifier.weight(1.5f),
                    onClick = {
                        val keys = keysText.split(",").map { it.trim() }.filter { it.isNotEmpty() }
                        val updated = JSONObject(entry.toString())
                        updated.put("key", JSONArray(keys))
                        updated.put("content", content)
                        updated.put("constant", constant)
                        updated.put("order", order.toLongOrNull() ?: 100L)
                        updated.put("position", position)
                        updated.put("depth", depth.toIntOrNull() ?: 4)
                        onSave(updated)
                    },
                )
            }
        },
    ) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState())) {
            GlassField("关键词（逗号分隔）", keysText) { keysText = it }
            GlassField("内容", content, minLines = 4) { content = it }
            Row(
                Modifier.fillMaxWidth().padding(vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Text("常驻", color = c.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                    Text("无需关键词匹配，每次都会注入", color = c.muted, fontSize = 11.sp)
                }
                IosSwitch(checked = constant, onCheckedChange = { constant = it })
            }
            Spacer(Modifier.height(6.dp))
            Text("插入位置 position", color = c.muted, fontSize = 12.sp, modifier = Modifier.padding(start = 4.dp, bottom = 5.dp))
            IosChipGrid(
                options = POSITION_LABELS,
                selectedIndex = position,
                onSelect = { position = it },
                columns = 4,
            )
            Spacer(Modifier.height(10.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Box(Modifier.weight(1f)) {
                    GlassField("顺序 order", order, keyboardType = androidx.compose.ui.text.input.KeyboardType.Number) { order = it }
                }
                Box(Modifier.weight(1f)) {
                    GlassField("深度 depth", depth, keyboardType = androidx.compose.ui.text.input.KeyboardType.Number) { depth = it }
                }
            }
            Spacer(Modifier.height(4.dp))
        }
    }
}
