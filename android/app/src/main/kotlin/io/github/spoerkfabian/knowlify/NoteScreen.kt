package io.github.spoerkfabian.knowlify

import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import io.github.spoerkfabian.knowlify.core.PageSize
import io.github.spoerkfabian.knowlify.core.PageText

/** Width of an inserted picture as a part of the page's. */
private const val PICTURE_PART = 0.6f

/** Windows less wide than this show their buttons in two rows. */
private val NARROW = 600.dp

/** The open note: title and steps at the top, the tools below, then the pages. */
@Composable
fun NoteScreen(desk: Desk, open: OpenNote, case: PenCase, dark: Boolean, onDark: (Boolean) -> Unit) {
    var writing by remember { mutableStateOf<Pair<String, PageText>?>(null) }
    var isReading by remember { mutableStateOf(false) }
    var hasSelection by remember { mutableStateOf(false) }
    var isDarkPage by remember { mutableStateOf(dark) }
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
        view.onDarkPage = { isDarkPage = it }
        view.onText = { page, text -> writing = page to text }
        open.redraw = {
            showSteps()
            view.refresh()
        }
        view
    }
    BackHandler(onBack = desk::close)
    val pickPicture = rememberLauncherForActivityResult(PickVisualMedia()) { uri ->
        if (uri != null) insertPicture(desk, view, uri) { case.pick(Tool.LASSO) }
    }
    val pickPdf = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) insertPdf(desk, view, uri)
    }
    writing?.let { (page, text) ->
        val spacing = open.sheet.pages.find { it.id == page }?.info?.spacing ?: 0u
        TextDialog(text, spacing, { writing = null }) { new ->
            writing = null
            if (new != text) {
                view.change { putText(page, new, System.currentTimeMillis()) }
                desk.saveNow() // The app may be about to be left.
            }
        }
    }
    desk.problem?.let { ProblemDialog(it, desk::forgetProblem) }
    LifecycleEventEffect(Lifecycle.Event.ON_PAUSE) { desk.saveNow() }
    if (desk.mustDecide) UnsavedDialog(open.state, desk::decide)
    Column(Modifier.safeDrawingPadding()) {
        val tools: @Composable () -> Unit = {
            if (!isReading) {
                IconToggleButton(case.fingerWrites, case::letFingerWrite) {
                    Icon(painterResource(R.drawable.ic_finger), stringResource(R.string.finger_writes))
                }
                PageMenu(view)
                IconMenu(
                    R.drawable.ic_add,
                    R.string.insert,
                    listOf(
                        R.string.picture to { pickPicture.launch(PickVisualMediaRequest(PickVisualMedia.ImageOnly)) },
                        R.string.pdf to { pickPdf.launch(arrayOf("application/pdf")) },
                    ),
                )
            }
            IconMenu(
                R.drawable.ic_share,
                R.string.share,
                listOf(
                    R.string.share_pdf to { desk.export("", open.title, ExportKind.PDF) },
                    R.string.share_samsung to { desk.export("", open.title, ExportKind.SAMSUNG) },
                ),
            )
            IconToggleButton(isReading, { isReading = it }) {
                Icon(painterResource(R.drawable.ic_read), stringResource(R.string.reading))
            }
            IconButton(onClick = { onDark(!dark) }) {
                Icon(painterResource(R.drawable.ic_dark), stringResource(R.string.dark))
            }
        }
        // A phone has no room for everything in one row.
        val isNarrow = LocalWindowInfo.current.containerSize.width < with(LocalDensity.current) { NARROW.toPx() }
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
            if (!isNarrow) tools()
            IconButton(onClick = view::undo, enabled = canUndo && !isReading) {
                Icon(painterResource(R.drawable.ic_undo), stringResource(R.string.undo))
            }
            IconButton(onClick = view::redo, enabled = canRedo && !isReading) {
                Icon(painterResource(R.drawable.ic_redo), stringResource(R.string.redo))
            }
        }
        if (isNarrow) {
            Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), Arrangement.SpaceBetween) { tools() }
        }
        if (!isReading) Toolbar(
            case,
            isDarkPage,
            hasSelection,
            view,
            Modifier.align(Alignment.CenterHorizontally).padding(bottom = 6.dp),
        )
        AndroidView(
            factory = { view },
            modifier = Modifier.weight(1f).fillMaxSize(),
            update = {
                it.isReading = isReading
                it.fingerWrites = case.fingerWrites
                it.tool = case.tool
                it.penColor = case.look.color
                it.nib = case.look.nib
                it.widthFactor = case.size.factor
                it.eraserKind = case.eraser
                it.darkPaper = dark
            },
        )
    }
}

/** Puts a picture into the middle of the screen. */
private fun insertPicture(desk: Desk, view: PenView, uri: Uri, done: () -> Unit) {
    val files = view.context.contentResolver
    val (page, middle) = view.middle() ?: return
    desk.insert(
        { note ->
            val picture = readPicture(files, uri)
            val width = (page.info.width.toInt() * PICTURE_PART).toInt()
            val height = (width.toLong() * picture.height / picture.width).toInt().coerceAtLeast(1)
            val x = (page.info.width.toInt() - width) / 2
            val y = ((middle * page.fileUnits).toInt() - height / 2).coerceAtLeast(0)
            note.addPicture(page.id, x, y, PageSize(width.toUInt(), height.toUInt()), picture.data, System.currentTimeMillis())
        },
        done,
    )
}

/** Puts the pages of a PDF behind the page in the middle of the screen, or in the place of an empty note. */
private fun insertPdf(desk: Desk, view: PenView, uri: Uri) {
    val context = view.context
    val page = view.pageInView() ?: return
    desk.insert(
        { note ->
            val pdf = readPdf(context.contentResolver, uri, context.cacheDir)
            note.insertPdf(page.id, pdf.data, pdf.pages, System.currentTimeMillis())
        },
        {
            val index = view.sheet.pages.indexOfFirst { it.id == page.id }
            view.sheet.pages.getOrNull(index + 1)?.let { view.showPage(it.id) }
        },
    )
}

@Composable
private fun ProblemDialog(problem: String, onClose: () -> Unit) {
    AlertDialog(
        onDismissRequest = onClose,
        text = { Text(problem) },
        confirmButton = { TextButton(onClose) { Text(stringResource(R.string.ok)) } },
    )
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
