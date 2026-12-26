package io.github.spoerkfabian.knowlify

import io.github.spoerkfabian.knowlify.core.NoteInfo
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

    @Test
    fun foldersContainTheFoldersBelowThem() {
        val notes = listOf("" to "A Plan", "Schule" to "Mathe", "Schule/Kunst" to "Skizze", "Schulen" to "B")
            .map { (folder, title) -> NoteInfo("$folder/$title", title, folder, 0) }
        fun titles(folder: String?, search: String = "") = shownNotes(notes, folder, search).map { it.title }
        assertEquals(4, titles(null).size)
        assertEquals(listOf("A Plan"), titles(""))
        assertEquals(listOf("Mathe", "Skizze"), titles("Schule"))
        assertEquals(listOf("A Plan"), titles(null, "plan a"))
    }
}
