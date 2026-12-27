package io.github.spoerkfabian.knowlify

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp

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

/** An icon that opens a menu of [entries]. */
@Composable
fun IconMenu(@DrawableRes icon: Int, @StringRes name: Int, entries: List<Pair<Int, () -> Unit>>) {
    var isOpen by remember { mutableStateOf(false) }
    Box {
        IconButton({ isOpen = true }) { Icon(painterResource(icon), stringResource(name)) }
        DropdownMenu(isOpen, { isOpen = false }) {
            for ((text, action) in entries) {
                DropdownMenuItem({ Text(stringResource(text)) }, {
                    isOpen = false
                    action()
                })
            }
        }
    }
}

/** What can be done with the page in the middle of the screen. */
@Composable
fun PageMenu(view: PenView) {
    var deleting by remember { mutableStateOf<SheetPage?>(null) }
    var choosing by remember { mutableStateOf<SheetPage?>(null) }

    /** Does something with the page and shows it again where it is then. */
    fun act(change: (String) -> Unit) {
        val page = view.pageInView()?.id ?: return
        change(page)
        view.showPage(page)
    }
    IconMenu(
        R.drawable.ic_page,
        R.string.page,
        listOf(
            R.string.new_page to {
                val pages = view.sheet.pages
                val page = view.pageInView()
                if (page != null) {
                    view.change { insertPage(page.id, System.currentTimeMillis()) }
                    view.sheet.pages.getOrNull(pages.indexOf(page) + 1)?.let { view.showPage(it.id) }
                }
            },
            R.string.paper to { choosing = view.pageInView() },
            R.string.page_up to { act { view.change { movePage(it, false) } } },
            R.string.page_down to { act { view.change { movePage(it, true) } } },
            R.string.delete_page to {
                val page = view.pageInView()
                if (page?.isEmpty == true) view.change { deletePage(page.id) } else deleting = page
            },
        ),
    )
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
        PaperDialog(page, { choosing = null }) { kind, spacing, everywhere ->
            choosing = null
            val pages = if (everywhere) view.sheet.pages.filter { !it.isPrinted } else listOf(page)
            view.change { setPaper(pages.map { it.id }, kind, spacing) }
        }
    }
}

@Composable
private fun PaperDialog(page: SheetPage, onClose: () -> Unit, onPaper: (String, UInt, everywhere: Boolean) -> Unit) {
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
            }
        },
        confirmButton = {
            TextButton({ onPaper(paper.kind, spacing.size, true) }) { Text(stringResource(R.string.all_pages)) }
            TextButton({ onPaper(paper.kind, spacing.size, false) }) { Text(stringResource(R.string.this_page)) }
        },
        dismissButton = { TextButton(onClose) { Text(stringResource(R.string.cancel)) } },
    )
}
