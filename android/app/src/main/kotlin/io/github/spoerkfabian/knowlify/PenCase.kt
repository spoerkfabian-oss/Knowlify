package io.github.spoerkfabian.knowlify

import android.content.SharedPreferences
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit

/** The colours everyone has. */
val COLORS = listOf(0xFF000000, 0xFF1E5BD0, 0xFFD32F2F, 0xFF2E7D32, 0xFFFFC107).map { it.toInt() }

/** How many colours of one's own and favourite pens are kept. */
private const val OWN_COLORS = 3
private const val MAX_FAVORITES = 6

/** The widths to choose from. */
enum class PenSize(val factor: Float) { THIN(0.6f), MEDIUM(1f), THICK(2f) }

/** Colour (`0xAARRGGBB`), width and tip of a pen. */
data class PenLook(val color: Int, val size: PenSize, val nib: Nib = Nib.FOUNTAIN)

/** A pen kept for quick use. */
data class Favorite(val isMarker: Boolean, val look: PenLook) {
    private val kind get() = if (isMarker) "marker" else "pen"

    override fun toString() = "$kind ${hexOf(look.color)} ${look.size.name} ${look.nib.kind}"
}

/** Reads what [Favorite.toString] wrote; null if it is something else. */
fun favoriteOf(text: String): Favorite? {
    val parts = text.split(' ')
    if (parts.size !in 3..4) return null
    val (kind, hex, name) = parts
    val color = colorOf(hex) ?: return null
    val size = PenSize.entries.find { it.name == name } ?: return null
    return Favorite(kind == "marker", PenLook(color, size, nibOf(parts.getOrElse(3) { "" })))
}

/** `#1E5BD0` */
fun hexOf(color: Int): String = "#%06X".format(color and 0xFFFFFF)

/** The colour written as six hexadecimal digits, with or without `#`; null if it is none. */
fun colorOf(hex: String): Int? {
    val digits = hex.trim().removePrefix("#")
    if (digits.length != 6 || !digits.all { it in '0'..'9' || it.lowercaseChar() in 'a'..'f' }) return null
    return 0xFF000000.toInt() or digits.toInt(16)
}

/** [color] in front of the [own] ones, without those that are no longer kept. */
fun withColor(own: List<Int>, color: Int): List<Int> =
    if (color in COLORS) own else (listOf(color) + (own - color)).take(OWN_COLORS)

/** What was picked in the toolbar. Kept for the next note and the next start. */
class PenCase(private val store: SharedPreferences, hasPen: Boolean) {
    /** One finger writes and two move the page. At first only where there is no pen. */
    var fingerWrites by mutableStateOf(store.getBoolean("finger_writes", !hasPen))
        private set

    /** Starts as the pen or marker used last; an eraser in hand would surprise. */
    var tool by mutableStateOf(if (store.getBoolean("marker", false)) Tool.MARKER else Tool.PEN)
        private set

    /** What the lasso copied last; also for other notes. */
    var clipboard: Clipboard? by mutableStateOf(null)
    var pen by mutableStateOf(look("pen", COLORS.first()))
        private set
    var marker by mutableStateOf(look("marker", COLORS.last()))
        private set
    var eraserSize by mutableStateOf(size("eraser_size"))
        private set
    var eraser by mutableStateOf(
        EraserKind(store.getBoolean("eraser_exact", false), store.getBoolean("eraser_marker", false)),
    )
        private set
    var ownColors by mutableStateOf(store.getString("own_colors", "").orEmpty().split(' ').mapNotNull(::colorOf))
        private set

    var favorites by mutableStateOf(store.getString("favorites", "").orEmpty().lines().mapNotNull(::favoriteOf))
        private set

    /** Pen or marker in hand; null = another tool. */
    val inHand: Favorite?
        get() = if (tool == Tool.PEN || tool == Tool.MARKER) Favorite(tool == Tool.MARKER, look) else null

    /** Whether there is room for one more. */
    val canKeep: Boolean get() = favorites.size < MAX_FAVORITES

    private fun size(key: String) = PenSize.entries.find { it.name == store.getString(key, null) } ?: PenSize.MEDIUM

    private fun look(key: String, color: Int) = PenLook(
        store.getInt("${key}_color", color),
        size("${key}_size"),
        nibOf(store.getString("${key}_nib", null).orEmpty()),
    )

    /** The marker if it is in hand, or else the pen. */
    val look: PenLook get() = if (tool == Tool.MARKER) marker else pen

    /** Width of the tool in hand. */
    val size: PenSize get() = if (tool == Tool.ERASER) eraserSize else look.size

    fun letFingerWrite(writes: Boolean) {
        fingerWrites = writes
        store.edit { putBoolean("finger_writes", writes) }
    }

    fun pick(tool: Tool) {
        this.tool = tool
        if (tool == Tool.PEN || tool == Tool.MARKER) store.edit { putBoolean("marker", tool == Tool.MARKER) }
    }

    fun pick(color: Int) = keep(look.copy(color = color))

    fun pick(nib: Nib) = keep(look.copy(nib = nib))

    fun pick(size: PenSize) {
        if (tool == Tool.ERASER) {
            eraserSize = size
            store.edit { putString("eraser_size", size.name) }
        } else {
            keep(look.copy(size = size))
        }
    }

    private fun keep(look: PenLook) {
        val key = if (tool == Tool.MARKER) "marker" else "pen"
        if (tool == Tool.MARKER) marker = look else pen = look
        store.edit {
            putInt("${key}_color", look.color)
            putString("${key}_size", look.size.name)
            putString("${key}_nib", look.nib.kind)
        }
    }

    fun pick(kind: EraserKind) {
        eraser = kind
        store.edit {
            putBoolean("eraser_exact", kind.isExact)
            putBoolean("eraser_marker", kind.onlyMarker)
        }
    }

    /** Takes a favourite pen into the hand. */
    fun pick(favorite: Favorite) {
        pick(if (favorite.isMarker) Tool.MARKER else Tool.PEN)
        keep(favorite.look)
    }

    /** Keeps the pen as a favourite, or no longer. */
    fun toggle(favorite: Favorite) {
        favorites = if (favorite in favorites) favorites - favorite else (favorites + favorite).take(MAX_FAVORITES)
        store.edit { putString("favorites", favorites.joinToString("\n")) }
    }

    fun addColor(color: Int) {
        ownColors = withColor(ownColors, color)
        store.edit { putString("own_colors", ownColors.joinToString(" ", transform = ::hexOf)) }
    }
}
