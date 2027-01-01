package io.github.spoerkfabian.knowlify

import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import io.github.spoerkfabian.knowlify.core.Copied
import io.github.spoerkfabian.knowlify.core.Movement
import io.github.spoerkfabian.knowlify.core.PageChange
import io.github.spoerkfabian.knowlify.core.PenNote
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.hypot

/** Space between the chosen things and their frame. */
private const val FRAME_SPACE = 8f

/** Points of the loop closer together than this are left out. */
private const val LOOP_STEP = 2f

/** Duplicates are put this far down and to the right. */
private const val COPY_SHIFT = 30f

/**
 * How far to the right and down a copy lies from what was copied, so that it stays on the page. [right] and
 * [bottom] are the edges of the original, [pageHeight] is null for a page that grows.
 */
fun copyShift(right: Float, bottom: Float, pageHeight: Float?): Pair<Float, Float> {
    val isLow = pageHeight != null && bottom + COPY_SHIFT > pageHeight
    return minOf(COPY_SHIFT, maxOf(0f, PAGE_WIDTH - right)) to if (isLow) -COPY_SHIFT else COPY_SHIFT
}

/** The frame never gets smaller than this by scaling. */
private const val LEAST_FRAME = 24f

/** Sizes in density-independent pixels: how close to a corner touches it, and a loop that is only a tap. */
private const val CORNER_REACH = 20f
private const val TAP = 6f

/** Things copied, and the [frame] they had on their page in 1/100 mm. */
class Clipboard(val copied: Copied, val frame: RectF)

/** Things chosen on [page]. Known by their [ids], because changing them makes them anew. */
private class Selection(val page: SheetPage, wanted: Collection<String>) {
    val ids: Set<String>
    val frame = RectF()

    /** Text cannot be turned. */
    val canTurn: Boolean

    init {
        val all = wanted.toSet()
        val strokes = page.strokes.filter { it.data.id in all }
        val texts = page.texts.filter { it.info.id in all }
        val pictures = page.pictures.filter { it.id in all }
        ids = (strokes.map { it.data.id } + texts.map { it.info.id } + pictures.map { it.id }).toSet()
        canTurn = texts.isEmpty()
        for (stroke in strokes) stroke.box?.let { frame.union(RectF(it.xMin, it.yMin, it.xMax, it.yMax)) }
        for (text in texts) frame.union(text.frame)
        for (picture in pictures) frame.union(coveredBy(picture, page))
        frame.inset(-FRAME_SPACE, -FRAME_SPACE)
    }
}

/** This movement of page units in the units of the file. */
private fun Matrix.toFile(fileUnits: Float): Movement {
    val v = FloatArray(9).also(::getValues)
    return Movement(
        a = v[Matrix.MSCALE_X],
        b = v[Matrix.MSKEW_X],
        c = v[Matrix.MTRANS_X] * fileUnits,
        d = v[Matrix.MSKEW_Y],
        e = v[Matrix.MSCALE_Y],
        f = v[Matrix.MTRANS_Y] * fileUnits,
    )
}

/**
 * Chooses strokes, texts and pictures with a loop, moves, turns and scales them, and changes them. Every
 * change is one undo step. Places are in page units below the first page's top left corner.
 */
class Lasso(private val sheet: Sheet, private val onSelected: (Boolean) -> Unit) {
    private enum class Grip { LOOP, MOVE, SCALE, TURN }

    private var selection: Selection? = null
        set(value) {
            field = value
            onSelected(value != null)
        }
    private var grip: Grip? = null

    /** What was chosen before the loop that is being drawn. */
    private var dropped: Selection? = null
    private val loop = mutableListOf<Float>()
    private var startX = 0f
    private var startY = 0f

    /** What the pen did to the chosen things since it came down; null = nothing. */
    private var movement: Matrix? = null

    fun clear() {
        reset()
        if (selection != null) selection = null
    }

    /** Looks for the chosen things again if the pages were read anew. */
    fun findAgain() {
        val chosen = selection ?: return
        if (chosen.page in sheet.pages) return
        reset()
        choose(chosen.page.id, chosen.ids)
    }

