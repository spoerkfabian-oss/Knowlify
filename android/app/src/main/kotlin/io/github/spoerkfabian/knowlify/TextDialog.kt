package io.github.spoerkfabian.knowlify

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.FilterChip
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import io.github.spoerkfabian.knowlify.core.PageText

/** Sizes of typed text in 1/100 mm. */
enum class TextSize(val size: UInt, @param:StringRes val label: Int) {
    SMALL(420u, R.string.small),
    MEDIUM(560u, R.string.medium_size),
    LARGE(900u, R.string.large),
}

/** Size of the letters and height of a line. */
class TextStyle(val size: UInt, val line: UInt?)

/** Text of this [size] on paper whose lines are [spacing] apart (0 = no lines) stands on every line or every second one. */
fun textStyle(size: TextSize, spacing: UInt): TextStyle {
    val least = size.size * 5u / 4u
    return TextStyle(size.size, if (spacing == 0u) null else (least + spacing - 1u) / spacing * spacing)
}

private val BOXES = listOf(OPEN_BOX, TICKED_BOX)

/** Goes on with a check list: after Enter in a line with a box, the next line gets one, too. */
fun continueList(old: TextFieldValue, new: TextFieldValue): TextFieldValue {
    val at = new.selection.start
    val isEnter = new.text.length == old.text.length + 1 && at > 0 && new.text[at - 1] == '\n' &&
        old.text == new.text.removeRange(at - 1, at)
    if (!isEnter) return new
    val line = new.text.substring(0, at - 1).substringAfterLast('\n')
    if (line.firstOrNull() !in BOXES) return new
    if (line.drop(1).isBlank()) {
        // Enter in an empty line ends the list.
        val start = at - 1 - line.length
        return TextFieldValue(new.text.removeRange(start, at), TextRange(start))
    }
    return TextFieldValue(new.text.replaceRange(at, at, "$OPEN_BOX "), TextRange(at + 2))
}

/** Puts a box in front of the line with the cursor, or takes it away. */
fun toggleBox(value: TextFieldValue): TextFieldValue {
    val at = value.selection.start
    val start = value.text.lastIndexOf('\n', at - 1) + 1
    val hasBox = value.text.getOrNull(start) in BOXES
    if (hasBox) {
        val end = if (value.text.getOrNull(start + 1) == ' ') start + 2 else start + 1
        return TextFieldValue(value.text.removeRange(start, end), TextRange(maxOf(start, at - (end - start))))
    }
    return TextFieldValue(value.text.replaceRange(start, start, "$OPEN_BOX "), TextRange(at + 2))
}

/** Lets the user type [start]. Whatever closes the dialog keeps the text; only "Cancel" throws it away. */
@Composable
fun TextDialog(start: PageText, spacing: UInt, onCancel: () -> Unit, onDone: (PageText) -> Unit) {
    var value by remember { mutableStateOf(TextFieldValue(start.text, TextRange(start.text.length))) }
    var size by remember { mutableStateOf(TextSize.entries.find { it.size == start.size }) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    fun done() {
        val style = size?.takeIf { it.size != start.size }?.let { textStyle(it, spacing) }
        onDone(start.copy(text = value.text, size = style?.size ?: start.size, line = if (style != null) style.line else start.line))
    }
    LifecycleEventEffect(Lifecycle.Event.ON_PAUSE) { done() }
    AlertDialog(
        onDismissRequest = ::done,
        title = { Text(stringResource(R.string.text)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value,
                    { value = continueList(value, it) },
                    Modifier.fillMaxWidth().focusRequester(focus),
                    minLines = 4,
                    maxLines = 12,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    for (choice in TextSize.entries) {
                        FilterChip(size == choice, { size = choice }, { Text(stringResource(choice.label)) })
                    }
                    TextButton({ value = toggleBox(value) }) { Text("$OPEN_BOX " + stringResource(R.string.check_box)) }
                }
            }
        },
        confirmButton = { TextButton(::done) { Text(stringResource(R.string.ok)) } },
        dismissButton = { TextButton(onCancel) { Text(stringResource(R.string.cancel)) } },
    )
}
