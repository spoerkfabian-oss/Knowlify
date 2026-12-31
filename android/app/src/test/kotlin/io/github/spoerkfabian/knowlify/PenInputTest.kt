package io.github.spoerkfabian.knowlify

import android.view.MotionEvent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PenInputTest {
    @Test
    fun fingersNeverWriteWhateverToolIsPicked() {
        for (tool in Tool.entries) {
            assertEquals(Role.MOVE_PAGE, roleOf(MotionEvent.TOOL_TYPE_FINGER, 0, tool))
        }
    }

    @Test
    fun thePenWritesAndItsButtonErases() {
        val pen = MotionEvent.TOOL_TYPE_STYLUS
        assertEquals(Role.WRITE, roleOf(pen, 0, Tool.PEN))
        assertEquals(Role.WRITE, roleOf(pen, MotionEvent.BUTTON_PRIMARY, Tool.MARKER))
        assertEquals(Role.ERASE, roleOf(pen, 0, Tool.ERASER))
        assertEquals(Role.SELECT, roleOf(pen, 0, Tool.LASSO))
        assertEquals(Role.ERASE, roleOf(pen, MotionEvent.BUTTON_STYLUS_PRIMARY, Tool.LASSO))
        assertEquals(Role.ERASE, roleOf(pen, MotionEvent.BUTTON_STYLUS_PRIMARY, Tool.PEN))
        assertEquals(Role.ERASE, roleOf(MotionEvent.TOOL_TYPE_ERASER, 0, Tool.PEN))
    }

    @Test
    fun aFingerWritesOnlyIfTheUserWantsIt() {
        val finger = MotionEvent.TOOL_TYPE_FINGER
        assertEquals(Role.WRITE, roleOf(finger, 0, Tool.PEN, fingerWrites = true))
        assertEquals(Role.ERASE, roleOf(finger, 0, Tool.ERASER, fingerWrites = true))
        assertEquals(Role.SELECT, roleOf(finger, 0, Tool.LASSO, fingerWrites = true))
        assertEquals(Role.MOVE_PAGE, roleOf(finger, 0, Tool.PEN, isReading = true, fingerWrites = true))
    }

    @Test
    fun whileReadingThePenOnlyMovesThePage() {
        for (tool in Tool.entries) {
            val button = MotionEvent.BUTTON_STYLUS_PRIMARY
            assertEquals(Role.MOVE_PAGE, roleOf(MotionEvent.TOOL_TYPE_STYLUS, button, tool, isReading = true))
        }
        assertEquals(Role.MOVE_PAGE, roleOf(MotionEvent.TOOL_TYPE_ERASER, 0, Tool.PEN, isReading = true))
    }

    @Test
    fun aPalmNeverMovesThePageUntilItIsLifted() {
        val guard = PalmGuard()
        guard.touching(listOf(0), 0, penDown = false)
        assertTrue("a finger before writing", guard.mayMove(0))
        guard.touching(listOf(1), 1000, penDown = true)
        guard.penSeen(1000)
        guard.touching(listOf(2), 1100, penDown = false)
        guard.touching(listOf(1, 2, 3), 9000, penDown = false)
        assertFalse("down while writing", guard.mayMove(1))
        assertFalse("down shortly after", guard.mayMove(2))
        assertTrue("a finger much later", guard.mayMove(3))
        guard.lifted(1)
        assertTrue(guard.mayMove(1))
        guard.firstTouch()
        assertTrue(guard.mayMove(2))
    }
}
