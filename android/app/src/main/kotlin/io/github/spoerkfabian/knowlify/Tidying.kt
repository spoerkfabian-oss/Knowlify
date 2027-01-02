package io.github.spoerkfabian.knowlify

import androidx.activity.compose.BackHandler
import androidx.annotation.StringRes
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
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
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.spoerkfabian.knowlify.core.DeletedNote
import io.github.spoerkfabian.knowlify.core.NoteInfo

private const val DAY_MS = 24 * 60 * 60 * 1000L
private const val DAYS_IN_BIN = 30

/** How many days a note deleted at the time [deleted] stays in the bin, counted at [now]. */
fun daysLeft(deleted: Long, now: Long): Int =
    (DAYS_IN_BIN - (now - deleted) / DAY_MS).toInt().coerceIn(0, DAYS_IN_BIN)

private enum class Asking { NOTHING, NEW, NAME, FOLDER, COLOR, DELETE }

/** A button with three dots; [items] gets what closes the menu. */
@Composable
private fun Menu(items: @Composable (close: () -> Unit) -> Unit) {
    var isOpen by remember { mutableStateOf(false) }
    Box {
        IconButton({ isOpen = true }) { Icon(painterResource(R.drawable.ic_more), stringResource(R.string.more)) }
        DropdownMenu(isOpen, { isOpen = false }) { items { isOpen = false } }
    }
}

@Composable
private fun Item(@StringRes text: Int, onClick: () -> Unit) = DropdownMenuItem({ Text(stringResource(text)) }, onClick)

/** What can be done with a note in the list. */
@Composable
fun NoteMenu(desk: Desk, note: NoteInfo) {
    var asking by remember { mutableStateOf(Asking.NOTHING) }
    val done = { asking = Asking.NOTHING }
    Menu { close ->
        fun ask(what: Asking) {
            close()
            asking = what
        }
        Item(if (note.path in desk.pins.paths) R.string.unpin else R.string.pin) {
            close()
            desk.pins.toggle(note.path)
        }
        Item(R.string.share_pdf) {
            close()
            desk.export(note.path, note.title, ExportKind.PDF)
        }
        Item(R.string.share_samsung) {
            close()
            desk.export(note.path, note.title, ExportKind.SAMSUNG)
        }
        Item(R.string.rename) { ask(Asking.NAME) }
        Item(R.string.move) { ask(Asking.FOLDER) }
        Item(R.string.to_bin) {
            close()
            desk.delete(note)
        }
    }
    when (asking) {
        Asking.NAME -> NameDialog(R.string.rename, note.title, done) {
            done()
            desk.rename(note, it)
        }
        Asking.FOLDER -> FolderDialog(desk, note, done)
        else -> {}
    }
}

/** What can be done with the shown folder and with the list. */
@Composable
fun FolderMenu(desk: Desk, dark: Boolean, onDark: (Boolean) -> Unit) {
    var asking by remember { mutableStateOf(Asking.NOTHING) }
    val done = { asking = Asking.NOTHING }
    val left = stringResource(R.string.folder_not_empty)
    val folder = desk.shownFolder.orEmpty()
    Menu { close ->
        fun ask(what: Asking) {
            close()
            asking = what
        }
        Item(R.string.new_folder) { ask(Asking.NEW) }
        if (folder.isNotEmpty()) {
            Item(R.string.folder_color) { ask(Asking.COLOR) }
            Item(R.string.rename_folder) { ask(Asking.NAME) }
            Item(R.string.delete_folder) { ask(Asking.DELETE) }
        }
        for (sorting in Sorting.entries) {
            DropdownMenuItem(
                { Text(stringResource(sorting.text)) },
                {
                    close()
                    desk.order.choose(sorting)
                },
                leadingIcon = { RadioButton(desk.order.sorting == sorting, null) },
            )
        }
        Item(if (dark) R.string.light_mode else R.string.dark_mode) {
            close()
            onDark(!dark)
        }
    }
    when (asking) {
        Asking.NEW -> NameDialog(R.string.new_folder, "", done) {
            done()
            desk.createFolder(it)
        }
        Asking.COLOR -> FolderColorDialog(done) {
            done()
            desk.folderColors.set(folder, it)
        }
        Asking.NAME -> NameDialog(R.string.rename_folder, folder.substringAfterLast('/'), done) {
            done()
            desk.renameFolder(folder, it)
        }
        Asking.DELETE -> SureDialog(R.string.delete_folder, R.string.delete_folder_text, done) {
            done()
            desk.deleteFolder(folder, left)
        }
        else -> {}
    }
}