    private fun choose(page: String, ids: Collection<String>) {
        val found = sheet.pages.find { it.id == page }?.let { Selection(it, ids) }
        selection = found?.takeIf { it.ids.isNotEmpty() }
    }

    private fun reset() {
        grip = null
        dropped = null
        loop.clear()
        movement = null
    }

    /** The pen comes down. [pixel] is a density-independent pixel in page units. */
    fun down(x: Float, y: Float, pixel: Float) {
        reset()
        startX = x
        startY = y
        val chosen = selection
        val frame = chosen?.frame
        val onPage = y - (chosen?.page?.top ?: 0f)
        val reach = CORNER_REACH * pixel
        grip = when {
            frame == null -> Grip.LOOP
            hypot(x - frame.right, onPage - frame.bottom) <= reach -> Grip.SCALE
            chosen.canTurn && hypot(x - frame.left, onPage - frame.bottom) <= reach -> Grip.TURN
            frame.contains(x, onPage) -> Grip.MOVE
            else -> Grip.LOOP
        }
        if (grip == Grip.LOOP) {
            dropped = chosen
            if (chosen != null) selection = null
            loop += listOf(x, y)
        }
    }

    fun moveTo(x: Float, y: Float) {
        if (grip == Grip.LOOP) {
            val (lastX, lastY) = loop.takeLast(2)
            if (hypot(x - lastX, y - lastY) >= LOOP_STEP) loop += listOf(x, y)
            return
        }
        val chosen = selection ?: return
        val frame = chosen.frame
        val new = Matrix()
        when (grip) {
            Grip.MOVE -> new.setTranslate(
                // The middle stays on the page, so nothing gets out of reach.
                (x - startX).coerceIn(-frame.centerX(), maxOf(-frame.centerX(), PAGE_WIDTH - frame.centerX())),
                (y - startY).coerceIn(-frame.centerY(), maxOf(-frame.centerY(), chosen.page.height - frame.centerY())),
            )
            Grip.SCALE -> {
                val before = hypot(frame.width(), frame.height())
                val now = hypot(maxOf(0f, frame.width() + x - startX), maxOf(0f, frame.height() + y - startY))
                val scale = (now / before).coerceIn(minOf(1f, LEAST_FRAME / before), maxOf(1f, PAGE_WIDTH / before))
                new.setScale(scale, scale, frame.left, frame.top)
            }
            Grip.TURN -> {
                val middle = frame.centerY() + chosen.page.top
                fun angle(x: Float, y: Float) = atan2(y - middle, x - frame.centerX())
                val turned = Math.toDegrees((angle(x, y) - angle(startX, startY)).toDouble()).toFloat()
                new.setRotate(turned, frame.centerX(), frame.centerY())
            }
            else -> return
        }
        movement = new
    }

    /** The pen was lifted. Returns whether the note was changed. */
    fun finish(canceled: Boolean, pixel: Float): Boolean {
        val way = loop.toList()
        val isLoop = grip == Grip.LOOP
        val movement = movement?.takeIf { !it.isIdentity }
        val before = dropped
        reset()
        if (canceled) {
            if (before != null) {
                selection = before
                findAgain()
            }
            return false
        }
        if (isLoop) {
            val isTap = (2 until way.size).all { abs(way[it] - way[it % 2]) < TAP * pixel }
            if (isTap) chooseAt(way[0], way[1]) else chooseIn(way)
            return false
        }
        val chosen = selection ?: return false
        if (movement == null) return false
        change { transform(it.page.id, it.ids.toList(), movement.toFile(chosen.page.fileUnits)) }
        return true
    }

    /** Takes what is in the loop, on the page where most of it is. */
    private fun chooseIn(way: List<Float>) {
        val found = sheet.pages.map { page ->
            page.id to sheet.itemsIn(page, way.mapIndexed { i, v -> if (i % 2 == 1) v - page.top else v })
        }
        val (page, ids) = found.maxByOrNull { it.second.size } ?: return
        choose(page, ids)
    }

