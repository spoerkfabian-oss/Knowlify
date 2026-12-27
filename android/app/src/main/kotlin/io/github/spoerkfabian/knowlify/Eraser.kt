package io.github.spoerkfabian.knowlify

import androidx.ink.geometry.ImmutableAffineTransform
import androidx.ink.geometry.ImmutableParallelogram
import androidx.ink.geometry.ImmutableSegment
import androidx.ink.geometry.ImmutableVec
import androidx.ink.geometry.Intersection.intersects
import io.github.spoerkfabian.knowlify.core.EraserStep
import io.github.spoerkfabian.knowlify.core.cutStroke

/** What the eraser does to the strokes it touches. */
data class EraserKind(
    /** Takes out only what it touches, not whole strokes. */
    val isExact: Boolean = false,
    val onlyMarker: Boolean = false,
)

private val AS_IT_IS = ImmutableAffineTransform.translate(ImmutableVec(0f, 0f))

/** Erases on the pages. Nothing reaches the note before the pen is lifted. Places are in page units. */
class Eraser(private val sheet: Sheet) {
    var kind = EraserKind()

    /** Where it is while it touches the screen. */
    var place: ImmutableVec? = null
        private set

    /** Half its width. */
    var radius = 0f
        private set

    /** What is left of the strokes touched since the pen came down. */
    private val left = mutableMapOf<Written, List<Written>>()

    /** What is left of [item]; null = all of it. */
    fun leftOf(item: Written): List<Written>? = left[item]

    /** The eraser goes on to a place below the first page's top left corner. */
    fun moveTo(x: Float, y: Float, radius: Float) {
        val to = ImmutableVec(x, y)
        val from = place ?: to
        place = to
        this.radius = radius
        for (page in sheet.pages) {
            if (maxOf(from.y, y) + radius < page.top || minOf(from.y, y) - radius > page.top + page.height) continue
            val start = ImmutableVec(from.x, from.y - page.top)
            erase(page, start, ImmutableVec(x, y - page.top))
        }
    }

    private fun erase(page: SheetPage, from: ImmutableVec, to: ImmutableVec) {
        val area = ImmutableParallelogram.fromSegmentAndPadding(ImmutableSegment(from, to), radius)
        val units = page.fileUnits
        val step = EraserStep(from.x * units, from.y * units, to.x * units, to.y * units, radius * units)
        for (item in page.strokes) {
            if (kind.onlyMarker && !item.data.marker) continue
            val box = item.box ?: continue
            if (box.xMin > maxOf(from.x, to.x) + radius || box.xMax < minOf(from.x, to.x) - radius) continue
            if (box.yMin > maxOf(from.y, to.y) + radius || box.yMax < minOf(from.y, to.y) - radius) continue
            if (!kind.isExact) {
                if (item !in left && area.intersects(item.stroke.shape, AS_IT_IS)) {
                    left[item] = emptyList()
                }
                continue
            }
            val before = left[item] ?: listOf(item)
            val after = before.flatMap { piece ->
                cutStroke(piece.data, step)?.map { Written(it, units) } ?: listOf(piece)
            }
            if (after != before) left[item] = after
        }
    }

    /** The pen was lifted: the note changes now, unless the touch was [canceled]. */
    fun finish(canceled: Boolean) {
        val done = left.toMap()
        left.clear()
        place = null
        if (!canceled && done.isNotEmpty()) {
            sheet.replace(done.mapValues { (_, pieces) -> pieces.map { it.data } })
        }
    }
}
