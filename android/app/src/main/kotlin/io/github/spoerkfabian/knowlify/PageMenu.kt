package io.github.spoerkfabian.knowlify

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.semantics.Role as SemanticsRole

/** Kinds of paper as the file calls them. */
private enum class Paper(val kind: String, @param:StringRes val label: Int) {
    BLANK("blank", R.string.paper_blank),
    RULED("ruled", R.string.paper_ruled),
    GRID("grid", R.string.paper_grid),
    DOTS("dots", R.string.paper_dots),
}

/** Distances between lines in 1/100 mm. */
private enum class Spacing(val size: UInt, @param:StringRes val label: Int) {
    NARROW(500u, R.string.narrow),
    MEDIUM(840u, R.string.medium_size),
    WIDE(1200u, R.string.wide),
}

/** Colours of paper; none = white, or dark while the app is dark. */
private enum class PaperColor(val argb: Int?, @param:StringRes val label: Int) {
    USUAL(null, R.string.color_usual),
    CREAM(0xFFFBF3DC.toInt(), R.string.color_cream),
    YELLOW(0xFFFFF1A8.toInt(), R.string.color_yellow),
    PINK(0xFFFADCE4.toInt(), R.string.color_pink),
    GREEN(0xFFDDF0D8.toInt(), R.string.color_green),
    BLUE(0xFFD9E8FA.toInt(), R.string.color_blue),
    GRAY(0xFFE4E5E8.toInt(), R.string.color_gray),
    BOARD(0xFF1F3D32.toInt(), R.string.color_board),
    NAVY(0xFF1B2A4A.toInt(), R.string.color_navy),
    BLACK(0xFF000000.toInt(), R.string.color_black),
}

/** A line of a menu; [isOn] says whether what can be turned on and off is on. */
class Entry(@param:StringRes val text: Int, val isOn: Boolean? = null, val action: () -> Unit)

/** An icon that opens a menu of [groups] of entries. */
@Composable
fun IconMenu(@DrawableRes icon: Int, @StringRes name: Int, vararg groups: List<Entry>) {
    var isOpen by remember { mutableStateOf(false) }
    Box {
        IconButton({ isOpen = true }) { Icon(painterResource(icon), stringResource(name)) }
        DropdownMenu(isOpen, { isOpen = false }, shape = RoundedCornerShape(24.dp)) {
            groups.forEachIndexed { index, entries ->
                if (index > 0) HorizontalDivider()
                for (entry in entries) {
                    DropdownMenuItem(
                        { Text(stringResource(entry.text)) },
                        {
                            isOpen = false
                            entry.action()
                        },
                        trailingIcon = entry.isOn?.let { { Switch(it, null, Modifier.scale(0.7f)) } },
                    )
                }
            }
        }
    }
}

/** What can be done with the page in the middle of the screen. Shows the dialogs for it, too. */
@Composable
fun pageEntries(view: PenView): List<Entry> {
    var deleting by remember { mutableStateOf<SheetPage?>(null) }
    var choosing by remember { mutableStateOf<SheetPage?>(null) }

    /** Does something with the page and shows it again where it is then. */
    fun act(change: (String) -> Unit) {
        val page = view.pageInView()?.id ?: return
        change(page)
        view.showPage(page)
    }
    deleting?.let { page ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            text = { Text(stringResource(R.string.delete_page_question)) },
            confirmButton = {
                TextButton({
                    deleting = null
                    // A note has at least one page: an empty one takes the place of the last.
                    if (view.sheet.pages.size == 1) view.change { insertPage(page.id, System.currentTimeMillis()) }
                    view.change { deletePage(page.id) }
                }) { Text(stringResource(R.string.delete)) }
            },
            dismissButton = { TextButton({ deleting = null }) { Text(stringResource(R.string.cancel)) } },
        )
    }
    choosing?.let { page ->
        PaperDialog(page, view.darkPaper, { choosing = null }) { kind, spacing, color, everywhere ->
            choosing = null
            val pages = if (everywhere) view.sheet.pages.filter { !it.isPrinted } else listOf(page)
            view.change { setPaper(pages.map { it.id }, kind, spacing, color) }
        }
    }
    return listOf(
        Entry(R.string.new_page) {
            val pages = view.sheet.pages
            val page = view.pageInView()
            if (page != null) {
                view.change { insertPage(page.id, System.currentTimeMillis()) }
                view.sheet.pages.getOrNull(pages.indexOf(page) + 1)?.let { view.showPage(it.id) }
            }
        },
        Entry(R.string.paper) { choosing = view.pageInView() },
        Entry(R.string.page_up) { act { view.change { movePage(it, false) } } },
        Entry(R.string.page_down) { act { view.change { movePage(it, true) } } },
        Entry(R.string.delete_page) {
            val page = view.pageInView()
            if (page?.isEmpty == true) view.change { deletePage(page.id) } else deleting = page
        },
    )
}

@Composable
private fun PaperDialog(
    page: SheetPage,
    darkPaper: Boolean,
    onClose: () -> Unit,
    onPaper: (String, UInt, color: Int?, everywhere: Boolean) -> Unit,
) {
    var color by remember { mutableStateOf(page.info.paperColor) }
    var paper by remember { mutableStateOf(Paper.entries.find { it.kind == page.info.paper } ?: Paper.RULED) }
    var spacing by remember { mutableStateOf(Spacing.entries.find { it.size == page.info.spacing } ?: Spacing.MEDIUM) }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(stringResource(R.string.paper)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (choice in Paper.entries) {
                        FilterChip(paper == choice, { paper = choice }, { Text(stringResource(choice.label)) })
                    }
                }
                if (paper != Paper.BLANK) {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        for (choice in Spacing.entries) {
                            FilterChip(spacing == choice, { spacing = choice }, { Text(stringResource(choice.label)) })
                        }
                    }
                }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    for (choice in PaperColor.entries) {
                        ColorDot(choice, darkPaper, choice.argb == color) { color = choice.argb }
                    }
                }
            }
        },
        confirmButton = {
            TextButton({ onPaper(paper.kind, spacing.size, color, true) }) { Text(stringResource(R.string.all_pages)) }
            TextButton({ onPaper(paper.kind, spacing.size, color, false) }) { Text(stringResource(R.string.this_page)) }
        },
        dismissButton = { TextButton(onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

@Composable
private fun ColorDot(choice: PaperColor, darkPaper: Boolean, isChosen: Boolean, onClick: () -> Unit) {
    val name = stringResource(choice.label)
    val ring = if (isChosen) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant
    Box(
        Modifier
            .size(48.dp)
            .selectable(isChosen, role = SemanticsRole.RadioButton, onClick = onClick)
            .semantics { contentDescription = name }
            .padding(6.dp)
            .background(Color(paperColors(choice.argb, darkPaper).first), CircleShape)
            .border(if (isChosen) 3.dp else 1.dp, ring, CircleShape),
    )
}
