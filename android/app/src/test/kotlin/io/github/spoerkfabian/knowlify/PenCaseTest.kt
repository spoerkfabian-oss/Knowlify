package io.github.spoerkfabian.knowlify

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PenCaseTest {
    @Test
    fun colorCodesAreReadAndWritten() {
        assertEquals(0xFF1E5BD0.toInt(), colorOf(" #1e5bD0"))
        assertEquals(0xFF00000A.toInt(), colorOf("00000A"))
        assertEquals("#00000A", hexOf(0xFF00000A.toInt()))
        for (wrong in listOf("", "#", "12345", "1234567", "12345G", "+12345", "-12345")) assertNull(wrong, colorOf(wrong))
    }

    @Test
    fun favoritePensAreReadAsWritten() {
        val pen = Favorite(isMarker = true, PenLook(0xFFFFC107.toInt(), 100))
        assertEquals(pen, favoriteOf(pen.toString()))
        val pencil = Favorite(isMarker = false, PenLook(0xFF000000.toInt(), 1, Nib.PENCIL))
        assertEquals(pencil, favoriteOf(pencil.toString()))
        val old = Favorite(isMarker = false, PenLook(0xFF000000.toInt(), 18))
        assertEquals("kept by an older version", old, favoriteOf("pen #000000 THIN"))
        for (wrong in listOf("", "pen", "pen #FFC107 HUGE", "pen yellow THIN", "pen #FFC107 0", "pen #FFC107 101")) assertNull(wrong, favoriteOf(wrong))
    }

    @Test
    fun theNewestOwnColorsAreKept() {
        assertEquals((8 downTo 1).toList(), withColor((7 downTo 0).toList(), 8))
        assertEquals(listOf(1, 3, 2), withColor(listOf(3, 2, 1), 1))
        assertEquals("everyone has black", listOf(3), withColor(listOf(3), PALETTES[0][0]))
    }
}
