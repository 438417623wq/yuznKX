package com.rusttavern.ui.components

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import kotlin.math.abs

/** Shared spring physics presets — no linear easing anywhere in the UI. */
object IosSpring {
    fun <T> snappy() = spring<T>(dampingRatio = 0.82f, stiffness = 520f)
    fun <T> bouncy() = spring<T>(dampingRatio = 0.66f, stiffness = 420f)
    fun <T> smooth() = spring<T>(dampingRatio = 0.92f, stiffness = 300f)
    fun <T> gentle() = spring<T>(dampingRatio = 1f, stiffness = 180f)
}

/** Global lock that temporarily disables the tab HorizontalPager when a pushed child page is open. */
class TabSwipeLock {
    var locked by mutableStateOf(false)
        private set
    private var holders by mutableStateOf(setOf<Any>())

    fun set(key: Any, value: Boolean) {
        holders = if (value) holders + key else holders - key
        locked = holders.isNotEmpty()
    }
}

val LocalTabSwipeLock = staticCompositionLocalOf<TabSwipeLock?> { null }

/**
 * iOS-style spring press: scales to [pressedScale] on touch down, springs back on release,
 * and gives a subtle haptic tick.
 */
@Composable
fun Modifier.bouncyClickable(
    enabled: Boolean = true,
    pressedScale: Float = 0.96f,
    haptic: Boolean = true,
    onClick: () -> Unit,
): Modifier {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val haptics = LocalHapticFeedback.current
    val scale by animateFloatAsState(
        targetValue = if (pressed && enabled) pressedScale else 1f,
        animationSpec = IosSpring.bouncy(),
        label = "bouncyScale",
    )
    val currentOnClick by rememberUpdatedState(onClick)
    return this
        .graphicsLayer {
            scaleX = scale
            scaleY = scale
        }
        .clickable(
            enabled = enabled,
            interactionSource = interaction,
            indication = null,
        ) {
            if (haptic) haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
            currentOnClick()
        }
}

/**
 * iOS-style push stack for secondary pages.
 *
 * - When [visible] flips to true, [child] springs in from the right (`100% → 0%`) while [root]
 *   parallaxes left by `-28%` and dims under a soft scrim.
 * - Dragging from the left edge tracks the finger 1:1; releasing past the threshold (or with
 *   enough velocity) invokes [onBack], otherwise it springs back to rest.
 * - System back is intercepted while the child page is open.
 */
@Composable
fun IosPushStack(
    visible: Boolean,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
    onExitFinished: () -> Unit = {},
    root: @Composable () -> Unit,
    child: @Composable () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val progress = remember { Animatable(0f) }
    var childAlive by remember { mutableStateOf(visible) }
    val lock = LocalTabSwipeLock.current
    val lockKey = remember { Any() }
    val childHaze = remember { dev.chrisbanes.haze.HazeState() }
    val currentOnBack by rememberUpdatedState(onBack)
    val currentOnExitFinished by rememberUpdatedState(onExitFinished)

    // Lock tab paging while the child page is alive.
    LaunchedEffect(childAlive) { lock?.set(lockKey, childAlive) }
    DisposableEffect(Unit) {
        onDispose { lock?.set(lockKey, false) }
    }

    LaunchedEffect(visible) {
        if (visible) {
            childAlive = true
            progress.animateTo(1f, IosSpring.snappy())
        } else if (childAlive) {
            progress.animateTo(0f, IosSpring.smooth())
            childAlive = false
            currentOnExitFinished()
        }
    }

    BackHandler(enabled = visible) { currentOnBack() }

    BoxWithConstraints(modifier.fillMaxSize()) {
        val widthPx = constraints.maxWidth.toFloat().coerceAtLeast(1f)
        val edgePx = with(LocalDensity.current) { 34.dp.toPx() }

        // Root page (parallax + dim)
        Box(
            Modifier.fillMaxSize().graphicsLayer {
                translationX = -0.28f * widthPx * progress.value
            },
        ) {
            root()
        }
        if (childAlive) {
            // Dimming scrim between layers
            Box(
                Modifier.fillMaxSize().graphicsLayer {
                    alpha = 0.42f * progress.value
                }.background(Color.Black),
            )
            // Child page (slides from right, edge-swipe back)
            Box(
                Modifier
                    .fillMaxSize()
                    .graphicsLayer {
                        translationX = (1f - progress.value) * widthPx
                    }
                    .pointerInput(widthPx, edgePx) {
                        awaitEachGesture {
                            val down = awaitFirstDown(requireUnconsumed = false)
                            if (down.position.x > edgePx) return@awaitEachGesture
                            var dragging = false
                            var dragProgress = progress.value
                            var lastUptime = down.uptimeMillis
                            var velocity = 0f
                            while (true) {
                                val event = awaitPointerEvent()
                                val change = event.changes.firstOrNull { it.id == down.id } ?: break
                                if (!change.pressed) break
                                val dx = change.position.x - change.previousPosition.x
                                if (!dragging && abs(dx) > 0f) dragging = true
                                if (dragging) {
                                    val dt = (change.uptimeMillis - lastUptime).coerceAtLeast(1L)
                                    velocity = velocity * 0.6f + (dx / dt) * 0.4f
                                    // Dragging right pulls the page back toward the edge: progress 1 → 0.
                                    dragProgress = (dragProgress - dx / widthPx).coerceIn(0f, 1f)
                                    scope.launch { progress.snapTo(dragProgress) }
                                    change.consume()
                                }
                                lastUptime = change.uptimeMillis
                            }
                            if (dragging) {
                                val p = progress.value
                                if (p < 0.66f || velocity > 0.35f) {
                                    currentOnBack()
                                } else {
                                    scope.launch { progress.animateTo(1f, IosSpring.snappy()) }
                                }
                            }
                        }
                    },
            ) {
                // The child page owns a separate HazeState so its frosted header only blurs
                // the editor content beneath it, never the root page underneath the push stack.
                androidx.compose.runtime.CompositionLocalProvider(
                    LocalHazeState provides childHaze,
                ) {
                    child()
                }
            }
        }
    }
}

/**
 * Simple iOS-style horizontal paging header for sub-sections (rarely needed; kept for completeness).
 * Returns true when a left-edge back gesture should be considered active.
 */
@Suppress("unused")
internal fun edgeSwipeZonePx(density: Float): Float = 34.dp.value * density
