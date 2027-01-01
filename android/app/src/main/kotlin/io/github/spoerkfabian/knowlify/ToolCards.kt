package io.github.spoerkfabian.knowlify

import androidx.annotation.StringRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role as SemanticsRole
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

private val STEEL = Color(0xFF9A9AA0)
private val GRIP = Color(0xFF6E6E74)
private val WOOD = Color(0xFFE3BE93)

@StringRes
private fun label(nib: Nib) = when (nib) {
    Nib.FOUNTAIN -> R.string.fountain_pen
    Nib.BALL -> R.string.ballpoint
    Nib.CALLIGRAPHY -> R.string.calligraphy
    Nib.PENCIL -> R.string.pencil
}

/** A rounded box over the page. */
@Composable
fun CardBox(modifier: Modifier, content: @Composable () -> Unit) {
    Surface(
        modifier.padding(10.dp).widthIn(max = 392.dp),
        RoundedCornerShape(30.dp),
        MaterialTheme.colorScheme.surfaceContainerHigh,
        shadowElevation = 8.dp,
    ) {
        Column(
            Modifier.verticalScroll(rememberScrollState()).padding(18.dp, 12.dp),
            Arrangement.spacedBy(6.dp),
            Alignment.CenterHorizontally,
        ) { content() }
    }
}

/** Kind, width and colour of the pen or marker in hand. */
@Composable
fun PenCard(case: PenCase, dark: Boolean, onClose: () -> Unit, modifier: Modifier) {
    val inHand = case.inHand ?: return
    CardBox(modifier) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()), verticalAlignment = Alignment.CenterVertically) {
                Favorites(case, inHand, dark)
            }
            CloseButton(onClose)
        }
        val color = Color(inkOnPaper(inHand.look.color, dark))
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceEvenly) {
            if (inHand.isMarker) {
                PenPicture(stringResource(R.string.marker), true, {}) { marker(color) }
            } else {
                for (nib in Nib.entries) {
                    PenPicture(stringResource(label(nib)), inHand.look.nib == nib, { case.pick(nib) }) {
                        when (nib) {
                            Nib.FOUNTAIN -> fountainPen(color)
                            Nib.BALL -> ballpoint(color)
                            Nib.CALLIGRAPHY -> broadPen(color)
                            Nib.PENCIL -> pencil(color)
                        }
                    }
                }
            }
        }
        HorizontalDivider()
        WidthSlider(case)
        SwitchRow(R.string.straighten, case.isStraight) { case.isStraight = it }
        ColorPages(case, dark, inHand.look.color, case::pick)
    }
}

@Composable
private fun CloseButton(onClose: () -> Unit) = IconButton(onClose) {
    Icon(painterResource(R.drawable.ic_close), stringResource(R.string.close))
}

/** A star that keeps the pen in hand or lets it go, and the pens kept for quick use. */
@Composable
private fun Favorites(case: PenCase, inHand: Favorite, dark: Boolean) {
    val isKept = inHand in case.favorites
    IconButton({ case.toggle(inHand) }, enabled = isKept || case.canKeep) {
        Icon(
            painterResource(R.drawable.ic_star),
            stringResource(if (isKept) R.string.remove_favorite else R.string.add_favorite),
            tint = if (isKept) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outline,
        )
    }
    case.favorites.forEachIndexed { index, favorite ->
        val nib = stringResource(if (favorite.isMarker) R.string.marker else label(favorite.look.nib))
        ToolButton(stringResource(R.string.favorite, index + 1, nib), favorite == inHand, { case.pick(favorite) }) {
            Icon(
                painterResource(if (favorite.isMarker) R.drawable.ic_marker else R.drawable.ic_pen),
                null,
                tint = Color(inkOnPaper(favorite.look.color, dark)),
            )
            // Which kind of pen: its first letter.
            if (!favorite.isMarker) {
                Text(nib.take(1), Modifier.align(Alignment.BottomEnd).padding(end = 4.dp), style = MaterialTheme.typography.labelSmall)
            }
        }
    }
}

/** A standing pen; the chosen one is pulled out further. */
@Composable
private fun PenPicture(name: String, selected: Boolean, onClick: () -> Unit, draw: DrawScope.() -> Unit) {
    Box(
        Modifier
            .size(56.dp, 92.dp)
            .selectable(selected, role = SemanticsRole.RadioButton, onClick = onClick)
            .semantics { contentDescription = name },
        Alignment.BottomCenter,
    ) {
        Canvas(Modifier.size(26.dp, if (selected) 88.dp else 64.dp)) { draw() }
    }
}

