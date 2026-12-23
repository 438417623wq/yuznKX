package com.rusttavern.ui.components

import android.os.Build
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.rusttavern.ui.theme.LocalRtColors
import com.rusttavern.ui.theme.LocalRtDark
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.HazeStyle
import dev.chrisbanes.haze.HazeTint
import dev.chrisbanes.haze.hazeEffect
import dev.chrisbanes.haze.hazeSource
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

/** Whether real-time GPU backdrop blur (RenderEffect) is available on this device. */
val isRealtimeBlurSupported: Boolean get() = Build.VERSION.SDK_INT >= 31

/** Shared Haze state provided by the root screen so floating bars/dock can blur page content. */
val LocalHazeState = androidx.compose.runtime.staticCompositionLocalOf<HazeState?> { null }

/** Tracks whether any modal bottom sheet is open so the root screen can apply iOS depth scaling. */
class ModalController {
    var isOpen by androidx.compose.runtime.mutableStateOf(false)
        private set
    private var holders = 0

    fun acquire() {
        holders++
        isOpen = holders > 0
    }

    fun release() {
        holders = (holders - 1).coerceAtLeast(0)
        isOpen = holders > 0
    }
}

val LocalModalController = androidx.compose.runtime.staticCompositionLocalOf { ModalController() }

@Composable
fun ModalEffect(visible: Boolean) {
    val modal = LocalModalController.current
    androidx.compose.runtime.DisposableEffect(visible) {
        if (visible) modal.acquire()
        onDispose { if (visible) modal.release() }
    }
}

/** Applies [hazeSource] only on devices with real-time blur support. */
@Composable
fun Modifier.optionalHazeSource(state: HazeState?): Modifier =
    if (state != null && isRealtimeBlurSupported) {
        this.then(Modifier.hazeSource(state))
    } else this

