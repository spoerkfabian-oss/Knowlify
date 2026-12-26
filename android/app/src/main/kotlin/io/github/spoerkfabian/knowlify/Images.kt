package io.github.spoerkfabian.knowlify

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.graphics.pdf.PdfRenderer
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.util.LruCache
import androidx.core.graphics.createBitmap
import io.github.spoerkfabian.knowlify.core.PagePicture
import io.github.spoerkfabian.knowlify.core.PenNote
import java.io.File
import java.io.IOException
import java.util.concurrent.Executors

/** Longest side of a picture in memory. */
private const val MAX_SIDE = 2048

/** Width of a drawn PDF page. */
private const val PDF_WIDTH = 1600
private const val MEMORY_BYTES = 120 * 1024 * 1024

/** A picture made ready; [width] and [height] are those of the original. */
class Image(val bitmap: Bitmap, val width: Int, val height: Int)

/** Makes the pictures of one note ready. Slow; for one background thread at a time. */
class ImageReader(private val note: PenNote, private val cache: File) : AutoCloseable {
    private var pdfName: String? = null
    private var pdf: PdfRenderer? = null

    /** Null if the picture is missing or cannot be read. */
    fun read(picture: PagePicture): Image? = try {
        val page = picture.pdfPage
        if (page == null) readPicture(picture.media) else readPage(picture.media, page.toInt())
    } catch (_: IOException) {
        null
    } catch (_: SecurityException) { // A PDF with a password.
        null
    } catch (_: OutOfMemoryError) {
        null
    }

    private fun readPicture(media: String): Image? {
        val bytes = note.media(media) ?: return null
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, size)
        val longest = maxOf(size.outWidth, size.outHeight)
        if (longest <= 0) return null
        val options = BitmapFactory.Options().apply {
            while (longest / inSampleSize.coerceAtLeast(1) > MAX_SIDE) inSampleSize = inSampleSize.coerceAtLeast(1) * 2
        }
        val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options) ?: return null
        return Image(bitmap, size.outWidth, size.outHeight)
    }

    private fun readPage(media: String, number: Int): Image? {
        val document = document(media) ?: return null
        if (number !in 0 until document.pageCount) return null
        return document.openPage(number).use { page ->
            val height = (PDF_WIDTH.toLong() * page.height / page.width.coerceAtLeast(1)).toInt()
            val bitmap = createBitmap(PDF_WIDTH, height.coerceIn(1, PDF_WIDTH * 4))
            bitmap.eraseColor(Color.WHITE)
            page.render(bitmap, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
            Image(bitmap, bitmap.width, bitmap.height)
        }
    }

    private fun document(media: String): PdfRenderer? {
        if (pdfName == media) return pdf
        close()
        pdfName = media
        val bytes = note.media(media) ?: return null
        // Android only reads PDFs from a file. It is deleted at once and lives on while it is open.
        val file = File.createTempFile("page", ".pdf", cache)
        try {
            file.writeBytes(bytes)
            pdf = PdfRenderer(ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY))
        } finally {
            file.delete()
        }
        return pdf
    }

    override fun close() {
        pdf?.close()
        pdf = null
        pdfName = null
    }
}

/** The pictures of the open note: read in the background when they are first needed. */
class Images(private val reader: ImageReader, private val onReady: () -> Unit) : AutoCloseable {
    private val worker = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())
    private val requested = mutableSetOf<Pair<String, UInt?>>()
    private val ready = object : LruCache<Pair<String, UInt?>, Image>(MEMORY_BYTES) {
        override fun sizeOf(key: Pair<String, UInt?>, value: Image) = value.bitmap.allocationByteCount
        override fun entryRemoved(evicted: Boolean, key: Pair<String, UInt?>, old: Image, new: Image?) {
            requested -= key
        }
    }

    /** Null while the picture is being read, or if that failed. */
    fun get(picture: PagePicture): Image? {
        val key = picture.media to picture.pdfPage
        ready.get(key)?.let { return it }
        if (requested.add(key) && !worker.isShutdown) {
            worker.execute {
                val image = reader.read(picture) ?: return@execute
                main.post {
                    ready.put(key, image)
                    onReady()
                }
            }
        }
        return null
    }

    override fun close() {
        worker.execute(reader::close)
        worker.shutdown()
    }
}