/** Draws a shape through [points], given in parts of the width (x) and in widths from the top (y). */
private fun DrawScope.shape(color: Color, vararg points: Pair<Float, Float>) {
    val path = Path()
    points.forEachIndexed { index, (x, y) ->
        if (index == 0) path.moveTo(x * size.width, y * size.width) else path.lineTo(x * size.width, y * size.width)
    }
    path.close()
    drawPath(path, color)
}

/** The body from [top] (in widths) down to the lower edge. */
private fun DrawScope.body(color: Color, top: Float, side: Float = 0.1f) {
    val from = Offset(side * size.width, top * size.width)
    drawRoundRect(color, from, Size((1 - 2 * side) * size.width, size.height - from.y + 9f), CornerRadius(6f))
}

/** A ring around the body, [height] widths high. */
private fun DrawScope.ring(color: Color, top: Float, height: Float, side: Float = 0.1f) =
    drawRect(color, Offset(side * size.width, top * size.width), Size((1 - 2 * side) * size.width, height * size.width))

private fun DrawScope.fountainPen(color: Color) {
    shape(STEEL, 0.5f to 0f, 0.82f to 0.9f, 0.66f to 1.4f, 0.34f to 1.4f, 0.18f to 0.9f)
    drawLine(GRIP, Offset(size.width / 2, 0f), Offset(size.width / 2, size.width * 0.9f), 2f)
    body(color, 1.4f)
}

private fun DrawScope.broadPen(color: Color) {
    shape(STEEL, 0.34f to 0f, 0.66f to 0f, 0.84f to 0.8f, 0.68f to 1.3f, 0.32f to 1.3f, 0.16f to 0.8f)
    body(GRIP, 1.3f)
    ring(color, 1.5f, 0.35f)
}

private fun DrawScope.ballpoint(color: Color) {
    shape(color, 0.42f to 0f, 0.58f to 0f, 0.6f to 0.3f, 0.4f to 0.3f)
    shape(STEEL, 0.38f to 0.25f, 0.62f to 0.25f, 0.9f to 1.4f, 0.1f to 1.4f)
    body(GRIP, 1.35f)
    ring(color, 1.5f, 0.35f)
}

private fun DrawScope.pencil(color: Color) {
    shape(WOOD, 0.5f to 0f, 0.9f to 1.4f, 0.1f to 1.4f)
    shape(color, 0.5f to 0f, 0.62f to 0.42f, 0.38f to 0.42f)
    body(GRIP, 1.35f)
    ring(color, 1.5f, 0.35f)
}

private fun DrawScope.marker(color: Color) {
    shape(color, 0.3f to 0.15f, 0.7f to 0f, 0.7f to 0.5f, 0.3f to 0.5f)
    shape(GRIP, 0.25f to 0.45f, 0.75f to 0.45f, 0.95f to 1.4f, 0.05f to 1.4f)
    body(color, 1.4f, 0.05f)
}

/** Width of the tool in hand. */
@Composable
fun WidthSlider(case: PenCase) {
    val name = stringResource(R.string.width)
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        IconButton({ case.pickWidth(case.width - 1) }, enabled = case.width > WIDTHS.first) {
            Icon(painterResource(R.drawable.ic_minus), stringResource(R.string.thinner))
        }
        Slider(
            case.width.toFloat(),
            { case.pickWidth(it.roundToInt()) },
            Modifier.weight(1f).semantics { contentDescription = name },
            valueRange = WIDTHS.first.toFloat()..WIDTHS.last.toFloat(),
        )
        Text("${case.width}", Modifier.widthIn(min = 32.dp), textAlign = TextAlign.Center)
        IconButton({ case.pickWidth(case.width + 1) }, enabled = case.width < WIDTHS.last) {
            Icon(painterResource(R.drawable.ic_add), stringResource(R.string.thicker))
        }
    }
}

@Composable
private fun SwitchRow(@StringRes text: Int, isOn: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(isOn, role = SemanticsRole.Switch, onValueChange = onChange).padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(stringResource(text), Modifier.weight(1f))
        Switch(isOn, null)
    }
}

