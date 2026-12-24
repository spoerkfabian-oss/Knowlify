package io.github.spoerkfabian.knowlify

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.graphics.Paint
import android.os.Build
import android.view.MotionEvent
import android.view.View
import android.widget.FrameLayout
import androidx.core.graphics.withMatrix
import androidx.ink.authoring.InProgressStrokeId
import androidx.ink.authoring.InProgressStrokesFinishedListener
import androidx.ink.authoring.InProgressStrokesView
import androidx.ink.brush.Brush
import androidx.ink.geometry.AffineTransform
import androidx.ink.geometry.ImmutableParallelogram
import androidx.ink.geometry.ImmutableSegment
import androidx.ink.geometry.ImmutableVec
import androidx.ink.geometry.Intersection.intersects
import androidx.ink.rendering.android.canvas.CanvasStrokeRenderer
import androidx.ink.strokes.Stroke
import androidx.input.motionprediction.MotionEventPredictor
import java.util.concurrent.TimeUnit
import kotlin.math.hypot

/** Width of the page in page units. The page fits the screen's width at zoom 1. */
private const val PAGE_WIDTH = 1000f
private const val LINE_DISTANCE = 40f

/** Half the eraser's width on the screen, in density-independent pixels. */
private const val ERASER_RADIUS_DP = 6f
private const val MAX_ZOOM = 6f

/** Longest wait for the last strokes when the page is left. */
private const val FLUSH_MS = 500L

private val DARK_PAPER = Color.rgb(0x1B, 0x1C, 0x1F)
private val DARK_LINE = Color.rgb(0x35, 0x38, 0x3D)
private val LIGHT_LINE = Color.rgb(0xD5, 0xDE, 0xE6)

/** A finished stroke. Compared by identity. Strokes lie in the order of [at], then of [id]. */
class Written(val id: String, val at: Long, val stroke: Stroke, val isMarker: Boolean) {
    private val onDark by lazy(LazyThreadSafetyMode.NONE) {
        val brush = stroke.brush
        stroke.copy(brush.copyWithColorIntArgb(inkOnPaper(brush.colorIntArgb, darkPaper = true)))
    }

    /** The stroke in the colour that suits the paper. */
    fun shown(darkPaper: Boolean): Stroke = if (darkPaper) onDark else stroke
}

/**
 * A page to write on. The pen writes or erases, fingers move and zoom the page.
 *
 * The stroke being written is drawn by [InProgressStrokesView], which reaches the screen faster than
 * normal drawing. Finished strokes are drawn by the view below it.
 */