    /** Takes the text or picture at this place. */
    private fun chooseAt(x: Float, y: Float) {
        val page = sheet.pageAt(y) ?: return
        val onPage = y - page.top
        val text = page.texts.findLast { it.frame.contains(x, onPage) }?.info?.id
        val item = text ?: page.pictures.findLast { it.pdfPage == null && placeOf(it, page).contains(x, onPage) }?.id
        choose(page.id, listOfNotNull(item))
    }

    private fun change(change: PenNote.(Selection) -> PageChange) {
        val chosen = selection ?: return
        choose(chosen.page.id, sheet.change { change(chosen) })
    }

    /** Gives the chosen things another colour; markers stay see-through. */
    fun recolor(color: Int) = change { recolor(it.page.id, it.ids.toList(), color) }

    fun delete() = change { erase(it.page.id, it.ids.toList()) }

    /** Puts a copy next to the chosen things and chooses that. */
    fun duplicate() {
        val chosen = selection ?: return
        val height = chosen.page.height.takeUnless { chosen.page.isEndless }
        val (right, down) = copyShift(chosen.frame.right, chosen.frame.bottom, height)
        val shift = Matrix().apply { setTranslate(right, down) }.toFile(chosen.page.fileUnits)
        val copied = sheet.copy(chosen.page, chosen.ids.toList())
        change { paste(it.page.id, copied, shift, System.currentTimeMillis()) }
    }

    fun copy(): Clipboard? {
        val chosen = selection ?: return null
        val frame = RectF(chosen.frame)
        Matrix().apply { setScale(chosen.page.fileUnits, chosen.page.fileUnits) }.mapRect(frame)
        return Clipboard(sheet.copy(chosen.page, chosen.ids.toList()), frame)
    }

    /** Puts copied things in the middle of the page, at the height [y], and chooses them. */
    fun paste(clipboard: Clipboard, y: Float) {
        val page = sheet.pageAt(y) ?: return
        val units = page.fileUnits
        val frame = clipboard.frame
        val shift = Matrix().apply {
            setTranslate(PAGE_WIDTH / 2 - frame.centerX() / units, y - page.top - frame.centerY() / units)
        }
        val ids = sheet.change { paste(page.id, clipboard.copied, shift.toFile(units), System.currentTimeMillis()) }
        choose(page.id, ids)
    }

    /** Where to draw the item [id] while it is being moved; null = where it is. */
    fun movementOf(id: String): Matrix? = movement?.takeIf { id in selection?.ids.orEmpty() }

    private val line = Paint(Paint.ANTI_ALIAS_FLAG)

    /** Draws loop and frame. [canvas] is in page units, [pixel] is a density-independent pixel in them. */
    fun draw(canvas: Canvas, color: Int, pixel: Float) {
        line.color = color
        line.strokeWidth = 1.5f * pixel
        line.style = Paint.Style.STROKE
        line.pathEffect = DashPathEffect(floatArrayOf(6 * pixel, 4 * pixel), 0f)
        if (loop.size > 2) canvas.drawPath(pathOf(loop, closed = false), line)
        val chosen = selection ?: return
        val frame = chosen.frame
        val corners = floatArrayOf(
            frame.left, frame.top, frame.right, frame.top, frame.right, frame.bottom, frame.left, frame.bottom,
        )
        movement?.mapPoints(corners)
        for (i in 1 until corners.size step 2) corners[i] += chosen.page.top
        canvas.drawPath(pathOf(corners.toList(), closed = true), line)
        line.pathEffect = null
        // An open ring turns, a full dot scales.
        if (chosen.canTurn) canvas.drawCircle(corners[6], corners[7], 7 * pixel, line)
        line.style = Paint.Style.FILL
        canvas.drawCircle(corners[4], corners[5], 7 * pixel, line)
    }

    private fun pathOf(points: List<Float>, closed: Boolean) = Path().apply {
        moveTo(points[0], points[1])
        for (i in 2 until points.size step 2) lineTo(points[i], points[i + 1])
        if (closed) close()
    }
}
