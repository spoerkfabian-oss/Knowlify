package io.github.spoerkfabian.knowlify

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PdfExportTest {
    @Test
    fun aLongPageIsCutBetweenItsLines() {
        assertEquals(listOf(Slice(0f, 1400f)), slices(0f, 40f))
        assertEquals(listOf(Slice(0f, 1400f), Slice(1400f, 2800f)), slices(1401f, 40f))
        assertEquals(listOf(Slice(0f, ENDLESS_HEIGHT)), slices(ENDLESS_HEIGHT, 0f))
    }

    @Test
    fun manyPicturesShareTheMemory() {
        assertEquals(2048, pictureSide(3))
        assertEquals(1158, pictureSide(100))
        assertNull(pictureSide(1000))
    }
}
