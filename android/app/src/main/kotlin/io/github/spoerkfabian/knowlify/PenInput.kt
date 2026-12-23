package io.github.spoerkfabian.knowlify

import android.view.MotionEvent

/** What the user picked in the toolbar. */
enum class Tool { PEN, MARKER, ERASER }

/** What a touch does. */
enum class Role { WRITE, ERASE, MOVE_PAGE }

/**
 * Decides what a pointer does. Only the pen writes: fingers and the palm can never leave a mark.
 * The pen's button, or its rubber end, erases whatever tool is picked.
 */
fun roleOf(toolType: Int, buttons: Int, tool: Tool): Role = when (toolType) {
    MotionEvent.TOOL_TYPE_ERASER -> Role.ERASE
    MotionEvent.TOOL_TYPE_STYLUS -> {
        val button = buttons and (MotionEvent.BUTTON_STYLUS_PRIMARY or MotionEvent.BUTTON_SECONDARY)
        if (tool == Tool.ERASER || button != 0) Role.ERASE else Role.WRITE
    }
    else -> Role.MOVE_PAGE
}

/** Some Samsung tablets use their own numbers for down, up and move while the pen's button is held. */
fun standardAction(actionMasked: Int): Int = when (actionMasked) {
    211 -> MotionEvent.ACTION_DOWN
    212 -> MotionEvent.ACTION_UP
    213 -> MotionEvent.ACTION_MOVE
    else -> actionMasked
}

/** Tells a resting palm from a finger that wants to move the page. */
class PalmGuard {
    private var lastPen = Long.MIN_VALUE / 2

    /** The pen touched the screen or hovered over it at [time] (milliseconds). */
    fun penSeen(time: Long) {
        lastPen = time
    }

    /** Whether fingers may move the page at [time]: not while, or shortly after, writing. */
    fun fingersMayMove(time: Long): Boolean = time - lastPen > PALM_PAUSE_MS

    private companion object {
        const val PALM_PAUSE_MS = 400L
    }
}
