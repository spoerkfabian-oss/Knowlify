package io.github.spoerkfabian.knowlify

import org.junit.Assert.assertEquals
import org.junit.Test

class LassoTest {
    @Test
    fun aCopyStaysOnThePage() {
        assertEquals(30f to 30f, copyShift(right = 500f, bottom = 500f, pageHeight = 1414f))
        assertEquals("at the right edge", 10f to 30f, copyShift(990f, 500f, 1414f))
        assertEquals("beyond it", 0f to 30f, copyShift(1020f, 500f, 1414f))
        assertEquals("at the lower edge", 30f to -30f, copyShift(500f, 1400f, 1414f))
        assertEquals("a page that grows", 30f to 30f, copyShift(500f, 9000f, null))
    }
}
