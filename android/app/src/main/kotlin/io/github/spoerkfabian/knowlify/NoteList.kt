package io.github.spoerkfabian.knowlify

import android.graphics.Bitmap
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.spoerkfabian.knowlify.core.NoteInfo
import java.text.SimpleDateFormat
import java.time.Instant
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.format.DateTimeFormatter
import java.util.Date
import java.util.Locale
import kotlinx.coroutines.launch

/** Below this width there is no room for the folders at the side. */
private val WIDE = 600.dp

/** The name of a note made at [time]; works as a file name everywhere. */
fun newNoteName(time: Date): String = SimpleDateFormat("yyyy-MM-dd HH.mm", Locale.ROOT).format(time)

/** [time] in few words: today only the hour, this year without the year. */
fun shortDate(time: ZonedDateTime, now: ZonedDateTime, locale: Locale = Locale.getDefault()): String {
    val pattern = when {
        time.toLocalDate() == now.toLocalDate() -> "HH:mm"
        time.year == now.year -> "d MMM"
        else -> "d MMM yyyy"
    }
    return DateTimeFormatter.ofPattern(pattern, locale).format(time)
}

/**
 * The notes to show: those in [folder] (null = all), or from everywhere those with every word of [search] in the
 * title; [pins] first, then as [sorting] says.
 */
fun shownNotes(
    notes: List<NoteInfo>,
    folder: String?,
    search: String,
    pins: Set<String> = emptySet(),
    sorting: Sorting = Sorting.NEWEST,
): List<NoteInfo> {
    val words = search.split(' ').filter { it.isNotEmpty() }
    val found = notes.filter { note ->
        if (words.isEmpty()) {
            folder == null || note.folder == folder
        } else {
            words.all { note.title.contains(it, ignoreCase = true) }
        }
    }
    return sorting.sort(found).sortedByDescending { it.path in pins }
}

/** The folders and notes as tiles, newest notes first, with the folders at the side. */
@Composable
fun NoteListScreen(desk: Desk, dark: Boolean, onDark: (Boolean) -> Unit) {
    BoxWithConstraints(Modifier.fillMaxSize()) {
        if (maxWidth >= WIDE) {
            var isOpen by rememberSaveable { mutableStateOf(false) }
            Row(Modifier.safeDrawingPadding()) {
                Side(desk, isOpen, { isOpen = !isOpen }, Modifier.padding(start = 10.dp, top = 8.dp, bottom = 8.dp))
                Content(desk, dark, onDark, null, Modifier.weight(1f))
            }
        } else {
            val drawer = rememberDrawerState(DrawerValue.Closed)
            val scope = rememberCoroutineScope()
            val close: () -> Unit = { scope.launch { drawer.close() } }
            BackHandler(drawer.isOpen, close)
            ModalNavigationDrawer(
                { Side(desk, true, close, Modifier.safeDrawingPadding().padding(8.dp), close) },
                drawerState = drawer,
            ) {
                Content(desk, dark, onDark, { scope.launch { drawer.open() } }, Modifier.safeDrawingPadding())
            }
        }
    }
}

/** Everything beside the folders. [onMenu] shows them where they have no room. */
@Composable
private fun Content(desk: Desk, dark: Boolean, onDark: (Boolean) -> Unit, onMenu: (() -> Unit)?, modifier: Modifier) {
    val bin = desk.bin
    when {
        desk.showsDevices -> DevicesScreen(desk.sync, { desk.showFolder(desk.shownFolder) }, modifier)
        bin != null -> BinScreen(desk, bin, modifier)
        else -> Notes(desk, dark, onDark, onMenu, modifier)
    }
}

