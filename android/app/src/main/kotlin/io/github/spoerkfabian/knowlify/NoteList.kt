package io.github.spoerkfabian.knowlify

import android.graphics.Bitmap
import androidx.annotation.DrawableRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.spoerkfabian.knowlify.core.NoteInfo
import java.text.DateFormat
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** Below this width there is no room for the folders at the side. */
private val WIDE = 600.dp

/** The name of a note made at [time]; works as a file name everywhere. */
fun newNoteName(time: Date): String = SimpleDateFormat("yyyy-MM-dd HH.mm", Locale.ROOT).format(time)

/**
 * The notes to show: those in [folder] and below it (null = all) with every word of [search] in the title;
 * [pins] first.
 */
fun shownNotes(notes: List<NoteInfo>, folder: String?, search: String, pins: Set<String> = emptySet()): List<NoteInfo> {
    val words = search.split(' ').filter { it.isNotEmpty() }
    return notes.filter { note ->
        val isHere = folder == null || note.folder == folder ||
            folder.isNotEmpty() && note.folder.startsWith("$folder/")
        isHere && words.all { note.title.contains(it, ignoreCase = true) }
    }.sortedByDescending { it.path in pins }
}

/** All pen notes as tiles, newest first, with the folders at the side. */
@Composable
fun NoteListScreen(desk: Desk, dark: Boolean, onDark: (Boolean) -> Unit) {
    val all = desk.list?.notes.orEmpty()
    BoxWithConstraints(Modifier.fillMaxSize().safeDrawingPadding()) {
        val isWide = maxWidth >= WIDE
        Row {
            if (isWide) Folders(desk, all)
            if (desk.showsDevices) {
                DevicesScreen(desk.sync, { desk.showFolder(desk.shownFolder) }, Modifier.weight(1f))
                return@Row
            }
            desk.bin?.let {
                BinScreen(desk, it, Modifier.weight(1f))
                return@Row
            }
            Column(Modifier.weight(1f).padding(horizontal = 20.dp)) {
                val shown = shownNotes(all, desk.shownFolder, desk.search, desk.pins.paths)
                Header(desk, shown.size, dark, onDark, isWide)
                Messages(desk, all.isEmpty(), shown.isEmpty())
                LazyVerticalGrid(
                    GridCells.Adaptive(150.dp),
                    contentPadding = PaddingValues(top = 12.dp, bottom = 96.dp),
                    horizontalArrangement = Arrangement.spacedBy(18.dp),
                    verticalArrangement = Arrangement.spacedBy(20.dp),
                ) {
                    items(shown, key = { it.path }) { note -> NoteTile(desk, note, dark) }
                }
            }
        }
        if (desk.bin == null && !desk.showsDevices) FloatingActionButton(
            onClick = { desk.create(newNoteName(Date())) },
            modifier = Modifier.align(Alignment.BottomEnd).padding(28.dp),
        ) {
            Icon(painterResource(R.drawable.ic_edit), stringResource(R.string.new_note))
        }
    }
}

@Composable
private fun Header(desk: Desk, count: Int, dark: Boolean, onDark: (Boolean) -> Unit, isWide: Boolean) {
    Row(
        Modifier.fillMaxWidth().padding(top = 20.dp, bottom = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            if (isWide) Title(desk) else FolderChoice(desk)
            Text(
                pluralStringResource(R.plurals.count, count, count),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.bodyMedium,
            )
        }
        if (isWide) {
            Search(desk, Modifier.width(260.dp))
        } else {
            IconButton(desk::showBin) { Icon(painterResource(R.drawable.ic_delete), stringResource(R.string.bin)) }
            IconButton(desk::showDevices) { Icon(painterResource(R.drawable.ic_devices), stringResource(R.string.devices)) }
        }
        IconButton(onClick = { onDark(!dark) }) {
            Icon(painterResource(R.drawable.ic_dark), stringResource(R.string.dark))
        }
    }
    if (!isWide) Search(desk, Modifier.fillMaxWidth())
}

@Composable
private fun Title(desk: Desk) = Text(
    folderName(desk.shownFolder),
    style = MaterialTheme.typography.headlineMedium,
    maxLines = 1,
    overflow = TextOverflow.Ellipsis,
)

/** The title opens a menu of the folders where they have no room at the side. */
@Composable
private fun FolderChoice(desk: Desk) {
    var isOpen by remember { mutableStateOf(false) }
    var asksName by remember { mutableStateOf(false) }
    if (asksName) {
        NameDialog(R.string.new_folder, "", { asksName = false }) {
            asksName = false
            desk.createFolder(it)
        }
    }
    Box {
        Box(Modifier.clickable { isOpen = true }) { Title(desk) }
        DropdownMenu(isOpen, { isOpen = false }) {
            val folders = desk.list?.folders.orEmpty()
            // Without folders there is only one place, and that is "All notes".
            for (folder in listOf(null) + if (folders.isEmpty()) emptyList() else listOf("") + folders) {
                DropdownMenuItem({ Text(folder?.ifEmpty { null } ?: folderName(folder)) }, {
                    isOpen = false
                    desk.showFolder(folder)
                })
            }
            DropdownMenuItem({ Text(stringResource(R.string.new_folder)) }, {
                isOpen = false
                asksName = true
            })
        }
    }
}

