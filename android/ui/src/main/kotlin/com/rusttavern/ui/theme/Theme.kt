package com.rusttavern.ui.theme

import androidx.compose.animation.Crossfade
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.AnimationSpec
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.rusttavern.ui.components.AvatarCache

// ----------------------------------------------------------------------------
// Liquid Glass color tokens
// ----------------------------------------------------------------------------

data class RtColors(
    // Legacy / structural fields (kept so older code paths keep compiling).
    val ink: Color,
    val panel: Color,
    val panelHigh: Color,
    val stroke: Color,
    val accent: Color,
    val text: Color,
    val muted: Color,
    val userBubble: Color,
    val charBubble: Color,
    val danger: Color,
    val success: Color,
    // Liquid glass extensions.
    val secondary: Color = Color(0xFFC4A0FF),
    val userBubbleEnd: Color = Color(0xFF8B5CF6),
    val onUserBubble: Color = Color.White,
    val backdropBase: Color = Color(0xFF07090F),
    val aurora1: Color = Color(0xFF3B4DFF),
    val aurora2: Color = Color(0xFF8B5CF6),
    val aurora3: Color = Color(0xFF1FD3E8),
    val aurora4: Color = Color(0xFFE0489B),
    val glassTint: Color = Color(0x99141A2B),
    val glassTintStrong: Color = Color(0xCC0C1120),
    val glassStrokeTop: Color = Color(0x4DFFFFFF),
    val glassStrokeBottom: Color = Color(0x12FFFFFF),
    val glassHighlight: Color = Color(0x24FFFFFF),
    val glassTrack: Color = Color(0x33FFFFFF),
    val scrim: Color = Color(0x66000712),
    val chipBg: Color = Color(0x1FFFFFFF),
    val successContainer: Color = Color(0x3322DDAA),
)

private val DarkScheme = darkColorScheme(
    primary = Color(0xFF8AA4FF),
    onPrimary = Color(0xFF081020),
    primaryContainer = Color(0xFF26325C),
    onPrimaryContainer = Color(0xFFF3F6FF),
    secondary = Color(0xFFC4A0FF),
    onSecondary = Color(0xFF120A24),
    background = Color(0xFF07090F),
    onBackground = Color(0xFFF3F6FF),
    surface = Color(0xFF141A2B),
    onSurface = Color(0xFFF3F6FF),
    surfaceVariant = Color(0xFF1C2438),
    onSurfaceVariant = Color(0xFF9AA6BD),
    outline = Color(0x55FFFFFF),
    error = Color(0xFFFF7A90),
    onError = Color(0xFF24060C),
)

private val LightScheme = lightColorScheme(
    primary = Color(0xFF2F6BFF),
    onPrimary = Color.White,
    primaryContainer = Color(0xFFD6E4FF),
    onPrimaryContainer = Color(0xFF0E1B30),
    secondary = Color(0xFF7C5CFF),
    onSecondary = Color.White,
    background = Color(0xFFEEF2F9),
    onBackground = Color(0xFF101726),
    surface = Color(0xFFFFFFFF),
    onSurface = Color(0xFF101726),
    surfaceVariant = Color(0xFFE4EBF7),
    onSurfaceVariant = Color(0xFF5F6E86),
    outline = Color(0x5523324D),
    error = Color(0xFFD83A55),
    onError = Color.White,
)

val DarkRtColors = RtColors(
    ink = Color(0xFF07090F),
    panel = Color(0xFF141A2B),
    panelHigh = Color(0xFF1C2438),
    stroke = Color(0x33FFFFFF),
    accent = Color(0xFF8AA4FF),
    text = Color(0xFFF3F6FF),
    muted = Color(0xFF9AA6BD),
    userBubble = Color(0xFF5E6CFF),
    charBubble = Color(0xCC151B2B),
    danger = Color(0xFFFF7A90),
    success = Color(0xFF5EEAD4),
    secondary = Color(0xFFC4A0FF),
    userBubbleEnd = Color(0xFF8B5CF6),
    onUserBubble = Color.White,
    backdropBase = Color(0xFF07090F),
    aurora1 = Color(0xFF3B4DFF),
    aurora2 = Color(0xFF8B5CF6),
    aurora3 = Color(0xFF1FD3E8),
    aurora4 = Color(0xFFE0489B),
    glassTint = Color(0x99141A2B),
    glassTintStrong = Color(0xCC0C1120),
    glassStrokeTop = Color(0x4DFFFFFF),
    glassStrokeBottom = Color(0x12FFFFFF),
    glassHighlight = Color(0x24FFFFFF),
    glassTrack = Color(0x33FFFFFF),
    scrim = Color(0x66000712),
    chipBg = Color(0x1FFFFFFF),
    successContainer = Color(0x3322DDAA),
)

