package io.github.spoerkfabian.knowlify

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PaperColorTest {
    private val black = 0xFF000000.toInt()

    @Test
    fun lightPaperShowsInkAsWritten() {
        assertEquals(black, inkOnPaper(black, darkPaper = false))
    }

    @Test
    fun blackInkIsReadableOnDarkPaper() {
        assertEquals(0xFFEDEDED.toInt(), inkOnPaper(black, darkPaper = true))
        assertEquals("the marker stays see-through", 0x70EDEDED, inkOnPaper(0x70000000, darkPaper = true))
    }

    @Test
    fun darkColorsGetLighterButKeepTheirHue() {
        val green = inkOnPaper(0xFF2E7D32.toInt(), darkPaper = true)
        val (r, g, b) = listOf(green shr 16 and 0xFF, green shr 8 and 0xFF, green and 0xFF)
        assertTrue("$r $g $b", g > 0x7D && g > r && g > b)
        val yellow = 0xFFFFC107.toInt()
        assertEquals(yellow, inkOnPaper(yellow, darkPaper = true))
    }
}
