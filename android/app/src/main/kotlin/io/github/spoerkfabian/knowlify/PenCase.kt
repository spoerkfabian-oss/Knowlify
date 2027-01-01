package io.github.spoerkfabian.knowlify

import android.content.SharedPreferences
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit

private fun colors(vararg rgb: Int) = rgb.map { 0xFF000000.toInt() or it }

/** The colours everyone has, page by page. */
val PALETTES = listOf(
    colors(0x000000, 0xD32F2F, 0xFF9800, 0xFFC107, 0x2E7D32, 0x26C6DA, 0x1E5BD0, 0x8E24AA),
    colors(0x616161, 0xE91E63, 0xBF360C, 0xCDDC39, 0x00897B, 0x0097A7, 0x3D5AFE, 0xA1887F),
    colors(0x9E9E9E, 0xF48FB1, 0xFFAB91, 0xFFF59D, 0xA5D6A7, 0x80DEEA, 0x90CAF9, 0xCE93D8),
    colors(0x37474F, 0x7F0000, 0x8D4E00, 0x827717, 0x1B5E20, 0x004D40, 0x0D2C6C, 0x4A148C),
)
private val COLORS = PALETTES.flatten()
private val MARKER_COLOR = PALETTES[0][3]

/** The colours next to the tools at first. */
private val QUICK_COLORS = listOf(PALETTES[0][0], PALETTES[0][6], PALETTES[0][1])

/** How many colours of one's own and favourite pens are kept. */
private const val OWN_COLORS = 8
private const val MAX_FAVORITES = 6

/** The widths to choose from, and the usual one. */
val WIDTHS = 1..100
const val USUAL_WIDTH = 30

/** The width written as a number, or as older versions wrote it; null if it is something else. */
fun widthOf(text: String): Int? = when (text) {
    "THIN" -> 18
    "MEDIUM" -> USUAL_WIDTH
    "THICK" -> 60
    else -> text.toIntOrNull()?.takeIf { it in WIDTHS }
}

/** Colour (`0xAARRGGBB`), width and tip of a pen. */
data class PenLook(val color: Int, val width: Int, val nib: Nib = Nib.FOUNTAIN)

/** A pen kept for quick use. */
data class Favorite(val isMarker: Boolean, val look: PenLook) {
    private val kind get() = if (isMarker) "marker" else "pen"

    override fun toString() = "$kind ${hexOf(look.color)} ${look.width} ${look.nib.kind}"
}

/** Reads what [Favorite.toString] wrote; null if it is something else. */
fun favoriteOf(text: String): Favorite? {
    val parts = text.split(' ')
    if (parts.size !in 3..4) return null
    val (kind, hex, width) = parts
    val color = colorOf(hex) ?: return null
    return Favorite(kind == "marker", PenLook(color, widthOf(width) ?: return null, nibOf(parts.getOrElse(3) { "" })))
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
    var marker by mutableStateOf(look("marker", MARKER_COLOR))
        private set
    var eraserWidth by mutableIntStateOf(width("eraser_size"))
        private set
    var eraser by mutableStateOf(
        EraserKind(store.getBoolean("eraser_exact", false), store.getBoolean("eraser_marker", false)),
    )
        private set
    var ownColors by mutableStateOf(store.getString("own_colors", "").orEmpty().split(' ').mapNotNull(::colorOf))
        private set

    var favorites by mutableStateOf(store.getString("favorites", "").orEmpty().lines().mapNotNull(::favoriteOf))
        private set

    /** The colours next to the tools. */
    var quickColors by mutableStateOf(
        store.getString("quick_colors", "").orEmpty().split(' ').mapNotNull(::colorOf)
            .takeIf { it.size == QUICK_COLORS.size } ?: QUICK_COLORS,
    )
        private set

    /** Every stroke of pen and marker becomes a straight line. */
    var isStraight by mutableStateOf(false)

    /** Pen or marker in hand; null = another tool. */
    val inHand: Favorite?
        get() = if (tool == Tool.PEN || tool == Tool.MARKER) Favorite(tool == Tool.MARKER, look) else null

    /** Whether there is room for one more. */
    val canKeep: Boolean get() = favorites.size < MAX_FAVORITES

    private fun width(key: String) = widthOf(store.getString(key, null).orEmpty()) ?: USUAL_WIDTH

    private fun look(key: String, color: Int) = PenLook(
        store.getInt("${key}_color", color),
        width("${key}_size"),
        nibOf(store.getString("${key}_nib", null).orEmpty()),
    )

    /** The marker if it is in hand, or else the pen. */
    val look: PenLook get() = if (tool == Tool.MARKER) marker else pen

    /** Width of the tool in hand. */
    val width: Int get() = if (tool == Tool.ERASER) eraserWidth else look.width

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

    fun pickWidth(width: Int) {
        if (tool == Tool.ERASER) {
            eraserWidth = width
            store.edit { putString("eraser_size", "$width") }
        } else {
            keep(look.copy(width = width))
        }
    }

    private fun keep(look: PenLook) {
        val key = if (tool == Tool.MARKER) "marker" else "pen"
        if (tool == Tool.MARKER) marker = look else pen = look
        store.edit {
            putInt("${key}_color", look.color)
            putString("${key}_size", "${look.width}")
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

    /** Puts another colour in the place of the one at [index] next to the tools. */
    fun setQuickColor(index: Int, color: Int) {
        quickColors = quickColors.toMutableList().also { it[index] = color }
        store.edit { putString("quick_colors", quickColors.joinToString(" ", transform = ::hexOf)) }
    }

    fun addColor(color: Int) {
        ownColors = withColor(ownColors, color)
        store.edit { putString("own_colors", ownColors.joinToString(" ", transform = ::hexOf)) }
    }
}
