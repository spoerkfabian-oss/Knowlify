package io.github.spoerkfabian.knowlify

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.pdf.PdfDocument
import android.graphics.pdf.PdfRenderer
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.SurfaceView
import android.view.View
import android.view.ViewGroup
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import io.github.spoerkfabian.knowlify.core.PageChange
import io.github.spoerkfabian.knowlify.core.PageSize
import io.github.spoerkfabian.knowlify.core.PageText
import io.github.spoerkfabian.knowlify.core.PenNote
import io.github.spoerkfabian.knowlify.core.PenStroke
import java.io.File
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

private const val STYLUS = MotionEvent.TOOL_TYPE_STYLUS

/** Writes on a real (or simulated) device with made-up pen and finger events. */
class WritingTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()

    private val desk get() = (instrumentation.targetContext.applicationContext as KnowlifyApp).desk

    /** Time of the next event; goes on by itself, so the test need not wait. */
    private var clock = SystemClock.uptimeMillis()

    private fun <T : View> find(view: View, type: Class<T>): T? = when {
        type.isInstance(view) -> type.cast(view)
        view is ViewGroup -> (0 until view.childCount).firstNotNullOfOrNull { find(view.getChildAt(it), type) }
        else -> null
    }

    /** Waits (up to a minute, for slow emulators) until [done] holds on the main thread. */
    private fun waitUntil(done: () -> Boolean) {
        val deadline = SystemClock.uptimeMillis() + 60_000
        var held = false
        while (!held && SystemClock.uptimeMillis() < deadline) {
            instrumentation.waitForIdleSync()
            instrumentation.runOnMainSync { held = done() }
        }
    }

    /** Moves a pointer from one point to another, in pixels of [view]. */
    private fun drag(view: PenView, toolType: Int, from: Pair<Float, Float>, to: Pair<Float, Float>, end: Int = MotionEvent.ACTION_UP, begin: Int = MotionEvent.ACTION_DOWN) {
        val steps = 20
        val down = clock
        clock += 1000
        val properties = arrayOf(MotionEvent.PointerProperties().apply { id = 0; this.toolType = toolType })
        val source = if (toolType == MotionEvent.TOOL_TYPE_FINGER) InputDevice.SOURCE_TOUCHSCREEN else InputDevice.SOURCE_STYLUS
        for (step in 0..steps + 1) {
            val part = minOf(step, steps).toFloat() / steps
            val point = MotionEvent.PointerCoords().apply {
                x = from.first + (to.first - from.first) * part
                y = from.second + (to.second - from.second) * part
                pressure = 0.2f + 0.7f * part
                size = 0.1f
            }
            val action = when (step) {
                0 -> begin
                steps + 1 -> end
                else -> MotionEvent.ACTION_MOVE
            }
            val event = MotionEvent.obtain(down, down + step * 8L, action, 1, properties, arrayOf(point), 0, 0, 1f, 1f, 0, 0, source, 0)
            instrumentation.runOnMainSync { view.dispatchTouchEvent(event) }
            event.recycle()
        }
    }

    private fun strokes(view: PenView): Int {
        var count = 0
        instrumentation.runOnMainSync { count = view.sheet.items.size }
        return count
    }

    /** Finished strokes arrive a few frames later. */
    private fun waitForStrokes(view: PenView, count: Int) {
        waitUntil { view.sheet.items.size == count }
        assertEquals(count, strokes(view))
    }

    private fun picture(name: String) {
        instrumentation.waitForIdleSync()
        save(instrumentation.uiAutomation.takeScreenshot(), name)
    }

    private fun save(picture: Bitmap, name: String) {
        val folder = instrumentation.targetContext.filesDir
        folder.resolve("$name.png").outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    private fun act(action: () -> Unit) = instrumentation.runOnMainSync(action)

    /** Opens the app on [folder] and a new note in it, and hands over its page. */
    private fun onNewPage(folder: File, test: (PenView) -> Unit) {
        act { desk.start(folder) }
        waitUntil { desk.isReady && !desk.isBusy }
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            waitUntil { !desk.isBusy }
            act { desk.create("Test") }
            try {
                test(page(scenario))
            } finally {
                closeNote() // Or the next test would get this one's note.
            }
        }
    }

    private fun page(scenario: ActivityScenario<MainActivity>): PenView {
        var pen: PenView? = null
        waitUntil {
            scenario.onActivity { pen = find(it.window.decorView, PenView::class.java) }
            // The surface must be there before the first touch, not because of it.
            pen?.let { find(it, SurfaceView::class.java) }?.holder?.surface?.isValid == true
        }
        val page = checkNotNull(pen) { "no page: ${desk.problem}" }
        act { page.fingerWrites = false } // As on a tablet with a pen.
        return page
    }

    private fun closeNote() {
        act { desk.close() }
        waitUntil { desk.open == null && !desk.isBusy }
        assertNull(desk.problem, desk.open)
    }

    /** An empty folder that belongs to the app alone. */
    private fun ownFolder() = instrumentation.targetContext.filesDir.resolve("test-notes").also { it.deleteRecursively() }

    @Test
    fun everyWidthWorks() = onNewPage(ownFolder()) { page ->
        act {
            val view = PenView(page.context, page.sheet, checkNotNull(desk.open).images) {}
            for (width in 300..2600) view.layout(0, 0, width, 1000)
        }
    }

    @Test
    fun turningTheTabletWhileWritingDropsTheStroke() = onNewPage(ownFolder()) { pen ->
        drag(pen, STYLUS, 100f to 200f, 800f to 400f, end = MotionEvent.ACTION_MOVE)
        act { pen.layout(0, 0, pen.width / 2, pen.height) }
        drag(pen, STYLUS, 100f to 500f, 400f to 300f)
        waitForStrokes(pen, 1)
    }

    @Test
    fun writeMarkEraseUndoAndMove() = onNewPage(ownFolder()) { pen ->
        drag(pen, STYLUS, 100f to 200f, 800f to 400f)
        drag(pen, STYLUS, 100f to 500f, 800f to 300f)
        waitForStrokes(pen, 2)
        act { pen.undo() }
        assertEquals("one step back takes one stroke", 1, strokes(pen))
        act { pen.redo() }

        // A touch the system takes back (a palm) leaves nothing behind.
        drag(pen, STYLUS, 100f to 700f, 800f to 700f, end = MotionEvent.ACTION_CANCEL)
        act { pen.tool = Tool.MARKER; pen.penColor = 0xFFFFC107.toInt() }
        drag(pen, STYLUS, 100f to 350f, 800f to 350f)
        waitForStrokes(pen, 3)
        picture("written")

        act { pen.tool = Tool.ERASER }
        drag(pen, STYLUS, 150f to 150f, 150f to 260f)
        waitForStrokes(pen, 2)
        act { pen.undo() }
        waitForStrokes(pen, 3)

        clock += 1000 // Fingers are ignored shortly after the pen.
        drag(pen, MotionEvent.TOOL_TYPE_FINGER, 400f to 700f, 400f to 550f)
        assertEquals(3, strokes(pen))
        act { pen.darkPaper = false }
        assertEquals("ink keeps the colour picked", 0xFF000000.toInt(), pen.sheet.items.first().data.color)
        picture("moved")
    }

    /** Sends one event with these fingers, in pixels of [view]. */
    private fun fingers(view: PenView, action: Int, at: Long, vararg places: Pair<Float, Float>) {
        val properties = Array(places.size) { index ->
            MotionEvent.PointerProperties().apply { id = index; toolType = MotionEvent.TOOL_TYPE_FINGER }
        }
        val points = Array(places.size) { index ->
            MotionEvent.PointerCoords().apply { x = places[index].first; y = places[index].second; pressure = 1f; size = 0.1f }
        }
        val source = InputDevice.SOURCE_TOUCHSCREEN
        val event = MotionEvent.obtain(clock, clock + at, action, places.size, properties, points, 0, 0, 1f, 1f, 0, 0, source, 0)
        act { view.dispatchTouchEvent(event) }
        event.recycle()
    }

    @Test
    fun oneFingerWritesAndTwoMoveIfTheUserWantsIt() = onNewPage(ownFolder()) { pen ->
        val secondDown = MotionEvent.ACTION_POINTER_DOWN or (1 shl MotionEvent.ACTION_POINTER_INDEX_SHIFT)
        val secondUp = MotionEvent.ACTION_POINTER_UP or (1 shl MotionEvent.ACTION_POINTER_INDEX_SHIFT)
        fun middle(): Float {
            var place = 0f
            act { place = checkNotNull(pen.middle()).second }
            return place
        }
        act { pen.fingerWrites = true }
        drag(pen, MotionEvent.TOOL_TYPE_FINGER, 100f to 300f, 400f to 350f)
        drag(pen, MotionEvent.TOOL_TYPE_FINGER, 100f to 500f, 400f to 550f)
        waitForStrokes(pen, 2)

        // Two fingers, one shortly after the other: zoomed, and nothing is written.
        val before = middle()
        fingers(pen, MotionEvent.ACTION_DOWN, 0, 300f to 400f)
        fingers(pen, MotionEvent.ACTION_MOVE, 20, 302f to 400f)
        fingers(pen, secondDown, 60, 302f to 400f, 500f to 400f)
        fingers(pen, MotionEvent.ACTION_MOVE, 80, 302f to 400f, 500f to 400f)
        fingers(pen, MotionEvent.ACTION_MOVE, 100, 200f to 400f, 600f to 400f)
        fingers(pen, secondUp, 120, 200f to 400f, 600f to 400f)
        fingers(pen, MotionEvent.ACTION_MOVE, 140, 210f to 400f)
        fingers(pen, MotionEvent.ACTION_UP, 160, 210f to 400f)
        clock += 1000
        assertTrue("moved from $before", before != middle())
        assertEquals(2, strokes(pen))

        // A palm in the middle of a stroke neither ends it nor moves the page.
        val still = middle()
        fingers(pen, MotionEvent.ACTION_DOWN, 0, 100f to 600f)
        fingers(pen, MotionEvent.ACTION_MOVE, 100, 300f to 600f)
        fingers(pen, secondDown, 200, 400f to 600f, 600f to 900f)
        fingers(pen, MotionEvent.ACTION_MOVE, 300, 500f to 600f, 620f to 900f)
        fingers(pen, secondUp, 400, 500f to 600f, 620f to 900f)
        fingers(pen, MotionEvent.ACTION_UP, 500, 500f to 600f)
        clock += 1000
        waitForStrokes(pen, 3)
        assertEquals(still, middle(), 0f)

        // Moving the page with two fingers does not let go of what the lasso has chosen.
        var isChosen = false
        act { pen.onSelected = { isChosen = it }; pen.tool = Tool.LASSO }
        drag(pen, MotionEvent.TOOL_TYPE_FINGER, 0f to 0f, pen.width.toFloat() to 0f, end = MotionEvent.ACTION_MOVE)
        drag(pen, MotionEvent.TOOL_TYPE_FINGER, pen.width.toFloat() to pen.height.toFloat(), 0f to pen.height.toFloat(), begin = MotionEvent.ACTION_MOVE)
        assertTrue(isChosen)
        fingers(pen, MotionEvent.ACTION_DOWN, 0, 5f to 1000f)
        fingers(pen, secondDown, 60, 5f to 1000f, 300f to 1000f)
        fingers(pen, MotionEvent.ACTION_CANCEL, 80, 5f to 1000f, 300f to 1000f)
        clock += 1000
        assertTrue("still chosen", isChosen)
        act { pen.tool = Tool.PEN }

        // The pen still writes.
        drag(pen, STYLUS, 100f to 700f, 400f to 700f)
        waitForStrokes(pen, 4)
    }

    @Test
    fun whatIsFurtherDownIsShownAfterScrolling() = onNewPage(ownFolder()) { pen ->
        val x = 400f
        val y = pen.height - 100f
        drag(pen, STYLUS, 100f to y, 800f to y)
        // Made anew by redo, so it is drawn by the page and not by the fast layer.
        act { pen.undo(); pen.redo() }
        clock += 1000 // Fingers are ignored shortly after the pen.
        val way = 400f
        drag(pen, MotionEvent.TOOL_TYPE_FINGER, x to 900f, x to 900f - way)
        val shown = Bitmap.createBitmap(pen.width, pen.height, Bitmap.Config.ARGB_8888)
        act { pen.draw(Canvas(shown)) }
        // The page follows from the finger's second event on.
        val ink = (-5..way.toInt() / 10).map { Color.luminance(shown.getPixel(x.toInt(), (y - way).toInt() + it)) }
        assertTrue("light ink on dark paper: $ink", ink.max() > 0.5f)
    }

    @Test
    fun theExactEraserLeavesTheRest() = onNewPage(ownFolder()) { pen ->
        drag(pen, STYLUS, 100f to 200f, 800f to 200f)
        act { pen.tool = Tool.MARKER }
        drag(pen, STYLUS, 100f to 300f, 800f to 300f)
        act { pen.tool = Tool.ERASER; pen.eraserKind = EraserKind(isExact = true, onlyMarker = true) }
        drag(pen, STYLUS, 400f to 150f, 400f to 350f)
        assertEquals("the marker in two", listOf(false, true, true), pen.sheet.items.map { it.data.marker })
        act { pen.eraserKind = EraserKind(isExact = true) }
        drag(pen, STYLUS, 400f to 150f, 400f to 250f, end = MotionEvent.ACTION_CANCEL)
        assertEquals("a palm erases nothing", 3, strokes(pen))
        drag(pen, STYLUS, 400f to 150f, 400f to 250f)
        assertEquals(4, strokes(pen))
        picture("cut")
        act { pen.undo(); pen.undo() }
        assertEquals("each time one step", 2, strokes(pen))
    }

    @Test
    fun everyNibWritesInItsOwnWay() = onNewPage(ownFolder()) { pen ->
        Nib.entries.forEachIndexed { index, nib ->
            act { pen.nib = nib; pen.widthFactor = 2f }
            val x = 100f + 160 * index
            drag(pen, STYLUS, x to 200f, x + 120 to 320f)
            drag(pen, STYLUS, x to 520f, x + 120 to 400f)
        }
        waitForStrokes(pen, 8)
        assertEquals(Nib.entries.flatMap { listOf(it.kind, it.kind) }, pen.sheet.items.map { it.data.nib })
        val opacity = pen.sheet.items.map { it.stroke.brush.colorIntArgb ushr 24 }
        assertTrue("a pencil is lighter", opacity[6] in 100..200 && opacity.take(6).all { it == 255 })
        picture("nibs")
        val pdf = sharedFile(instrumentation.targetContext.cacheDir, "Nibs.pdf")
        writePdf(checkNotNull(desk.open).note, instrumentation.targetContext.cacheDir, pdf)
        PdfRenderer(ParcelFileDescriptor.open(pdf, ParcelFileDescriptor.MODE_READ_ONLY)).use { file ->
            file.openPage(0).use { page ->
                val shown = Bitmap.createBitmap(page.width * 2, page.height * 2, Bitmap.Config.ARGB_8888)
                shown.eraseColor(Color.WHITE)
                page.render(shown, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                save(shown, "nibs-pdf")
                /** How many dark pixels the stroke has. */
                fun ink(index: Int): Int {
                    val box = checkNotNull(pen.sheet.items[index].box)
                    val scale = shown.width / PAGE_WIDTH
                    val rows = (box.yMin * scale).toInt()..(box.yMax * scale).toInt()
                    val columns = (box.xMin * scale).toInt()..(box.xMax * scale).toInt()
                    return rows.sumOf { y -> columns.count { x -> Color.red(shown.getPixel(x, y)) < 100 } }
                }
                assertTrue("a ballpoint writes evenly", ink(2) in ink(3) * 9 / 10..ink(3) * 11 / 10)
                assertTrue("a broad nib does not", ink(4) > 2 * ink(5))
            }
        }
    }

    @Test
    fun aLineHeldAtItsEndBecomesStraight() = onNewPage(ownFolder()) { pen ->
        // Down and along, but not up: the pen rests.
        drag(pen, STYLUS, 100f to 300f, 700f to 330f, end = MotionEvent.ACTION_MOVE)
        waitForStrokes(pen, 1)
        val points = pen.sheet.items.single().data.filePoints().toList()
        assertEquals("level", 1, points.map { it.y }.distinct().size)
        picture("straight")
        act { pen.undo() }
        val drawn = pen.sheet.items.single().data.filePoints().toList()
        assertTrue("what the hand drew", drawn.map { it.y }.distinct().size > 5)
        act { pen.undo() }
        assertEquals(0, strokes(pen))
    }

    @Test
    fun aLoopChoosesMovesAndChangesStrokes() = onNewPage(ownFolder()) { pen ->
        var isChosen = false
        fun first() = pen.sheet.items.first()
        drag(pen, STYLUS, 300f to 300f, 400f to 300f)
        drag(pen, STYLUS, 100f to 800f, 800f to 800f)
        act { pen.onSelected = { isChosen = it }; pen.tool = Tool.LASSO }
        // An open loop is closed by itself: a triangle.
        drag(pen, STYLUS, 200f to 200f, 700f to 250f, end = MotionEvent.ACTION_MOVE)
        drag(pen, STYLUS, 700f to 250f, 200f to 500f, begin = MotionEvent.ACTION_MOVE)
        assertTrue(isChosen)
        picture("chosen")
        val (id, before) = first().data.id to checkNotNull(first().box)
        drag(pen, STYLUS, 350f to 300f, 450f to 500f)
        val after = checkNotNull(first().box)
        val unit = PAGE_WIDTH / pen.width
        assertEquals(before.xMin + 100 * unit, after.xMin, 0.5f)
        assertEquals(before.yMin + 200 * unit, after.yMin, 0.5f)
        act { pen.changeSelection { it.recolor(0xFFD32F2F.toInt()) } }
        assertEquals(id to 0xFFD32F2F.toInt(), first().data.id to first().data.color)
        act { pen.changeSelection(Lasso::duplicate) }
        assertEquals(3, strokes(pen))
        picture("copied")
        act { pen.changeSelection(Lasso::delete) }
        assertEquals("only the copy", 2, strokes(pen))
        assertFalse(isChosen)
        act { repeat(4) { pen.undo() } }
        assertEquals(before.xMin, checkNotNull(first().box).xMin, 0.01f)
        assertEquals(2, strokes(pen))
    }

    private fun tap(view: PenView, x: Float, y: Float) = drag(view, MotionEvent.TOOL_TYPE_FINGER, x to y, x to y)

    @Test
    fun textIsTypedTickedAndMoved() = onNewPage(ownFolder()) { pen ->
        var asked: Pair<String, PageText>? = null
        act { pen.onText = { page, text -> asked = page to text }; pen.tool = Tool.TEXT }
        tap(pen, 300f, 400f)
        val (page, empty) = checkNotNull(asked)
        val list = empty.copy(text = "$OPEN_BOX Milch\n$OPEN_BOX Brot")
        act { pen.change { putText(page, list, 1) } }
        fun block() = pen.sheet.pages.first().texts.single()
        val scale = pen.width / PAGE_WIDTH
        val size = block().info.size.toFloat() / pen.sheet.pages.first().fileUnits
        val lineHeight = (block().frame.bottom - block().frame.top) / 2
        fun box(line: Int) = (block().frame.left + size / 2) * scale to (block().frame.top + lineHeight * (line + 0.5f)) * scale
        act { pen.isReading = true }
        box(1).let { (x, y) -> tap(pen, x, y) }
        assertEquals("$OPEN_BOX Milch\n$TICKED_BOX Brot", block().info.text)
        picture("checklist")
        act { pen.isReading = false }
        asked = null
        tap(pen, (block().frame.left + size * 3) * scale, box(0).second)
        assertEquals(block().info, asked?.second)

        var isChosen = false
        act { pen.onSelected = { isChosen = it }; pen.tool = Tool.LASSO }
        val before = block().info
        box(0).let { (x, y) -> drag(pen, STYLUS, x to y, x to y) }
        assertTrue(isChosen)
        box(0).let { (x, y) -> drag(pen, STYLUS, x to y, x to y + 100) }
        assertEquals(before.y + 100 / scale * pen.sheet.pages.first().fileUnits, block().info.y.toFloat(), 2f)
        assertTrue("still chosen", isChosen)
        act { pen.undo(); pen.undo(); pen.undo() }
        assertEquals(0, pen.sheet.pages.first().texts.size)
    }

    @Test
    fun pagesPicturesAndPdfsAreInserted() {
        val folder = ownFolder()
        val files = instrumentation.targetContext.cacheDir
        val photo = files.resolve("photo.png").apply {
            val colors = Bitmap.createBitmap(4000, 2000, Bitmap.Config.ARGB_8888).apply { eraseColor(Color.GREEN) }
            outputStream().use { colors.compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
        val paper = files.resolve("paper.pdf").apply {
            val pdf = PdfDocument()
            for (number in 1..3) {
                val page = pdf.startPage(PdfDocument.PageInfo.Builder(595, 842, number).create())
                page.canvas.drawColor(Color.YELLOW)
                pdf.finishPage(page)
            }
            outputStream().use(pdf::writeTo)
            pdf.close()
        }
        onNewPage(folder) { pen ->
            val context = pen.context
            fun insert(change: (PenNote) -> PageChange) {
                var isDone = false
                act { desk.insert(change) { isDone = true } }
                waitUntil { isDone || desk.problem != null }
                assertNull(desk.problem)
            }
            val first = pen.sheet.pages.single().id
            val picture = readPicture(context.contentResolver, Uri.fromFile(photo))
            assertEquals(3000 to 1500, picture.width to picture.height)
            insert { it.addPicture(first, 3000, 3000, PageSize(9000u, 4500u), picture.data, 1) }
            val pdf = readPdf(context.contentResolver, Uri.fromFile(paper), context.cacheDir)
            assertEquals(3, pdf.pages.size)
            assertEquals(21000f, pdf.pages[0].width.toFloat(), 20f)
            insert { it.insertPdf(first, pdf.data, pdf.pages, 1) }
            assertEquals(listOf(false, true, true, true), pen.sheet.pages.map { it.isPrinted })
            act {
                pen.change { setPaper(listOf(first), "grid", 500u, 0xFFFFF1A8.toInt()) }
                pen.change { insertPage(first, 1) }
                pen.change { deletePage(pen.sheet.pages[2].id) }
            }
            assertEquals(listOf("grid", "grid"), pen.sheet.pages.take(2).map { it.info.paper })
            assertEquals(4, pen.sheet.pages.size)
            fun colorAt(x: Int, y: Int): Int {
                val shown = instrumentation.uiAutomation.takeScreenshot()
                val place = IntArray(2)
                act { pen.getLocationOnScreen(place) }
                return shown.getPixel(place[0] + x, place[1] + y)
            }
            fun isGreen(color: Int) = Color.green(color) > 200 && Color.red(color) < 90
            waitUntilShown { isGreen(colorAt(pen.width * 2 / 5, pen.width / 4)) }
            picture("picture")
            act { pen.showPage(pen.sheet.pages[2].id) }
            waitUntilShown { colorAt(pen.width / 2, pen.height / 3).let { Color.red(it) > 200 && Color.blue(it) < 90 } }
            picture("pdf")
            // Writing on a page of the PDF.
            drag(pen, STYLUS, 100f to 200f, 800f to 400f)
            waitForStrokes(pen, 1)
            assertEquals(1, pen.sheet.pages[2].strokes.size)
        }
        act { desk.open(checkNotNull(desk.list).notes.single().path) }
        waitUntil { desk.open != null }
        act { assertEquals(4, checkNotNull(desk.open).sheet.pages.size) }
        closeNote()
    }

    @Test
    fun aNoteBecomesAPdf() = onNewPage(ownFolder()) { pen ->
        // On an endless page, one line at the top and a marker far down.
        fun line(y: Int, marker: Boolean): PenStroke {
            val log = PointLog(1f)
            for (step in 0..10) log.add(3000f + step * 1000, y.toFloat(), 1f, step * 10L)
            val page = pen.sheet.pages.first().id
            val color = if (marker) 0x70FFC107 else 0xFF1E5BD0.toInt()
            return PenStroke("", page, 0, marker, Nib.FOUNTAIN.kind, color, 300u, log.toByteArray())
        }
        act {
            pen.change { add(line(5000, false), 1); add(line(40_000, true), 2); undo(); redo() }
        }
        // Two pixels for a point of the PDF; 1/100 mm on the first page.
        fun colorAt(file: PdfRenderer, index: Int, x: Int, y: Int): Int = file.openPage(index).use { page ->
            assertEquals(595, page.width)
            val picture = Bitmap.createBitmap(page.width * 2, page.height * 2, Bitmap.Config.ARGB_8888)
            picture.eraseColor(Color.WHITE)
            page.render(picture, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
            save(picture, "sheet$index")
            picture.getPixel(x * 144 / 2540, y * 144 / 2540)
        }
        // Not through the window, which would hand it to another app.
        val cache = instrumentation.targetContext.cacheDir
        val pdf = sharedFile(cache, "Test.pdf")
        writePdf(checkNotNull(desk.open).note, cache, pdf)
        PdfRenderer(ParcelFileDescriptor.open(pdf, ParcelFileDescriptor.MODE_READ_ONLY)).use { file ->
            assertEquals(2, file.pageCount)
            val ink = colorAt(file, 0, 8000, 5000)
            assertTrue("ink", Color.blue(ink) > 180 && Color.red(ink) < 90)
            // Lines are 840 apart, so a sheet has 35 of them.
            val marked = colorAt(file, 1, 8000, 40_000 - 35 * 840)
            val line = colorAt(file, 1, 100, 65 * 840 - 35 * 840)
            assertTrue("lines down to the end", Color.red(line) < 250)
            assertTrue("marker", Color.red(marked) > 240 && Color.blue(marked) in 100..200)
        }
        // Black ink on a blackboard is shown light, in the PDF as well.
        act {
            val page = pen.sheet.pages.first().id
            pen.change { setPaper(listOf(page), "blank", 0u, 0xFF1F3D32.toInt()) }
            pen.sheet.add(line(8000, false).copy(color = Color.BLACK))
        }
        writePdf(checkNotNull(desk.open).note, cache, pdf)
        PdfRenderer(ParcelFileDescriptor.open(pdf, ParcelFileDescriptor.MODE_READ_ONLY)).use { file ->
            assertEquals(0xFF1F3D32.toInt(), colorAt(file, 0, 8000, 10_000))
            assertTrue("ink", Color.red(colorAt(file, 0, 8000, 8000)) > 200)
        }
    }

    /** Waits until the screen shows something; it is looked at from the test's own thread. */
    private fun waitUntilShown(isShown: () -> Boolean) {
        val deadline = SystemClock.uptimeMillis() + 60_000
        var held = false
        while (!held && SystemClock.uptimeMillis() < deadline) {
            instrumentation.waitForIdleSync()
            held = isShown()
        }
        assertTrue("not shown", held)
    }

    /** In shared storage, which has rules of its own for renaming. */
    @Test
    fun notesAndFoldersAreTidiedUp() {
        fun step(action: () -> Unit) {
            waitUntil { !desk.isBusy }
            act(action)
            waitUntil { !desk.isBusy }
            assertNull(desk.problem)
        }
        fun only() = checkNotNull(desk.list).notes.single()
        val folder = sharedFolder()
        step { desk.start(folder) }
        step { desk.showFolder(null); desk.createFolder("Schule") }
        step { desk.create("Test") }
        closeNote()
        waitUntil { desk.list?.notes?.size == 1 }
        step { desk.pins.toggle(only().path); desk.rename(only(), "test") }
        step { desk.move(only(), "Schule") }
        step { desk.showFolder("Schule"); desk.renameFolder("Schule", "Uni") }
        assertEquals("Uni/test.knowlify", only().path)
        assertEquals("Uni", desk.shownFolder)
        assertTrue(only().path in desk.pins.paths)
        act { desk.pins.toggle(only().path) }
        step { desk.deleteFolder("Uni", "left") }
        assertEquals(emptyList<String>(), desk.list?.folders)
        step { desk.showBin() }
        step { desk.restore(checkNotNull(desk.bin).single()) }
        assertEquals("Uni/test.knowlify", only().path)
        step { desk.showFolder(null) }
        folder.deleteRecursively()
    }

    /** An empty folder beside the real one. */
    private fun sharedFolder(): File {
        val app = instrumentation.targetContext.packageName
        instrumentation.uiAutomation.executeShellCommand("appops set $app MANAGE_EXTERNAL_STORAGE allow").close()
        waitUntil { mayUseNotesFolder(instrumentation.targetContext) }
        return notesFolder().resolveSibling("Knowlify-Test").also { it.deleteRecursively() }
    }

    /** In the real folder's neighbourhood, because shared storage has rules of its own. */
    @Test
    fun writingIsSavedAndLooksTheSameWhenOpenedAgain() {
        val folder = sharedFolder()
        lateinit var before: List<PenStroke>
        onNewPage(folder) { pen ->
            drag(pen, STYLUS, 100f to 200f, 800f to 400f)
            act { pen.tool = Tool.MARKER }
            drag(pen, STYLUS, 100f to 350f, 800f to 350f)
            // Kept as soon as the pen is lifted: the note may be left at once.
            assertEquals(2, strokes(pen))
            before = pen.sheet.items.map { it.data }
            picture("before")
        }
        assertEquals(listOf("Test.knowlify"), folder.list()?.toList())
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            waitUntil { !desk.isBusy && desk.list?.notes?.size == 1 }
            picture("list")
            act { desk.open("Test.knowlify") }
            val pen = page(scenario)
            val after = pen.sheet.items.map { it.data }
            assertEquals(before.size, after.size)
            before.zip(after) { written, read ->
                assertArrayEquals(written.points, read.points)
                assertEquals(written.copy(points = read.points), read)
            }
            picture("after")
            closeNote()
        }
        folder.deleteRecursively()
    }
}
