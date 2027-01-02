package io.github.spoerkfabian.knowlify

import io.github.spoerkfabian.knowlify.core.NoteInfo
import java.time.ZonedDateTime
import java.util.Date
import java.util.Locale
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
    fun aFolderShowsOnlyItsOwnNotes() {
        val notes = listOf("" to "A Plan", "Schule" to "Mathe", "Schule/Kunst" to "Skizze", "Schulen" to "B")
            .map { (folder, title) -> NoteInfo("$folder/$title", title, folder, 0) }
        fun titles(folder: String?, search: String = "") = shownNotes(notes, folder, search).map { it.title }
        assertEquals(4, titles(null).size)
        assertEquals(listOf("A Plan"), titles(""))
        assertEquals(listOf("Mathe"), titles("Schule"))
        assertEquals("the search looks everywhere", listOf("A Plan"), titles("Schule", "plan a"))
        assertEquals(2, countIn(notes, "Schule"))
        assertEquals(4, countIn(notes, ""))
        val pinned = shownNotes(notes, null, "", setOf("Schulen/B")).map { it.title }
        assertEquals(listOf("B", "A Plan", "Mathe", "Skizze"), pinned)
    }

    @Test
    fun notesAreSortedAsTheUserLikes() {
        val notes = listOf("b" to 2L, "Zoo" to 3L, "Ärger" to 1L, "Arm" to 4L).map { (title, time) -> NoteInfo(title, title, "", time) }
        fun titles(sorting: Sorting) = shownNotes(notes, null, "", setOf("b"), sorting).map { it.title }
        assertEquals(listOf("b", "Arm", "Zoo", "Ärger"), titles(Sorting.NEWEST))
        assertEquals(listOf("b", "Ärger", "Zoo", "Arm"), titles(Sorting.OLDEST))
        assertEquals(listOf("b", "Ärger", "Arm", "Zoo"), titles(Sorting.TITLE))
    }

    @Test
    fun theTreeShowsWhatIsOpen() {
        val folders = listOf("Schule", "Schule/Kunst", "Schule/Kunst/Alt", "Spiele")
        assertEquals(listOf("Schule", "Spiele"), innerFolders(folders, ""))
        assertEquals(listOf("Schule/Kunst"), innerFolders(folders, "Schule"))
        assertEquals(listOf("Schule", "Spiele"), visibleFolders(folders, emptyList()))
        assertEquals(listOf("Schule", "Schule/Kunst", "Spiele"), visibleFolders(folders, listOf("Schule")))
        assertEquals("Schule/Kunst", outerFolder("Schule/Kunst/Alt"))
        assertEquals("", outerFolder("Schule"))
    }

    @Test
    fun aStraightenedStrokeKeepsItsEnds() {
        val log = PointLog(1f)
        for (x in 1..5) log.add(x.toFloat(), 2f * x, 1f, x.toLong())
        val points = log.toByteArray()
        val straight = straightened(points)
        assertEquals(32, straight.size)
        assertEquals(points.take(16) + points.takeLast(16), straight.toList())
        assertEquals("a dot stays", 16, straightened(points.copyOf(16)).size)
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

    @Test
    fun datesAreAsShortAsPossible() {
        fun date(time: String) =
            shortDate(ZonedDateTime.parse("$time:00Z"), ZonedDateTime.parse("2026-12-31T19:00:00Z"), Locale.ENGLISH)
        assertEquals("08:05", date("2026-12-31T08:05"))
        assertEquals("2 Mar", date("2026-03-02T08:05"))
        assertEquals("31 Dec 2025", date("2025-12-31T19:00"))
    }
}
