package io.github.spoerkfabian.knowlify

import androidx.activity.compose.BackHandler
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect

private val COLORS = listOf(
    Color.Black,
    Color(0xFF1E5BD0),
    Color(0xFFD32F2F),
    Color(0xFF2E7D32),
    Color(0xFFFFC107),
)

@StringRes
private fun label(tool: Tool): Int = when (tool) {
    Tool.PEN -> R.string.pen
    Tool.MARKER -> R.string.marker
    Tool.ERASER -> R.string.eraser
}

/** The open note with its tools. */
@Composable
fun NoteScreen(desk: Desk, open: OpenNote, dark: Boolean, onDark: (Boolean) -> Unit) {
    var tool by remember { mutableStateOf(Tool.PEN) }
    var color by remember { mutableStateOf(COLORS.first()) }
    var canUndo by remember { mutableStateOf(open.sheet.canUndo) }
    var canRedo by remember { mutableStateOf(open.sheet.canRedo) }
    val context = LocalContext.current
    val view = remember {
        fun showSteps() {
            canUndo = open.sheet.canUndo
            canRedo = open.sheet.canRedo
        }
        val view = PenView(context, open.sheet) {
            showSteps()
            desk.changed()
        }
        open.redraw = {
            showSteps()
            view.refresh()
        }
        view
    }
    val close = {
        view.finishWriting()
        desk.close()
    }
    BackHandler(onBack = close)
    LifecycleEventEffect(Lifecycle.Event.ON_PAUSE) {
        view.finishWriting()
        desk.saveNow()
    }
    Column(Modifier.safeDrawingPadding()) {
        Row(
            Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val back = stringResource(R.string.back)
            TextButton(onClick = close, Modifier.semantics { contentDescription = back }) {
                Text("‹ " + stringResource(R.string.notes))
            }
            for (choice in Tool.entries) {
                FilterChip(
                    selected = tool == choice,
                    onClick = { tool = choice },
                    label = { Text(stringResource(label(choice))) },
                )
            }
            COLORS.forEachIndexed { index, choice ->
                val shown = Color(inkOnPaper(choice.toArgb(), dark))
                ColorDot(stringResource(R.string.color, index + 1), shown, color == choice) {
                    color = choice
                }
            }
            TextButton(onClick = view::undo, enabled = canUndo) { Text(stringResource(R.string.undo)) }
            TextButton(onClick = view::redo, enabled = canRedo) { Text(stringResource(R.string.redo)) }
            FilterChip(
                selected = dark,
                onClick = { onDark(!dark) },
                label = { Text(stringResource(R.string.dark)) },
            )
            val state = open.state
            Text(
                when (state) {
                    SaveState.Saved -> stringResource(R.string.saved)
                    SaveState.Unsaved -> stringResource(R.string.unsaved)
                    SaveState.Saving -> stringResource(R.string.saving)
                    is SaveState.Failed -> stringResource(R.string.not_saved, state.reason)
                },
                color = if (state is SaveState.Failed) MaterialTheme.colorScheme.error else Color.Unspecified,
                style = MaterialTheme.typography.labelMedium,
            )
            if (state is SaveState.Failed) {
                TextButton(onClick = desk::saveNow) { Text(stringResource(R.string.try_again)) }
            }
        }
        AndroidView(
            factory = { view },
            modifier = Modifier.weight(1f).fillMaxSize(),
            update = {
                it.tool = tool
                it.penColor = color.toArgb()
                it.darkPaper = dark
            },
        )
    }
}

@Composable
private fun ColorDot(name: String, color: Color, selected: Boolean, onClick: () -> Unit) {
    val ring = if (selected) MaterialTheme.colorScheme.primary else Color.Transparent
    Box(
        Modifier
            .size(44.dp)
            .clip(CircleShape)
            .selectable(selected = selected, onClick = onClick)
            .border(3.dp, ring, CircleShape)
            .padding(8.dp)
            .background(color, CircleShape)
            .semantics { contentDescription = name },
    )
}