/** Floating iOS-style frosted header pill sitting under the status bar. */
@Composable
fun GlassHeader(
    modifier: Modifier = Modifier,
    content: @Composable RowScope.() -> Unit,
) {
    val haze = LocalHazeState.current
    val shape = RoundedCornerShape(24.dp)
    Row(
        modifier = modifier
            .fillMaxWidth()
            .statusBarsPadding()
            .padding(horizontal = 14.dp, vertical = 8.dp)
            .then(
                if (haze != null) {
                    Modifier.glassSurface(haze, shape, blurRadius = 24.dp, tintAlpha = 0.82f)
                } else {
                    Modifier.glassCard(shape)
                },
            )
            .padding(horizontal = 12.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        content = content,
    )
}

/** Top padding for scrollable pages so content starts below the floating header. */
@Composable
fun headerTopPadding(): Dp {
    val density = androidx.compose.ui.platform.LocalDensity.current
    val statusTop = with(density) { WindowInsets.statusBars.getTop(this).toDp() }
    return statusTop + 78.dp
}

/**
 * Cloud ceiling for the shared [HazeState]: render surfaces (top bars, dock, sheets) draw
 * the live blurred backdrop; everything inside scrolls beneath.
 */
@Composable
fun Modifier.glassSurface(
    hazeState: HazeState,
    shape: RoundedCornerShape,
    blurRadius: Dp = 26.dp,
    tintAlpha: Float = 1f,
    border: Boolean = true,
    highlight: Boolean = true,
): Modifier {
    val c = LocalRtColors.current
    val dark = LocalRtDark.current
    val baseTint = (if (dark) Color(0xFF0C1120) else Color.White).copy(alpha = (if (dark) 0.60f else 0.62f) * tintAlpha)
    val fallback = baseTint.copy(alpha = (if (dark) 0.86f else 0.88f) * tintAlpha)

    var m = this
    if (isRealtimeBlurSupported) {
        m = m.hazeEffect(
            state = hazeState,
            style = HazeStyle(
                backgroundColor = Color.Transparent,
                tints = listOf(HazeTint(baseTint)),
                blurRadius = blurRadius,
                noiseFactor = 0.05f,
                fallbackTint = HazeTint(fallback),
            ),
        )
    }
    return m
        .clip(shape)
        .then(if (!isRealtimeBlurSupported) Modifier.background(fallback) else Modifier)
        .then(
            if (isRealtimeBlurSupported) {
                // Guarantees legibility even if no source content overlaps the surface yet.
                Modifier.background(
                    (if (dark) Color(0xFF0C1120) else Color.White).copy(
                        alpha = (if (dark) 0.16f else 0.22f) * tintAlpha,
                    ),
                )
            } else Modifier,
        )
        .then(
            if (highlight) {
                Modifier.background(
                    Brush.linearGradient(
                        colors = listOf(
                            c.glassHighlight.copy(alpha = 0.50f * tintAlpha),
                            Color.Transparent,
                            Color.Transparent,
                        ),
                        start = Offset.Zero,
                        end = Offset(600f, 600f),
                    ),
                )
            } else Modifier,
        )
        .then(
            if (border) {
                Modifier.border(
                    width = 0.9.dp,
                    brush = Brush.linearGradient(
                        listOf(c.glassStrokeTop, c.glassStrokeBottom),
                    ),
                    shape = shape,
                )
            } else Modifier,
        )
}

/** Frosted bar used by floating top bars; blurs content scrolling underneath. */
@Composable
fun Modifier.glassBar(
    hazeState: HazeState,
    tintAlpha: Float = 0.56f,
    blurRadius: Dp = 28.dp,
): Modifier {
    val dark = LocalRtDark.current
    val tint = (if (dark) Color(0xFF0A0F1C) else Color.White).copy(alpha = tintAlpha)
    val fallback = tint.copy(alpha = if (dark) 0.86f else 0.88f)
    return if (isRealtimeBlurSupported) {
        hazeEffect(
            state = hazeState,
            style = HazeStyle(
                backgroundColor = Color.Transparent,
                tints = listOf(HazeTint(tint)),
                blurRadius = blurRadius,
                noiseFactor = 0.05f,
                fallbackTint = HazeTint(fallback),
            ),
        )
    } else {
        background(fallback)
    }
}

/** A non-blurred translucent glass card for list items and content panels. */
@Composable
fun Modifier.glassCard(
    shape: RoundedCornerShape = RoundedCornerShape(20.dp),
    tintAlpha: Float = 1f,
    border: Boolean = true,
    elevated: Boolean = true,
): Modifier {
    val c = LocalRtColors.current
    val dark = LocalRtDark.current
    val base = if (dark) c.glassTint else c.glassTint
    var m = this
    if (elevated) {
        m = m.shadow(
            elevation = 10.dp,
            shape = shape,
            ambientColor = Color.Black.copy(alpha = 0.25f),
            spotColor = Color.Black.copy(alpha = 0.35f),
        )
    }
    return m
        .clip(shape)
        .background(
            Brush.linearGradient(
                colors = listOf(
                    base.copy(alpha = base.alpha * tintAlpha),
                    (if (dark) c.panelHigh else c.panel).copy(alpha = (if (dark) 0.72f else 0.66f) * tintAlpha),
                ),
                start = Offset.Zero,
                end = Offset(900f, 1200f),
            ),
        )
        .background(
            Brush.linearGradient(
                listOf(c.glassHighlight.copy(alpha = 0.42f), Color.Transparent),
                start = Offset.Zero,
                end = Offset(420f, 220f),
            ),
        )
        .then(
            if (border) {
                Modifier.border(
                    0.8.dp,
                    Brush.linearGradient(listOf(c.glassStrokeTop, c.glassStrokeBottom)),
                    shape,
                )
            } else Modifier,
        )
}

/** Frosted glass capsule chip (tags, counters, status badges). */
@Composable
fun GlassPill(
    text: String,
    modifier: Modifier = Modifier,
    tint: Color? = null,
    textColor: Color? = null,
    filled: Boolean = false,
    fontSize: Int = 11,
    leading: (@Composable () -> Unit)? = null,
) {
    val c = LocalRtColors.current
    val accent = tint ?: c.accent
    val fg = textColor ?: (if (filled) Color.White else accent)
    val shape = RoundedCornerShape(999.dp)
    Row(
        modifier = modifier
            .clip(shape)
            .background(
                if (filled) accent.copy(alpha = 0.88f)
                else accent.copy(alpha = 0.14f),
            )
            .border(
                0.8.dp,
                if (filled) accent.copy(alpha = 0.9f) else accent.copy(alpha = 0.34f),
                shape,
            )
            .padding(horizontal = 10.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        if (leading != null) leading()
        Text(text, color = fg, fontSize = fontSize.sp, fontWeight = FontWeight.Medium, maxLines = 1)
    }
}

/** Circular glass icon button used in floating top bars. */
@Composable
fun GlassIconButton(
    icon: IosIcon,
    contentDescription: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    size: Dp = 40.dp,
    iconSize: Dp = 20.dp,
    tint: Color = LocalRtColors.current.accent,
    enabled: Boolean = true,
) {
    val c = LocalRtColors.current
    Box(
        modifier = modifier
            .size(size)
            .clip(RoundedCornerShape(999.dp))
            .background(c.chipBg)
            .border(0.8.dp, Brush.linearGradient(listOf(c.glassStrokeTop, c.glassStrokeBottom)), RoundedCornerShape(999.dp))
            .bouncyClickable(enabled = enabled, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        IosIconView(icon, contentDescription, tint = if (enabled) tint else tint.copy(alpha = 0.35f), size = iconSize)
    }
}

/** iOS-style jelly toggle. */
@Composable
fun IosSwitch(
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    accent: Color? = null,
    enabled: Boolean = true,
) {
    val c = LocalRtColors.current
    val trackOn = accent ?: c.accent
    val knob by animateFloatAsState(
        targetValue = if (checked) 1f else 0f,
        animationSpec = IosSpring.bouncy(),
        label = "iosSwitchKnob",
    )
    val trackColor by androidx.compose.animation.animateColorAsState(
        targetValue = if (checked) trackOn.copy(alpha = 0.92f) else c.glassTrack,
        animationSpec = IosSpring.smooth(),
        label = "iosSwitchTrack",
    )
    Box(
        modifier = modifier
            .size(width = 50.dp, height = 30.dp)
            .graphicsLayer { alpha = if (enabled) 1f else 0.45f }
            .clip(RoundedCornerShape(999.dp))
            .background(trackColor)
            .border(0.8.dp, c.glassStrokeTop.copy(alpha = 0.30f), RoundedCornerShape(999.dp))
            .bouncyClickable(
                enabled = enabled,
                pressedScale = 0.94f,
                onClick = { onCheckedChange(!checked) },
            ),
        contentAlignment = Alignment.CenterStart,
    ) {
        val paddingPx = 3.dp
        Box(
            modifier = Modifier
                .padding(horizontal = 3.dp)
                .offset(x = (22.dp) * knob)
                .size(24.dp)
                .shadow(4.dp, RoundedCornerShape(999.dp))
                .clip(RoundedCornerShape(999.dp))
                .background(Color.White),
        )
    }
}

/**
 * Thin iOS-style slider with a soft elastic thumb. Works alongside exact numeric input.
 */
@Composable
fun IosSlider(
    value: Float,
    onValueChange: (Float) -> Unit,
    valueRange: ClosedFloatingPointRange<Float>,
    modifier: Modifier = Modifier,
    onValueChangeFinished: (() -> Unit)? = null,
    accent: Color? = null,
) {
    val c = LocalRtColors.current
    val active = accent ?: c.accent
    val span = (valueRange.endInclusive - valueRange.start).coerceAtLeast(0.0001f)
    val fraction = ((value - valueRange.start) / span).coerceIn(0f, 1f)
    var trackWidth by remember { mutableFloatStateOf(1f) }
    var dragging by remember { mutableFloatStateOf(0f) }

    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(34.dp)
            .pointerInput(valueRange) {
                detectTapGestures { offset ->
                    val f = (offset.x / size.width.toFloat()).coerceIn(0f, 1f)
                    onValueChange(valueRange.start + f * span)
                    onValueChangeFinished?.invoke()
                }
            }
            .pointerInput(valueRange) {
                detectHorizontalDragGestures(
                    onDragStart = { offset ->
                        dragging = 1f
                        val f = (offset.x / size.width.toFloat()).coerceIn(0f, 1f)
                        onValueChange(valueRange.start + f * span)
                    },
                    onDragEnd = {
                        dragging = 0f
                        onValueChangeFinished?.invoke()
                    },
                    onDragCancel = {
                        dragging = 0f
                        onValueChangeFinished?.invoke()
                    },
                    onHorizontalDrag = { change, _ ->
                        val f = (change.position.x / size.width.toFloat()).coerceIn(0f, 1f)
                        onValueChange(valueRange.start + f * span)
                        change.consume()
                    },
                )
            }
            .drawBehind {
                trackWidth = size.width
                val cy = size.height / 2f
                val trackH = 5.dp.toPx()
                val radius = CornerRadius(trackH / 2f)
                // Track
                drawRoundRect(
                    color = c.glassTrack,
                    topLeft = Offset(0f, cy - trackH / 2f),
                    size = Size(size.width, trackH),
                    cornerRadius = radius,
                )
                // Active fill
                val fillW = (size.width * fraction).coerceAtLeast(trackH)
                drawRoundRect(
                    brush = Brush.horizontalGradient(listOf(active, c.secondary)),
                    topLeft = Offset(0f, cy - trackH / 2f),
                    size = Size(fillW, trackH),
                    cornerRadius = radius,
                )
                // Thumb
                val thumbR = (13.dp.toPx()) * (1f + 0.12f * dragging)
                val cx = (size.width * fraction).coerceIn(thumbR, (size.width - thumbR).coerceAtLeast(thumbR))
                drawCircle(
                    color = Color.Black.copy(alpha = 0.18f),
                    radius = thumbR + 1.dp.toPx(),
                    center = Offset(cx, cy + 1.5.dp.toPx()),
                )
                drawCircle(color = Color.White, radius = thumbR, center = Offset(cx, cy))
                drawCircle(
                    color = active.copy(alpha = 0.28f),
                    radius = thumbR - 3.5.dp.toPx(),
                    center = Offset(cx, cy),
                )
            },
    )
}

/** Multi-row segmented chips for option sets that don't fit one row (e.g. 7 positions). */
@Composable
fun IosChipGrid(
    options: List<String>,
    selectedIndex: Int,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
    columns: Int = 4,
) {
    val c = LocalRtColors.current
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        options.chunked(columns).forEachIndexed { rowIdx, row ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                row.forEachIndexed { colIdx, label ->
                    val idx = rowIdx * columns + colIdx
                    val active = idx == selectedIndex
                    val bg by androidx.compose.animation.animateColorAsState(
                        targetValue = if (active) c.accent.copy(alpha = 0.88f) else c.chipBg,
                        animationSpec = IosSpring.smooth(),
                        label = "chipBg",
                    )
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(11.dp))
                            .background(bg)
                            .border(
                                0.8.dp,
                                if (active) c.accent.copy(alpha = 0.9f) else c.glassStrokeTop.copy(alpha = 0.35f),
                                RoundedCornerShape(11.dp),
                            )
                            .bouncyClickable(pressedScale = 0.94f) { onSelect(idx) }
                            .padding(vertical = 8.dp, horizontal = 4.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = label,
                            color = if (active) Color.White else c.muted,
                            fontSize = 11.sp,
                            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                            maxLines = 1,
                        )
                    }
                }
                repeat(columns - row.size) {
                    Spacer(Modifier.weight(1f))
                }
            }
        }
    }
}

