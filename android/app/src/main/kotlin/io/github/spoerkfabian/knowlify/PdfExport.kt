package io.github.spoerkfabian.knowlify

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.pdf.PdfDocument
import androidx.core.content.FileProvider
import androidx.core.graphics.ColorUtils
import androidx.core.graphics.withSave
import androidx.core.graphics.withTranslation
import io.github.spoerkfabian.knowlify.core.PagePicture
import io.github.spoerkfabian.knowlify.core.PenNote
import java.io.File
import java.io.IOException
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.roundToInt
import kotlin.math.sqrt

/** 1/100 mm in one point of a PDF. */
private const val UNITS_PER_POINT = 2540f / 72f

/** Memory for all pictures of a PDF: Android keeps every page until the end. */
private const val PICTURE_BYTES = 256L * 1024 * 1024

/** Longest side of a picture in the PDF, in pixels; with less than the least one, print cannot be read. */
private const val MOST_SIDE = 2048
private const val LEAST_SIDE = 700

/** The part of a page's height that goes onto one sheet of the PDF, in page units. */
data class Slice(val from: Float, val to: Float)

/**
 * Cuts an endless page of which [used] is written on into sheets like A4. Between two lines of the paper,
 * which are [spacing] apart, so that writing is not cut.
 */
fun slices(used: Float, spacing: Float): List<Slice> {
    val height = if (spacing in 1f..ENDLESS_HEIGHT) floor(ENDLESS_HEIGHT / spacing) * spacing else ENDLESS_HEIGHT
    val count = ceil(used / height).toInt().coerceAtLeast(1)
    return List(count) { Slice(it * height, (it + 1) * height) }
}

/** How large each of [count] pictures may be, in pixels of its longest side; null = too many. */
fun pictureSide(count: Int): Int? {
    // Two bytes for a pixel, and at worst a square.
    val side = sqrt(PICTURE_BYTES / 2.0 / count.coerceAtLeast(1)).toInt()
    return side.coerceAtMost(MOST_SIDE).takeIf { it >= LEAST_SIDE }
}

/** Reads the pictures for a PDF. */
private class Prints(private val images: ImageReader, private val side: Int) {
    fun read(picture: PagePicture): Image {
        val image = images.read(picture, side)
            ?: throw InsertProblem("The PDF was not made, because a picture in this note cannot be read.")
        // Unchangeable, or the PDF would hold a copy of its own.
        val needsAlpha = image.bitmap.hasAlpha() && picture.pdfPage == null
        val config = if (needsAlpha) Bitmap.Config.ARGB_8888 else Bitmap.Config.RGB_565
        val print = image.bitmap.copy(config, false) ?: throw OutOfMemoryError()
        image.bitmap.recycle()
        return Image(print, image.width, image.height)
    }
}

/** Writes [note] as a PDF into [target], on white paper or that of the page's own colour. Slow; not for the main thread. */
fun writePdf(note: PenNote, cache: File, target: File) {
    val pdf = PdfDocument()
    try {
        val pages = Sheet(note).pages
        val side = pictureSide(pages.sumOf { it.pictures.size })
            ?: throw InsertProblem("This note has too many pictures or PDF pages for one PDF.")
        ImageReader(note, cache).use { reader ->
            val images = Prints(reader, side)
            for (page in pages) {
                val used = page.usedHeight
                val sheets = if (page.isEndless) slices(used, page.spacing) else listOf(Slice(0f, page.height))
                for (slice in sheets) drawSheet(pdf, page, slice, images)
            }
        }
        target.outputStream().use(pdf::writeTo)
    } finally {
        pdf.close()
    }
}

private fun drawSheet(pdf: PdfDocument, page: SheetPage, slice: Slice, images: Prints) {
    val scale = page.fileUnits / UNITS_PER_POINT
    val width = (PAGE_WIDTH * scale).roundToInt().coerceAtLeast(1)
    val height = ((slice.to - slice.from) * scale).roundToInt().coerceAtLeast(1)
    val sheet = pdf.startPage(PdfDocument.PageInfo.Builder(width, height, pdf.pages.size + 1).create())
    sheet.canvas.withSave {
        scale(scale, scale)
        withTranslation(0f, -slice.from) { drawSlice(this, page, slice, scale, images) }
    }
    pdf.finishPage(sheet)
}

