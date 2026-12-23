package com.rusttavern

import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.*
import com.rusttavern.core.Repository
import com.rusttavern.ui.RootScreen
import com.rusttavern.ui.theme.RustTavernTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        // Full edge-to-edge: content draws behind transparent status/nav bars.
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)
        val ok = Repository.init(applicationContext)
        if (!ok) {
            setContent {
                RustTavernTheme(darkTheme = true) {
                    com.rusttavern.ui.InitErrorScreen(com.rusttavern.core.NativeBridge.initError ?: "原生核心初始化失败")
                }
            }
            return
        }
        // Warm up native runtime with a trivial call off main thread.
        Thread { runCatching { Repository.info() } }.start()

        setContent {
            var darkTheme by remember { mutableStateOf(true) }
            var fontSize by remember { mutableStateOf(16f) }
            var avatarBackground by remember { mutableStateOf(true) }
            var loaded by remember { mutableStateOf(false) }
            LaunchedEffect(Unit) {
                runCatching {
                    val s = Repository.getSettings()
                    darkTheme = s.optString("theme", "dark") != "light"
                    fontSize = s.optDouble("font_size", 16.0).toFloat().coerceIn(12f, 24f)
                    avatarBackground = s.optJSONObject("extra")?.optBoolean("avatar_background", true) ?: true
                }
                loaded = true
            }
            // Honour the user's explicit choice (dark or light) without forcing system override.
            RustTavernTheme(darkTheme = darkTheme, fontSize = fontSize) {
                RootScreen(
                    initialDark = darkTheme,
                    initialFontSize = fontSize,
                    initialAvatarBackground = avatarBackground,
                    onThemeChanged = { dark, font ->
                        darkTheme = dark
                        fontSize = font
                    },
                    onAvatarBackgroundChanged = { avatarBackground = it },
                )
            }
        }
    }
}