/** iOS segmented control (used for worldbook entry position etc.). */
@Composable
fun IosSegmented(
    options: List<String>,
    selectedIndex: Int,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val c = LocalRtColors.current
    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(c.glassTrack.copy(alpha = 0.55f))
            .border(0.8.dp, c.glassStrokeTop.copy(alpha = 0.35f), RoundedCornerShape(12.dp))
            .padding(3.dp),
        horizontalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        options.forEachIndexed { idx, label ->
            val active = idx == selectedIndex
            val bg by androidx.compose.animation.animateColorAsState(
                targetValue = if (active) c.accent.copy(alpha = 0.85f) else Color.Transparent,
                animationSpec = IosSpring.smooth(),
                label = "segBg",
            )
            Box(
                modifier = Modifier
                    .weight(1f)
                    .clip(RoundedCornerShape(9.dp))
                    .background(bg)
                    .bouncyClickable(pressedScale = 0.95f) { onSelect(idx) }
                    .padding(vertical = 8.dp, horizontal = 4.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = label,
                    color = if (active) Color.White else c.muted,
                    fontSize = 11.sp,
                    fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                    maxLines = 1,
                )
            }
        }
    }
}

/**
 * iOS-style frosted modal bottom sheet.
 *
 * - Frosted glass sheet with a centered drag handle, spring entrance, drag-down dismissal.
 * - While open, the dimmed backdrop fades in; the root screen can additionally scale via
 *   [scrimScale] (see RootScreen).
 */
