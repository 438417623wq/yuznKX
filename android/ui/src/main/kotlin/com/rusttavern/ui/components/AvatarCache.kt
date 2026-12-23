package com.rusttavern.ui.components

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color as AndroidColor
import android.graphics.Paint
import android.util.Base64
import android.util.LruCache
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Decodes the Base64 PNG avatar stored on character cards into [ImageBitmap]s.
 *
 * Results are cached in memory so list scrolling and chat re-compositions never re-decode.
 * The blurred variant is produced by down-scaling the source portrait then upscaling with
 * bilinear filtering — a cheap, API-26-safe large-radius soft blur with zero extra deps.
 */
object AvatarCache {
    private const val MAX_AVATAR_PX = 512
    private const val BLUR_DOWNSCALE_PX = 40

    private val cache = LruCache<String, ImageBitmap>(48)
    private val blurCache = LruCache<String, ImageBitmap>(4)
    private val missing = LinkedHashSet<String>()

    private fun markMissing(avatarB64: String) {
        if (missing.size >= 64) {
            missing.iterator().let { if (it.hasNext()) { it.next(); it.remove() } }
        }
        missing.add(avatarB64)
    }

    fun peek(avatarB64: String?): ImageBitmap? {
        if (avatarB64.isNullOrBlank()) return null
        return cache.get(avatarB64)
    }

    /** Decode + cache the avatar. Safe to call from a background thread. */
    suspend fun load(avatarB64: String?): ImageBitmap? {
        if (avatarB64.isNullOrBlank()) return null
        cache.get(avatarB64)?.let { return it }
        if (missing.contains(avatarB64)) return null
        val bitmap = withContext(Dispatchers.IO) {
            decodeBitmap(avatarB64, MAX_AVATAR_PX)
        }
        if (bitmap == null) {
            markMissing(avatarB64)
            return null
        }
        val image = bitmap.asImageBitmap()
        cache.put(avatarB64, image)
        return image
    }

    /**
     * Large-radius soft-focus variant used as the chat page glass backdrop.
     * Returns null when the avatar cannot be decoded (caller falls back to aurora).
     */
    suspend fun loadBlurred(avatarB64: String?): ImageBitmap? {
        if (avatarB64.isNullOrBlank()) return null
        blurCache.get(avatarB64)?.let { return it }
        val blurred = withContext(Dispatchers.IO) {
            val source = decodeBitmap(avatarB64, MAX_AVATAR_PX) ?: return@withContext null
            softBlur(source).also { if (source.width > 0) runCatching { source.recycle() } }
        } ?: return null
        blurCache.put(avatarB64, blurred)
        return blurred
    }

    private fun decodeBitmap(avatarB64: String, maxPx: Int): Bitmap? {
        return try {
            val bytes = Base64.decode(avatarB64, Base64.DEFAULT)
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
            if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
            var sample = 1
            while (bounds.outWidth / sample > maxPx || bounds.outHeight / sample > maxPx) sample *= 2
            val opts = BitmapFactory.Options().apply {
                inSampleSize = sample
                inPreferredConfig = Bitmap.Config.ARGB_8888
            }
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)
        } catch (_: Throwable) {
            null
        }
    }

    private fun softBlur(source: Bitmap): ImageBitmap? {
        return try {
            val w = source.width
            val h = source.height
            if (w <= 0 || h <= 0) return null
            val aspect = w.toFloat() / h.toFloat()
            val smallW = if (aspect >= 1f) BLUR_DOWNSCALE_PX else (BLUR_DOWNSCALE_PX * aspect).toInt().coerceAtLeast(8)
            val smallH = if (aspect >= 1f) (BLUR_DOWNSCALE_PX / aspect).toInt().coerceAtLeast(8) else BLUR_DOWNSCALE_PX
            val small = Bitmap.createScaledBitmap(source, smallW, smallH, true)
            // Two rounds of downscale+upscale approximate a wide gaussian cheaply.
            val medium = Bitmap.createScaledBitmap(small, smallW * 3, smallH * 3, true)
            val out = Bitmap.createBitmap(medium.width, medium.height, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(out)
            val paint = Paint(Paint.FILTER_BITMAP_FLAG or Paint.DITHER_FLAG)
            canvas.drawBitmap(medium, 0f, 0f, paint)
            // Gentle darkening so foreground glass and text stay readable.
            canvas.drawColor(AndroidColor.argb(58, 4, 6, 12))
            if (medium !== small) medium.recycle()
            if (small !== source) small.recycle()
            out.asImageBitmap()
        } catch (_: Throwable) {
            null
        }
    }

    fun clear() {
        cache.evictAll()
        blurCache.evictAll()
        missing.clear()
    }
}

/** Deterministic Morandi-style gradient pair derived from a character's name. */
fun placeholderGradient(name: String): Pair<Long, Long> {
    val palette = longArrayOf(
        0xFF6D7BFF, 0xFF9B6BFF, 0xFF4FB8D9, 0xFFE06D9C,
        0xFF55B9A5, 0xFFD9825B, 0xFF7C8BA8, 0xFFB37BDB,
    )
    val hash = name.fold(7) { acc, ch -> acc * 31 + ch.code }
    val first = palette[(hash and 0x7fffffff) % palette.size]
    val second = palette[((hash ushr 8) and 0x7fffffff) % palette.size]
    return first to second
}