@SuppressLint("ViewConstructor") // Only created from code.
class PenView(
    context: Context,
    /** The strokes on the page. */
    val sheet: Sheet,
    private val onChanged: () -> Unit,
) : FrameLayout(context) {
    var tool = Tool.PEN
    var penColor = Color.BLACK

    /** Dark paper with light lines; dark ink is shown light on it. */
    var darkPaper = false
        set(value) {
            field = value
            setBackgroundColor(if (value) DARK_PAPER else Color.WHITE)
            page.invalidate()
        }

    private val page = PageView(context)
    private val wet = InProgressStrokesView(context)
    private val predictor = MotionEventPredictor.newInstance(this)
    private val palm = PalmGuard()

    /** From page units to pixels. */
    private val pageToView = Matrix()
    private var scale = 1f
    private var left = 0f
    private var top = 0f

    /** The pen's pointer while it touches the screen. */
    private var penPointer: Int? = null
    private var writing: InProgressStrokeId? = null

    /** What was picked when the strokes on their way to the page were begun. */
    private val begun = mutableMapOf<InProgressStrokeId, Begun>()

    private class Begun(val brush: Brush, val isMarker: Boolean)

    /** Touched by the eraser since the pen came down; hidden, and removed in one step at the end. */
    private val erased = mutableSetOf<Written>()
    private var lastErase: ImmutableVec? = null

    /** Middle and spread of the fingers at the last event. */
    private var fingers: Fingers? = null

    private class Fingers(val count: Int, val x: Float, val y: Float, val spread: Float)

    init {
        setBackgroundColor(Color.WHITE)
        addView(page)
        addView(wet)
        // Otherwise the fast drawing surface is only made during the first stroke, which can get lost.
        wet.eagerInit()
        wet.addFinishedStrokesListener(
            object : InProgressStrokesFinishedListener {
                override fun onStrokesFinished(strokes: Map<InProgressStrokeId, Stroke>) {
                    // Quick strokes may arrive together; each one is still undone alone.
                    for ((id, stroke) in strokes) {
                        // Drawn in the colour that suits the paper, kept in the colour picked.
                        val start = checkNotNull(begun.remove(id))
                        sheet.add(stroke.copy(start.brush), start.isMarker)
                    }
                    changed()
                    wet.removeFinishedStrokes(strokes.keys)
                }
            },
        )
    }

    fun undo() {
        sheet.undo()
        changed()
    }

    fun redo() {
        sheet.redo()
        changed()
    }

    /** Draws the page again after [sheet] was changed from outside. */
    fun refresh() = page.invalidate()

    /** Hands over strokes that are still on their way to the page. Call before the page goes away. */
    @SuppressLint("RestrictedApi") // Public, and meant for exactly this; the library's version is pinned.
    fun finishWriting() {
        if (penPointer != null) endPen(null, canceled = true)
        wet.flush(FLUSH_MS, TimeUnit.MILLISECONDS, cancelAllInProgress = true)
    }

    private fun changed() {
        page.invalidate()
        onChanged()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        if (w == 0) return
        // The rest of the stroke would land in the wrong place.
        if (penPointer != null) endPen(null, canceled = true)
        // Keeps the same part of the page in view when the tablet is turned.
        val factor = if (oldw == 0) w / PAGE_WIDTH else w.toFloat() / oldw
        scale *= factor
        left *= factor
        top *= factor
        placePage()
    }

    private fun placePage() {
        val fit = width / PAGE_WIDTH
        scale = scale.coerceIn(fit, fit * MAX_ZOOM)
        left = left.coerceIn(minOf(width - PAGE_WIDTH * scale, 0f), 0f) // minOf: rounding
        val end = sheet.items.maxOfOrNull { it.stroke.shape.computeBoundingBox()?.yMax ?: 0f } ?: 0f
        top = top.coerceIn(-(end + height / scale) * scale, 0f)
        pageToView.setScale(scale, scale)
        pageToView.postTranslate(left, top)
        page.invalidate()
    }

    override fun onInterceptTouchEvent(event: MotionEvent) = true

    override fun onHoverEvent(event: MotionEvent): Boolean {
        if (event.getToolType(0) != MotionEvent.TOOL_TYPE_FINGER) palm.penSeen(event.eventTime)
        return super.onHoverEvent(event)
    }

    /** Samsung's own numbers for the pen's button arrive here, because Compose does not know them. */
    override fun onGenericMotionEvent(event: MotionEvent): Boolean {
        val action = event.actionMasked
        return if (standardAction(action) != action) onTouchEvent(event) else super.onGenericMotionEvent(event)
    }

    @SuppressLint("ClickableViewAccessibility") // There is nothing to click on a page.
    override fun onTouchEvent(event: MotionEvent): Boolean {
        predictor.record(event)
        val action = standardAction(event.actionMasked)
        if (action == MotionEvent.ACTION_DOWN) palm.firstTouch()
        val pointers = (0 until event.pointerCount).map(event::getPointerId)
        palm.touching(pointers, event.eventTime, penDown = penPointer != null)
        when (action) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> down(event)
            MotionEvent.ACTION_MOVE -> move(event)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> up(event)
            MotionEvent.ACTION_CANCEL -> {
                fingers = null
                if (penPointer != null) endPen(event, canceled = true)
            }
        }
        if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_POINTER_UP) {
            palm.lifted(event.getPointerId(event.actionIndex))
        }
        return true
    }

    private fun down(event: MotionEvent) {
        fingers = null
        if (penPointer != null) return
        val index = event.actionIndex
        val role = roleOf(event.getToolType(index), event.buttonState, tool)
        if (role == Role.MOVE_PAGE) return
        // Every point the pen reports, at once instead of once per frame.
        requestUnbufferedDispatch(event)
        val pointer = event.getPointerId(index)
        penPointer = pointer
        palm.penSeen(event.eventTime)
        if (role == Role.ERASE) {
            erase(event, index)
        } else {
            val viewToPage = Matrix().also { pageToView.invert(it) }
            val brush = brush()
            val shown = brush.copyWithColorIntArgb(inkOnPaper(brush.colorIntArgb, darkPaper))
            val id = wet.startStroke(event, pointer, shown, viewToPage)
            begun[id] = Begun(brush, tool == Tool.MARKER)
            writing = id
        }
    }

    private fun brush(): Brush = if (tool == Tool.MARKER) {
        val color = Color.argb(0x70, Color.red(penColor), Color.green(penColor), Color.blue(penColor))
        brushOf(isMarker = true, color, MARKER_WIDTH)
    } else {
        brushOf(isMarker = false, penColor, PEN_WIDTH)
    }

    private fun move(event: MotionEvent) {
        val pointer = penPointer ?: return movePage(event)
        val index = event.findPointerIndex(pointer)
        if (index < 0) return
        palm.penSeen(event.eventTime)
        val id = writing
        if (id == null) {
            erase(event, index)
            return
        }
        val predicted = predictor.predict()
        try {
            wet.addToStroke(event, pointer, id, predicted)
        } finally {
            predicted?.recycle()
        }
    }

    private fun up(event: MotionEvent) {
        fingers = null
        if (event.getPointerId(event.actionIndex) != penPointer) return
        // Since Android 13 the system says so when a touch turns out to be a palm.
        val canceled = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            event.flags and MotionEvent.FLAG_CANCELED != 0
        endPen(event, canceled)
    }

    /** [event] is null if the stroke ends without the pen being lifted. */
    private fun endPen(event: MotionEvent?, canceled: Boolean) {
        val pointer = penPointer ?: return
        val id = writing
        penPointer = null
        writing = null
        lastErase = null
        if (event != null) palm.penSeen(event.eventTime)
        when {
            id != null && event != null && !canceled -> wet.finishStroke(event, pointer, id)
            id != null -> {
                begun -= id
                wet.cancelStroke(id, event)
            }
            else -> {
                val gone = erased.toSet()
                erased.clear()
                if (!canceled) sheet.remove(gone)
                changed()
            }
        }
    }

    private fun erase(event: MotionEvent, index: Int) {
        for (h in 0 until event.historySize) {
            eraseTo(event.getHistoricalX(index, h), event.getHistoricalY(index, h))
        }
        eraseTo(event.getX(index), event.getY(index))
    }

    private fun eraseTo(x: Float, y: Float) {
        val to = ImmutableVec((x - left) / scale, (y - top) / scale)
        val from = lastErase ?: to
        lastErase = to
        val radius = ERASER_RADIUS_DP * resources.displayMetrics.density / scale
        val area = ImmutableParallelogram.fromSegmentAndPadding(ImmutableSegment(from, to), radius)
        val hit = sheet.items.filter {
            it !in erased && area.intersects(it.stroke.shape, AffineTransform.IDENTITY)
        }
        if (erased.addAll(hit)) page.invalidate()
    }

    private fun movePage(event: MotionEvent) {
        val moving = (0 until event.pointerCount).filter { palm.mayMove(event.getPointerId(it)) }
        if (moving.isEmpty()) {
            fingers = null
            return
        }
        val count = moving.size
        val x = moving.sumOf { event.getX(it).toDouble() }.toFloat() / count
        val y = moving.sumOf { event.getY(it).toDouble() }.toFloat() / count
        val spread = moving.maxOf { hypot(event.getX(it) - x, event.getY(it) - y) }
        val now = Fingers(count, x, y, spread)
        val last = fingers
        fingers = now
        if (last == null || last.count != count) return
        val before = scale
        if (count > 1 && last.spread > 0f) {
            val fit = width / PAGE_WIDTH
            scale = (scale * spread / last.spread).coerceIn(fit, fit * MAX_ZOOM)
        }
        // The point of the page under the fingers stays under them.
        left = x - (last.x - left) * scale / before
        top = y - (last.y - top) * scale / before
        placePage()
    }

    /** Draws the paper and the finished strokes. */
    private inner class PageView(context: Context) : View(context) {
        private val renderer = CanvasStrokeRenderer.create()
        private val line = Paint()

        override fun onDraw(canvas: Canvas) {
            line.color = if (darkPaper) DARK_LINE else LIGHT_LINE
            val firstVisible = -top / scale
            val lastVisible = firstVisible + height / scale
            var y = (firstVisible / LINE_DISTANCE).toInt() * LINE_DISTANCE
            while (y <= lastVisible) {
                if (y > 0f) canvas.drawLine(0f, y * scale + top, width.toFloat(), y * scale + top, line)
                y += LINE_DISTANCE
            }
            canvas.withMatrix(pageToView) {
                // Marker below ink, so writing stays readable.
                drawStrokes(this, firstVisible, lastVisible, markers = true)
                drawStrokes(this, firstVisible, lastVisible, markers = false)
            }
        }

        private fun drawStrokes(canvas: Canvas, from: Float, to: Float, markers: Boolean) {
            for (item in sheet.items) {
                if (item.isMarker != markers || item in erased) continue
                val box = item.stroke.shape.computeBoundingBox() ?: continue
                if (box.yMax < from || box.yMin > to) continue
                renderer.draw(canvas, item.shown(darkPaper), pageToView)
            }
        }
    }
}
