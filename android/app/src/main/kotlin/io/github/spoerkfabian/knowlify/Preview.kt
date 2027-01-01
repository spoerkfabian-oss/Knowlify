package io.github.spoerkfabian.knowlify

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import androidx.core.graphics.createBitmap
import androidx.core.graphics.withScale
import io.github.spoerkfabian.knowlify.core.PageInfo
import io.github.spoerkfabian.knowlify.core.PenNote
import io.github.spoerkfabian.knowlify.core.PenStroke
import java.io.File

/** Size of a preview in pixels: the upper part of a page. */
private const val PREVIEW_WIDTH = 360
private const val PREVIEW_HEIGHT = 509

/** Draws the beginning of [note] small. Slow; not for the main thread. */
fun drawPreview(note: PenNote, cache: File, darkPaper: Boolean): Bitmap {
    val info = note.pages().firstOrNull() ?: return createBitmap(PREVIEW_WIDTH, PREVIEW_HEIGHT)
    return drawPage(note, info, note.strokes().filter { it.page == info.id }, cache, darkPaper)
}

/** Draws the upper part of a page of [note] small. Slow; not for the main thread. */
fun drawPage(note: PenNote, info: PageInfo, strokes: List<PenStroke>, cache: File, darkPaper: Boolean): Bitmap {
    val bitmap = createBitmap(PREVIEW_WIDTH, PREVIEW_HEIGHT)
    val page = SheetPage(info)
    val scale = PREVIEW_WIDTH / PAGE_WIDTH
    page.place(0f)
    val dark = isDark(page, darkPaper)
    Canvas(bitmap).withScale(scale, scale) {
        drawPaper(this, page, darkPaper, 0f, PREVIEW_HEIGHT / scale, scale)
        ImageReader(note, cache).use { images ->
            for (picture in page.pictures) drawPicture(this, picture, placeOf(picture, page), images.read(picture, PREVIEW_WIDTH))
        }
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeCap = Paint.Cap.ROUND
            strokeJoin = Paint.Join.ROUND
        }
        // Plain lines are enough at this size, and much quicker than real strokes.
        for (stroke in strokes.sortedByDescending { it.marker }) {
            val path = Path()
            for (point in stroke.filePoints()) {
                val x = point.x / page.fileUnits
                val y = point.y / page.fileUnits
                if (path.isEmpty) path.moveTo(x, y)
                path.lineTo(x, y)
            }
            paint.color = inkOnPaper(stroke.color, dark)
            paint.strokeWidth = maxOf(stroke.width.toFloat() / page.fileUnits, 1 / scale)
            drawPath(path, paint)
        }
        for (text in page.texts) text.draw(this, dark)
    }
    return bitmap
}