@Composable
private fun Search(desk: Desk, modifier: Modifier) = OutlinedTextField(
    value = desk.search,
    onValueChange = { desk.search = it },
    modifier = modifier,
    placeholder = { Text(stringResource(R.string.search)) },
    shape = RoundedCornerShape(28.dp),
    singleLine = true,
)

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
        nothingShown -> Text(stringResource(R.string.nothing_found))
    }
}

@Composable
fun folderName(folder: String?): String = when (folder) {
    null -> stringResource(R.string.all_notes)
    "" -> stringResource(R.string.no_folder)
    else -> folder.substringAfterLast('/')
}

@Composable
private fun Folders(desk: Desk, notes: List<NoteInfo>) {
    val folders = desk.list?.folders.orEmpty()
    var asksName by remember { mutableStateOf(false) }
    if (asksName) {
        NameDialog(R.string.new_folder, "", { asksName = false }) {
            asksName = false
            desk.createFolder(it)
        }
    }
    Surface(Modifier.width(250.dp).fillMaxHeight(), color = MaterialTheme.colorScheme.surfaceContainer) {
        LazyColumn(contentPadding = PaddingValues(12.dp)) {
            item {
                Text("Knowlify", Modifier.padding(12.dp, 12.dp, 12.dp, 20.dp), style = MaterialTheme.typography.titleLarge)
            }
            item { FolderRow(desk, null, notes.size, R.drawable.ic_notes) }
            // Without folders there is only one place, and that is "All notes".
            if (folders.isNotEmpty()) {
                items(listOf("") + folders) { folder ->
                    FolderRow(desk, folder, shownNotes(notes, folder, "").size, R.drawable.ic_folder)
                }
            }
            item {
                SideRow(stringResource(R.string.new_folder), R.drawable.ic_add, false, { asksName = true }) {}
                SideRow(stringResource(R.string.bin), R.drawable.ic_delete, desk.bin != null, desk::showBin) {}
                SideRow(stringResource(R.string.devices), R.drawable.ic_devices, desk.showsDevices, desk::showDevices) {}
            }
        }
    }
}

@Composable
private fun FolderRow(desk: Desk, folder: String?, count: Int, @DrawableRes icon: Int) {
    val isShown = desk.bin == null && !desk.showsDevices && desk.shownFolder == folder
    val depth = folder.orEmpty().count { it == '/' }
    SideRow(folderName(folder), icon, isShown, { desk.showFolder(folder) }, Modifier.padding(start = 14.dp * depth)) {
        // Only the shown folder has a menu, so it cannot be opened by accident.
        if (isShown && !folder.isNullOrEmpty()) {
            FolderMenu(desk, folder)
        } else {
            Text("$count", color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

@Composable
private fun SideRow(
    name: String,
    @DrawableRes icon: Int,
    isShown: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    end: @Composable () -> Unit,
) {
    val color = if (isShown) MaterialTheme.colorScheme.secondaryContainer else MaterialTheme.colorScheme.surfaceContainer
    val shape = RoundedCornerShape(20.dp)
    Surface(modifier.fillMaxWidth().clip(shape).clickable(onClick = onClick), shape, color) {
        Row(
            Modifier.heightIn(min = 48.dp).padding(horizontal = 14.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(painterResource(icon), null, Modifier.size(20.dp), MaterialTheme.colorScheme.primary)
            Text(name, Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
            end()
        }
    }
}

@Composable
private fun NoteTile(desk: Desk, note: NoteInfo, dark: Boolean) {
    val preview by produceState<Bitmap?>(null, note, dark) { value = desk.preview(note, dark) }
    Column(
        Modifier.clip(RoundedCornerShape(18.dp)).clickable { desk.open(note.path) },
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Surface(
            Modifier.fillMaxWidth().aspectRatio(0.78f),
            RoundedCornerShape(18.dp),
            MaterialTheme.colorScheme.surfaceContainer,
        ) {
            Box {
                preview?.let {
                    Image(it.asImageBitmap(), null, Modifier.fillMaxSize(), Alignment.TopCenter, ContentScale.Crop)
                }
            }
        }
        Row(Modifier.padding(start = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            if (note.path in desk.pins.paths) {
                Icon(painterResource(R.drawable.ic_pin), stringResource(R.string.pinned), Modifier.size(16.dp))
            }
            Text(
                note.title,
                Modifier.weight(1f),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                style = MaterialTheme.typography.titleSmall,
            )
            NoteMenu(desk, note)
        }
        Text(
            DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(note.modified)),
            Modifier.padding(bottom = 6.dp),
            maxLines = 1,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.bodySmall,
        )
    }
}
