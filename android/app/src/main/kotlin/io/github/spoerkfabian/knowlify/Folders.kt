package io.github.spoerkfabian.knowlify

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.spoerkfabian.knowlify.core.NoteInfo

/** A folder without a colour of its own. */
private val PLAIN_FOLDER = Color(0xFF8E8E93)

/** The folders right inside of [folder]; empty = the outermost ones. */
fun innerFolders(folders: List<String>, folder: String): List<String> =
    folders.filter { it != folder && outerFolder(it) == folder }

/** How many notes are in [folder] and below it. */
fun countIn(notes: List<NoteInfo>, folder: String): Int =
    notes.count { folder.isEmpty() || it.folder == folder || it.folder.startsWith("$folder/") }

/** The folders of the tree that can be seen if those in [open] show what is inside of them. */
fun visibleFolders(folders: List<String>, open: Collection<String>): List<String> {
    fun below(folder: String): List<String> =
        innerFolders(folders, folder).flatMap { listOf(it) + if (it in open) below(it) else emptyList() }
    return below("")
}

@Composable
fun folderName(folder: String?): String = when (folder) {
    null -> stringResource(R.string.all_notes)
    "" -> stringResource(R.string.folders)
    else -> folder.substringAfterLast('/')
}

/** The places at the side: only their signs, or ([isOpen]) with names and all folders. [onPicked] is told of a choice. */
@Composable
fun Side(desk: Desk, isOpen: Boolean, onToggle: () -> Unit, modifier: Modifier, onPicked: () -> Unit = {}) {
    val isList = desk.bin == null && !desk.showsDevices
    Surface(
        modifier.width(if (isOpen) 290.dp else 64.dp).fillMaxHeight(),
        RoundedCornerShape(28.dp),
        MaterialTheme.colorScheme.surfaceContainerHigh,
    ) {
        Column(Modifier.padding(8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onToggle) { Icon(painterResource(R.drawable.ic_menu), stringResource(R.string.folders)) }
                if (isOpen) Text("Knowlify", style = MaterialTheme.typography.titleMedium)
            }
            fun pick(action: () -> Unit): () -> Unit = {
                action()
                onPicked()
            }
            val all = desk.list?.notes.orEmpty()
            val outermost = isList && desk.shownFolder == ""
            Place(R.string.all_notes, R.drawable.ic_notes, isOpen, isList && desk.shownFolder == null, pick { desk.showFolder(null) }, all.size)
            Place(R.string.bin, R.drawable.ic_delete, isOpen, desk.bin != null, pick(desk::showBin))
            Place(R.string.devices, R.drawable.ic_devices, isOpen, desk.showsDevices, pick(desk::showDevices))
            HorizontalDivider(Modifier.padding(10.dp, 6.dp))
            val isInside = isList && !desk.shownFolder.isNullOrEmpty()
            Place(R.string.folders, R.drawable.ic_folder, isOpen, outermost || isInside && !isOpen, pick { desk.showFolder("") })
            if (isOpen) {
                FolderTree(desk, all, isList, Modifier.weight(1f)) { pick { desk.showFolder(it) }() }
                NewFolderButton(desk)
            }
        }
    }
}

@Composable
private fun Place(
    @StringRes name: Int,
    @DrawableRes icon: Int,
    isOpen: Boolean,
    isShown: Boolean,
    onClick: () -> Unit,
    count: Int? = null,
) {
    val text = stringResource(name)
    SideRow(if (isOpen) text else "", icon, Color.Unspecified, isShown, onClick, count, Modifier.semantics { contentDescription = text })
}

