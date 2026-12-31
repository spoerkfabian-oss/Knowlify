package io.github.spoerkfabian.knowlify

import android.content.Context
import android.os.Build
import android.view.InputDevice
import android.view.MotionEvent

/** What the user picked in the toolbar. */
enum class Tool { PEN, MARKER, ERASER, LASSO, TEXT }

/** What a touch does. */
enum class Role { WRITE, ERASE, SELECT, MOVE_PAGE }

/**
 * Decides what a pointer does. Only the pen writes, so that fingers and the palm leave no mark, unless the user
 * lets a finger write ([fingerWrites]): then two fingers move and zoom. The pen's button, or its rubber end, erases
 * whatever tool is picked. While reading, the pen is a finger, too.
 */
fun roleOf(toolType: Int, buttons: Int, tool: Tool, isReading: Boolean = false, fingerWrites: Boolean = false): Role = when {
    isReading -> Role.MOVE_PAGE
    fingerWrites && toolType == MotionEvent.TOOL_TYPE_FINGER -> writingRoleOf(MotionEvent.TOOL_TYPE_STYLUS, 0, tool)
    else -> writingRoleOf(toolType, buttons, tool)
}

/** Whether this device has a pen of its own. Samsung's say so themselves; some without the S Pen name one all the same. */
fun hasPen(context: Context): Boolean = if (Build.MANUFACTURER.equals("samsung", ignoreCase = true)) {
    context.packageManager.hasSystemFeature("com.sec.feature.spen_usp")
} else {
    InputDevice.getDeviceIds().any { InputDevice.getDevice(it)?.supportsSource(InputDevice.SOURCE_STYLUS) == true }
}

private fun writingRoleOf(toolType: Int, buttons: Int, tool: Tool): Role = when (toolType) {
    MotionEvent.TOOL_TYPE_ERASER -> Role.ERASE
    MotionEvent.TOOL_TYPE_STYLUS -> {
        val button = buttons and (MotionEvent.BUTTON_STYLUS_PRIMARY or MotionEvent.BUTTON_SECONDARY)
        when {
            tool == Tool.ERASER || button != 0 -> Role.ERASE
            tool == Tool.TEXT -> Role.MOVE_PAGE
            tool == Tool.LASSO -> Role.SELECT
            else -> Role.WRITE
        }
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

    /** Touches seen during or shortly after writing. They never move the page until they are lifted. */
    private val resting = mutableSetOf<Int>()

    /** The pen touched the screen or hovered over it at [time] (milliseconds). */
    fun penSeen(time: Long) {
        lastPen = time
    }

    /** The first touch after all others were lifted. */
    fun firstTouch() = resting.clear()

    /** These [pointers] touch the screen at [time], while the pen is down or not. */
    fun touching(pointers: List<Int>, time: Long, penDown: Boolean) {
        if (penDown || time - lastPen <= PALM_PAUSE_MS) resting += pointers
    }

    /** The [pointer] left the screen. */
    fun lifted(pointer: Int) {
        resting -= pointer
    }

    /** Whether the [pointer] may move the page. */
    fun mayMove(pointer: Int): Boolean = pointer !in resting

    private companion object {
        const val PALM_PAUSE_MS = 400L
    }
}
