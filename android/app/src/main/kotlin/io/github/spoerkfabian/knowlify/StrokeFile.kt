package io.github.spoerkfabian.knowlify

import androidx.ink.brush.Brush
import androidx.ink.brush.InputToolType
import androidx.ink.brush.StockBrushes
import androidx.ink.strokes.MutableStrokeInputBatch
import androidx.ink.strokes.Stroke
import io.github.spoerkfabian.knowlify.core.PenStroke
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.roundToInt

/** The highest pressure in a file. */
private const val FULL_PRESSURE = 1000f

/** Bytes of a point: x, y, pressure and time. */
private const val POINT_BYTES = 16

/** The brush that draws a pen or marker of this width in page units. */
fun brushOf(isMarker: Boolean, color: Int, width: Float): Brush {
    val size = width.coerceIn(0.1f, PAGE_WIDTH)
    return if (isMarker) {
        Brush.createWithColorIntArgb(StockBrushes.highlighter(), color, size, 0.1f)
    } else {
        Brush.createWithColorIntArgb(StockBrushes.pressurePen(), color, size, 0.05f)
    }
}

/** Collects what the pen reports while a stroke is written, in the form of the file. */
class PointLog(private val fileUnits: Float) {
    private var points = ByteBuffer.allocate(64 * POINT_BYTES).order(ByteOrder.LITTLE_ENDIAN)

    /** [x] and [y] in page units, [pressure] from 0 to 1, [time] in milliseconds since the start. */
    fun add(x: Float, y: Float, pressure: Float, time: Long) {
        if (points.remaining() < POINT_BYTES) {
            val more = ByteBuffer.allocate(points.capacity() * 2).order(ByteOrder.LITTLE_ENDIAN)
            points.flip()
            points = more.put(points)
        }
        points.putInt((x * fileUnits).roundToInt())
        points.putInt((y * fileUnits).roundToInt())
        points.putInt((pressure.coerceIn(0f, 1f) * FULL_PRESSURE).roundToInt())
        points.putInt(time.toInt())
    }

    fun toByteArray(): ByteArray = points.array().copyOf(points.position())
}

/** One point of a stroke in the file's units. */
class FilePoint(val x: Int, val y: Int, val pressure: Int, val time: Int)

/** The points of a stroke in the file's units. */
fun PenStroke.filePoints(): Sequence<FilePoint> = sequence {
    val numbers = ByteBuffer.wrap(points).order(ByteOrder.LITTLE_ENDIAN).asIntBuffer()
    while (numbers.remaining() >= POINT_BYTES / Int.SIZE_BYTES) {
        yield(FilePoint(numbers.get(), numbers.get(), numbers.get(), numbers.get()))
    }
}

/** The stroke in page units, ready to be drawn. Odd points, as from a damaged file, are left out. */
fun PenStroke.toStroke(fileUnits: Float): Stroke {
    val batch = MutableStrokeInputBatch()
    var last: FilePoint? = null
    for (point in filePoints()) {
        val before = last
        // The drawing library accepts neither a step back in time nor the same point twice.
        val isOdd = point.time < 0 || before != null &&
            (point.time < before.time || point.time == before.time && point.x == before.x && point.y == before.y)
        if (isOdd) continue
        batch.add(
            type = InputToolType.STYLUS,
            x = point.x / fileUnits,
            y = point.y / fileUnits,
            elapsedTimeMillis = point.time.toLong(),
            pressure = (point.pressure / FULL_PRESSURE).coerceIn(0f, 1f),
        )
        last = point
    }
    return Stroke(brushOf(marker, color, width.toFloat() / fileUnits), batch.toImmutable())
}
