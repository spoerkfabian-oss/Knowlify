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
private const val MIN_SIDE = 128

/** Width of a drawn PDF page. */
private const val PDF_WIDTH = 1600
private const val MEMORY_BYTES = 120 * 1024 * 1024

/** A picture made ready; [width] and [height] are those of the original. */
class Image(val bitmap: Bitmap, val width: Int, val height: Int)

/** Makes the pictures of one note ready. Slow; for one background thread at a time. */
class ImageReader(private val note: PenNote, private val cache: File) : AutoCloseable {
    private var pdfName: String? = null
    private var pdf: PdfRenderer? = null

    /** Null if the picture is missing or cannot be read. Its longest side is [side] pixels at most. */
    fun read(picture: PagePicture, side: Int): Image? = try {
        val page = picture.pdfPage
        if (page == null) readPicture(picture.media, side) else readPage(picture.media, page.toInt(), minOf(side, PDF_WIDTH))
    } catch (_: IOException) {
        null
    } catch (_: RuntimeException) { // A PDF with a password or a damaged page; Android names no fixed errors.
        null
    } catch (_: OutOfMemoryError) {
        null
    }

    private fun readPicture(media: String, side: Int): Image? {
        val bytes = note.media(media) ?: return null
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, size)
        val longest = maxOf(size.outWidth, size.outHeight)
        if (longest <= 0) return null
        val options = BitmapFactory.Options().apply {
            while (longest / inSampleSize.coerceAtLeast(1) > side) inSampleSize = inSampleSize.coerceAtLeast(1) * 2
        }
        val bitmap = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options) ?: return null
        return Image(bitmap, size.outWidth, size.outHeight)
    }

    private fun readPage(media: String, number: Int, width: Int): Image? {
        val document = document(media) ?: return null
        if (number !in 0 until document.pageCount) return null
        return document.openPage(number).use { page ->
            val height = (width.toLong() * page.height / page.width.coerceAtLeast(1)).toInt()
            val bitmap = createBitmap(width, height.coerceIn(1, width * 4))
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
    private data class Key(val media: String, val pdfPage: UInt?, val side: Int)

    private val worker = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())
    private val requested = mutableSetOf<Key>()
    private val ready = object : LruCache<Key, Image>(MEMORY_BYTES) {
        override fun sizeOf(key: Key, value: Image) = value.bitmap.allocationByteCount
        override fun entryRemoved(evicted: Boolean, key: Key, old: Image, new: Image?) {
            requested -= key
        }
    }

    /** Null while the picture is being read, or if that failed. */
    fun get(picture: PagePicture, page: SheetPage): Image? {
        val key = Key(picture.media, picture.pdfPage, sideOf(picture, page))
        ready.get(key)?.let { return it }
        if (requested.add(key) && !worker.isShutdown) {
            worker.execute {
                val image = reader.read(picture, key.side) ?: return@execute
                main.post {
                    ready.put(key, image)
                    onReady()
                }
            }
        }
        return null
    }

    /** A small picture needs few pixels, so any number of them fits into memory. */
    private fun sideOf(picture: PagePicture, page: SheetPage): Int {
        if (picture.pdfPage != null || picture.crop != null) return MAX_SIDE
        val part = maxOf(picture.width, picture.height).toFloat() / page.fileUnits / PAGE_WIDTH
        return (MAX_SIDE * part).toInt().coerceIn(MIN_SIDE, MAX_SIDE)
    }

    override fun close() {
        worker.execute(reader::close)
        worker.shutdown()
    }
}
