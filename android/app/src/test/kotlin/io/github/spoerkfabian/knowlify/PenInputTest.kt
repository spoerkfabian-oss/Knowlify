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
        assertEquals(Role.ERASE, roleOf(pen, MotionEvent.BUTTON_STYLUS_PRIMARY, Tool.PEN))
        assertEquals(Role.ERASE, roleOf(MotionEvent.TOOL_TYPE_ERASER, 0, Tool.PEN))
    }

    @Test
    fun aPalmRightAfterWritingDoesNotMoveThePage() {
        val guard = PalmGuard()
        assertTrue(guard.fingersMayMove(0))
        guard.penSeen(1000)
        assertFalse(guard.fingersMayMove(1100))
        assertTrue(guard.fingersMayMove(2000))
    }
}
