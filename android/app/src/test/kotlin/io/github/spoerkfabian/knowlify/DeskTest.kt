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
        val pinned = shownNotes(notes, null, "", setOf("Schulen/B")).map { it.title }
        assertEquals(listOf("B", "A Plan", "Mathe", "Skizze"), pinned)
    }

    @Test
    fun pathsFollowARenamedFolder() {
        assertEquals("Uni/a", movedPath("Schule/a", "Schule", "Uni"))
        assertEquals("Uni", movedPath("Schule", "Schule", "Uni"))
        assertEquals("Schulen/a", movedPath("Schulen/a", "Schule", "Uni"))
    }

    @Test
    fun theBinCountsTheDays() {
        val day = 24 * 60 * 60 * 1000L
        assertEquals(30, daysLeft(0, 5))
        assertEquals(29, daysLeft(0, day))
        assertEquals(0, daysLeft(0, 40 * day))
        assertEquals("the clock was set back", 30, daysLeft(5 * day, 0))
    }
}