@Composable
fun GlassBottomSheet(
    visible: Boolean,
    onDismiss: () -> Unit,
    title: String,
    modifier: Modifier = Modifier,
    maxHeightFraction: Float = 0.86f,
    footer: (@Composable (dismiss: () -> Unit) -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    ModalEffect(visible)
    if (!visible) return
    val c = LocalRtColors.current
    val dark = LocalRtDark.current
    val scope = rememberCoroutineScope()
    val offsetY = remember { androidx.compose.animation.core.Animatable(1f) }
    val scrimAlpha = remember { androidx.compose.animation.core.Animatable(0f) }
    var dragPx by remember { mutableFloatStateOf(0f) }

    LaunchedEffect(Unit) {
        launch { offsetY.animateTo(0f, IosSpring.bouncy()) }
        launch { scrimAlpha.animateTo(1f, IosSpring.smooth()) }
    }

    fun animateDismiss() {
        scope.launch {
            coroutineScope {
                launch { offsetY.animateTo(1.05f, IosSpring.snappy()) }
                launch { scrimAlpha.animateTo(0f, IosSpring.smooth()) }
            }
            onDismiss()
        }
    }

    androidx.compose.ui.window.Dialog(
        onDismissRequest = { animateDismiss() },
        properties = androidx.compose.ui.window.DialogProperties(
            usePlatformDefaultWidth = false,
            decorFitsSystemWindows = false,
        ),
    ) {
        BoxWithConstraints(
            Modifier.fillMaxSize().padding(top = 48.dp).imePadding(),
        ) {
            val maxSheetHeight = maxHeight * maxHeightFraction
            Box(
                Modifier
                    .fillMaxSize()
                    .graphicsLayer { alpha = scrimAlpha.value * 0.66f }
                    .background(Color.Black)
                    .pointerInput(Unit) { detectTapGestures { animateDismiss() } },
            )
            Column(
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .heightIn(max = maxSheetHeight)
                    .navigationBarsPadding()
                    .graphicsLayer {
                        val h = size.height.coerceAtLeast(1f)
                        translationY = offsetY.value * h + dragPx
                    }
                    .clip(RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp))
                    .background(
                        Brush.verticalGradient(
                            listOf(
                                (if (dark) Color(0xEE181F35) else Color(0xF5FFFFFF)),
                                (if (dark) Color(0xFA0A0F1D) else Color(0xFAF7FAFF)),
                            ),
                        ),
                    )
                    .background(
                        Brush.linearGradient(
                            listOf(c.glassHighlight.copy(alpha = 0.35f), Color.Transparent),
                            start = Offset.Zero,
                            end = Offset(420f, 260f),
                        ),
                    )
                    .border(
                        0.9.dp,
                        Brush.verticalGradient(listOf(c.glassStrokeTop, Color.Transparent)),
                        RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
                    ),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                // Drag handle
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .pointerInput(Unit) {
                            detectVerticalDragGestures(
                                onDragEnd = {
                                    if (dragPx > 140f) {
                                        dragPx = 0f
                                        animateDismiss()
                                    } else {
                                        scope.launch {
                                            val start = dragPx
                                            dragPx = 0f
                                            offsetY.snapTo(start / size.height.coerceAtLeast(1))
                                            offsetY.animateTo(0f, IosSpring.bouncy())
                                        }
                                    }
                                },
                                onVerticalDrag = { change, dy ->
                                    if (dy > 0 || dragPx > 0) {
                                        dragPx = (dragPx + dy).coerceAtLeast(0f)
                                        change.consume()
                                    }
                                },
                            )
                        }
                        .padding(top = 10.dp, bottom = 6.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Box(
                        Modifier
                            .width(42.dp)
                            .height(5.dp)
                            .clip(RoundedCornerShape(999.dp))
                            .background(c.muted.copy(alpha = 0.45f)),
                    )
                }
                // Header
                Row(
                    Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = title,
                        color = c.text,
                        fontSize = 18.sp,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.weight(1f),
                    )
                    GlassIconButton(
                        icon = IosIcon.Close,
                        contentDescription = "关闭",
                        size = 32.dp,
                        iconSize = 15.dp,
                        tint = c.muted,
                        onClick = { animateDismiss() },
                    )
                }
                Column(
                    Modifier
                        .weight(1f, fill = false)
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp),
                    content = content,
                )
                if (footer != null) {
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 20.dp, vertical = 12.dp),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        footer { animateDismiss() }
                    }
                }
                Spacer(Modifier.height(6.dp))
            }
        }
    }
}

