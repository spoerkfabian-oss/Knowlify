package io.github.spoerkfabian.knowlify

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.PointF
import android.graphics.RectF
import android.os.Build
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.widget.FrameLayout
import androidx.core.graphics.ColorUtils
import androidx.core.graphics.withMatrix
import androidx.ink.authoring.InProgressStrokeId
import androidx.ink.authoring.InProgressStrokesFinishedListener
import androidx.ink.authoring.InProgressStrokesView
import androidx.ink.rendering.android.canvas.CanvasStrokeRenderer
import androidx.ink.strokes.Stroke
import androidx.input.motionprediction.MotionEventPredictor
import io.github.spoerkfabian.knowlify.core.PageChange
import io.github.spoerkfabian.knowlify.core.PageText
import io.github.spoerkfabian.knowlify.core.PenNote
import io.github.spoerkfabian.knowlify.core.PenStroke
import io.github.spoerkfabian.knowlify.core.cleanPoints
import kotlin.math.hypot
import kotlin.math.roundToInt

/** Widths in 1/100 mm. */
private const val PEN_WIDTH = 63u
private const val CALLIGRAPHY_WIDTH = 150u
private const val MARKER_WIDTH = 588u

/** Half the medium eraser's width on the screen, in density-independent pixels. */
private const val ERASER_RADIUS_DP = 6f

/** A touch shorter than this is a tap. */
private const val TAP_MS = 350L

/** How long after the first finger the second one may come to move the page, and how far that may have gone. */
private const val PINCH_MS = 400L
private const val PINCH_SLOPS = 4

/** Where new text is put; its right border is this far from the page's, in page units. */
private const val TEXT_MARGIN = 40f
private const val MAX_ZOOM = 6f

/** Holding the pen still for this long makes a clean shape; so far it may tremble. */
private const val HOLD_MS = 600L
private const val TREMBLE_DP = 4f

private val DARK_DESK = Color.rgb(0x0B, 0x0B, 0x0D)
private val LIGHT_DESK = Color.rgb(0xE6, 0xE7, 0xEA)

/** Colour of the loop, the frame and the eraser's ring: seen well on dark and on light paper. */
private val HELPER = Color.rgb(0x2F, 0x86, 0xEB)

