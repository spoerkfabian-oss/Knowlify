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
import androidx.ink.brush.StockBrushes
import androidx.ink.geometry.AffineTransform
import androidx.ink.geometry.ImmutableParallelogram
import androidx.ink.geometry.ImmutableSegment
import androidx.ink.geometry.ImmutableVec
import androidx.ink.geometry.Intersection.intersects
import androidx.ink.rendering.android.canvas.CanvasStrokeRenderer
import androidx.ink.strokes.Stroke
import androidx.input.motionprediction.MotionEventPredictor
import kotlin.math.hypot

/** Width of the page in page units. The page fits the screen's width at zoom 1. */
private const val PAGE_WIDTH = 1000f
private const val LINE_DISTANCE = 40f
private const val PEN_WIDTH = 3f
private const val MARKER_WIDTH = 28f

/** Half the eraser's width on the screen, in density-independent pixels. */
private const val ERASER_RADIUS_DP = 6f
private const val MAX_ZOOM = 6f

/** A finished stroke. Compared by identity: two equal strokes are still two. */
class Written(val stroke: Stroke, val isMarker: Boolean)

/**
 * A page to write on. The pen writes or erases, fingers move and zoom the page.
 *
 * The stroke being written is drawn by [InProgressStrokesView], which reaches the screen faster than
 * normal drawing. Finished strokes are drawn by the view below it.
 */
@SuppressLint("ViewConstructor") // Only created from code.
class PenView(context: Context, private val onChanged: () -> Unit) : FrameLayout(context) {
    /** The strokes on the page. */
    val sheet = Sheet<Written>()
    var tool = Tool.PEN
    var penColor = Color.BLACK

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
    private val markers = mutableSetOf<InProgressStrokeId>()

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
                    sheet.add(strokes.map { (id, stroke) -> Written(stroke, markers.remove(id)) })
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

    private fun changed() {
        page.invalidate()
        onChanged()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        if (w == 0) return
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
        left = left.coerceIn(width - PAGE_WIDTH * scale, 0f)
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

    @SuppressLint("ClickableViewAccessibility") // There is nothing to click on a page.
    override fun onTouchEvent(event: MotionEvent): Boolean {
        predictor.record(event)
        when (standardAction(event.actionMasked)) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> down(event)
            MotionEvent.ACTION_MOVE -> move(event)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> up(event)
            MotionEvent.ACTION_CANCEL -> {
                fingers = null
                if (penPointer != null) endPen(event, canceled = true)
            }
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
            val id = wet.startStroke(event, pointer, brush(), viewToPage)
            if (tool == Tool.MARKER) markers += id
            writing = id
        }
    }

    private fun brush(): Brush = if (tool == Tool.MARKER) {
        val color = Color.argb(0x70, Color.red(penColor), Color.green(penColor), Color.blue(penColor))
        Brush.createWithColorIntArgb(StockBrushes.highlighter(), color, MARKER_WIDTH, 0.1f)
    } else {
        Brush.createWithColorIntArgb(StockBrushes.pressurePen(), penColor, PEN_WIDTH, 0.05f)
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

    private fun endPen(event: MotionEvent, canceled: Boolean) {
        val pointer = penPointer ?: return
        val id = writing
        penPointer = null
        writing = null
        lastErase = null
        palm.penSeen(event.eventTime)
        when {
            id != null && canceled -> {
                markers -= id
                wet.cancelStroke(id, event)
            }
            id != null -> wet.finishStroke(event, pointer, id)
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
        if (!palm.fingersMayMove(event.eventTime)) {
            fingers = null
            return
        }
        val count = event.pointerCount
        val x = (0 until count).sumOf { event.getX(it).toDouble() }.toFloat() / count
        val y = (0 until count).sumOf { event.getY(it).toDouble() }.toFloat() / count
        val spread = (0 until count).maxOf { hypot(event.getX(it) - x, event.getY(it) - y) }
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
        private val line = Paint().apply { color = Color.rgb(0xD5, 0xDE, 0xE6) }

        override fun onDraw(canvas: Canvas) {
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
                renderer.draw(canvas, item.stroke, pageToView)
            }
        }
    }
}
