package io.github.spoerkfabian.knowlify

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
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
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

@StringRes
private fun label(tool: Tool): Int = when (tool) {
    Tool.PEN -> R.string.pen
    Tool.MARKER -> R.string.marker
    Tool.ERASER -> R.string.eraser
    Tool.LASSO -> R.string.lasso
    Tool.TEXT -> R.string.text
}

@DrawableRes
private fun icon(tool: Tool): Int = when (tool) {
    Tool.PEN -> R.drawable.ic_pen
    Tool.MARKER -> R.drawable.ic_marker
    Tool.ERASER -> R.drawable.ic_eraser
    Tool.LASSO -> R.drawable.ic_lasso
    Tool.TEXT -> R.drawable.ic_text
}

@StringRes
private fun label(size: PenSize): Int = when (size) {
    PenSize.THIN -> R.string.thin
    PenSize.MEDIUM -> R.string.medium
    PenSize.THICK -> R.string.thick
}

/** The tools, and next to them what can be chosen for the one in hand. */
@Composable
fun Toolbar(case: PenCase, dark: Boolean, hasSelection: Boolean, view: PenView, modifier: Modifier) {
    Surface(modifier, CircleShape, MaterialTheme.colorScheme.surfaceContainer) {
        Row(
            Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            for (choice in Tool.entries) {
                Choice(stringResource(label(choice)), case.tool == choice, { case.pick(choice) }) {
                    Icon(painterResource(icon(choice)), null)
                }
            }
            Line()
            Favorites(case, dark)
            when (case.tool) {
                Tool.PEN, Tool.MARKER -> {
                    if (case.tool == Tool.PEN) Nibs(case)
                    Sizes(case)
                    Line()
                    Colors(case, dark, case.look.color, case::pick)
                }
                Tool.ERASER -> {
                    Sizes(case)
                    Line()
                    EraserKinds(case)
                }
                Tool.LASSO -> if (hasSelection) Selected(case, dark, view) else Hint(R.string.lasso_hint, case, view)
                Tool.TEXT -> Hint(R.string.text_hint)
            }
        }
    }
}

/** What can be done with the chosen things. */
@Composable
private fun Selected(case: PenCase, dark: Boolean, view: PenView) {
    Colors(case, dark, null) { color -> view.changeSelection { it.recolor(color) } }
    Line()
    IconButton({ view.changeSelection(Lasso::duplicate) }) {
        Icon(painterResource(R.drawable.ic_duplicate), stringResource(R.string.duplicate))
    }
    IconButton({ view.changeSelection { lasso -> lasso.copy()?.let { case.clipboard = it } } }) {
        Icon(painterResource(R.drawable.ic_copy), stringResource(R.string.copy))
    }
    IconButton({ view.changeSelection(Lasso::delete) }) {
        Icon(painterResource(R.drawable.ic_delete), stringResource(R.string.delete))
    }
}

@Composable
private fun Hint(@StringRes text: Int, case: PenCase? = null, view: PenView? = null) {
    Text(stringResource(text), Modifier.padding(horizontal = 12.dp))
    val clipboard = case?.clipboard
    if (clipboard != null && view != null) {
        TextButton({ view.paste(clipboard) }) { Text(stringResource(R.string.paste)) }
    }
}

@Composable
private fun Line() = VerticalDivider(Modifier.padding(horizontal = 4.dp).size(1.dp, 28.dp))

