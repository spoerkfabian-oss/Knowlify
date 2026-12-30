package io.github.spoerkfabian.knowlify

import android.content.ContentResolver
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.graphics.pdf.PdfRenderer
import android.net.Uri
import android.os.ParcelFileDescriptor
import io.github.spoerkfabian.knowlify.core.PageSize
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import kotlin.math.roundToInt

/** Longest side of an inserted picture in pixels. */
private const val MAX_PIXELS = 3000
private const val JPEG_QUALITY = 90

/** Largest PDF in bytes; more would not fit into the tablet's memory. */
private const val MAX_PDF = 100 * 1024 * 1024

/** A point, the unit of PDF, in 1/100 mm. */
private const val POINT = 2540f / 72f

/** A picture as it is put into the note, and its size in pixels. */
class NewPicture(val data: ByteArray, val width: Int, val height: Int)

/** A PDF and the sizes of its pages. */
class NewPdf(val data: ByteArray, val pages: List<PageSize>)

/** Something could not be inserted or shared; the message is for the user. */
class InsertProblem(message: String) : Exception(message)

/**
 * Reads a picture of any kind Android knows. It is made upright and not larger than needed, so every device
 * shows it the same way. Slow; not for the main thread.
 */
fun readPicture(files: ContentResolver, uri: Uri): NewPicture {
    val picture = try {
        ImageDecoder.decodeBitmap(ImageDecoder.createSource(files, uri)) { decoder, info, _ ->
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            val longest = maxOf(info.size.width, info.size.height)
            if (longest > MAX_PIXELS) {
                val part = MAX_PIXELS.toFloat() / longest
                decoder.setTargetSize(
                    (info.size.width * part).roundToInt().coerceAtLeast(1),
                    (info.size.height * part).roundToInt().coerceAtLeast(1),
                )
            }
        }
    } catch (e: IOException) {
        throw InsertProblem("The picture cannot be read: ${e.message}")
    }
    val out = ByteArrayOutputStream()
    val isFine = if (picture.hasAlpha()) {
        picture.compress(Bitmap.CompressFormat.PNG, 100, out)
    } else {
        picture.compress(Bitmap.CompressFormat.JPEG, JPEG_QUALITY, out)
    }
    if (!isFine) throw InsertProblem("The picture cannot be put into the note.")
    return NewPicture(out.toByteArray(), picture.width, picture.height)
}

/** Reads a PDF. Slow; not for the main thread. */
fun readPdf(files: ContentResolver, uri: Uri, cache: File): NewPdf {
    // Android only opens PDFs from a file. It is deleted at once and lives on while it is open.
    val copy = File.createTempFile("insert", ".pdf", cache)
    try {
        val input = files.openInputStream(uri) ?: throw InsertProblem("The PDF cannot be opened.")
        input.use { from -> copy.outputStream().use { copy(from, it, MAX_PDF) } }
        if (copy.length() > MAX_PDF) throw InsertProblem("The PDF is larger than 100 MB.")
        val pages = PdfRenderer(ParcelFileDescriptor.open(copy, ParcelFileDescriptor.MODE_READ_ONLY)).use { pdf ->
            (0 until pdf.pageCount).map { number ->
                pdf.openPage(number).use { PageSize(sizeOf(it.width), sizeOf(it.height)) }
            }
        }
        return NewPdf(copy.readBytes(), pages)
    } catch (e: IOException) {
        throw InsertProblem("The PDF cannot be read: ${e.message}")
    } catch (_: SecurityException) {
        throw InsertProblem("The PDF is protected with a password and cannot be inserted.")
    } finally {
        copy.delete()
    }
}

private fun sizeOf(points: Int): UInt = (points * POINT).roundToInt().coerceAtLeast(1).toUInt()

/** Copies [from] to [to] and stops when it gets larger than [most] bytes. */
private fun copy(from: InputStream, to: OutputStream, most: Int) {
    val part = ByteArray(64 * 1024)
    var size = 0
    while (size <= most) {
        val count = from.read(part)
        if (count < 0) return
        to.write(part, 0, count)
        size += count
    }
}
