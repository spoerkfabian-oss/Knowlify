package io.github.spoerkfabian.knowlify

import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.text.Layout
import android.text.SpannableString
import android.text.Spanned
import android.text.StaticLayout
import android.text.TextPaint
import android.text.style.LineHeightSpan
import androidx.core.graphics.withSave
import androidx.core.graphics.withTranslation
import io.github.spoerkfabian.knowlify.core.PagePicture
import io.github.spoerkfabian.knowlify.core.PageText
import kotlin.math.roundToInt

private val DARK_PAPER = Color.rgb(0x1B, 0x1C, 0x1F)
private val DARK_LINE = Color.rgb(0x35, 0x38, 0x3D)
private val LIGHT_LINE = Color.rgb(0xD5, 0xDE, 0xE6)

/** Lines closer than this on the screen would only make a gray area. */
private const val LEAST_SPACING_PX = 3f

/** A box to tick at the beginning of a line. */
const val OPEN_BOX = '\u2610'
const val TICKED_BOX = '\u2611'

/** Typed text, broken into lines, in page units. */
class TextBlock(val info: PageText, fileUnits: Float) {
    private val x = info.x / fileUnits
    private val y = info.y / fileUnits
    private val color = info.color
    private val paint = TextPaint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG).apply {
        textSize = (info.size.toFloat() / fileUnits).coerceIn(1f, PAGE_WIDTH)
        // The page is zoomed: letters keep their place in the line at every size.
        isLinearText = true
    }
    private val layout: StaticLayout

    init {
        val text = SpannableString(info.text)
        val line = info.line?.let { (it.toFloat() / fileUnits).roundToInt() } ?: 0
        if (line > 0) text.setSpan(LineHeightSpan.Standard(line), 0, text.length, Spanned.SPAN_INCLUSIVE_INCLUSIVE)
        val width = (info.width.toFloat() / fileUnits).roundToInt().coerceIn(1, PAGE_WIDTH.toInt())
        layout = StaticLayout.Builder.obtain(text, 0, text.length, paint, width)
            .setAlignment(Layout.Alignment.ALIGN_NORMAL)
            .setIncludePad(false)
            .build()
    }

    val bottom: Float get() = y + layout.height

    /** What the letters cover. */
    val frame: RectF
        get() {
            val width = (0 until layout.lineCount).maxOfOrNull { layout.getLineRight(it) } ?: 0f
            return RectF(x, y, x + maxOf(width, paint.textSize), bottom)
        }

    /** The text with the box at this place ticked, or no longer; null if there is none. */
    fun ticked(atX: Float, atY: Float): String? {
        if (atX - x !in -paint.textSize..paint.textSize * 1.6f || atY !in y..bottom) return null
        val start = layout.getLineStart(layout.getLineForVertical((atY - y).toInt()))
        val text = info.text
        if (start > 0 && text[start - 1] != '\n') return null
        val new = when (text.getOrNull(start)) {
            OPEN_BOX -> TICKED_BOX
            TICKED_BOX -> OPEN_BOX
            else -> return null
        }
        return text.replaceRange(start, start + 1, new.toString())
    }

    fun draw(canvas: Canvas, darkPaper: Boolean) {
        paint.color = inkOnPaper(color, darkPaper)
        canvas.withTranslation(x, y) { layout.draw(this) }
    }
}

/** Lines on paper with a colour of its own. */
private const val LINE_ON_LIGHT = 0x28000000
private const val LINE_ON_DARK = 0x2DFFFFFF

/** Whether [page] is drawn dark. Paper with a colour of its own keeps it in light and dark mode. */
fun isDark(page: SheetPage, darkPaper: Boolean): Boolean = when {
    page.isPrinted -> false
    page.info.paperColor != null -> page.info.isDarkPaper
    else -> darkPaper
}

/** The colours of paper and lines: its [own], or the usual ones. */
fun paperColors(own: Int?, dark: Boolean): Pair<Int, Int> = when {
    own != null -> (own or 0xFF000000.toInt()) to if (dark) LINE_ON_DARK else LINE_ON_LIGHT
    dark -> DARK_PAPER to DARK_LINE
    else -> Color.WHITE to LIGHT_LINE
}

/** Draws the paper of [page] and its lines between [from] and [to]. All in page units. */
fun drawPaper(
    canvas: Canvas,
    page: SheetPage,
    darkPaper: Boolean,
    from: Float,
    to: Float,
    scale: Float,
    /** The end of the paper. */
    bottom: Float = page.height,
) {
    val dark = isDark(page, darkPaper)
    val paint = Paint()
    val (ground, line) = paperColors(page.info.paperColor.takeIf { !page.isPrinted }, dark)
    paint.color = ground
    canvas.drawRect(0f, 0f, PAGE_WIDTH, bottom, paint)
    val step = page.spacing
    if (step * scale < LEAST_SPACING_PX) return
    paint.color = line
    paint.strokeWidth = 1 / scale
    val end = minOf(to, bottom)
    val rows = generateSequence(maxOf(1f, (from / step).toInt().toFloat()) * step) { it + step }.takeWhile { it < end }
    val columns = generateSequence(step) { it + step }.takeWhile { it < PAGE_WIDTH }
    if (page.paper == "ruled" || page.paper == "grid") {
        for (y in rows) canvas.drawLine(0f, y, PAGE_WIDTH, y, paint)
    }
    if (page.paper == "grid") {
        for (x in columns) canvas.drawLine(x, maxOf(from, 0f), x, end, paint)
    }
    if (page.paper == "dots") {
        for (y in rows) for (x in columns) canvas.drawCircle(x, y, 1.5f / scale, paint)
    }
}

/** Where [picture] is on [page], before it is turned. */
fun placeOf(picture: PagePicture, page: SheetPage): RectF {
    val left = picture.x / page.fileUnits
    val top = picture.y / page.fileUnits
    return RectF(
        left,
        top,
        left + picture.width.toFloat() / page.fileUnits,
        top + picture.height.toFloat() / page.fileUnits,
    )
}

/** What [picture] covers on [page] once it is turned. */
fun coveredBy(picture: PagePicture, page: SheetPage): RectF {
    val place = placeOf(picture, page)
    Matrix().apply { setRotate(picture.angle / 100f, place.centerX(), place.centerY()) }.mapRect(place)
    return place
}

/** Draws [picture] at [place]; a frame stands in for it while [image] is not there. */
fun drawPicture(canvas: Canvas, picture: PagePicture, place: RectF, image: Image?) {
    canvas.withSave {
        rotate(picture.angle / 100f, place.centerX(), place.centerY())
        if (image == null) {
            val frame = Paint().apply {
                style = Paint.Style.STROKE
                color = Color.GRAY
            }
            drawRect(place, frame)
        } else {
            drawBitmap(image.bitmap, image.part(picture.crop), place, Paint(Paint.FILTER_BITMAP_FLAG))
        }
    }
}

/** The part of the bitmap that [crop] (in pixels of the original picture) means; null = all. */
private fun Image.part(crop: List<UInt>?): Rect? {
    if (crop == null || crop.size != 4) return null
    fun x(at: UInt) = (at.toLong() * bitmap.width / width).toInt().coerceIn(0, bitmap.width)
    fun y(at: UInt) = (at.toLong() * bitmap.height / height).toInt().coerceIn(0, bitmap.height)
    return Rect(x(crop[0]), y(crop[1]), x(crop[2]), y(crop[3])).takeUnless { it.isEmpty }
}