/** The usual colours, page by page; the first page has those the user mixed. */
@Composable
fun ColorPages(case: PenCase, dark: Boolean, chosen: Int?, onColor: (Int) -> Unit) {
    var asks by remember { mutableStateOf(false) }
    val pages = listOf(case.ownColors) + PALETTES
    val pager = rememberPagerState(maxOf(1, pages.indexOfFirst { chosen in it })) { pages.size }
    Row(verticalAlignment = Alignment.CenterVertically) {
        HorizontalPager(pager, Modifier.weight(1f)) { page ->
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), Arrangement.SpaceBetween) {
                if (pages[page].isEmpty()) Text(stringResource(R.string.no_own_colors), Modifier.padding(8.dp))
                pages[page].forEachIndexed { index, color ->
                    ColorChoice(stringResource(R.string.color, index + 1), inkOnPaper(color, dark), color == chosen) { onColor(color) }
                }
            }
        }
        IconButton({ asks = true }) { Icon(painterResource(R.drawable.ic_palette), stringResource(R.string.any_color)) }
    }
    Row(Modifier.padding(6.dp), Arrangement.spacedBy(12.dp)) {
        for (page in pages.indices) {
            val color = if (page == pager.currentPage) MaterialTheme.colorScheme.onSurface else MaterialTheme.colorScheme.outlineVariant
            Box(Modifier.size(7.dp).background(color, CircleShape))
        }
    }
    if (asks) {
        ColorDialog(chosen ?: PALETTES[0][1], case.ownColors, dark, { asks = false }) {
            asks = false
            case.addColor(it)
            onColor(it)
        }
    }
}

@Composable
fun EraserCard(case: PenCase, onEraseAll: () -> Unit, onClose: () -> Unit, modifier: Modifier) {
    val kind = case.eraser
    CardBox(modifier) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(R.string.eraser), Modifier.padding(start = 8.dp).weight(1f), style = MaterialTheme.typography.titleMedium)
            CloseButton(onClose)
        }
        for ((name, isExact) in listOf(R.string.whole_strokes to false, R.string.exact to true)) {
            Row(
                Modifier
                    .fillMaxWidth()
                    .heightIn(min = 48.dp)
                    .selectable(kind.isExact == isExact, role = SemanticsRole.RadioButton) { case.pick(kind.copy(isExact = isExact)) }
                    .padding(horizontal = 8.dp),
                Arrangement.spacedBy(16.dp),
                Alignment.CenterVertically,
            ) {
                RadioButton(kind.isExact == isExact, null)
                Text(stringResource(name))
            }
        }
        WidthSlider(case)
        SwitchRow(R.string.only_marker, kind.onlyMarker) { case.pick(kind.copy(onlyMarker = it)) }
        HorizontalDivider()
        TextButton(onEraseAll) { Text(stringResource(R.string.erase_page), style = MaterialTheme.typography.titleSmall) }
    }
}

/** What can be done with the chosen things. */
@Composable
fun SelectionCard(case: PenCase, dark: Boolean, view: PenView, modifier: Modifier) = CardBox(modifier) {
    Row {
        IconButton({ view.changeSelection(Lasso::duplicate) }) {
            Icon(painterResource(R.drawable.ic_duplicate), stringResource(R.string.duplicate))
        }
        IconButton({ view.changeSelection { lasso -> lasso.copy()?.let { case.clipboard = it } } }) {
            Icon(painterResource(R.drawable.ic_copy), stringResource(R.string.copy))
        }
        Spacer(Modifier.weight(1f))
        IconButton({ view.changeSelection(Lasso::delete) }) {
            Icon(painterResource(R.drawable.ic_delete), stringResource(R.string.delete))
        }
    }
    ColorPages(case, dark, null) { color -> view.changeSelection { it.recolor(color) } }
}

/** One line that says what to do with the tool in hand. */
@Composable
fun HintCard(@StringRes text: Int, modifier: Modifier, onPaste: (() -> Unit)?) {
    Surface(modifier.padding(10.dp), CircleShape, MaterialTheme.colorScheme.surfaceContainerHigh, shadowElevation = 4.dp) {
        Row(Modifier.padding(16.dp, 4.dp).heightIn(min = 36.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(text), Modifier.weight(1f, fill = false), style = MaterialTheme.typography.bodyMedium)
            if (onPaste != null) TextButton(onPaste) { Text(stringResource(R.string.paste)) }
        }
    }
}
