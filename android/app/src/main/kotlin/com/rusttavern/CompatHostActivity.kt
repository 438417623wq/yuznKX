package com.rusttavern

import android.annotation.SuppressLint
import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.rusttavern.core.Repository
import com.rusttavern.webview.CompatBridge
import java.io.ByteArrayInputStream

/**
 * Full WebView compatibility host for cards that depend on DOM, iframes, or background scripts.
 * Loads the locally bundled runtime page (assets/compat/index.html) which exposes
 * SillyTavern and TavernHelper-compatible APIs backed by the Rust core.
 */
class CompatHostActivity : ComponentActivity() {
    private var webView: WebView? = null
    private var bridge: CompatBridge? = null
    private var sessionId: String = ""
    private var characterId: String = ""

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)
        if (!Repository.init(applicationContext)) {
            finish()
            return
        }
        sessionId = intent.getStringExtra("sessionId") ?: ""
        characterId = intent.getStringExtra("characterId") ?: ""

        val web = WebView(this)
        webView = web
        web.setBackgroundColor(Color.parseColor("#07090F"))
        val settings = web.settings
        settings.javaScriptEnabled = true
        settings.domStorageEnabled = true
        settings.allowFileAccess = true
        settings.allowContentAccess = true
        settings.mediaPlaybackRequiresUserGesture = false
        settings.javaScriptCanOpenWindowsAutomatically = true
        settings.loadWithOverviewMode = true
        settings.useWideViewPort = true
        settings.builtInZoomControls = false
        settings.cacheMode = WebSettings.LOAD_DEFAULT
        settings.mixedContentMode = WebSettings.MIXED_CONTENT_ALWAYS_ALLOW
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.KITKAT) {
            WebView.setWebContentsDebuggingEnabled(false)
        }

        val b = CompatBridge(applicationContext, web, sessionId, characterId)
        bridge = b
        web.addJavascriptInterface(b, "__RustTavernNative")

        // Pass real Android insets into CSS variables so the glass status pill and floating
        // input capsule avoid cutouts, the gesture bar and the soft keyboard.
        val density = resources.displayMetrics.density
        var insetTopPx = 0
        var insetBottomPx = 0
        fun pushInsetsToPage() {
            val js = "document.documentElement.style.setProperty('--safe-top','${insetTopPx / density}px');" +
                "document.documentElement.style.setProperty('--safe-bottom','${insetBottomPx / density}px');"
            runCatching { web.evaluateJavascript(js, null) }
        }

        web.webViewClient = object : WebViewClient() {
            override fun onPageFinished(view: WebView?, url: String?) {
                pushInsetsToPage()
                super.onPageFinished(view, url)
            }

            override fun shouldInterceptRequest(view: WebView?, request: WebResourceRequest?): WebResourceResponse? {
                val url = request?.url?.toString() ?: return null
                if (url.startsWith("https://rusttavern.local/")) {
                    val path = url.removePrefix("https://rusttavern.local/").substringBefore('?')
                    val assetPath = if (path.isEmpty() || path == "index.html") "compat/index.html" else "compat/$path"
                    return try {
                        val stream = assets.open(assetPath)
                        val mime = when {
                            assetPath.endsWith(".js") -> "application/javascript"
                            assetPath.endsWith(".css") -> "text/css"
                            assetPath.endsWith(".json") -> "application/json"
                            assetPath.endsWith(".wasm") -> "application/wasm"
                            else -> "text/html"
                        }
                        WebResourceResponse(mime, "utf-8", stream)
                    } catch (e: Exception) {
                        WebResourceResponse("text/plain", "utf-8", 404, "Not Found", emptyMap(), ByteArrayInputStream(ByteArray(0)))
                    }
                }
                return null
            }

            override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
                val url = request?.url?.toString() ?: return false
                if (!url.startsWith("https://rusttavern.local/")) {
                    try {
                        startActivity(Intent(Intent.ACTION_VIEW, request.url))
                    } catch (_: Throwable) {
                    }
                    return true
                }
                return false
            }
        }
        web.webChromeClient = WebChromeClient()

        setContentView(web)
        ViewCompat.setOnApplyWindowInsetsListener(web) { v, insets ->
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.ime())
            insetTopPx = bars.top
            insetBottomPx = bars.bottom
            pushInsetsToPage()
            insets
        }
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                finish()
            }
        })
        web.loadUrl("https://rusttavern.local/index.html")
    }

    override fun onDestroy() {
        bridge?.release()
        webView?.let { w ->
            w.removeJavascriptInterface("__RustTavernNative")
            w.stopLoading()
            w.loadUrl("about:blank")
            w.destroy()
        }
        webView = null
        super.onDestroy()
    }
}
