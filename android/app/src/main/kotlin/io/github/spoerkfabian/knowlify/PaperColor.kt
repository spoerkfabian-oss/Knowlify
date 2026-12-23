package io.github.spoerkfabian.knowlify

import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** The brightest ink on dark paper: a soft white that does not glare. */
private const val MAX_LIGHT = 0.93f

/**
 * How ink of the colour [argb] is shown on the paper. On dark paper, dark ink becomes light and keeps
 * its hue, so black writing is white there. The stroke itself keeps the colour it was written with.
 */
fun inkOnPaper(argb: Int, darkPaper: Boolean): Int {
    if (!darkPaper) return argb
    val red = (argb shr 16 and 0xFF) / 255f
    val green = (argb shr 8 and 0xFF) / 255f
    val blue = (argb and 0xFF) / 255f
    val high = max(red, max(green, blue))
    val low = min(red, min(green, blue))
    val light = (high + low) / 2
    if (light >= 0.5f) return argb
    val wanted = min(1 - light, MAX_LIGHT)
    // Same hue and saturation at the new lightness: stretch each part's distance from the middle.
    val stretch = if (light == 0f) 0f else (1 - wanted) / light
    fun part(value: Float) = ((wanted + (value - light) * stretch).coerceIn(0f, 1f) * 255).roundToInt()
    return (argb and 0xFF000000.toInt()) or (part(red) shl 16) or (part(green) shl 8) or part(blue)
}
