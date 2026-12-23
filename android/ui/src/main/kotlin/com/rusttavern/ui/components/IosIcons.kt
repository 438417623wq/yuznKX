package com.rusttavern.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.rusttavern.ui.theme.LocalRtColors
import kotlin.math.cos
import kotlin.math.sin

/** SF Symbols-style line icons drawn natively on a 24x24 grid (zero icon-font dependency). */
enum class IosIcon {
    Menu, Chat, Person, PersonCircle, Sliders, Book, Gear, Branch, Eye, Plus, Send, Stop,
    Trash, Pencil, ChevronLeft, ChevronRight, ChevronDown, Close, Refresh, Export,
    Import, Sparkles, Check, ArrowDown, Globe, Archive, Info, Play, ArrowLeft,
    Code, Moon, Sun, Folder, Server, Key,
}

@Composable
fun IosIconView(
    icon: IosIcon,
    contentDescription: String?,
    modifier: Modifier = Modifier,
    tint: Color = LocalRtColors.current.text,
    size: Dp = 22.dp,
    strokeWidth: Float = 1.8f,
) {
    Canvas(modifier.size(size)) {
        drawIosIcon(icon, tint, strokeWidth)
    }
}

private fun DrawScope.drawIosIcon(icon: IosIcon, tint: Color, strokeWidth: Float) {
    val s = size.minDimension / 24f
    val stroke = Stroke(
        width = strokeWidth * s,
        cap = StrokeCap.Round,
        join = StrokeJoin.Round,
    )
    fun p(x: Float, y: Float) = Offset(x * s, y * s)
    fun line(x1: Float, y1: Float, x2: Float, y2: Float) {
        drawLine(tint, p(x1, y1), p(x2, y2), strokeWidth * s, StrokeCap.Round)
    }
    fun circle(cx: Float, cy: Float, r: Float, filled: Boolean = false) {
        drawCircle(tint, radius = r * s, center = p(cx, cy), style = if (filled) Fill else stroke)
    }
    fun poly(vararg pts: Pair<Float, Float>, close: Boolean = false) {
        val path = Path().apply {
            moveTo(pts.first().first * s, pts.first().second * s)
            for (i in 1 until pts.size) lineTo(pts[i].first * s, pts[i].second * s)
            if (close) close()
        }
        drawPath(path, tint, style = stroke)
    }

    when (icon) {
        IosIcon.Menu -> {
            line(5f, 7f, 19f, 7f)
            line(5f, 12f, 19f, 12f)
            line(5f, 17f, 19f, 17f)
        }
        IosIcon.Chat -> {
            val pth = Path().apply {
                moveTo(8f * s, 4.5f * s)
                lineTo(16f * s, 4.5f * s)
                cubicTo(18.6f * s, 4.5f * s, 20.5f * s, 6.4f * s, 20.5f * s, 9f * s)
                lineTo(20.5f * s, 13f * s)
                cubicTo(20.5f * s, 15.6f * s, 18.6f * s, 17.5f * s, 16f * s, 17.5f * s)
                lineTo(11.6f * s, 17.5f * s)
                lineTo(7f * s, 20.6f * s)
                lineTo(7.9f * s, 17.3f * s)
                cubicTo(5.2f * s, 16.7f * s, 3.5f * s, 14.8f * s, 3.5f * s, 12.4f * s)
                lineTo(3.5f * s, 9f * s)
                cubicTo(3.5f * s, 6.4f * s, 5.4f * s, 4.5f * s, 8f * s, 4.5f * s)
                close()
            }
            drawPath(pth, tint, style = stroke)
        }
        IosIcon.Person -> {
            circle(12f, 8.2f, 3.6f)
            val pth = Path().apply {
                moveTo(4.8f * s, 20f * s)
                cubicTo(5.2f * s, 16.3f * s, 8.2f * s, 14f * s, 12f * s, 14f * s)
                cubicTo(15.8f * s, 14f * s, 18.8f * s, 16.3f * s, 19.2f * s, 20f * s)
            }
            drawPath(pth, tint, style = stroke)
        }
        IosIcon.PersonCircle -> {
            circle(12f, 12f, 8.8f)
            circle(12f, 9.6f, 2.7f)
            val pth = Path().apply {
                moveTo(6.6f * s, 18.6f * s)
                cubicTo(7.4f * s, 15.8f * s, 9.4f * s, 14.5f * s, 12f * s, 14.5f * s)
                cubicTo(14.6f * s, 14.5f * s, 16.6f * s, 15.8f * s, 17.4f * s, 18.6f * s)
            }
            drawPath(pth, tint, style = stroke)
        }
        IosIcon.Sliders -> {
            line(4f, 6.5f, 20f, 6.5f)
            line(4f, 12f, 20f, 12f)
            line(4f, 17.5f, 20f, 17.5f)
            circle(9f, 6.5f, 2.1f)
            circle(15f, 12f, 2.1f)
            circle(7.5f, 17.5f, 2.1f)
        }
        IosIcon.Book -> {
            val pth = Path().apply {
                moveTo(12f * s, 6.6f * s)
                cubicTo(10.2f * s, 5.2f * s, 7.6f * s, 4.8f * s, 4.5f * s, 5.2f * s)
                lineTo(4.5f * s, 17.8f * s)
                cubicTo(7.6f * s, 17.4f * s, 10.2f * s, 17.8f * s, 12f * s, 19.1f * s)
                cubicTo(13.8f * s, 17.8f * s, 16.4f * s, 17.4f * s, 19.5f * s, 17.8f * s)
                lineTo(19.5f * s, 5.2f * s)
                cubicTo(16.4f * s, 4.8f * s, 13.8f * s, 5.2f * s, 12f * s, 6.6f * s)
                close()
            }
            drawPath(pth, tint, style = stroke)
            line(12f, 6.6f, 12f, 19.1f)
            line(7.6f, 9.4f, 9.6f, 9.8f)
            line(14.4f, 9.8f, 16.4f, 9.4f)
        }
        IosIcon.Gear -> {
            circle(12f, 12f, 3.1f)
            for (i in 0 until 8) {
                val a = Math.toRadians((i * 45).toDouble())
                val c = cos(a).toFloat()
                val sn = sin(a).toFloat()
                drawLine(
                    tint,
                    p(12f + c * 5.2f, 12f + sn * 5.2f),
                    p(12f + c * 7.4f, 12f + sn * 7.4f),
                    strokeWidth * 1.5f * s,
                    StrokeCap.Round,
                )
            }
        }
        IosIcon.Branch -> {
            circle(7f, 6.2f, 2.2f)
            circle(7f, 17.8f, 2.2f)
            circle(17f, 9.2f, 2.2f)
            line(7f, 8.4f, 7f, 15.6f)
            val pth = Path().apply {
                moveTo(17f * s, 11.4f * s)
                cubicTo(17f * s, 14.6f * s, 13.6f * s, 14.6f * s, 9.6f * s, 14.6f * s)
            }
            drawPath(pth, tint, style = stroke)
        }
        IosIcon.Eye -> {
            val pth = Path().apply {
                moveTo(2.8f * s, 12f * s)
                cubicTo(5.4f * s, 7.8f * s, 8.6f * s, 6f * s, 12f * s, 6f * s)
                cubicTo(15.4f * s, 6f * s, 18.6f * s, 7.8f * s, 21.2f * s, 12f * s)
                cubicTo(18.6f * s, 16.2f * s, 15.4f * s, 18f * s, 12f * s, 18f * s)
                cubicTo(8.6f * s, 18f * s, 5.4f * s, 16.2f * s, 2.8f * s, 12f * s)
                close()
            }
            drawPath(pth, tint, style = stroke)
            circle(12f, 12f, 2.6f)
        }
        IosIcon.Plus -> {
            line(12f, 5f, 12f, 19f)
            line(5f, 12f, 19f, 12f)
        }
        IosIcon.Send -> {
            line(12f, 19f, 12f, 5f)
            poly(6f to 11f, 12f to 5f, 18f to 11f)
        }
        IosIcon.Stop -> {
            drawRoundRect(
                tint,
                topLeft = p(6.5f, 6.5f),
                size = Size(11f * s, 11f * s),
                cornerRadius = CornerRadius(3f * s),
                style = Fill,
            )
        }
        IosIcon.Trash -> {
            line(5f, 7f, 19f, 7f)
            val lid = Path().apply {
                moveTo(9f * s, 7f * s)
                lineTo(9f * s, 5.4f * s)
                cubicTo(9f * s, 4.7f * s, 9.5f * s, 4.2f * s, 10.2f * s, 4.2f * s)
                lineTo(13.8f * s, 4.2f * s)
                cubicTo(14.5f * s, 4.2f * s, 15f * s, 4.7f * s, 15f * s, 5.4f * s)
                lineTo(15f * s, 7f * s)
            }
            drawPath(lid, tint, style = stroke)
            val body = Path().apply {
                moveTo(6.8f * s, 7f * s)
                lineTo(7.5f * s, 19.2f * s)
                cubicTo(7.6f * s, 20f * s, 8.2f * s, 20.5f * s, 9f * s, 20.5f * s)
                lineTo(15f * s, 20.5f * s)
                cubicTo(15.8f * s, 20.5f * s, 16.4f * s, 20f * s, 16.5f * s, 19.2f * s)
                lineTo(17.2f * s, 7f * s)
            }
            drawPath(body, tint, style = stroke)
            line(10.2f, 10.6f, 10.5f, 17f)
            line(13.8f, 10.6f, 13.5f, 17f)
        }
        IosIcon.Pencil -> {
            val pth = Path().apply {
                moveTo(4f * s, 20.2f * s)
                lineTo(4.7f * s, 16f * s)
                lineTo(16.4f * s, 4.2f * s)
                cubicTo(17.1f * s, 3.5f * s, 18.2f * s, 3.5f * s, 18.9f * s, 4.2f * s)
                lineTo(19.8f * s, 5.1f * s)
                cubicTo(20.5f * s, 5.8f * s, 20.5f * s, 6.9f * s, 19.8f * s, 7.6f * s)
                lineTo(8.1f * s, 19.4f * s)
                lineTo(4f * s, 20.2f * s)
                close()
            }
            drawPath(pth, tint, style = stroke)
            line(14.8f, 5.9f, 18.1f, 9.2f)
        }
        IosIcon.ChevronLeft -> poly(14.5f to 5.5f, 8f to 12f, 14.5f to 18.5f)
        IosIcon.ChevronRight -> poly(9.5f to 5.5f, 16f to 12f, 9.5f to 18.5f)
        IosIcon.ChevronDown -> poly(5.8f to 9.2f, 12f to 15.4f, 18.2f to 9.2f)
        IosIcon.Close -> {
            line(6.2f, 6.2f, 17.8f, 17.8f)
            line(17.8f, 6.2f, 6.2f, 17.8f)
        }
        IosIcon.Refresh -> {
            drawArc(
                color = tint,
                startAngle = 40f,
                sweepAngle = 290f,
                useCenter = false,
                topLeft = p(3.8f, 3.8f),
                size = Size(16.4f * s, 16.4f * s),
                style = stroke,
            )
            poly(19.2f to 3.4f, 19.2f to 7.8f, 14.8f to 7.8f)
        }
        IosIcon.Export -> {
            line(12f, 15f, 12f, 4.5f)
            poly(7.5f to 9f, 12f to 4.5f, 16.5f to 9f)
            val tray = Path().apply {
                moveTo(4.5f * s, 14.5f * s)
                lineTo(4.5f * s, 18f * s)
                cubicTo(4.5f * s, 19.1f * s, 5.4f * s, 20f * s, 6.5f * s, 20f * s)
                lineTo(17.5f * s, 20f * s)
                cubicTo(18.6f * s, 20f * s, 19.5f * s, 19.1f * s, 19.5f * s, 18f * s)
                lineTo(19.5f * s, 14.5f * s)
            }
            drawPath(tray, tint, style = stroke)
        }
        IosIcon.Import -> {
            line(12f, 4.5f, 12f, 15f)
            poly(7.5f to 10.5f, 12f to 15f, 16.5f to 10.5f)
            val tray = Path().apply {
                moveTo(4.5f * s, 14.5f * s)
                lineTo(4.5f * s, 18f * s)
                cubicTo(4.5f * s, 19.1f * s, 5.4f * s, 20f * s, 6.5f * s, 20f * s)
                lineTo(17.5f * s, 20f * s)
                cubicTo(18.6f * s, 20f * s, 19.5f * s, 19.1f * s, 19.5f * s, 18f * s)
                lineTo(19.5f * s, 14.5f * s)
            }
            drawPath(tray, tint, style = stroke)
        }
        IosIcon.Sparkles -> {
            val star = Path().apply {
                moveTo(11f * s, 4f * s)
                lineTo(12.9f * s, 9.6f * s)
                lineTo(18.5f * s, 11.5f * s)
                lineTo(12.9f * s, 13.4f * s)
                lineTo(11f * s, 19f * s)
                lineTo(9.1f * s, 13.4f * s)
                lineTo(3.5f * s, 11.5f * s)
                lineTo(9.1f * s, 9.6f * s)
                close()
            }
            drawPath(star, tint, style = stroke)
            line(18.6f, 3.4f, 18.6f, 7f)
            line(16.8f, 5.2f, 20.4f, 5.2f)
        }
        IosIcon.Check -> poly(5f to 12.8f, 9.8f to 17.5f, 19f to 7.5f)
        IosIcon.ArrowDown -> {
            line(12f, 5f, 12f, 19f)
            poly(6f to 13f, 12f to 19f, 18f to 13f)
        }
        IosIcon.Globe -> {
            circle(12f, 12f, 8.6f)
            drawOval(
                tint,
                topLeft = p(8.2f, 3.4f),
                size = Size(7.6f * s, 17.2f * s),
                style = stroke,
            )
            line(3.4f, 12f, 20.6f, 12f)
        }
        IosIcon.Archive -> {
            drawRoundRect(
                tint,
                topLeft = p(3.6f, 5f),
                size = Size(16.8f * s, 14.6f * s),
                cornerRadius = CornerRadius(2.6f * s),
                style = stroke,
            )
            line(3.6f, 9.6f, 20.4f, 9.6f)
            line(9.6f, 13.4f, 14.4f, 13.4f)
        }
        IosIcon.Info -> {
            circle(12f, 12f, 8.8f)
            line(12f, 11f, 12f, 16.4f)
            circle(12f, 7.8f, 1.05f, filled = true)
        }
        IosIcon.Play -> poly(8f to 5.4f, 18f to 12f, 8f to 18.6f, close = true)
        IosIcon.ArrowLeft -> {
            line(19f, 12f, 5f, 12f)
            poly(11f to 6f, 5f to 12f, 11f to 18f)
        }
        IosIcon.Code -> {
            poly(8.5f to 7f, 3.5f to 12f, 8.5f to 17f)
            poly(15.5f to 7f, 20.5f to 12f, 15.5f to 17f)
            line(13.6f, 5.2f, 10.4f, 18.8f)
        }
        IosIcon.Moon -> {
            val pth = Path().apply {
                moveTo(20f * s, 14.6f * s)
                cubicTo(18.9f * s, 15f * s, 17.7f * s, 15.2f * s, 16.4f * s, 15.2f * s)
                cubicTo(11.4f * s, 15.2f * s, 7.4f * s, 11.2f * s, 7.4f * s, 6.2f * s)
                cubicTo(7.4f * s, 5.2f * s, 7.6f * s, 4.2f * s, 7.9f * s, 3.3f * s)
                cubicTo(5f * s, 4.8f * s, 3.2f * s, 7.9f * s, 3.2f * s, 11.4f * s)
                cubicTo(3.2f * s, 16.2f * s, 7.1f * s, 20.2f * s, 12f * s, 20.2f * s)
                cubicTo(15.4f * s, 20.2f * s, 18.5f * s, 18.3f * s, 20f * s, 14.6f * s)
                close()
            }
            drawPath(pth, tint, style = stroke)
        }
        IosIcon.Sun -> {
            circle(12f, 12f, 4f)
            for (i in 0 until 8) {
                val a = Math.toRadians((i * 45).toDouble())
                val c = cos(a).toFloat()
                val sn = sin(a).toFloat()
                line(12f + c * 6.4f, 12f + sn * 6.4f, 12f + c * 8.6f, 12f + sn * 8.6f)
            }
        }
        IosIcon.Folder -> {
            val pth = Path().apply {
                moveTo(3.5f * s, 7f * s)
                cubicTo(3.5f * s, 6f * s, 4.3f * s, 5.2f * s, 5.3f * s, 5.2f * s)
                lineTo(9.4f * s, 5.2f * s)
                lineTo(11.4f * s, 7.6f * s)
                lineTo(18.7f * s, 7.6f * s)
                cubicTo(19.7f * s, 7.6f * s, 20.5f * s, 8.4f * s, 20.5f * s, 9.4f * s)
                lineTo(20.5f * s, 17.6f * s)
                cubicTo(20.5f * s, 18.6f * s, 19.7f * s, 19.4f * s, 18.7f * s, 19.4f * s)
                lineTo(5.3f * s, 19.4f * s)
                cubicTo(4.3f * s, 19.4f * s, 3.5f * s, 18.6f * s, 3.5f * s, 17.6f * s)
                close()
            }
            drawPath(pth, tint, style = stroke)
        }
        IosIcon.Server -> {
            drawRoundRect(
                tint,
                topLeft = p(3.6f, 4.6f),
                size = Size(16.8f * s, 6.2f * s),
                cornerRadius = CornerRadius(2.2f * s),
                style = stroke,
            )
            drawRoundRect(
                tint,
                topLeft = p(3.6f, 13.2f),
                size = Size(16.8f * s, 6.2f * s),
                cornerRadius = CornerRadius(2.2f * s),
                style = stroke,
            )
            circle(7.4f, 7.7f, 1f, filled = true)
            circle(7.4f, 16.3f, 1f, filled = true)
        }
        IosIcon.Key -> {
            circle(8f, 15.5f, 4f)
            line(10.8f, 12.7f, 19.5f, 4f)
            line(16.2f, 7.3f, 18.8f, 9.9f)
            line(13.6f, 9.9f, 15.9f, 12.2f)
        }
    }
}