@Composable
private fun FolderColorDialog(onClose: () -> Unit, onColor: (Int?) -> Unit) {
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(stringResource(R.string.folder_color)) },
        text = {
            FlowRow {
                // Black says nothing on a folder.
                for ((index, color) in PALETTES.take(2).flatten().drop(1).withIndex()) {
                    ColorChoice(stringResource(R.string.color, index + 1), color, false) { onColor(color) }
                }
            }
        },
        confirmButton = { TextButton(onClose) { Text(stringResource(R.string.cancel)) } },
        dismissButton = { TextButton({ onColor(null) }) { Text(stringResource(R.string.no_color)) } },
    )
}

/** Asks for a name; [title] says what for. */
@Composable
fun NameDialog(@StringRes title: Int, start: String, onClose: () -> Unit, onName: (String) -> Unit) {
    var name by remember { mutableStateOf(TextFieldValue(start, TextRange(0, start.length))) }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(stringResource(title)) },
        text = {
            OutlinedTextField(
                name,
                { name = it },
                Modifier.focusRequester(focus),
                label = { Text(stringResource(R.string.name)) },
                singleLine = true,
            )
        },
        confirmButton = {
            TextButton({ onName(name.text) }, enabled = name.text.isNotBlank()) { Text(stringResource(R.string.ok)) }
        },
        dismissButton = { TextButton(onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

@Composable
private fun SureDialog(@StringRes title: Int, @StringRes text: Int, onClose: () -> Unit, onSure: () -> Unit) {
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(stringResource(title)) },
        text = { Text(stringResource(text)) },
        confirmButton = { TextButton(onSure) { Text(stringResource(title)) } },
        dismissButton = { TextButton(onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

@Composable
private fun FolderDialog(desk: Desk, note: NoteInfo, onClose: () -> Unit) {
    val folders = (listOf("") + desk.list?.folders.orEmpty()).filter { it != note.folder }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(stringResource(R.string.move)) },
        text = {
            LazyColumn {
                if (folders.isEmpty()) item { Text(stringResource(R.string.no_folders)) }
                items(folders) { folder ->
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable {
                            onClose()
                            desk.move(note, folder)
                        },
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(if (folder.isEmpty()) stringResource(R.string.no_folder) else folder.replace("/", " › "))
                    }
                }
            }
        },
        confirmButton = { TextButton(onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

/** The deleted [notes], shown instead of the list. */
@Composable
fun BinScreen(desk: Desk, notes: List<DeletedNote>, modifier: Modifier) {
    var asks by remember { mutableStateOf(false) }
    if (asks) {
        SureDialog(R.string.empty_bin, R.string.empty_bin_text, { asks = false }) {
            asks = false
            desk.emptyBin()
        }
    }
    val leave = { desk.showFolder(desk.shownFolder) }
    BackHandler(onBack = leave)
    Column(modifier.padding(horizontal = 20.dp)) {
        Row(Modifier.fillMaxWidth().padding(top = 20.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(leave) { Icon(painterResource(R.drawable.ic_back), stringResource(R.string.back)) }
            Column(Modifier.weight(1f)) {
                Text(stringResource(R.string.bin), style = MaterialTheme.typography.headlineMedium)
                Text(stringResource(R.string.bin_text), color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            TextButton({ asks = true }, enabled = notes.isNotEmpty()) { Text(stringResource(R.string.empty_bin)) }
        }
        desk.problem?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        if (notes.isEmpty()) Text(stringResource(R.string.bin_is_empty))
        val now = System.currentTimeMillis()
        LazyColumn(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            items(notes, key = { "${it.at} ${it.path}" }) { note ->
                Row(Modifier.fillMaxWidth().heightIn(min = 56.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Text(note.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        val days = daysLeft(note.at, now)
                        Text(
                            listOf(note.folder.ifEmpty { stringResource(R.string.no_folder) }, pluralStringResource(R.plurals.days_left, days, days)).joinToString(" · "),
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                    TextButton({ desk.restore(note) }) { Text(stringResource(R.string.restore)) }
                }
            }
        }
    }
}
