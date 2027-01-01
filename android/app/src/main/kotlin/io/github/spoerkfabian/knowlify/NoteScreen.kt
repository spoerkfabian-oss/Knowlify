package io.github.spoerkfabian.knowlify

import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconToggleButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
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
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import io.github.spoerkfabian.knowlify.core.PageSize
import io.github.spoerkfabian.knowlify.core.PageText

/** Width of an inserted picture as a part of the page's. */
private const val PICTURE_PART = 0.6f

/** Windows less wide than this have the tools at the bottom, where the thumb is. */
private val NARROW = 600.dp

/** The open note: title and menus at the top, the tools, and the pages. */
@Composable
fun NoteScreen(desk: Desk, open: OpenNote, case: PenCase, dark: Boolean, onDark: (Boolean) -> Unit) {
    var writing by remember { mutableStateOf<Pair<String, PageText>?>(null) }
    var isReading by remember { mutableStateOf(false) }
    var hasSelection by remember { mutableStateOf(false) }
    var isDarkPage by remember { mutableStateOf(dark) }
    var canUndo by remember { mutableStateOf(open.sheet.canUndo) }
    var canRedo by remember { mutableStateOf(open.sheet.canRedo) }
    var revision by remember { mutableIntStateOf(0) }
    var card by remember { mutableStateOf<Card?>(null) }
    var hasStrip by remember { mutableStateOf(false) }
    var isFull by remember { mutableStateOf(false) }
    val context = LocalContext.current
    val view = remember {
        fun showSteps() {
            canUndo = open.sheet.canUndo
            canRedo = open.sheet.canRedo
            revision++
        }
        val view = PenView(context, open.sheet, open.images) {
            showSteps()
            desk.changed()
        }
        view.onSelected = { hasSelection = it }
        view.onTouched = { card = null }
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
    val ofPage = pageEntries(view)
    val undoing = Steps(canUndo && !isReading, canRedo && !isReading, view::undo, view::redo)
    val toolbar: @Composable () -> Unit = {
        if (!isReading) Toolbar(case, isDarkPage, undoing, card, { card = it }, Modifier) {
            if (isFull) {
                IconButton({ isFull = false }) {
                    Icon(painterResource(R.drawable.ic_leave_fullscreen), stringResource(R.string.leave_fullscreen))
                }
            }
        }
    }
    BackHandler(isFull) { isFull = false }
    BackHandler(card != null) { card = null }
    FullScreen(isFull)
    BoxWithConstraints(Modifier.safeDrawingPadding()) {
        val isNarrow = maxWidth < NARROW
        Column {
            // A failed save is shown whatever else is hidden.
            if (!isFull || isReading || open.state is SaveState.Failed) {
                TopBar(open, desk) {
                    IconToggleButton(isReading, {
                        isReading = it
                        card = null
                    }) { Icon(painterResource(R.drawable.ic_read), stringResource(R.string.reading)) }
                    if (!isReading) {
                        IconMenu(
                            R.drawable.ic_add,
                            R.string.insert,
                            listOf(
                                ofPage.first(),
                                Entry(R.string.picture) { pickPicture.launch(PickVisualMediaRequest(PickVisualMedia.ImageOnly)) },
                                Entry(R.string.pdf) { pickPdf.launch(arrayOf("application/pdf")) },
                            ),
                        )
                    }
                    val views = listOf(
                        Entry(R.string.all_pages, hasStrip) { hasStrip = !hasStrip },
                        Entry(R.string.fullscreen, isFull) { isFull = !isFull },
                    )
                    if (!isNarrow) {
                        IconToggleButton(hasStrip, { hasStrip = it }) {
                            Icon(painterResource(R.drawable.ic_pages), stringResource(R.string.all_pages))
                        }
                        IconButton({ isFull = !isFull }) {
                            Icon(painterResource(R.drawable.ic_fullscreen), stringResource(R.string.fullscreen))
                        }
                    }
                    IconMenu(
                        R.drawable.ic_more,
                        R.string.more,
                        (if (isNarrow) views else emptyList()) + if (isReading) emptyList() else ofPage.drop(1),
                        listOf(
                            Entry(R.string.finger_writes, case.fingerWrites) { case.letFingerWrite(!case.fingerWrites) },
                            Entry(R.string.dark, dark) { onDark(!dark) },
                        ),
                        listOf(
                            Entry(R.string.share_pdf) { desk.export("", open.title, ExportKind.PDF) },
                            Entry(R.string.share_samsung) { desk.export("", open.title, ExportKind.SAMSUNG) },
                        ),
                    )
                }
            }
            if (!isNarrow) toolbar()
            Row(Modifier.weight(1f)) {
                if (hasStrip && !isNarrow) PageStrip(desk, open, revision, dark) { view.showPage(it.id) }
                Box(Modifier.weight(1f)) {
                    AndroidView(
                        factory = { view },
                        modifier = Modifier.fillMaxSize(),
                        update = {
                            it.isReading = isReading
                            it.fingerWrites = case.fingerWrites
                            it.tool = case.tool
                            it.penColor = case.look.color
                            it.nib = case.look.nib
                            it.widthFactor = case.width.toFloat() / USUAL_WIDTH
                            it.isStraight = case.isStraight
                            it.eraserKind = case.eraser
                            it.darkPaper = dark
                        },
                    )
                    if (!isReading) {
                        val place = Modifier.align(if (isNarrow) Alignment.BottomCenter else Alignment.TopCenter)
                        Cards(case, isDarkPage, card, { card = it }, view, place)
                        if (card == null) ToolHelp(case, isDarkPage, hasSelection, view, Modifier.align(Alignment.BottomCenter))
                    }
                    // Over the page: beside it, the page would become tiny and lose its place.
                    if (hasStrip && isNarrow) {
                        BackHandler { hasStrip = false }
                        PageStrip(desk, open, revision, dark) {
                            view.showPage(it.id)
                            hasStrip = false
                        }
                    }
                }
            }
            if (isNarrow) toolbar()
        }
    }
}

/** The [card] that is open over the page. */
@Composable
private fun Cards(
    case: PenCase,
    dark: Boolean,
    card: Card?,
    onCard: (Card?) -> Unit,
    view: PenView,
    modifier: Modifier,
) {
    val close = { onCard(null) }
    when (card) {
        Card.OfTool -> if (case.tool == Tool.ERASER) {
            EraserCard(case, {
                view.eraseInk()
                close()
            }, close, modifier)
        } else {
            PenCard(case, dark, close, modifier)
        }
        Card.Width -> CardBox(modifier) { WidthSlider(case) }
        is Card.QuickColor -> ColorDialog(case.quickColors[card.index], case.ownColors, dark, close) {
            close()
            case.addColor(it)
            case.setQuickColor(card.index, it)
            case.pick(it)
        }
        null -> {}
    }
}

/** What suits the tool in hand when no card is open. Away from the top, where most things are chosen. */
@Composable
private fun ToolHelp(case: PenCase, dark: Boolean, hasSelection: Boolean, view: PenView, modifier: Modifier) {
    when (case.tool) {
        Tool.LASSO -> if (hasSelection) {
            SelectionCard(case, dark, view, modifier)
        } else {
            HintCard(R.string.lasso_hint, modifier, case.clipboard?.let { { view.paste(it) } })
        }
        Tool.TEXT -> HintCard(R.string.text_hint, modifier, null)
        else -> {}
    }
}

@Composable
private fun TopBar(open: OpenNote, desk: Desk, buttons: @Composable () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        IconButton(desk::close) { Icon(painterResource(R.drawable.ic_back), stringResource(R.string.back)) }
        Column(Modifier.weight(1f)) {
            Text(open.title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
            SaveLine(open.state, desk::saveNow)
        }
        buttons()
    }
}

/** Hides the system's bars while [isFull]. */
@Composable
private fun FullScreen(isFull: Boolean) {
    val window = LocalActivity.current?.window ?: return
    DisposableEffect(isFull) {
        val bars = WindowCompat.getInsetsController(window, window.decorView)
        bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        if (isFull) bars.hide(WindowInsetsCompat.Type.systemBars())
        onDispose { bars.show(WindowInsetsCompat.Type.systemBars()) }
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
