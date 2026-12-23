package io.github.spoerkfabian.knowlify

import android.graphics.Bitmap
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.SurfaceView
import android.view.View
import android.view.ViewGroup
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** Writes on a real (or simulated) device with made-up pen and finger events. */
class WritingTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()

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
    private fun drag(view: PenView, toolType: Int, from: Pair<Float, Float>, to: Pair<Float, Float>, end: Int = MotionEvent.ACTION_UP) {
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
                0 -> MotionEvent.ACTION_DOWN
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
        val folder = instrumentation.targetContext.filesDir
        folder.resolve("$name.png").outputStream().use {
            instrumentation.uiAutomation.takeScreenshot().compress(Bitmap.CompressFormat.PNG, 100, it)
        }
    }

    @Test
    fun everyWidthWorks() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            scenario.onActivity { activity ->
                val view = PenView(activity) {}
                for (width in 300..2600) view.layout(0, 0, width, 1000)
            }
        }
    }

    @Test
    fun turningTheTabletWhileWritingDropsTheStroke() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            lateinit var pen: PenView
            scenario.onActivity { pen = checkNotNull(find(it.window.decorView, PenView::class.java)) }
            val stylus = MotionEvent.TOOL_TYPE_STYLUS
            waitUntil { find(pen, SurfaceView::class.java)?.holder?.surface?.isValid == true }
            drag(pen, stylus, 100f to 200f, 800f to 400f, end = MotionEvent.ACTION_MOVE)
            instrumentation.runOnMainSync { pen.layout(0, 0, pen.width / 2, pen.height) }
            drag(pen, stylus, 100f to 500f, 400f to 300f)
            waitForStrokes(pen, 1)
        }
    }

    @Test
    fun writeMarkEraseUndoAndMove() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            lateinit var pen: PenView
            scenario.onActivity { pen = checkNotNull(find(it.window.decorView, PenView::class.java)) }
            // The surface must be there before the first touch, not because of it.
            var ready = false
            waitUntil {
                ready = find(pen, SurfaceView::class.java)?.holder?.surface?.isValid == true
                ready
            }
            assertTrue(ready)
            val stylus = MotionEvent.TOOL_TYPE_STYLUS
            drag(pen, stylus, 100f to 200f, 800f to 400f)
            drag(pen, stylus, 100f to 500f, 800f to 300f)
            waitForStrokes(pen, 2)
            instrumentation.runOnMainSync { pen.undo() }
            assertEquals("one step back takes one stroke", 1, strokes(pen))
            instrumentation.runOnMainSync { pen.redo() }

            // A touch the system takes back (a palm) leaves nothing behind.
            drag(pen, stylus, 100f to 700f, 800f to 700f, end = MotionEvent.ACTION_CANCEL)
            instrumentation.runOnMainSync { pen.tool = Tool.MARKER; pen.penColor = 0xFFFFC107.toInt() }
            drag(pen, stylus, 100f to 350f, 800f to 350f)
            waitForStrokes(pen, 3)
            picture("written")

            instrumentation.runOnMainSync { pen.tool = Tool.ERASER }
            drag(pen, stylus, 150f to 150f, 150f to 260f)
            waitForStrokes(pen, 2)
            picture("erased")
            instrumentation.runOnMainSync { pen.undo() }
            waitForStrokes(pen, 3)

            clock += 1000 // Fingers are ignored shortly after the pen.
            drag(pen, MotionEvent.TOOL_TYPE_FINGER, 400f to 700f, 400f to 550f)
            assertEquals(3, strokes(pen))
            picture("moved")
            instrumentation.runOnMainSync { pen.darkPaper = false }
            assertEquals("ink keeps the colour picked", 0xFF000000.toInt(), pen.sheet.items.first().stroke.brush.colorIntArgb)
            picture("light")
            assertTrue(pen.sheet.canUndo)
        }
    }
}
