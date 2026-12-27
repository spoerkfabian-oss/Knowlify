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
import androidx.core.graphics.ColorUtils
import androidx.core.graphics.withMatrix
import androidx.ink.authoring.InProgressStrokeId
import androidx.ink.authoring.InProgressStrokesFinishedListener
import androidx.ink.authoring.InProgressStrokesView
import androidx.ink.rendering.android.canvas.CanvasStrokeRenderer
import androidx.ink.strokes.Stroke
import androidx.input.motionprediction.MotionEventPredictor
import io.github.spoerkfabian.knowlify.core.PenStroke
import kotlin.math.hypot
import kotlin.math.roundToInt

/** Widths in 1/100 mm. */
private const val PEN_WIDTH = 63u
private const val MARKER_WIDTH = 588u

/** Half the medium eraser's width on the screen, and how close to a corner counts as touching it, in density-independent pixels. */
private const val ERASER_RADIUS_DP = 6f
private const val CORNER_REACH_DP = 20f
private const val MAX_ZOOM = 6f

private val DARK_DESK = Color.rgb(0x0B, 0x0B, 0x0D)
private val LIGHT_DESK = Color.rgb(0xE6, 0xE7, 0xEA)

/** Colour of the loop, the frame and the eraser's ring: seen well on dark and on light paper. */
private val HELPER = Color.rgb(0x2F, 0x86, 0xEB)

/**
 * The pages of a note to write on. The pen writes, erases or chooses, fingers move and zoom the pages.
 *
 * The stroke being written is drawn by [InProgressStrokesView], which reaches the screen faster than
 * normal drawing. Finished strokes are drawn by the view below it. The note gets a stroke as soon as the
 * pen is lifted, without waiting for the drawing.
 */
