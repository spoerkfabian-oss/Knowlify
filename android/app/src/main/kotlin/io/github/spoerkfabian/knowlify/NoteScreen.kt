package io.github.spoerkfabian.knowlify

import androidx.activity.compose.BackHandler
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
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
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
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

/** The widths to choose from. */
private enum class PenSize(val factor: Float, val dot: Dp, @param:StringRes val label: Int) {
    THIN(0.6f, 6.dp, R.string.thin),
    MEDIUM(1f, 10.dp, R.string.medium),
    THICK(2f, 16.dp, R.string.thick),
}

@StringRes
private fun label(tool: Tool): Int = when (tool) {
    Tool.PEN -> R.string.pen
    Tool.MARKER -> R.string.marker
    Tool.ERASER -> R.string.eraser
}

@DrawableRes
private fun icon(tool: Tool): Int = when (tool) {
    Tool.PEN -> R.drawable.ic_pen
    Tool.MARKER -> R.drawable.ic_marker
    Tool.ERASER -> R.drawable.ic_eraser
}

/** The open note: title and steps at the top, the tools below, then the pages. */
@Composable
fun NoteScreen(desk: Desk, open: OpenNote, dark: Boolean, onDark: (Boolean) -> Unit) {
    var tool by remember { mutableStateOf(Tool.PEN) }
    var color by remember { mutableStateOf(COLORS.first()) }
    var size by remember { mutableStateOf(PenSize.MEDIUM) }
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
            IconButton(onClick = view::undo, enabled = canUndo) {
                Icon(painterResource(R.drawable.ic_undo), stringResource(R.string.undo))
            }
            IconButton(onClick = view::redo, enabled = canRedo) {
                Icon(painterResource(R.drawable.ic_redo), stringResource(R.string.redo))
            }
            IconButton(onClick = { onDark(!dark) }) {
                Icon(painterResource(R.drawable.ic_dark), stringResource(R.string.dark))
            }
        }
        Surface(
            Modifier.align(Alignment.CenterHorizontally).padding(bottom = 6.dp),
            CircleShape,
            MaterialTheme.colorScheme.surfaceContainer,
        ) {
            Row(
                Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                for (choice in Tool.entries) {
                    Choice(stringResource(label(choice)), tool == choice, { tool = choice }) {
                        Icon(painterResource(icon(choice)), null)
                    }
                }
                VerticalDivider(Modifier.size(1.dp, 28.dp))
                for (choice in PenSize.entries) {
                    Choice(stringResource(choice.label), size == choice, { size = choice }) {
                        Box(Modifier.size(choice.dot).background(MaterialTheme.colorScheme.onSurface, CircleShape))
                    }
                }
                VerticalDivider(Modifier.size(1.dp, 28.dp))
                COLORS.forEachIndexed { index, choice ->
                    val shown = Color(inkOnPaper(choice.toArgb(), dark))
                    Choice(stringResource(R.string.color, index + 1), color == choice, { color = choice }) {
                        Box(Modifier.size(24.dp).background(shown, CircleShape))
                    }
                }
            }
        }
        AndroidView(
            factory = { view },
            modifier = Modifier.weight(1f).fillMaxSize(),
            update = {
                it.tool = tool
                it.penColor = color.toArgb()
                it.widthFactor = size.factor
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

/** One of several things to choose from; a ring marks the chosen one. */
@Composable
private fun Choice(name: String, selected: Boolean, onClick: () -> Unit, content: @Composable () -> Unit) {
    val ring = if (selected) MaterialTheme.colorScheme.primary else Color.Transparent
    Box(
        Modifier
            .padding(vertical = 4.dp)
            .size(44.dp)
            .clip(CircleShape)
            .selectable(selected = selected, onClick = onClick)
            .border(2.dp, ring, CircleShape)
            .semantics { contentDescription = name },
        Alignment.Center,
    ) {
        content()
    }
}