/** The pens kept for quick use, and a star that keeps the one in hand or lets it go. */
@Composable
private fun Favorites(case: PenCase, dark: Boolean) {
    val inHand = case.inHand
    case.favorites.forEachIndexed { index, favorite ->
        val nib = stringResource(if (favorite.isMarker) R.string.marker else label(favorite.look.nib))
        val name = stringResource(R.string.favorite, index + 1, nib)
        Choice(name, favorite == inHand, { case.pick(favorite) }) {
            Icon(
                painterResource(if (favorite.isMarker) R.drawable.ic_marker else R.drawable.ic_pen),
                null,
                Modifier.size(12.dp + 6.dp * (favorite.look.size.ordinal + 1)),
                Color(inkOnPaper(favorite.look.color, dark)),
            )
            // Which kind of pen: its first letter.
            if (!favorite.isMarker) {
                Text(nib.take(1), Modifier.align(Alignment.BottomEnd).padding(end = 6.dp), style = MaterialTheme.typography.labelSmall)
            }
        }
    }
    val isKept = inHand != null && inHand in case.favorites
    if (inHand != null && (isKept || case.canKeep)) {
        IconButton({ case.toggle(inHand) }) {
            Icon(
                painterResource(R.drawable.ic_star),
                stringResource(if (isKept) R.string.remove_favorite else R.string.add_favorite),
                tint = if (isKept) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outline,
            )
        }
    }
    if (inHand != null || case.favorites.isNotEmpty()) Line()
}

@Composable
private fun Sizes(case: PenCase) {
    for (choice in PenSize.entries) {
        Choice(stringResource(label(choice)), case.size == choice, { case.pick(choice) }) {
            val dot = 5.dp + 5.5.dp * choice.ordinal
            Box(Modifier.size(dot).background(MaterialTheme.colorScheme.onSurface, CircleShape))
        }
    }
}

@StringRes
private fun label(nib: Nib) = when (nib) {
    Nib.FOUNTAIN -> R.string.fountain_pen
    Nib.BALL -> R.string.ballpoint
    Nib.CALLIGRAPHY -> R.string.calligraphy
    Nib.PENCIL -> R.string.pencil
}

/** The tip of the pen, and a menu of the others. */
@Composable
private fun Nibs(case: PenCase) {
    var isOpen by remember { mutableStateOf(false) }
    Box {
        TextButton({ isOpen = true }) { Text(stringResource(label(case.look.nib))) }
        DropdownMenu(isOpen, { isOpen = false }) {
            for (nib in Nib.entries) {
                DropdownMenuItem({ Text(stringResource(label(nib))) }, {
                    isOpen = false
                    case.pick(nib)
                })
            }
        }
    }
}

@Composable
private fun EraserKinds(case: PenCase) {
    val kind = case.eraser
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        FilterChip(!kind.isExact, { case.pick(kind.copy(isExact = false)) }, { Text(stringResource(R.string.whole_strokes)) })
        FilterChip(kind.isExact, { case.pick(kind.copy(isExact = true)) }, { Text(stringResource(R.string.exact)) })
        FilterChip(
            kind.onlyMarker,
            { case.pick(kind.copy(onlyMarker = !kind.onlyMarker)) },
            { Text(stringResource(R.string.only_marker)) },
        )
    }
}

/** The usual colours, one's own, and a button for any other. */
@Composable
private fun Colors(case: PenCase, dark: Boolean, chosen: Int?, onColor: (Int) -> Unit) {
    var asks by remember { mutableStateOf(false) }
    // A pen may still have a colour that is no longer among one's own.
    val more = case.ownColors + listOfNotNull(chosen).filter { it !in COLORS && it !in case.ownColors }
    (COLORS + more).forEachIndexed { index, color ->
        Choice(stringResource(R.string.color, index + 1), color == chosen, { onColor(color) }) {
            Box(Modifier.size(24.dp).background(Color(inkOnPaper(color, dark)), CircleShape))
        }
    }
    IconButton({ asks = true }) {
        Icon(painterResource(R.drawable.ic_palette), stringResource(R.string.any_color))
    }
    if (asks) {
        ColorDialog(chosen ?: COLORS[1], dark, { asks = false }) {
            asks = false
            case.addColor(it)
            onColor(it)
        }
    }
}

/** One of several things to choose from; a ring marks the chosen one. */
@Composable
private fun Choice(name: String, selected: Boolean, onClick: () -> Unit, content: @Composable BoxScope.() -> Unit) {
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
