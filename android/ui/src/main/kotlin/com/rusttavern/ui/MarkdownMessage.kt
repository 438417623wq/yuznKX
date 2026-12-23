package com.rusttavern.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.rusttavern.ui.theme.LocalRtColors

/**
 * Lightweight Markdown + roleplay renderer for native chat bubbles.
 *
 * Supports **bold**, *italic / action*, `inline code`, fenced code blocks, headings, quotes,
 * links, "dialogue" emphasis, and traditional `*动作/心理描写*` styling.
 */
@Composable
fun MarkdownMessage(
    text: String,
    textColor: Color,
    codeBackground: Color,
    modifier: Modifier = Modifier,
    fontSize: Float = 16f,
    onLinkClick: ((String) -> Unit)? = null,
) {
    val c = LocalRtColors.current
    val blocks = remember(text) { splitBlocks(text) }
    val actionColor = textColor.copy(alpha = 0.72f)
    val dialogueColor = textColor
    val quoteColor = c.accent
    val codeTextColor = textColor.copy(alpha = 0.92f)

    SelectionContainer {
        Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(7.dp)) {
            blocks.forEach { block ->
                when (block.type) {
                    BlockType.CODE -> {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(14.dp))
                                .background(
                                    Brush.verticalGradient(
                                        listOf(
                                            c.ink.copy(alpha = 0.78f),
                                            c.panelHigh.copy(alpha = 0.78f),
                                        ),
                                    ),
                                )
                                .border(0.8.dp, c.glassStrokeTop.copy(alpha = 0.35f), RoundedCornerShape(14.dp))
                                .padding(12.dp),
                        ) {
                            if (block.language.isNotEmpty()) {
                                Text(
                                    text = block.language.lowercase(),
                                    color = c.muted,
                                    fontSize = (fontSize - 5).coerceAtLeast(9f).sp,
                                    fontWeight = FontWeight.SemiBold,
                                    modifier = Modifier.padding(bottom = 6.dp),
                                )
                            }
                            Box(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState())) {
                                Text(
                                    text = block.text,
                                    color = codeTextColor,
                                    fontSize = (fontSize - 2).sp,
                                    lineHeight = (fontSize * 1.35f).sp,
                                    fontFamily = FontFamily.Monospace,
                                )
                            }
                        }
                    }

                    BlockType.HEADING -> {
                        Text(
                            text = parseInline(
                                block.text, textColor, codeBackground, fontSize + 2f, actionColor, dialogueColor, c.accent, onLinkClick,
                            ),
                            fontSize = (fontSize + 2.5f).sp,
                            fontWeight = FontWeight.Bold,
                            color = textColor,
                            lineHeight = (fontSize * 1.4f).sp,
                        )
                    }

                    BlockType.QUOTE -> {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(IntrinsicSize.Min)
                                .clip(RoundedCornerShape(12.dp))
                                .background(c.chipBg.copy(alpha = 0.35f))
                                .border(0.8.dp, c.glassStrokeTop.copy(alpha = 0.22f), RoundedCornerShape(12.dp))
                                .padding(vertical = 8.dp),
                        ) {
                            Box(
                                Modifier
                                    .width(3.5.dp)
                                    .fillMaxHeight()
                                    .clip(RoundedCornerShape(999.dp))
                                    .background(Brush.verticalGradient(listOf(quoteColor, c.secondary))),
                            )
                            Spacer(Modifier.width(10.dp))
                            Text(
                                text = parseInline(
                                    block.text, textColor.copy(alpha = 0.9f), codeBackground, fontSize,
                                    actionColor = actionColor, dialogueColor = textColor, accentColor = c.accent, onLinkClick = onLinkClick,
                                ),
                                fontSize = fontSize.sp,
                                lineHeight = (fontSize * 1.5f).sp,
                                modifier = Modifier.padding(end = 10.dp),
                            )
                        }
                    }

                    BlockType.TEXT -> {
                        Text(
                            text = parseInline(
                                block.text, textColor, codeBackground, fontSize, actionColor, dialogueColor, c.accent, onLinkClick,
                            ),
                            fontSize = fontSize.sp,
                            color = textColor,
                            lineHeight = (fontSize * 1.55f).sp,
                        )
                    }
                }
            }
        }
    }
}

private enum class BlockType { TEXT, CODE, HEADING, QUOTE }

private data class MdBlock(
    val type: BlockType,
    val text: String,
    val language: String = "",
)

