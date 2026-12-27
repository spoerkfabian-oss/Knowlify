package io.github.spoerkfabian.knowlify

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.SurfaceView
import android.view.View
import android.view.ViewGroup
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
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
        return checkNotNull(pen) { "no page: ${desk.problem}" }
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
