package io.github.spoerkfabian.knowlify

import androidx.ink.strokes.Stroke
import io.github.spoerkfabian.knowlify.core.PageChange
import io.github.spoerkfabian.knowlify.core.PenNote

private val ORDER = compareBy<Written>({ it.at }, { it.id })

/**
 * The strokes of an open note, ready to be drawn. The note itself, with undo and redo, is kept by the
 * Rust core; every change goes there first. Used on the main thread only.
 */
class Sheet(private val note: PenNote, strokes: List<Written>) {
    private val content = strokes.toMutableList()

    /** The strokes from bottom to top. */
    val items: List<Written> get() = content
    val canUndo: Boolean get() = note.canUndo()
    val canRedo: Boolean get() = note.canRedo()

    fun add(stroke: Stroke, isMarker: Boolean) {
        val kept = note.add(stroke.toFile(isMarker), System.currentTimeMillis())
        content += Written(kept.id, kept.at, stroke, isMarker)
    }

    fun remove(items: Set<Written>) {
        if (items.isEmpty()) return
        note.erase(items.map { it.id })
        content.removeAll(items)
    }

    fun undo() = apply(note.undo())

    fun redo() = apply(note.redo())

    /** Takes over the note's strokes after another device's were added. */
    fun reload() {
        val known = content.associateBy { it.id }
        val now = note.strokes().map { known[it.id] ?: it.toWritten() }
        content.clear()
        content += now
    }

    private fun apply(change: PageChange) {
        val gone = change.removed.toSet()
        if (gone.isNotEmpty()) content.removeAll { it.id in gone }
        if (change.added.isNotEmpty()) {
            content += change.added.map { it.toWritten() }
            content.sortWith(ORDER)
        }
    }
}