@SuppressLint("ViewConstructor") // Only created from code.
class PenView(
    context: Context,
    val sheet: Sheet,
    private val images: Images,
    private val onChanged: () -> Unit,
) : FrameLayout(context) {
    private val page = PageView(context)
    private val eraser = Eraser(sheet)
    private val lasso = Lasso(sheet) { onSelected(it) }

    var tool = Tool.PEN
        set(value) {
            if (field != value) lasso.clear()
            field = value
            page.invalidate()
        }
    var penColor = Color.BLACK

    /** Nothing can be changed; the pen moves the page like a finger. */
    var isReading = false
        set(value) {
            if (value && !field) {
                if (penPointer != null) endPen(null, canceled = true)
                lasso.clear()
                page.invalidate()
            }
            field = value
        }

    /** 1 = the usual width of pen, marker and eraser. */
    var widthFactor = 1f

    var eraserKind by eraser::kind

    /** Told whether strokes are chosen, each time that changes. */
    var onSelected: (Boolean) -> Unit = {}

    /** Dark paper with light lines; dark ink is shown light on it. */
    var darkPaper = false
        set(value) {
            field = value
            setBackgroundColor(if (value) DARK_DESK else LIGHT_DESK)
            page.invalidate()
        }

    private val wet = InProgressStrokesView(context)
    private val predictor = MotionEventPredictor.newInstance(this)
    private val palm = PalmGuard()

    /** From page units to pixels. */
    private val pageToView = Matrix()
    private var scale = 1f

    // Not "left" and "top": every view has those already, and the page below would take its own.
    private var shiftX = 0f
    private var shiftY = 0f

    /** The pen's pointer while it touches the screen. */
    private var penPointer: Int? = null

    /** What it does there. */
    private var role = Role.MOVE_PAGE
    private var writing: Writing? = null

    /** A stroke that is being written: [data] without its points, which are in [log]. */
    private class Writing(
        val id: InProgressStrokeId,
        val page: SheetPage,
        val data: PenStroke,
        val log: PointLog,
        val start: Long,
    )

    /** Strokes the note has already, but which the fast layer still draws. */
    private val arriving = mutableMapOf<InProgressStrokeId, Written>()

    /** Middle and spread of the fingers at the last event. */
    private var fingers: Fingers? = null

    private class Fingers(val count: Int, val x: Float, val y: Float, val spread: Float)

    init {
        addView(page)
        addView(wet)
        // Otherwise the fast drawing surface is only made during the first stroke, which can get lost.
        wet.eagerInit()
        wet.addFinishedStrokesListener(
            object : InProgressStrokesFinishedListener {
                override fun onStrokesFinished(strokes: Map<InProgressStrokeId, Stroke>) {
                    for (id in strokes.keys) arriving.remove(id)?.isArriving = false
                    page.invalidate()
                    wet.removeFinishedStrokes(strokes.keys)
                }
            },
        )
    }

    fun undo() {
        lasso.clear()
        sheet.undo()
        changed()
    }

    fun redo() {
        lasso.clear()
        sheet.redo()
        changed()
    }

    /** Changes the chosen strokes. */
    fun changeSelection(change: (Lasso) -> Unit) {
        if (penPointer != null) return
        change(lasso)
        changed()
    }

    /** Draws the page again after [sheet] was changed from outside. */
    fun refresh() {
        lasso.forgetOld()
        page.invalidate()
    }

    override fun onDetachedFromWindow() {
        // Whatever the fast layer still holds is drawn by the page from now on.
        for (written in arriving.values) written.isArriving = false
        arriving.clear()
        super.onDetachedFromWindow()
    }

    private fun changed() {
        page.invalidate()
        onChanged()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        if (w == 0) return
        // Only higher or lower: everything stays where it is, also the stroke being written.
        if (w == oldw && penPointer != null) return
        // The rest of the stroke would land in the wrong place.
        if (penPointer != null) endPen(null, canceled = true)
        // Keeps the same part of the page in view when the tablet is turned.
        val factor = if (oldw == 0) w / PAGE_WIDTH else w.toFloat() / oldw
        scale *= factor
        shiftX *= factor
        shiftY *= factor
        placePage()
    }

    private fun placePage() {
        val fit = width / PAGE_WIDTH
        scale = scale.coerceIn(fit, fit * MAX_ZOOM)
        shiftX = shiftX.coerceIn(minOf(width - PAGE_WIDTH * scale, 0f), 0f) // minOf: rounding
        shiftY = shiftY.coerceIn(minOf(height - sheet.height * scale, 0f), 0f)
        pageToView.setScale(scale, scale)
        pageToView.postTranslate(shiftX, shiftY)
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
        val wanted = roleOf(event.getToolType(index), event.buttonState, tool, isReading)
        if (wanted == Role.MOVE_PAGE) return
        role = wanted
        // Every point the pen reports, at once instead of once per frame.
        requestUnbufferedDispatch(event)
        val pointer = event.getPointerId(index)
        penPointer = pointer
        palm.penSeen(event.eventTime)
        when (role) {
            Role.WRITE -> startWriting(event, index)
            Role.SELECT -> {
                val reach = CORNER_REACH_DP * resources.displayMetrics.density / scale
                lasso.down(pageX(event.getX(index)), pageY(event.getY(index)), reach)
                page.invalidate()
            }
            else -> {
                lasso.clear()
                erase(event, index)
            }
        }
    }

    private fun pageX(x: Float) = (x - shiftX) / scale

    /** Below the first page's top. */
    private fun pageY(y: Float) = (y - shiftY) / scale

    private fun startWriting(event: MotionEvent, index: Int) {
        val pointer = event.getPointerId(index)
        val on = sheet.pageAt(pageY(event.getY(index))) ?: return
        val isMarker = tool == Tool.MARKER
        val alpha = if (isMarker) 0x70 else 0xFF
        val width = (if (isMarker) MARKER_WIDTH else PEN_WIDTH).toFloat() * widthFactor
        val data = PenStroke(
            id = "",
            page = on.id,
            at = 0,
            marker = isMarker,
            color = ColorUtils.setAlphaComponent(penColor, alpha),
            width = width.roundToInt().toUInt(),
            points = ByteArray(0),
        )
        val shown = brushOf(isMarker, inkOnPaper(data.color, isDark(on, darkPaper)), width / on.fileUnits)
        val viewToPage = Matrix()
        viewToPage.setTranslate(-shiftX, -shiftY - on.top * scale)
        viewToPage.postScale(1 / scale, 1 / scale)
        val id = wet.startStroke(event, pointer, shown, viewToPage)
        writing = Writing(id, on, data, PointLog(on.fileUnits), event.eventTime)
        log(event, index)
    }

    /** Notes the points of [event] for the stroke being written. */
    private fun log(event: MotionEvent, index: Int) {
        val writing = writing ?: return
        fun add(x: Float, y: Float, pressure: Float, time: Long) = writing.log.add(
            pageX(x),
            pageY(y) - writing.page.top,
            pressure,
            maxOf(0, time - writing.start),
        )
        for (h in 0 until event.historySize) {
            add(
                event.getHistoricalX(index, h),
                event.getHistoricalY(index, h),
                event.getHistoricalPressure(index, h),
                event.getHistoricalEventTime(h),
            )
        }
        add(event.getX(index), event.getY(index), event.getPressure(index), event.eventTime)
    }

    private fun move(event: MotionEvent) {
        val pointer = penPointer ?: return movePage(event)
        val index = event.findPointerIndex(pointer)
        if (index < 0) return
        palm.penSeen(event.eventTime)
        when (role) {
            Role.WRITE -> write(event, index)
            Role.SELECT -> {
                forEachPlace(event, index, lasso::moveTo)
                page.invalidate()
            }
            else -> erase(event, index)
        }
    }

    private fun write(event: MotionEvent, index: Int) {
        val writing = writing ?: return
        log(event, index)
        val predicted = predictor.predict()
        try {
            wet.addToStroke(event, event.getPointerId(index), writing.id, predicted)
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
        val written = writing
        if (event != null && !canceled) log(event, event.findPointerIndex(pointer))
        penPointer = null
        writing = null
        if (event != null) palm.penSeen(event.eventTime)
        when {
            written != null && event != null && !canceled -> {
                wet.finishStroke(event, pointer, written.id)
                val kept = sheet.add(written.data.copy(points = written.log.toByteArray()))
                kept.isArriving = true
                arriving[written.id] = kept
                changed()
            }
            written != null -> wet.cancelStroke(written.id, event)
            role == Role.SELECT -> if (lasso.finish(canceled)) changed() else page.invalidate()
            role == Role.ERASE -> {
                eraser.finish(canceled)
                changed()
            }
        }
    }

    /** All places the pen was at since the last event, in page units. */
    private inline fun forEachPlace(event: MotionEvent, index: Int, use: (Float, Float) -> Unit) {
        for (h in 0 until event.historySize) {
            use(pageX(event.getHistoricalX(index, h)), pageY(event.getHistoricalY(index, h)))
        }
        use(pageX(event.getX(index)), pageY(event.getY(index)))
    }

    private fun erase(event: MotionEvent, index: Int) {
        // The pen's button erases with a pen or marker picked, whose width is not the eraser's.
        val factor = if (tool == Tool.ERASER) widthFactor else 1f
        val radius = ERASER_RADIUS_DP * factor * resources.displayMetrics.density / scale
        forEachPlace(event, index) { x, y -> eraser.moveTo(x, y, radius) }
        page.invalidate()
    }

    private fun movePage(event: MotionEvent) {
        val moving = (0 until event.pointerCount).filter { isReading || palm.mayMove(event.getPointerId(it)) }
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
        shiftX = x - (last.x - shiftX) * scale / before
        shiftY = y - (last.y - shiftY) * scale / before
        placePage()
    }

    /** Draws the pages with everything that is finished. */
    private inner class PageView(context: Context) : View(context) {
        private val renderer = CanvasStrokeRenderer.create()
        private val onPage = Matrix()
        private val ring = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = HELPER
            style = Paint.Style.STROKE
        }

        override fun onDraw(canvas: Canvas) {
            val first = -shiftY / scale
            val last = first + height / scale
            for (page in sheet.pages) {
                if (page.top > last || page.top + page.height < first) continue
                onPage.set(pageToView)
                onPage.preTranslate(0f, page.top)
                canvas.withMatrix(onPage) { drawPage(this, page, first - page.top, last - page.top) }
            }
            val pixel = resources.displayMetrics.density / scale
            canvas.withMatrix(pageToView) {
                lasso.draw(this, HELPER, pixel)
                val place = eraser.place ?: return@withMatrix
                ring.strokeWidth = 1.5f * pixel
                drawCircle(place.x, place.y, eraser.radius, ring)
            }
        }

        private fun drawPage(canvas: Canvas, page: SheetPage, from: Float, to: Float) {
            val dark = isDark(page, darkPaper)
            canvas.clipRect(0f, 0f, PAGE_WIDTH, page.height)
            drawPaper(canvas, page, darkPaper, from, to, scale)
            for (picture in page.pictures) {
                // Only those on the screen, or a page full of photos would not fit into memory.
                val place = placeOf(picture, page)
                val reach = hypot(place.width(), place.height()) / 2
                if (place.centerY() + reach < from || place.centerY() - reach > to) continue
                drawPicture(canvas, picture, place, images.get(picture, page))
            }
            // Marker below ink, so writing stays readable.
            for (markers in listOf(true, false)) {
                for (item in page.strokes) {
                    if (item.data.marker != markers) continue
                    val left = eraser.leftOf(item)
                    when {
                        left != null -> for (piece in left) drawInk(canvas, piece, dark, from, to)
                        !item.isArriving -> drawInk(canvas, item, dark, from, to)
                    }
                }
            }
            for (text in page.texts) text.draw(canvas, dark)
        }

        private fun drawInk(canvas: Canvas, item: Written, dark: Boolean, from: Float, to: Float) {
            val moved = lasso.movementOf(item)
            if (moved != null) {
                val place = Matrix(onPage).apply { preConcat(moved) }
                canvas.withMatrix(moved) { renderer.draw(this, item.shown(dark), place) }
                return
            }
            val box = item.box ?: return
            if (box.yMax < from || box.yMin > to) return
            renderer.draw(canvas, item.shown(dark), onPage)
        }
    }
}