private fun splitBlocks(text: String): List<MdBlock> {
    val out = ArrayList<MdBlock>()
    val lines = text.replace("\r\n", "\n").split("\n")
    var i = 0
    val paragraph = StringBuilder()
    fun flushParagraph() {
        val trimmed = paragraph.toString().trim()
        if (trimmed.isNotEmpty()) out.add(MdBlock(BlockType.TEXT, trimmed))
        paragraph.setLength(0)
    }
    while (i < lines.size) {
        val line = lines[i]
        if (line.trimStart().startsWith("```")) {
            flushParagraph()
            val language = line.trim().removePrefix("```").trim()
            val code = StringBuilder()
            i++
            while (i < lines.size && !lines[i].trimStart().startsWith("```")) {
                if (code.isNotEmpty()) code.append('\n')
                code.append(lines[i])
                i++
            }
            i++ // skip closing fence
            out.add(MdBlock(BlockType.CODE, code.toString(), language))
            continue
        }
        val trimmed = line.trimStart()
        when {
            trimmed.startsWith("### ") -> {
                flushParagraph()
                out.add(MdBlock(BlockType.HEADING, trimmed.removePrefix("### ").trim()))
            }
            trimmed.startsWith("## ") -> {
                flushParagraph()
                out.add(MdBlock(BlockType.HEADING, trimmed.removePrefix("## ").trim()))
            }
            trimmed.startsWith("# ") -> {
                flushParagraph()
                out.add(MdBlock(BlockType.HEADING, trimmed.removePrefix("# ").trim()))
            }
            trimmed.startsWith(">") -> {
                flushParagraph()
                out.add(MdBlock(BlockType.QUOTE, trimmed.removePrefix(">").trim()))
            }
            line.isBlank() -> flushParagraph()
            else -> {
                if (paragraph.isNotEmpty()) paragraph.append('\n')
                paragraph.append(line)
            }
        }
        i++
    }
    flushParagraph()
    return out
}

private fun parseInline(
    text: String,
    baseColor: Color,
    codeBackground: Color,
    fontSize: Float,
    actionColor: Color,
    dialogueColor: Color,
    accentColor: Color,
    onLinkClick: ((String) -> Unit)?,
): AnnotatedString {
    val accent = accentColor
    return buildAnnotatedString {
        var i = 0
        val n = text.length
        val plain = StringBuilder()
        fun flushPlain() {
            if (plain.isNotEmpty()) {
                append(plain.toString())
                plain.setLength(0)
            }
        }
        while (i < n) {
            val ch = text[i]
            // Inline code `...`
            if (ch == '`') {
                val close = text.indexOf('`', i + 1)
                if (close > i) {
                    flushPlain()
                    withStyle(
                        SpanStyle(
                            fontFamily = FontFamily.Monospace,
                            background = codeBackground.copy(alpha = 0.85f),
                            color = baseColor.copy(alpha = 0.94f),
                            fontSize = (fontSize - 1.5f).sp,
                        ),
                    ) {
                        append(text.substring(i + 1, close))
                    }
                    i = close + 1
                    continue
                }
            }
            // **bold**
            if (ch == '*' && i + 1 < n && text[i + 1] == '*') {
                val close = text.indexOf("**", i + 2)
                if (close > i) {
                    flushPlain()
                    withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = baseColor)) {
                        append(text.substring(i + 2, close))
                    }
                    i = close + 2
                    continue
                }
            }
            // *italic / roleplay action*
            if (ch == '*' && (i + 1 >= n || text[i + 1] != '*')) {
                val close = text.indexOf('*', i + 1)
                if (close > i && close < n) {
                    flushPlain()
                    withStyle(
                        SpanStyle(
                            fontStyle = FontStyle.Italic,
                            color = actionColor,
                            fontWeight = FontWeight.Normal,
                        ),
                    ) {
                        append(text.substring(i + 1, close))
                    }
                    i = close + 1
                    continue
                }
            }
            // _italic_ at word boundary
            if (ch == '_' && (i == 0 || !text[i - 1].isLetterOrDigit())) {
                val close = text.indexOf('_', i + 1)
                if (close > i) {
                    flushPlain()
                    withStyle(SpanStyle(fontStyle = FontStyle.Italic, color = actionColor)) {
                        append(text.substring(i + 1, close))
                    }
                    i = close + 1
                    continue
                }
            }
            // [label](url)
            if (ch == '[') {
                val mid = text.indexOf("](", i + 1)
                val end = if (mid > i) text.indexOf(')', mid + 2) else -1
                if (mid > i && end > mid) {
                    flushPlain()
                    val label = text.substring(i + 1, mid)
                    val url = text.substring(mid + 2, end)
                    if (url.startsWith("http://") || url.startsWith("https://")) {
                        pushStringAnnotation("URL", url)
                        withStyle(
                            SpanStyle(
                                color = accent,
                                fontWeight = FontWeight.Medium,
                                textDecoration = TextDecoration.Underline,
                            ),
                        ) {
                            append(label)
                        }
                        pop()
                    } else {
                        withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) {
                            append("[$label]")
                        }
                    }
                    i = end + 1
                    continue
                }
            }
            // <br> → newline
            if (ch == '<' && text.startsWith("<br>", i)) {
                flushPlain()
                append('\n')
                i += 4
                continue
            }
            // "Dialogue" emphasis (ASCII and CJK quotes)
            if (ch == '"' || ch == '“' || ch == '「' || ch == '『') {
                val closing = when (ch) {
                    '“' -> '”'
                    '「' -> '」'
                    '『' -> '』'
                    else -> '"'
                }
                val close = text.indexOf(closing, i + 1)
                if (close > i && close - i <= 400) {
                    flushPlain()
                    withStyle(
                        SpanStyle(
                            color = dialogueColor,
                            fontWeight = FontWeight.Medium,
                        ),
                    ) {
                        append(ch)
                        append(text.substring(i + 1, close))
                        append(closing)
                    }
                    i = close + 1
                    continue
                }
            }
            plain.append(ch)
            i++
        }
        flushPlain()
    }
}