private fun drawSlice(canvas: Canvas, page: SheetPage, slice: Slice, scale: Float, images: Prints) {
    val dark = isDark(page, darkPaper = false)
    canvas.clipRect(0f, slice.from, PAGE_WIDTH, slice.to)
    drawPaper(canvas, page, false, slice.from, slice.to, scale, bottom = slice.to)
    for (picture in page.pictures) {
        val covered = coveredBy(picture, page)
        if (covered.bottom < slice.from || covered.top > slice.to) continue
        drawPicture(canvas, picture, placeOf(picture, page), images.read(picture))
    }
    // Marker below ink, as on the screen.
    for (item in page.strokes.sortedByDescending { it.data.marker }) {
        val box = item.box ?: continue
        if (box.yMax >= slice.from && box.yMin <= slice.to) drawLine(canvas, item, page.fileUnits, dark)
    }
    for (text in page.texts) text.draw(canvas, dark)
}

/** Draws a stroke as lines, which stay sharp at every size. */
private fun drawLine(canvas: Canvas, item: Written, fileUnits: Float, dark: Boolean) {
    val data = item.data
    val full = data.width.toFloat() / fileUnits
    val points = data.filePoints().toList()
    val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
        color = inkOnPaper(data.color, dark)
        strokeWidth = full
    }
    val isOpaque = data.color ushr 24 == 0xFF
    if (data.marker || !isOpaque || points.size < 2) {
        // In one piece: where parts of see-through ink overlap, it would be darker.
        val path = Path()
        for (point in points) {
            if (path.isEmpty) path.moveTo(point.x / fileUnits, point.y / fileUnits)
            path.lineTo(point.x / fileUnits, point.y / fileUnits)
        }
        canvas.drawPath(path, paint)
        return
    }
    val nib = nibOf(data.nib)
    // From the middle of a broad nib to its upper right end.
    val edge = if (nib == Nib.CALLIGRAPHY) full * (1 - NIB_EDGE) / 2 * sqrt(0.5f) else 0f
    // Where pieces of a pencil line meet, round ends would make dots.
    if (nib == Nib.PENCIL) paint.strokeCap = Paint.Cap.BUTT
    val opaque = paint.color
    points.zipWithNext { from, to ->
        val (width, opacity) = lookOf(nib, (from.pressure + to.pressure) / 2 / FULL_PRESSURE)
        paint.strokeWidth = full * width
        paint.color = ColorUtils.setAlphaComponent(opaque, (0xFF * opacity).roundToInt())
        val (x, y) = from.x / fileUnits to from.y / fileUnits
        val (toX, toY) = to.x / fileUnits to to.y / fileUnits
        if (edge == 0f) {
            canvas.drawLine(x, y, toX, toY, paint)
        } else {
            val area = Path()
            area.moveTo(x - edge, y + edge)
            area.lineTo(x + edge, y - edge)
            area.lineTo(toX + edge, toY - edge)
            area.lineTo(toX - edge, toY + edge)
            area.close()
            paint.style = Paint.Style.FILL_AND_STROKE
            canvas.drawPath(area, paint)
        }
    }
}

/** Where files wait for the app they are shared with. */
fun sharedFile(cache: File, name: String): File {
    val folder = cache.resolve("shared")
    folder.deleteRecursively()
    if (!folder.mkdirs()) throw IOException("The folder $folder cannot be made.")
    return folder.resolve(name)
}

/** What a note can be handed on as. No app but Samsung's knows the type of its files. */
enum class ExportKind(val ending: String, val type: String) {
    PDF("pdf", "application/pdf"),
    SAMSUNG("sdocx", "application/octet-stream"),
}

/** A file for another app. */
class Shared(val file: File, val kind: ExportKind)

/** Lets the user choose where the file goes: another app, the printer or a folder. */
fun share(context: Context, shared: Shared) {
    val file = shared.file
    val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", file)
    val send = Intent(Intent.ACTION_SEND)
        .setType(shared.kind.type)
        .putExtra(Intent.EXTRA_STREAM, uri)
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    send.clipData = ClipData.newRawUri(file.name, uri) // so the chooser may read it as well
    try {
        context.startActivity(Intent.createChooser(send, null))
    } catch (_: ActivityNotFoundException) {
        // The chooser itself says that there is no app; some devices have none.
    }
}