/** Primary frosted accent button. */
@Composable
fun GlassPrimaryButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    accent: Color? = null,
    leadingIcon: IosIcon? = null,
) {
    val c = LocalRtColors.current
    val base = accent ?: c.accent
    val shape = RoundedCornerShape(999.dp)
    Row(
        modifier = modifier
            .graphicsLayer { alpha = if (enabled) 1f else 0.45f }
            .clip(shape)
            .background(
                Brush.linearGradient(
                    listOf(base, c.userBubbleEnd),
                ),
            )
            .border(0.9.dp, Brush.linearGradient(listOf(Color.White.copy(alpha = 0.45f), Color.Transparent)), shape)
            .bouncyClickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 20.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (leadingIcon != null) {
            IosIconView(leadingIcon, null, tint = Color.White, size = 17.dp)
            Spacer(Modifier.width(7.dp))
        }
        Text(text, color = Color.White, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
    }
}

/** Secondary glass outline button. */
@Composable
fun GlassSecondaryButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    tint: Color = LocalRtColors.current.muted,
) {
    val c = LocalRtColors.current
    val shape = RoundedCornerShape(999.dp)
    Box(
        modifier = modifier
            .graphicsLayer { alpha = if (enabled) 1f else 0.45f }
            .clip(shape)
            .background(c.chipBg)
            .border(0.9.dp, c.glassStrokeTop.copy(alpha = 0.55f), shape)
            .bouncyClickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 18.dp, vertical = 11.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(text, color = tint, fontSize = 14.sp, fontWeight = FontWeight.Medium)
    }
}