/**
 * The pages of a note to write on. The pen writes, erases or chooses, fingers move and zoom the pages. With
 * [fingerWrites], one finger does what the pen does, and two move and zoom.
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
    var nib = Nib.FOUNTAIN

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

    /** One finger writes, two move and zoom the pages. */
    var fingerWrites = false

    /** 1 = the usual width of pen, marker and eraser. */
    var widthFactor = 1f

    /** Every stroke becomes a straight line when the pen is lifted. */
    var isStraight = false

    var eraserKind by eraser::kind

    /** Told that the pages are touched. */
    var onTouched: () -> Unit = {}

    /** Told whether something is chosen, each time that changes. */
    var onSelected: (Boolean) -> Unit = {}

    /** Told whether the page in the middle of the screen is dark, at first and each time that changes. */
    var onDarkPage: (Boolean) -> Unit = {}
    private var wasDarkPage: Boolean? = null

    /** Told that the user wants to change a text, or to write a new one: then it has no id. */
    var onText: (page: String, text: PageText) -> Unit = { _, _ -> }

    /** The pen moves the page like a finger, and a tap does something. */
    private val isForTaps: Boolean get() = isReading || tool == Tool.TEXT

    /** Where and when a single pointer came down, as long as it may become a tap. */
    private var tap: PointF? = null
    private val slop = ViewConfiguration.get(context).scaledTouchSlop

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

    /** The pointer that writes, while it touches the screen: the pen's or a finger's. */
    private var penPointer: Int? = null

    /** It is a finger. */
    private var isFinger = false

    /** Where and when that finger came down, as long as a second one makes it move the page instead. */
    private var pinch: PointF? = null
    private var pinchUntil = 0L

    /** The pen's pointer that has made a clean shape and still rests on the screen. */
    private var donePen: Int? = null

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
    ) {
        /** Where the pen rests, in pixels. */
        val resting = PointF(Float.NaN, Float.NaN)
    }

    /** The pen was held still at the end of a stroke. */
    private val held = Runnable { makeClean() }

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

    /** The page in the middle of the screen. */
    fun pageInView(): SheetPage? = sheet.pageAt(pageY(height / 2f))

    /** The page in the middle of the screen, and the middle's height on it. */
    fun middle(): Pair<SheetPage, Float>? = pageInView()?.let { it to pageY(height / 2f) - it.top }

    /** Puts copied things into the middle of the screen. */
    fun paste(clipboard: Clipboard) = changeSelection { it.paste(clipboard, pageY(height / 2f)) }

    /** Changes the note and draws the pages again. */
    fun change(change: PenNote.() -> PageChange) {
        sheet.change(change)
        lasso.findAgain()
        placePage()
        changed()
    }

    /** Scrolls so that the page [id] begins at the top. */
    fun showPage(id: String) {
        shiftY = -(sheet.pages.find { it.id == id } ?: return).top * scale
        placePage()
    }

    /** Erases all handwriting on the page in the middle of the screen. */
    fun eraseInk() {
        if (penPointer != null) return
        lasso.clear()
        sheet.replace(pageInView()?.strokes.orEmpty().associateWith { emptyList() })
        changed()
    }

    /** Changes the chosen things. */
    fun changeSelection(change: (Lasso) -> Unit) {
        if (penPointer != null) return
        change(lasso)
        changed()
    }

    /** Draws the page again after [sheet] was changed from outside. */
    fun refresh() {
        lasso.findAgain()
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
        if (action == MotionEvent.ACTION_DOWN) {
            palm.firstTouch()
            donePen = null
            onTouched()
        }
        val pointers = (0 until event.pointerCount).map(event::getPointerId)
        if (action == MotionEvent.ACTION_POINTER_DOWN && isFinger && donePen in pointers) {
            // The finger has made its clean shape; with a second one it moves the page.
            palm.firstTouch()
            donePen = null
        }
        val isDone = donePen in pointers
        if (isDone && !isFinger) palm.penSeen(event.eventTime)
        if (action == MotionEvent.ACTION_POINTER_DOWN && penPointer != null) yieldTo(event)
        val writes = penPointer != null && !(isFinger && event.pointerCount == 1)
        palm.touching(pointers, event.eventTime, penDown = writes || isDone)
        if (isForTaps) lookForTap(event, action) else tap = null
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
            val lifted = event.getPointerId(event.actionIndex)
            palm.lifted(lifted)
            if (lifted == donePen) donePen = null
        }
        return true
    }

    /** A finger that writes stops for the pen, and for a second finger that comes down right after it. */
    private fun yieldTo(event: MotionEvent) {
        val isPen = event.getToolType(event.actionIndex) != MotionEvent.TOOL_TYPE_FINGER
        val isPinch = pinch != null && event.eventTime <= pinchUntil
        if (isFinger && (isPen || isPinch)) endPen(event, canceled = true)
    }

    /** While the pen is used like a finger, it is no palm. */
    private fun mayMove(event: MotionEvent, index: Int): Boolean {
        val isPen = event.getToolType(index) != MotionEvent.TOOL_TYPE_FINGER
        return isForTaps && isPen || palm.mayMove(event.getPointerId(index))
    }

    private fun lookForTap(event: MotionEvent, action: Int) {
        val start = tap
        when (action) {
            MotionEvent.ACTION_DOWN -> tap = if (mayMove(event, 0)) PointF(event.x, event.y) else null
            MotionEvent.ACTION_MOVE -> if (start != null && hypot(event.x - start.x, event.y - start.y) > slop) tap = null
            MotionEvent.ACTION_UP -> {
                tap = null
                if (start != null && event.eventTime - event.downTime < TAP_MS) tapped(pageX(start.x), pageY(start.y))
            }
            else -> tap = null
        }
    }

    /** Ticks a box, or lets the user write. */
    private fun tapped(x: Float, y: Float) {
        val page = sheet.pageAt(y) ?: return
        val onPage = y - page.top
        val block = page.texts.findLast { RectF(it.frame).apply { inset(-TEXT_MARGIN / 2, 0f) }.contains(x, onPage) }
        val ticked = block?.ticked(x, onPage)
        when {
            ticked != null -> change { putText(page.id, block.info.copy(text = ticked), System.currentTimeMillis()) }
            isReading -> {}
            block != null -> onText(page.id, block.info)
            else -> onText(page.id, newText(page, x, onPage))
        }
    }

    /** An empty text at this place. On ruled paper it begins at a line. */
    private fun newText(page: SheetPage, x: Float, y: Float): PageText {
        val left = x.coerceIn(TEXT_MARGIN, PAGE_WIDTH * 0.6f)
        val top = if (page.spacing > 0) (y / page.spacing).toInt() * page.spacing else y
        val style = textStyle(TextSize.MEDIUM, page.info.spacing)
        return PageText(
            id = "",
            x = (left * page.fileUnits).roundToInt(),
            y = (top * page.fileUnits).roundToInt(),
            width = ((PAGE_WIDTH - left - TEXT_MARGIN) * page.fileUnits).roundToInt().toUInt(),
            size = style.size,
            line = style.line,
            color = penColor,
            text = "",
        )
    }

    private fun down(event: MotionEvent) {
        fingers = null
        if (penPointer != null) return
        val index = event.actionIndex
        val byFinger = event.getToolType(index) == MotionEvent.TOOL_TYPE_FINGER
        val wanted = roleOf(event.getToolType(index), event.buttonState, tool, isReading, fingerWrites)
        if (wanted == Role.MOVE_PAGE) return
        // A finger that joins others moves the page with them, and a palm beside the pen does nothing.
        if (byFinger && (event.pointerCount > 1 || !palm.mayMove(event.getPointerId(index)))) return
        isFinger = byFinger
        pinch = if (byFinger) PointF(event.getX(index), event.getY(index)) else null
        pinchUntil = event.eventTime + PINCH_MS
        role = wanted
        // Every point the pen reports, at once instead of once per frame.
        requestUnbufferedDispatch(event)
        val pointer = event.getPointerId(index)
        penPointer = pointer
        if (!isFinger) palm.penSeen(event.eventTime)
        when (role) {
            Role.WRITE -> startWriting(event, index)
            Role.SELECT -> {
                lasso.down(pageX(event.getX(index)), pageY(event.getY(index)), pixel())
                page.invalidate()
            }
            else -> {
                lasso.clear()
                erase(event, index)
            }
        }
    }

    /** A density-independent pixel in page units. */
    private fun pixel() = resources.displayMetrics.density / scale

    private fun pageX(x: Float) = (x - shiftX) / scale

    /** Below the first page's top. */
    private fun pageY(y: Float) = (y - shiftY) / scale

    private fun startWriting(event: MotionEvent, index: Int) {
        val pointer = event.getPointerId(index)
        val on = sheet.pageAt(pageY(event.getY(index))) ?: return
        val isMarker = tool == Tool.MARKER
        val alpha = if (isMarker) 0x70 else 0xFF
        val usual = when {
            isMarker -> MARKER_WIDTH
            nib == Nib.CALLIGRAPHY -> CALLIGRAPHY_WIDTH
            else -> PEN_WIDTH
        }
        val width = usual.toFloat() * widthFactor
        val tip = if (isMarker) Nib.FOUNTAIN else nib
        val data = PenStroke(
            id = "",
            page = on.id,
            at = 0,
            marker = isMarker,
            nib = tip.kind,
            color = ColorUtils.setAlphaComponent(penColor, alpha),
            width = width.roundToInt().coerceAtLeast(1).toUInt(),
            points = ByteArray(0),
        )
        val shown = brushOf(isMarker, tip, inkOnPaper(data.color, isDark(on, darkPaper)), width / on.fileUnits)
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
        if (!isFinger) palm.penSeen(event.eventTime)
        pinch?.let { if (hypot(event.getX(index) - it.x, event.getY(index) - it.y) > PINCH_SLOPS * slop) pinch = null }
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
        if (!isStraight) awaitRest(writing, event.getX(index), event.getY(index))
        val predicted = predictor.predict()
        try {
            wet.addToStroke(event, event.getPointerId(index), writing.id, predicted)
        } finally {
            predicted?.recycle()
        }
    }

    /** Asks for a clean shape once the pen has not moved from [x], [y] for a while. */
    private fun awaitRest(writing: Writing, x: Float, y: Float) {
        // Not a number at the beginning, so this must not be turned around.
        val trembles = hypot(x - writing.resting.x, y - writing.resting.y) <= TREMBLE_DP * resources.displayMetrics.density
        if (trembles) return
        writing.resting.set(x, y)
        removeCallbacks(held)
        postDelayed(held, HOLD_MS)
    }

    /** Puts a clean line or shape in the place of the stroke being written, if it looks like one. */
    private fun makeClean() {
        val writing = writing ?: return
        val drawn = writing.log.toByteArray()
        val clean = cleanPoints(drawn) ?: return
        donePen = penPointer
        endPen(null, canceled = true)
        // Undo first brings back what the hand drew.
        val kept = sheet.add(writing.data.copy(points = drawn))
        sheet.replace(mapOf(kept to listOf(kept.data.copy(points = clean))))
        performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        changed()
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
        removeCallbacks(held)
        if (event != null && !isFinger) palm.penSeen(event.eventTime)
        when {
            written != null && event != null && !canceled && isStraight -> {
                wet.cancelStroke(written.id, event)
                sheet.add(written.data.copy(points = straightened(written.log.toByteArray())))
                changed()
            }
            written != null && event != null && !canceled -> {
                wet.finishStroke(event, pointer, written.id)
                val kept = sheet.add(written.data.copy(points = written.log.toByteArray()))
                kept.isArriving = true
                arriving[written.id] = kept
                changed()
            }
            written != null -> wet.cancelStroke(written.id, event)
            role == Role.SELECT -> if (lasso.finish(canceled, pixel())) changed() else page.invalidate()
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
        val radius = ERASER_RADIUS_DP * factor * pixel()
        forEachPlace(event, index) { x, y -> eraser.moveTo(x, y, radius) }
        page.invalidate()
    }

    private fun movePage(event: MotionEvent) {
        val moving = (0 until event.pointerCount).filter { mayMove(event, it) }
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
            val isDarkPage = pageInView()?.let { isDark(it, darkPaper) } ?: darkPaper
            if (isDarkPage != wasDarkPage) {
                wasDarkPage = isDarkPage
                post { onDarkPage(isDarkPage) } // not while drawing
            }
            val first = -shiftY / scale
            val last = first + height / scale
            for (page in sheet.pages) {
                if (page.top > last || page.top + page.height < first) continue
                onPage.set(pageToView)
                onPage.preTranslate(0f, page.top)
                canvas.withMatrix(onPage) { drawPage(this, page, first - page.top, last - page.top) }
            }
            val pixel = pixel()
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
                moved(canvas, picture.id) { drawPicture(this, picture, place, images.get(picture, page)) }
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
            for (text in page.texts) moved(canvas, text.info.id) { text.draw(this, dark) }
        }

        /** Draws the item [id] where the lasso has moved it. */
        private fun moved(canvas: Canvas, id: String, draw: Canvas.() -> Unit) {
            val movement = lasso.movementOf(id)
            if (movement == null) canvas.draw() else canvas.withMatrix(movement, draw)
        }

        private fun drawInk(canvas: Canvas, item: Written, dark: Boolean, from: Float, to: Float) {
            val moved = lasso.movementOf(item.data.id)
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
