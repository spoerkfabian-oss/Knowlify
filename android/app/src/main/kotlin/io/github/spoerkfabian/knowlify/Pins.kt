package io.github.spoerkfabian.knowlify

import android.content.SharedPreferences
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit

private const val PINS = "pins"

/** The [path] after [from] (a note or a folder with everything in it) was renamed to [to]. */
fun movedPath(path: String, from: String, to: String): String = when {
    path == from -> to
    path.startsWith("$from/") -> to + path.substring(from.length)
    else -> path
}

/** The notes kept at the top of the list, by their paths. Known to this device only. */
class Pins(private val store: SharedPreferences) {
    var paths: Set<String> by mutableStateOf(store.getStringSet(PINS, null).orEmpty().toSet())
        private set

    private fun keep(new: Set<String>) {
        paths = new
        store.edit { putStringSet(PINS, new) }
    }

    fun toggle(path: String) = keep(if (path in paths) paths - path else paths + path)

    /** The note or folder [path] was deleted. */
    fun deleted(path: String) = keep(paths.filterNot { it == path || it.startsWith("$path/") }.toSet())

    fun renamed(from: String, to: String) = keep(paths.map { movedPath(it, from, to) }.toSet())
}

private const val FOLDER_COLORS = "folder_colors"

/** Colours of folders, by their paths. Known to this device only. */
class FolderColors(private val store: SharedPreferences) {
    var colors: Map<String, Int> by mutableStateOf(
        store.getStringSet(FOLDER_COLORS, null).orEmpty().mapNotNull { line ->
            colorOf(line.substringBefore(' '))?.let { line.substringAfter(' ') to it }
        }.toMap(),
    )
        private set

    private fun keep(new: Map<String, Int>) {
        colors = new
        store.edit { putStringSet(FOLDER_COLORS, new.map { (path, color) -> "${hexOf(color)} $path" }.toSet()) }
    }

    /** Gives the folder a colour, or takes it away (null). */
    fun set(path: String, color: Int?) = keep(if (color == null) colors - path else colors + (path to color))

    fun deleted(path: String) = keep(colors.filterKeys { it != path && !it.startsWith("$path/") })

    fun renamed(from: String, to: String) = keep(colors.mapKeys { movedPath(it.key, from, to) })
}