@Composable
private fun SideRow(
    name: String,
    @DrawableRes icon: Int,
    tint: Color,
    isShown: Boolean,
    onClick: () -> Unit,
    count: Int?,
    modifier: Modifier = Modifier,
    before: @Composable () -> Unit = {},
) {
    val color = if (isShown) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent
    Row(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(color)
            .clickable(onClick = onClick)
            .semantics { selected = isShown }
            .heightIn(min = 46.dp)
            .padding(horizontal = 13.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        before()
        val shown = if (tint == Color.Unspecified) MaterialTheme.colorScheme.onSurface else tint
        Icon(painterResource(icon), null, Modifier.size(22.dp), shown)
        if (name.isNotEmpty()) Text(name, Modifier.weight(1f), maxLines = 2, overflow = TextOverflow.Ellipsis)
        if (count != null && name.isNotEmpty()) Text("$count", color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun FolderTree(desk: Desk, notes: List<NoteInfo>, isList: Boolean, modifier: Modifier, onPick: (String) -> Unit) {
    val folders = desk.list?.folders.orEmpty()
    var open by rememberSaveable { mutableStateOf(emptyList<String>()) }
    val shown = desk.shownFolder
    // The shown folder can be seen, whichever way it was opened.
    LaunchedEffect(shown) {
        val around = generateSequence(shown.orEmpty(), ::outerFolder).drop(1).takeWhile { it.isNotEmpty() }
        open = (open + around).distinct()
    }
    LazyColumn(modifier.fillMaxWidth(), contentPadding = PaddingValues(vertical = 2.dp)) {
        items(visibleFolders(folders, open), key = { it }) { folder ->
            val isOpen = folder in open
            SideRow(
                folderName(folder),
                R.drawable.ic_folder,
                colorOfFolder(desk, folder),
                isList && shown == folder,
                { onPick(folder) },
                countIn(notes, folder),
                Modifier.padding(start = 14.dp * folder.count { it == '/' }),
            ) {
                if (innerFolders(folders, folder).isEmpty()) {
                    Spacer(Modifier.size(20.dp))
                } else {
                    val name = stringResource(if (isOpen) R.string.close_folder else R.string.open_folder)
                    Box(
                        Modifier.size(20.dp).clip(CircleShape).clickable { open = if (isOpen) open - folder else open + folder },
                    ) {
                        Icon(painterResource(if (isOpen) R.drawable.ic_close_row else R.drawable.ic_open_row), name)
                    }
                }
            }
        }
    }
}

private fun colorOfFolder(desk: Desk, folder: String): Color = desk.folderColors.colors[folder]?.let(::Color) ?: PLAIN_FOLDER

@Composable
private fun NewFolderButton(desk: Desk) {
    var asksName by remember { mutableStateOf(false) }
    if (asksName) {
        NameDialog(R.string.new_folder, "", { asksName = false }) {
            asksName = false
            desk.createFolder(it)
        }
    }
    FilledTonalButton({ asksName = true }, Modifier.fillMaxWidth().padding(horizontal = 24.dp)) {
        Text(stringResource(R.string.new_folder))
    }
}

/** Where [folder] is: each folder around it can be tapped. */
@Composable
fun Way(desk: Desk, folder: String) {
    val parts = generateSequence(folder, ::outerFolder).takeWhile { it.isNotEmpty() }.toList().reversed()
    Surface(Modifier.fillMaxWidth(), CircleShape, MaterialTheme.colorScheme.surfaceContainer) {
        val scroll = rememberScrollState()
        LaunchedEffect(folder, scroll.maxValue) { scroll.scrollTo(scroll.maxValue) }
        Row(
            Modifier.horizontalScroll(scroll).heightIn(min = 48.dp).padding(end = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton({ desk.showFolder("") }) {
                Icon(painterResource(R.drawable.ic_home), stringResource(R.string.folders), Modifier.size(20.dp))
            }
            for (path in parts) {
                Icon(painterResource(R.drawable.ic_open_row), null, Modifier.size(16.dp), MaterialTheme.colorScheme.onSurfaceVariant)
                if (path == folder) {
                    Icon(painterResource(R.drawable.ic_folder), null, Modifier.padding(start = 8.dp).size(20.dp), colorOfFolder(desk, path))
                }
                Text(
                    folderName(path),
                    Modifier.clip(CircleShape).clickable { desk.showFolder(path) }.padding(8.dp),
                    maxLines = 1,
                    style = if (path == folder) MaterialTheme.typography.titleSmall else MaterialTheme.typography.bodyMedium,
                )
            }
        }
    }
}

/** A folder among the notes, with the number of notes in it. */
@Composable
fun FolderTile(path: String, count: Int, argb: Int?, onClick: () -> Unit) {
    val color = argb?.let(::Color) ?: PLAIN_FOLDER
    val shape = RoundedCornerShape(12.dp)
    Box(Modifier.size(100.dp).clip(shape).background(color).clickable(onClick = onClick)) {
        // A sheet looks out of the folder if there is something in it.
        if (count > 0) Box(Modifier.offset(24.dp, 10.dp).size(54.dp, 40.dp).background(Color.White, RoundedCornerShape(3.dp)))
        Box(Modifier.offset(y = 22.dp).size(46.dp, 20.dp).background(front(color), RoundedCornerShape(topEnd = 10.dp)))
        Column(
            Modifier.padding(top = 32.dp).background(front(color)).fillMaxWidth().fillMaxHeight().padding(10.dp, 2.dp, 10.dp, 8.dp),
            Arrangement.SpaceBetween,
        ) {
            Text("$count", color = Color.White, style = MaterialTheme.typography.labelSmall)
            Text(
                folderName(path),
                color = Color.White,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                style = MaterialTheme.typography.labelLarge,
            )
        }
    }
}

/** The folder's darker front, on which white letters can be read. */
private fun front(color: Color) = Color(color.red * 0.55f, color.green * 0.55f, color.blue * 0.55f)
