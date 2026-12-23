# RustTavern ProGuard rules
# No minification currently enabled; keep JNI entry points and WebView bridge safe if enabled later.
-keep class com.rusttavern.core.NativeBridge { *; }
-keep class com.rusttavern.core.NativeBridge$GenerationCallback { *; }
-keep class com.rusttavern.webview.CompatBridge { *; }
