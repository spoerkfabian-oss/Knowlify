package io.github.spoerkfabian.knowlify

import android.annotation.SuppressLint
import androidx.core.graphics.ColorUtils
import androidx.ink.brush.Brush
import androidx.ink.brush.BrushFamily
import androidx.ink.brush.BrushTip
import androidx.ink.brush.ExperimentalInkCustomBrushApi
import androidx.ink.brush.InputToolType
import androidx.ink.brush.StockBrushes
import androidx.ink.strokes.MutableStrokeInputBatch
import androidx.ink.strokes.Stroke
import io.github.spoerkfabian.knowlify.core.PenStroke
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.roundToInt

/** The highest pressure in a file. */
const val FULL_PRESSURE = 1000f

/** Bytes of a point: x, y, pressure and time. */
private const val POINT_BYTES = 16

/** Tips of the pen as the file calls them. */
enum class Nib(val kind: String) { FOUNTAIN("fountain"), BALL("ball"), CALLIGRAPHY("calligraphy"), PENCIL("pencil") }

/** The nib the file calls [kind]; what is not known is a fountain pen. */
fun nibOf(kind: String): Nib = Nib.entries.find { it.kind == kind } ?: Nib.FOUNTAIN

/** Thickness of the calligraphy nib, as a part of its breadth. */
const val NIB_EDGE = 0.2f

/** How light a pencil writes without pressure. */
private const val LIGHTEST = 0.25f

// The drawing library is only there on the tablet: made when first used, tests can do without.
// It calls custom tips internal still; its version is fixed, so an update cannot break them unseen.

/** Broad, and rising to the right. */
private val CALLIGRAPHY by lazy(::broadTip)

@SuppressLint("RestrictedApi")
@OptIn(ExperimentalInkCustomBrushApi::class)
private fun broadTip() =
    BrushFamily(BrushTip(scaleX = 1f, scaleY = NIB_EDGE, cornerRounding = 1f, rotationDegrees = -45f))

/**
 * The brush that draws a pen or marker of this width in page units. A pencil line is as dark as the [pressure] from
 * 0 to 1 in all of it: older versions of Android cannot change that along the way.
 */
fun brushOf(isMarker: Boolean, nib: Nib, color: Int, width: Float, pressure: Float = 0.5f): Brush {
    val size = width.coerceIn(0.1f, PAGE_WIDTH)
    val family = when {
        isMarker -> StockBrushes.highlighter()
        nib == Nib.BALL || nib == Nib.PENCIL -> StockBrushes.marker()
        nib == Nib.CALLIGRAPHY -> CALLIGRAPHY
        else -> StockBrushes.pressurePen()
    }
    val opacity = if (isMarker) 1f else lookOf(nib, pressure).second
    val shown = ColorUtils.setAlphaComponent(color, ((color ushr 24) * opacity).roundToInt())
    return Brush.createWithColorIntArgb(family, shown, size, if (isMarker) 0.1f else 0.05f)
}

/** Width and opacity where the pen goes with this [pressure] from 0 to 1, as parts of those of the stroke. */
fun lookOf(nib: Nib, pressure: Float): Pair<Float, Float> = when (nib) {
    Nib.FOUNTAIN -> pressure.coerceIn(0.4f, 1f) to 1f
    Nib.BALL -> 1f to 1f
    Nib.CALLIGRAPHY -> NIB_EDGE to 1f
    Nib.PENCIL -> 1f to (LIGHTEST + (1 - LIGHTEST) * pressure).coerceIn(0.3f, 1f)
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

/** The points of a straight line from the first to the last of these [points], all in the form of the file. */
fun straightened(points: ByteArray): ByteArray {
    val end = points.size - POINT_BYTES
    if (end <= 0) return points
    return points.copyOfRange(0, POINT_BYTES) + points.copyOfRange(end, points.size)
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
    val pressure = filePoints().map { it.pressure }.average().takeIf { it.isFinite() } ?: 0.0
    val look = pressure.toFloat() / FULL_PRESSURE
    return Stroke(brushOf(marker, nibOf(nib), color, width.toFloat() / fileUnits, look), batch)
}