/** Small rounded-square icon tile for settings rows. */
@Composable
fun IconTile(icon: IosIcon, tint: Color, modifier: Modifier = Modifier, size: Dp = 30.dp) {
    Box(
        modifier = modifier
            .size(size)
            .clip(RoundedCornerShape(9.dp))
            .background(
                Brush.linearGradient(
                    listOf(tint.copy(alpha = 0.95f), tint.copy(alpha = 0.62f)),
                ),
            ),
        contentAlignment = Alignment.Center,
    ) {
        IosIconView(icon, null, tint = Color.White, size = size * 0.56f, strokeWidth = 2f)
    }
}

/** iOS-style grouped section container. */
@Composable
fun GlassGroup(
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(
        modifier = modifier.fillMaxWidth().glassCard(RoundedCornerShape(20.dp)),
        content = content,
    )
}

/** Text input styled as a frosted glass field. */
@Composable
fun GlassField(
    label: String,
    value: String,
    modifier: Modifier = Modifier,
    minLines: Int = 1,
    singleLine: Boolean = minLines == 1,
    keyboardType: androidx.compose.ui.text.input.KeyboardType = androidx.compose.ui.text.input.KeyboardType.Text,
    password: Boolean = false,
    onChange: (String) -> Unit,
) {
    val c = LocalRtColors.current
    val shape = RoundedCornerShape(14.dp)
    var passwordVisible by remember(label) { androidx.compose.runtime.mutableStateOf(false) }
    Column(modifier.padding(bottom = 10.dp)) {
        Text(label, color = c.muted, fontSize = 12.sp, fontWeight = FontWeight.Medium, modifier = Modifier.padding(start = 4.dp, bottom = 5.dp))
        androidx.compose.foundation.text.BasicTextField(
            value = value,
            onValueChange = onChange,
            singleLine = singleLine,
            minLines = if (singleLine) 1 else minLines,
            textStyle = androidx.compose.ui.text.TextStyle(
                color = c.text,
                fontSize = 14.sp,
                lineHeight = 20.sp,
            ),
            cursorBrush = androidx.compose.ui.graphics.SolidColor(c.accent),
            keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(keyboardType = keyboardType),
            visualTransformation = if (password && !passwordVisible) {
                androidx.compose.ui.text.input.PasswordVisualTransformation()
            } else {
                androidx.compose.ui.text.input.VisualTransformation.None
            },
            modifier = Modifier
                .fillMaxWidth()
                .clip(shape)
                .background(if (LocalRtDark.current) Color.White.copy(alpha = 0.06f) else Color(0x0F23324D))
                .border(0.9.dp, c.glassStrokeTop.copy(alpha = 0.45f), shape)
                .padding(horizontal = 13.dp, vertical = 7.dp),
            decorationBox = { inner ->
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.weight(1f).padding(vertical = 4.dp)) {
                        if (value.isEmpty()) {
                            Text("请输入", color = c.muted.copy(alpha = 0.65f), fontSize = 14.sp)
                        }
                        inner()
                    }
                    if (password) {
                        Box(
                            Modifier
                                .size(32.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .bouncyClickable(pressedScale = 0.9f, haptic = false) { passwordVisible = !passwordVisible },
                            contentAlignment = Alignment.Center,
                        ) {
                            IosIconView(
                                icon = IosIcon.Eye,
                                contentDescription = if (passwordVisible) "隐藏 API Key" else "显示 API Key",
                                tint = if (passwordVisible) c.accent else c.muted,
                                size = 17.dp,
                            )
                        }
                    }
                }
            },
        )
    }
}

/** Full-screen empty state with a glass glyph. */
@Composable
fun GlassEmptyState(
    icon: IosIcon,
    title: String,
    subtitle: String,
    modifier: Modifier = Modifier,
    action: (@Composable () -> Unit)? = null,
) {
    val c = LocalRtColors.current
    Column(
        modifier = modifier.fillMaxWidth().padding(32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            Modifier
                .size(72.dp)
                .clip(RoundedCornerShape(24.dp))
                .background(c.chipBg)
                .border(0.9.dp, c.glassStrokeTop.copy(alpha = 0.45f), RoundedCornerShape(24.dp)),
            contentAlignment = Alignment.Center,
        ) {
            IosIconView(icon, null, tint = c.accent.copy(alpha = 0.85f), size = 32.dp, strokeWidth = 1.6f)
        }
        Spacer(Modifier.height(14.dp))
        Text(title, color = c.text, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
        Spacer(Modifier.height(5.dp))
        Text(subtitle, color = c.muted, fontSize = 12.sp, lineHeight = 17.sp)
        if (action != null) {
            Spacer(Modifier.height(16.dp))
            action()
        }
    }
}
