package io.github.spoerkfabian.knowlify

import androidx.ink.brush.Brush
import androidx.ink.brush.InputToolType
import androidx.ink.brush.StockBrushes
import androidx.ink.strokes.MutableStrokeInputBatch
import androidx.ink.strokes.Stroke
import androidx.ink.strokes.StrokeInput
import io.github.spoerkfabian.knowlify.core.PenStroke
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.roundToInt

/** Files count in 1/100 mm; the page is 210 mm or 1000 units wide. */
private const val FILE_UNITS = 21f

/** The highest pressure in a file. */
private const val FULL_PRESSURE = 1000f

/** Bytes of a point: x, y, pressure and time. */
private const val POINT_BYTES = 16

/** Widths in page units. */
const val PEN_WIDTH = 3f
const val MARKER_WIDTH = 28f

/** The brush that draws a pen or marker of this width in page units. */
fun brushOf(isMarker: Boolean, color: Int, width: Float): Brush = if (isMarker) {
    Brush.createWithColorIntArgb(StockBrushes.highlighter(), color, width, 0.1f)
} else {
    Brush.createWithColorIntArgb(StockBrushes.pressurePen(), color, width, 0.05f)
}

/** What the file keeps of a stroke: what the pen reported and how it was set. */
fun Stroke.toFile(isMarker: Boolean): PenStroke {
    val points = ByteBuffer.allocate(inputs.size * POINT_BYTES).order(ByteOrder.LITTLE_ENDIAN)
    val input = StrokeInput()
    for (index in 0 until inputs.size) {
        inputs.populate(index, input)
        points.putInt((input.x * FILE_UNITS).roundToInt())
        points.putInt((input.y * FILE_UNITS).roundToInt())
        val pressure = if (input.hasPressure) input.pressure else 0.5f
        points.putInt((pressure * FULL_PRESSURE).roundToInt())
        points.putInt(input.elapsedTimeMillis.toInt())
    }
    return PenStroke(
        id = "",
        at = 0,
        marker = isMarker,
        color = brush.colorIntArgb,
        width = (brush.size * FILE_UNITS).roundToInt().toUInt(),
        points = points.array(),
    )
}

/** The stroke of a file, ready to be drawn. Odd points, as from a damaged file, are left out. */
fun PenStroke.toWritten(): Written {
    val numbers = ByteBuffer.wrap(points).order(ByteOrder.LITTLE_ENDIAN).asIntBuffer()
    val batch = MutableStrokeInputBatch()
    var lastX = 0
    var lastY = 0
    var lastTime = -1
    while (numbers.remaining() >= POINT_BYTES / Int.SIZE_BYTES) {
        val x = numbers.get()
        val y = numbers.get()
        val pressure = numbers.get()
        val time = numbers.get()
        val same = x == lastX && y == lastY && time == lastTime
        // The drawing library accepts neither a step back in time nor the same point twice.
        if (time < 0 || time < lastTime || same) continue
        batch.add(
            type = InputToolType.STYLUS,
            x = x / FILE_UNITS,
            y = y / FILE_UNITS,
            elapsedTimeMillis = time.toLong(),
            pressure = (pressure / FULL_PRESSURE).coerceIn(0f, 1f),
        )
        lastX = x
        lastY = y
        lastTime = time
    }
    val brush = brushOf(marker, color, (width.toFloat() / FILE_UNITS).coerceIn(0.1f, 1000f))
    return Written(id, at, Stroke(brush, batch.toImmutable()), marker)
}
