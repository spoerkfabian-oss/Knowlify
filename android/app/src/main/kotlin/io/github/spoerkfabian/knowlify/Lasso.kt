package io.github.spoerkfabian.knowlify

import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import androidx.core.graphics.ColorUtils
import io.github.spoerkfabian.knowlify.core.PenStroke
import io.github.spoerkfabian.knowlify.core.moveStroke
import kotlin.math.abs
import kotlin.math.hypot

/** Space between the chosen strokes and their frame. */
private const val FRAME_SPACE = 8f

/** Points of the loop closer together than this are left out. */
private const val LOOP_STEP = 2f

/** Copies are put this far down and to the right. */
private const val COPY_SHIFT = 30f

/** The frame never gets smaller than this by scaling. */
private const val LEAST_FRAME = 24f

/** Strokes chosen with a loop, all on [page]. */
private class Selection(val page: SheetPage, val items: List<Written>) {
    val frame = RectF()

    init {
        for (item in items) item.box?.let { frame.union(RectF(it.xMin, it.yMin, it.xMax, it.yMax)) }
        frame.inset(-FRAME_SPACE, -FRAME_SPACE)
    }

    val ids = items.map { it.data.id }.toSet()
}

/**
 * Chooses strokes with a loop, moves and scales them, and changes them. Every change is one undo step.
 * Places are in page units below the first page's top left corner.
 */
class Lasso(private val sheet: Sheet, private val onSelected: (Boolean) -> Unit) {
    private enum class Grip { LOOP, MOVE, SCALE }

    private var selection: Selection? = null
        set(value) {
            field = value
            onSelected(value != null)
        }
    private var grip: Grip? = null
    private val loop = mutableListOf<Float>()
    private var startX = 0f
    private var startY = 0f

    // How far the chosen strokes were moved and scaled since the pen came down.
    private var scale = 1f
    private var moveX = 0f
    private var moveY = 0f

    fun clear() {
        reset()
        if (selection != null) selection = null
    }

    /** Forgets the chosen strokes if the pages were read anew, because they may be different now. */
    fun forgetOld() {
        val chosen = selection
        if (chosen != null && chosen.page !in sheet.pages) clear()
    }

    private fun reset() {
        grip = null
        loop.clear()
        scale = 1f
        moveX = 0f
        moveY = 0f
    }

    /** The pen comes down; [reach] is how close to the corner counts as touching it. */
    fun down(x: Float, y: Float, reach: Float) {
        reset()
        startX = x
        startY = y
        val chosen = selection
        val frame = chosen?.frame
        val onPage = y - (chosen?.page?.top ?: 0f)
        grip = when {
            frame == null -> Grip.LOOP
            hypot(x - frame.right, onPage - frame.bottom) <= reach -> Grip.SCALE
            frame.contains(x, onPage) -> Grip.MOVE
            else -> Grip.LOOP
        }
        if (grip == Grip.LOOP) {
            if (chosen != null) selection = null
            loop += listOf(x, y)
        }
    }

    fun moveTo(x: Float, y: Float) {
        val chosen = selection
        when (grip) {
            Grip.LOOP -> {
                val (lastX, lastY) = loop.takeLast(2)
                if (hypot(x - lastX, y - lastY) >= LOOP_STEP) loop += listOf(x, y)
            }
            Grip.MOVE -> if (chosen != null) {
                // The middle stays on the page, so nothing gets out of reach.
                val frame = chosen.frame
                moveX = (x - startX).coerceIn(-frame.centerX(), PAGE_WIDTH - frame.centerX())
                moveY = (y - startY).coerceIn(-frame.centerY(), maxOf(0f, chosen.page.height - frame.centerY()))
            }
            Grip.SCALE -> if (chosen != null) {
                val frame = chosen.frame
                val before = hypot(frame.width(), frame.height())
                val now = hypot(
                    maxOf(0f, frame.width() + x - startX),
                    maxOf(0f, frame.height() + y - startY),
                )
                val least = minOf(1f, LEAST_FRAME / before)
                scale = (now / before).coerceIn(least, maxOf(1f, PAGE_WIDTH / before))
            }
            null -> {}
        }
    }

