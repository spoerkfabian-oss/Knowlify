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
