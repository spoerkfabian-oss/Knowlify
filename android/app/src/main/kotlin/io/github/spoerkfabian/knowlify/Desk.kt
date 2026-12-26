package io.github.spoerkfabian.knowlify

import android.graphics.Bitmap
import android.os.SystemClock
import android.util.LruCache
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.spoerkfabian.knowlify.core.NoteInfo
import io.github.spoerkfabian.knowlify.core.NoteList
import io.github.spoerkfabian.knowlify.core.NotesFolder
import io.github.spoerkfabian.knowlify.core.PenNote
import io.github.spoerkfabian.knowlify.core.Problem
import java.io.File
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Saved this long after the last stroke, but at the latest [MAX_WAIT_MS] after the first. */
private const val PAUSE_MS = 2_000L
private const val MAX_WAIT_MS = 10_000L
private const val MAX_PREVIEWS = 80

/** How long until the next save if the first change is [unsavedFor] milliseconds old. */
fun saveDelay(unsavedFor: Long): Long = (MAX_WAIT_MS - unsavedFor).coerceIn(0, PAUSE_MS)

/** Whether an open note is in its file. */
sealed interface SaveState {
    data object Saved : SaveState
    data object Unsaved : SaveState
    data object Saving : SaveState
    data class Failed(val reason: String) : SaveState
}

/** The note on the screen. */
class OpenNote(val note: PenNote, val sheet: Sheet, val images: Images) {
    var title by mutableStateOf(note.title())
    var state: SaveState by mutableStateOf(SaveState.Saved)

    /** Draws the page again; set by the page that shows this note. */
    var redraw: () -> Unit = {}
}

/**
 * The app's state: the list of notes and the open one. Lives as long as the app, so nothing is lost when
 * the window is made anew. Used on the main thread; files are only touched on [files], one job at a time.
 */
class Desk(
    private val scope: CoroutineScope,
    private val files: CoroutineDispatcher,
    /** Draws the previews, so saving never waits for them. */
    private val drawing: CoroutineDispatcher,
    /** For files that are only needed for a moment. */
    private val cache: File,
) {
    private var folder: NotesFolder? by mutableStateOf(null)

    /** The notes folder is open. */
    val isReady: Boolean get() = folder != null

    /** Null until the folder was read once. */
    var list: NoteList? by mutableStateOf(null)
        private set
    var open: OpenNote? by mutableStateOf(null)
        private set

    /** A note is being opened or closed. */
    var isBusy by mutableStateOf(false)
        private set
    var problem: String? by mutableStateOf(null)
        private set

    /** The open note cannot be saved, and the user wants to leave it. */
    var mustDecide by mutableStateOf(false)
        private set

    /** The folder shown in the list; null = all notes, empty = notes outside of folders. */
    var shownFolder: String? by mutableStateOf(null)
    var search by mutableStateOf("")

    private val previews = LruCache<String, Bitmap>(MAX_PREVIEWS)

    private var timer: Job? = null
    private var unsavedSince: Long? = null

    /** Uses the notes in [path]. */
    fun start(path: File) = work {
        folder = withContext(files) { NotesFolder.open(path.path) }
        readList()
    }

    /** Looks for notes that came or went. Does not keep the user from opening one meanwhile. */
    fun refresh() {
        scope.launch { readList() }
    }

    private suspend fun readList() {
        val folder = folder ?: return
        list = withContext(files) { folder.penNotes() }
    }

    /** Makes a note in the shown folder. */
    fun create(name: String) {
        val folder = shownFolder.orEmpty()
        show { it.createPenNote(if (folder.isEmpty()) name else "$folder/$name") }
    }

    fun open(path: String) = show { it.openPenNote(path) }

    private fun show(get: (NotesFolder) -> PenNote) = work {
        val folder = folder ?: return@work
        if (open != null) return@work
        lateinit var opened: OpenNote
        val (note, sheet) = withContext(files) {
            val note = get(folder)
            val sheet = Sheet(note)
            for (written in sheet.items) written.box // Takes a while for long notes, so not on the main thread.
            note to sheet
        }
        val images = Images(ImageReader(note, cache)) { opened.redraw() }
        opened = OpenNote(note, sheet, images)
        open = opened
    }

    /** A small picture of the note; null if it cannot be opened. */
    suspend fun preview(note: NoteInfo, dark: Boolean): Bitmap? {
        val key = "${note.path} ${note.modified} $dark"
        previews.get(key)?.let { return it }
        val folder = folder ?: return null
        val drawn = withContext(drawing) {
            try {
                drawPreview(folder.openPenNote(note.path), cache, dark)
            } catch (_: Problem) {
                null // Opening the note tells why.
            }
        }
        if (drawn != null) previews.put(key, drawn)
        return drawn
    }

    /** Something was written or erased: saves it soon. */
    fun changed() {
        val note = open ?: return
        if (!note.note.isUnsaved()) return
        if (note.state !is SaveState.Failed) note.state = SaveState.Unsaved
        val now = SystemClock.uptimeMillis()
        val since = unsavedSince ?: now.also { unsavedSince = it }
        timer?.cancel()
        timer = scope.launch {
            delay(saveDelay(now - since))
            // On its own, so the next stroke does not cancel a save that has begun.
            scope.launch { save(note) }
        }
    }

    /** Saves at once, for example because the app is left. */
    fun saveNow() {
        open?.let { scope.launch { save(it) } }
    }

    /** Whether everything is in the file now. */
    private suspend fun save(open: OpenNote): Boolean {
        timer?.cancel()
        unsavedSince = null
        if (!open.note.isUnsaved()) return true
        open.state = SaveState.Saving
        try {
            val moreStrokes = withContext(files) { open.note.save() }
            if (moreStrokes) {
                open.sheet.reload()
                open.redraw()
            }
        } catch (e: Problem) {
            open.state = SaveState.Failed(e.message.orEmpty())
            return false
        }
        open.title = open.note.title()
        open.state = if (open.note.isUnsaved()) SaveState.Unsaved else SaveState.Saved
        return true
    }

    /** Back to the list, but only once everything is saved. If that fails, the user is asked. */
    fun close() = work {
        val note = open ?: return@work
        if (!save(note)) {
            mustDecide = true
        } else if (!note.note.isUnsaved()) {
            leave(note)
        }
    }

    /** The user's answer: leaves the note although not everything is in its file, or stays. */
    fun decide(leave: Boolean) {
        mustDecide = false
        if (leave) open?.let(::leave)
    }

    private fun leave(note: OpenNote) {
        timer?.cancel()
        unsavedSince = null
        note.images.close()
        open = null
        refresh()
    }

    /** Runs one job at a time; what is tapped meanwhile is ignored. */
    private fun work(job: suspend () -> Unit) {
        if (isBusy) return
        isBusy = true
        problem = null
        scope.launch {
            try {
                job()
            } catch (e: Problem) {
                problem = e.message
            } finally {
                isBusy = false
            }
        }
    }
}