val LightRtColors = RtColors(
    ink = Color(0xFFEEF2F9),
    panel = Color(0xFFFFFFFF),
    panelHigh = Color(0xFFF4F7FD),
    stroke = Color(0x2E23324D),
    accent = Color(0xFF2F6BFF),
    text = Color(0xFF101726),
    muted = Color(0xFF5F6E86),
    userBubble = Color(0xFF4A7DFF),
    charBubble = Color(0xCCFFFFFF),
    danger = Color(0xFFD83A55),
    success = Color(0xFF0E9F87),
    secondary = Color(0xFF7C5CFF),
    userBubbleEnd = Color(0xFF7B5BFF),
    onUserBubble = Color.White,
    backdropBase = Color(0xFFEEF2F9),
    aurora1 = Color(0xFF7CC7FF),
    aurora2 = Color(0xFFC4B5FD),
    aurora3 = Color(0xFF9BE7FF),
    aurora4 = Color(0xFFFFC4D6),
    glassTint = Color(0xA6FFFFFF),
    glassTintStrong = Color(0xD9FFFFFF),
    glassStrokeTop = Color(0xF2FFFFFF),
    glassStrokeBottom = Color(0x1A23324D),
    glassHighlight = Color(0x66FFFFFF),
    glassTrack = Color(0x1F23324D),
    scrim = Color(0x33101828),
    chipBg = Color(0x1423324D),
    successContainer = Color(0x1F0E9F87),
)

val LocalRtColors = staticCompositionLocalOf { DarkRtColors }
val LocalRtDark = staticCompositionLocalOf { true }

@Composable
private fun animColor(target: Color, spec: AnimationSpec<Color>, label: String): Color =
    animateColorAsState(targetValue = target, animationSpec = spec, label = label).value

/** Theme colours driven through [LocalRtColors], with a smooth cross-fade on theme switch. */
@Composable
fun rememberRtColors(dark: Boolean): RtColors {
    val spec = tween<Color>(durationMillis = 420)
    val t = if (dark) DarkRtColors else LightRtColors
    return RtColors(
        ink = animColor(t.ink, spec, "ink"),
        panel = animColor(t.panel, spec, "panel"),
        panelHigh = animColor(t.panelHigh, spec, "panelHigh"),
        stroke = animColor(t.stroke, spec, "stroke"),
        accent = animColor(t.accent, spec, "accent"),
        text = animColor(t.text, spec, "text"),
        muted = animColor(t.muted, spec, "muted"),
        userBubble = animColor(t.userBubble, spec, "userBubble"),
        charBubble = animColor(t.charBubble, spec, "charBubble"),
        danger = animColor(t.danger, spec, "danger"),
        success = animColor(t.success, spec, "success"),
        secondary = animColor(t.secondary, spec, "secondary"),
        userBubbleEnd = animColor(t.userBubbleEnd, spec, "userBubbleEnd"),
        onUserBubble = animColor(t.onUserBubble, spec, "onUserBubble"),
        backdropBase = animColor(t.backdropBase, spec, "backdropBase"),
        aurora1 = animColor(t.aurora1, spec, "aurora1"),
        aurora2 = animColor(t.aurora2, spec, "aurora2"),
        aurora3 = animColor(t.aurora3, spec, "aurora3"),
        aurora4 = animColor(t.aurora4, spec, "aurora4"),
        glassTint = animColor(t.glassTint, spec, "glassTint"),
        glassTintStrong = animColor(t.glassTintStrong, spec, "glassTintStrong"),
        glassStrokeTop = animColor(t.glassStrokeTop, spec, "glassStrokeTop"),
        glassStrokeBottom = animColor(t.glassStrokeBottom, spec, "glassStrokeBottom"),
        glassHighlight = animColor(t.glassHighlight, spec, "glassHighlight"),
        glassTrack = animColor(t.glassTrack, spec, "glassTrack"),
        scrim = animColor(t.scrim, spec, "scrim"),
        chipBg = animColor(t.chipBg, spec, "chipBg"),
        successContainer = animColor(t.successContainer, spec, "successContainer"),
    )
}

@Composable
fun RustTavernTheme(darkTheme: Boolean = true, fontSize: Float = 16f, content: @Composable () -> Unit) {
    val dark = darkTheme
    val colors = rememberRtColors(dark)
    CompositionLocalProvider(LocalRtColors provides colors, LocalRtDark provides dark) {
        MaterialTheme(
            colorScheme = if (dark) DarkScheme else LightScheme,
            typography = Typography(
                bodyLarge = TextStyle(fontSize = fontSize.sp, lineHeight = (fontSize * 1.45f).sp),
                bodyMedium = TextStyle(fontSize = (fontSize - 1).sp, lineHeight = ((fontSize - 1) * 1.45f).sp),
                titleMedium = TextStyle(fontSize = (fontSize + 1).sp, fontWeight = FontWeight.SemiBold),
                titleLarge = TextStyle(fontSize = (fontSize + 5).sp, fontWeight = FontWeight.Bold),
                labelMedium = TextStyle(fontSize = (fontSize - 3).sp, fontWeight = FontWeight.Medium),
            ),
            content = content,
        )
    }
}

// ----------------------------------------------------------------------------
// Immersive ambient backdrop
// ----------------------------------------------------------------------------

/**
 * Full-screen ambient canvas behind every page.
 *
 * - When [useAvatar] is true and [avatarB64] holds a character's Base64 PNG, the image is
 *   softly blurred + darkened to act as the chat glass backdrop.
 * - Otherwise a slowly drifting aurora mesh is drawn (theme-aware).
 */
