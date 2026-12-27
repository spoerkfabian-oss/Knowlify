package io.github.spoerkfabian.knowlify

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconToggleButton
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect

/** The open note: title and steps at the top, the tools below, then the pages. */
@Composable
fun NoteScreen(desk: Desk, open: OpenNote, case: PenCase, dark: Boolean, onDark: (Boolean) -> Unit) {
    var isReading by remember { mutableStateOf(false) }
    var hasSelection by remember { mutableStateOf(false) }
    var canUndo by remember { mutableStateOf(open.sheet.canUndo) }
    var canRedo by remember { mutableStateOf(open.sheet.canRedo) }
    val context = LocalContext.current
    val view = remember {
        fun showSteps() {
            canUndo = open.sheet.canUndo
            canRedo = open.sheet.canRedo
        }
        val view = PenView(context, open.sheet, open.images) {
            showSteps()
            desk.changed()
        }
        view.onSelected = { hasSelection = it }
        open.redraw = {
            showSteps()
            view.refresh()
        }
        view
    }
    BackHandler(onBack = desk::close)
    LifecycleEventEffect(Lifecycle.Event.ON_PAUSE) { desk.saveNow() }
    if (desk.mustDecide) UnsavedDialog(open.state, desk::decide)
    Column(Modifier.safeDrawingPadding()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = desk::close) {
                Icon(painterResource(R.drawable.ic_back), stringResource(R.string.back))
            }
            Column(Modifier.weight(1f)) {
                Text(
                    open.title,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    style = MaterialTheme.typography.titleMedium,
                )
                SaveLine(open.state, desk::saveNow)
            }
            IconToggleButton(isReading, { isReading = it }) {
                Icon(painterResource(R.drawable.ic_read), stringResource(R.string.reading))
            }
            IconButton(onClick = view::undo, enabled = canUndo && !isReading) {
                Icon(painterResource(R.drawable.ic_undo), stringResource(R.string.undo))
            }
            IconButton(onClick = view::redo, enabled = canRedo && !isReading) {
                Icon(painterResource(R.drawable.ic_redo), stringResource(R.string.redo))
            }
            IconButton(onClick = { onDark(!dark) }) {
                Icon(painterResource(R.drawable.ic_dark), stringResource(R.string.dark))
            }
        }
        if (!isReading) Toolbar(
            case,
            dark,
            hasSelection,
            view::changeSelection,
            Modifier.align(Alignment.CenterHorizontally).padding(bottom = 6.dp),
        )
        AndroidView(
            factory = { view },
            modifier = Modifier.weight(1f).fillMaxSize(),
            update = {
                it.isReading = isReading
                it.tool = case.tool
                it.penColor = case.look.color
                it.widthFactor = case.size.factor
                it.eraserKind = case.eraser
                it.darkPaper = dark
            },
        )
    }
}

@Composable
private fun UnsavedDialog(state: SaveState, onAnswer: (leave: Boolean) -> Unit) {
    AlertDialog(
        onDismissRequest = { onAnswer(false) },
        title = { Text(stringResource(R.string.unsaved_title)) },
        text = {
            Text(stringResource(R.string.unsaved_text, (state as? SaveState.Failed)?.reason.orEmpty()))
        },
        confirmButton = { TextButton({ onAnswer(false) }) { Text(stringResource(R.string.stay)) } },
        dismissButton = { TextButton({ onAnswer(true) }) { Text(stringResource(R.string.leave)) } },
    )
}

/** Always one line high, so that the page below never moves while someone writes. */
@Composable
private fun SaveLine(state: SaveState, onRetry: () -> Unit) {
    val failed = state is SaveState.Failed
    Text(
        when (state) {
            SaveState.Saved -> stringResource(R.string.saved)
            SaveState.Unsaved -> stringResource(R.string.unsaved)
            SaveState.Saving -> stringResource(R.string.saving)
            is SaveState.Failed -> stringResource(R.string.not_saved, state.reason)
        },
        Modifier.clickable(enabled = failed, onClickLabel = stringResource(R.string.try_again), onClick = onRetry),
        color = if (failed) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        style = MaterialTheme.typography.labelMedium,
    )
}
