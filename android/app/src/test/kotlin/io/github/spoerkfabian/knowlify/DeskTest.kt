package io.github.spoerkfabian.knowlify

import java.util.Date
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class DeskTest {
    @Test
    fun savesAfterAPauseButNeverLaterThanTenSeconds() {
        assertEquals(2_000, saveDelay(0))
        assertEquals(2_000, saveDelay(7_000))
        assertEquals(500, saveDelay(9_500))
        assertEquals(0, saveDelay(60_000))
    }

    @Test
    fun newNotesAreNamedAfterTheTime() {
        val name = newNoteName(Date(0))
        assertTrue(name, Regex("""19(69|70)-\d\d-\d\d \d\d\.\d\d""").matches(name))
    }
}