@Composable
fun AmbientGlassBackdrop(
    useAvatar: Boolean,
    avatarB64: String?,
    modifier: Modifier = Modifier,
) {
    val colors = LocalRtColors.current
    val dark = LocalRtDark.current
    val wantAvatar = useAvatar && !avatarB64.isNullOrBlank()
    var blurred by remember(avatarB64, wantAvatar) { mutableStateOf<ImageBitmap?>(null) }

    LaunchedEffect(avatarB64, wantAvatar) {
        blurred = if (wantAvatar) AvatarCache.loadBlurred(avatarB64) else null
    }
    Box(modifier.fillMaxSize().background(colors.backdropBase)) {
        Crossfade(
            targetState = if (wantAvatar) blurred else null,
            animationSpec = tween(durationMillis = 650),
            label = "ambientBackdrop",
        ) { bg ->
            if (bg != null) {
                Box(Modifier.fillMaxSize()) {
                    Image(
                        bitmap = bg,
                        contentDescription = null,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize().graphicsLayer { alpha = if (dark) 0.82f else 0.78f },
                    )
                    // Soft scrim so text and glass surfaces stay readable over the portrait.
                    Box(
                        Modifier.fillMaxSize().background(
                            Brush.verticalGradient(
                                listOf(
                                    colors.backdropBase.copy(alpha = if (dark) 0.52f else 0.42f),
                                    colors.backdropBase.copy(alpha = if (dark) 0.30f else 0.28f),
                                    colors.backdropBase.copy(alpha = if (dark) 0.70f else 0.62f),
                                ),
                            ),
                        ),
                    )
                }
            } else {
                AuroraBackdrop(colors = colors, dark = dark)
            }
        }
    }
}

@Composable
private fun AuroraBackdrop(colors: RtColors, dark: Boolean) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val w = maxWidth
        val h = maxHeight
        val density = LocalDensity.current
        val amp = with(density) { 46.dp.toPx() }
        val transition = rememberInfiniteTransition(label = "aurora")
        val driftA by transition.animateFloat(
            initialValue = -1f,
            targetValue = 1f,
            animationSpec = infiniteRepeatable(tween(15000, easing = LinearEasing), RepeatMode.Reverse),
            label = "driftA",
        )
        val driftB by transition.animateFloat(
            initialValue = 1f,
            targetValue = -1f,
            animationSpec = infiniteRepeatable(tween(19000, easing = LinearEasing), RepeatMode.Reverse),
            label = "driftB",
        )
        val driftC by transition.animateFloat(
            initialValue = -1f,
            targetValue = 1f,
            animationSpec = infiniteRepeatable(tween(23000, easing = LinearEasing), RepeatMode.Reverse),
            label = "driftC",
        )
        val baseAlpha = if (dark) 0.72f else 0.78f

        AuroraBlob(
            color = colors.aurora1,
            modifier = Modifier
                .offset(x = -w * 0.34f, y = -h * 0.05f)
                .size(w * 1.10f)
                .graphicsLayer {
                    translationX = driftA * amp
                    translationY = driftB * amp * 0.5f
                    alpha = baseAlpha
                },
        )
        AuroraBlob(
            color = colors.aurora2,
            modifier = Modifier
                .offset(x = w * 0.26f, y = h * 0.10f)
                .size(w * 0.98f)
                .graphicsLayer {
                    translationX = driftB * amp * 0.8f
                    translationY = driftC * amp
                    alpha = baseAlpha * 0.92f
                },
        )
        AuroraBlob(
            color = colors.aurora3,
            modifier = Modifier
                .offset(x = -w * 0.30f, y = h * 0.44f)
                .size(w * 1.0f)
                .graphicsLayer {
                    translationX = driftC * amp
                    translationY = driftA * amp * 0.7f
                    alpha = baseAlpha * 0.78f
                },
        )
        AuroraBlob(
            color = colors.aurora4,
            modifier = Modifier
                .offset(x = w * 0.36f, y = h * 0.70f)
                .size(w * 0.78f)
                .graphicsLayer {
                    translationX = driftA * amp * 0.6f
                    translationY = driftC * amp * 0.6f
                    alpha = baseAlpha * 0.65f
                },
        )
        // Gentle vignette keeps the top bar and dock legible on both themes.
        Box(
            Modifier.fillMaxSize().background(
                Brush.verticalGradient(
                    listOf(
                        colors.backdropBase.copy(alpha = if (dark) 0.16f else 0.06f),
                        Color.Transparent,
                        colors.backdropBase.copy(alpha = if (dark) 0.40f else 0.28f),
                    ),
                ),
            ),
        )
    }
}

@Composable
private fun AuroraBlob(color: Color, modifier: Modifier) {
    Box(
        modifier.background(
            Brush.radialGradient(
                colors = listOf(
                    color.copy(alpha = 0.68f),
                    color.copy(alpha = 0.30f),
                    Color.Transparent,
                ),
            ),
        ),
    )
}