@Composable
private fun Notes(desk: Desk, dark: Boolean, onDark: (Boolean) -> Unit, onMenu: (() -> Unit)?, modifier: Modifier) {
    val all = desk.list?.notes.orEmpty()
    val folder = desk.shownFolder
    val (search, pins, sorting) = Triple(desk.search, desk.pins.paths, desk.order.sorting)
    val shown = remember(all, folder, search, pins, sorting) { shownNotes(all, folder, search, pins, sorting) }
    val isSearching = desk.search.isNotBlank()
    val inner = if (folder == null || isSearching) emptyList() else innerFolders(desk.list?.folders.orEmpty(), folder)
    BackHandler(!folder.isNullOrEmpty()) { desk.showFolder(outerFolder(folder.orEmpty())) }
    Box(modifier.fillMaxSize()) {
        Column(Modifier.padding(horizontal = if (onMenu == null) 20.dp else 12.dp)) {
            Header(desk, dark, onDark, onMenu)
            Messages(desk, all.isEmpty() && inner.isEmpty(), shown.isEmpty() && inner.isEmpty())
            LazyVerticalGrid(
                GridCells.Adaptive(if (onMenu == null) 180.dp else 104.dp),
                contentPadding = PaddingValues(top = 12.dp, bottom = 104.dp),
                horizontalArrangement = Arrangement.spacedBy(16.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                if (inner.isNotEmpty()) {
                    item(span = { GridItemSpan(maxLineSpan) }) {
                        FlowRow(
                            horizontalArrangement = Arrangement.spacedBy(20.dp),
                            verticalArrangement = Arrangement.spacedBy(14.dp),
                        ) {
                            for (path in inner) {
                                FolderTile(path, countIn(all, path), desk.folderColors.colors[path]) { desk.showFolder(path) }
                            }
                        }
                    }
                }
                items(shown, key = { it.path }) { note -> NoteTile(desk, note, dark) }
            }
        }
        FloatingActionButton(
            onClick = { desk.create(newNoteName(Date())) },
            modifier = Modifier.align(Alignment.BottomEnd).padding(28.dp),
            shape = CircleShape,
            containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
            contentColor = MaterialTheme.colorScheme.primary,
        ) {
            Icon(painterResource(R.drawable.ic_edit), stringResource(R.string.new_note))
        }
    }
}

@Composable
private fun Header(desk: Desk, dark: Boolean, onDark: (Boolean) -> Unit, onMenu: (() -> Unit)?) {
    var isSearching by rememberSaveable { mutableStateOf(desk.search.isNotEmpty()) }
    val stop = {
        isSearching = false
        desk.search = ""
    }
    // Choosing a folder ends the search.
    LaunchedEffect(desk.shownFolder) { if (desk.search.isEmpty()) isSearching = false }
    Row(Modifier.fillMaxWidth().padding(top = 8.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        if (isSearching) {
            BackHandler(onBack = stop)
            IconButton(stop) { Icon(painterResource(R.drawable.ic_back), stringResource(R.string.back)) }
            Search(desk, Modifier.weight(1f))
            return@Row
        }
        if (onMenu != null) {
            IconButton(onMenu) { Icon(painterResource(R.drawable.ic_menu), stringResource(R.string.folders)) }
        }
        Box(Modifier.weight(1f)) {
            val folder = desk.shownFolder
            if (folder.isNullOrEmpty()) {
                Text(
                    folderName(folder),
                    Modifier.padding(start = 4.dp),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    style = MaterialTheme.typography.titleLarge,
                )
            } else {
                Way(desk, folder)
            }
        }
        IconButton({ isSearching = true }) {
            Icon(painterResource(R.drawable.ic_search), stringResource(R.string.search))
        }
        FolderMenu(desk, dark, onDark)
    }
}

@Composable
private fun Search(desk: Desk, modifier: Modifier) {
    val focus = remember { FocusRequester() }
    // Coming back from a note that was found, the results matter, not the keyboard.
    LaunchedEffect(Unit) { if (desk.search.isEmpty()) focus.requestFocus() }
    OutlinedTextField(
        value = desk.search,
        onValueChange = { desk.search = it },
        modifier = modifier.focusRequester(focus),
        placeholder = { Text(stringResource(R.string.search)) },
        shape = RoundedCornerShape(28.dp),
        singleLine = true,
    )
}

@Composable
private fun Messages(desk: Desk, noNotes: Boolean, nothingShown: Boolean) {
    val unreadable = desk.list?.unreadable?.toInt() ?: 0
    desk.problem?.let { Text(it, color = MaterialTheme.colorScheme.error) }
    if (unreadable > 0) {
        Text(stringResource(R.string.unreadable, unreadable), color = MaterialTheme.colorScheme.error)
    }
    when {
        desk.list == null -> Text(stringResource(R.string.please_wait))
        noNotes -> Text(stringResource(R.string.no_notes))
        nothingShown -> Text(stringResource(if (desk.search.isBlank()) R.string.folder_is_empty else R.string.nothing_found))
    }
}

@Composable
private fun NoteTile(desk: Desk, note: NoteInfo, dark: Boolean) {
    val here = ZoneId.systemDefault()
    val date = shortDate(Instant.ofEpochMilli(note.modified).atZone(here), ZonedDateTime.now(here))
    val preview by produceState<Bitmap?>(null, note, dark) { value = desk.preview(note, dark) }
    val shape = RoundedCornerShape(16.dp)
    Column(
        Modifier.clip(shape).clickable { desk.open(note.path) },
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Surface(Modifier.fillMaxWidth().aspectRatio(1f), shape, MaterialTheme.colorScheme.surfaceContainer) {
            Box {
                preview?.let {
                    Image(it.asImageBitmap(), null, Modifier.fillMaxSize(), Alignment.TopCenter, ContentScale.Crop)
                }
                if (note.path in desk.pins.paths) {
                    Icon(
                        painterResource(R.drawable.ic_pin),
                        stringResource(R.string.pinned),
                        Modifier.align(Alignment.TopStart).padding(8.dp).size(18.dp),
                        MaterialTheme.colorScheme.primary,
                    )
                }
                Box(Modifier.align(Alignment.TopEnd)) { NoteMenu(desk, note) }
            }
        }
        Text(
            note.title,
            Modifier.fillMaxWidth().padding(start = 4.dp, top = 8.dp, end = 4.dp),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            textAlign = TextAlign.Center,
            style = MaterialTheme.typography.titleSmall,
        )
        Text(
            // In its own folder it is clear where the note is.
            if (note.folder == desk.shownFolder.orEmpty()) date else "$date  ·  ${note.folder}",
            Modifier.padding(bottom = 6.dp),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodySmall,
        )
    }
}