    /** The pen was lifted. Returns whether the note was changed. */
    fun finish(canceled: Boolean): Boolean {
        val chosen = selection
        val isLoop = grip == Grip.LOOP
        val isMoved = scale != 1f || abs(moveX) + abs(moveY) > 0f
        val way = loop.toList()
        val (scale, moveX, moveY) = Triple(scale, moveX, moveY)
        reset()
        if (canceled) return false
        if (isLoop) {
            choose(way)
            return false
        }
        if (chosen == null || !isMoved) return false
        val units = chosen.page.fileUnits
        val x = (chosen.frame.left * (1 - scale) + moveX) * units
        val y = (chosen.frame.top * (1 - scale) + moveY) * units
        change { moveStroke(it.data, scale, x, y) }
        return true
    }

    /** Takes the strokes in the loop, on the page where most of them are. */
    private fun choose(way: List<Float>) {
        val found = sheet.pages.map { page ->
            page to sheet.strokesIn(page, way.mapIndexed { i, v -> if (i % 2 == 1) v - page.top else v })
        }
        val (page, items) = found.maxByOrNull { it.second.size } ?: return
        if (items.isNotEmpty()) selection = Selection(page, items)
    }

    private fun change(new: (Written) -> PenStroke) {
        val chosen = selection ?: return
        val changed = sheet.change(chosen.page, chosen.items.associateWith { listOf(new(it)) }, emptyList())
        selection = if (changed.isEmpty()) null else Selection(chosen.page, changed)
    }

    /** Gives the chosen strokes another colour; markers stay see-through. */
    fun recolor(color: Int) = change {
        val alpha = it.data.color ushr 24
        it.data.copy(color = ColorUtils.setAlphaComponent(color, alpha))
    }

    fun delete() {
        val chosen = selection ?: return
        selection = null
        sheet.change(chosen.page, chosen.items.associateWith { emptyList() }, emptyList())
    }

    /** Puts a copy next to the chosen strokes and chooses that. */
    fun duplicate() {
        val chosen = selection ?: return
        val units = chosen.page.fileUnits
        val shiftX = minOf(COPY_SHIFT, maxOf(0f, PAGE_WIDTH - chosen.frame.right))
        val copies = chosen.items.map { moveStroke(it.data, 1f, shiftX * units, COPY_SHIFT * units) }
        selection = Selection(chosen.page, sheet.change(chosen.page, emptyMap(), copies))
    }

    /** Where to draw [item] while it is being moved; null = where it is. */
    fun movementOf(item: Written): Matrix? {
        val chosen = selection ?: return null
        if (scale == 1f && moveX == 0f && moveY == 0f || item.data.id !in chosen.ids) return null
        return Matrix().apply {
            setScale(scale, scale, chosen.frame.left, chosen.frame.top)
            postTranslate(moveX, moveY)
        }
    }

    private val line = Paint(Paint.ANTI_ALIAS_FLAG)

    /** Draws loop and frame. [canvas] is in page units, [pixel] is a density-independent pixel in them. */
    fun draw(canvas: Canvas, color: Int, pixel: Float) {
        line.color = color
        line.strokeWidth = 1.5f * pixel
        line.style = Paint.Style.STROKE
        line.pathEffect = DashPathEffect(floatArrayOf(6 * pixel, 4 * pixel), 0f)
        if (loop.size > 2) {
            val path = Path()
            path.moveTo(loop[0], loop[1])
            for (i in 2 until loop.size step 2) path.lineTo(loop[i], loop[i + 1])
            canvas.drawPath(path, line)
        }
        val chosen = selection ?: return
        val frame = RectF(chosen.frame)
        frame.right = frame.left + frame.width() * scale
        frame.bottom = frame.top + frame.height() * scale
        frame.offset(moveX, moveY + chosen.page.top)
        canvas.drawRect(frame, line)
        line.pathEffect = null
        line.style = Paint.Style.FILL
        canvas.drawCircle(frame.right, frame.bottom, 7 * pixel, line)
    }
}
