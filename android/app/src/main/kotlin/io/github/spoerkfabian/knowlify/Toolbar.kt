package io.github.spoerkfabian.knowlify

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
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
    Tool.TEXT -> R.drawable.ic_keyboard
}

/** What is opened over the page. */
sealed interface Card {
    /** Everything about the tool in hand. */
    data object OfTool : Card
    data object Width : Card

    /** Another colour for the place [index] next to the tools. */
    data class QuickColor(val index: Int) : Card
}

/** Undo and redo. */
class Steps(val canUndo: Boolean, val canRedo: Boolean, val undo: () -> Unit, val redo: () -> Unit)

/** The tools in one line. A tool that is in hand already opens its [card]. */
@Composable
fun Toolbar(
    case: PenCase,
    dark: Boolean,
    steps: Steps,
    card: Card?,
    onCard: (Card?) -> Unit,
    modifier: Modifier,
    end: @Composable () -> Unit,
) {
    Surface(modifier.fillMaxWidth(), color = MaterialTheme.colorScheme.surfaceContainer) {
        BoxWithConstraints {
            Row(
                Modifier.horizontalScroll(rememberScrollState()).widthIn(min = maxWidth).padding(horizontal = 8.dp),
                Arrangement.Center,
                Alignment.CenterVertically,
            ) {
                for (tool in listOf(Tool.TEXT, Tool.PEN, Tool.MARKER, Tool.ERASER, Tool.LASSO)) {
                    val isHeld = case.tool == tool
                    ToolButton(stringResource(label(tool)), isHeld, {
                        val hasCard = tool == Tool.PEN || tool == Tool.MARKER || tool == Tool.ERASER
                        onCard(if (isHeld && hasCard && card != Card.OfTool) Card.OfTool else null)
                        case.pick(tool)
                    }) { Icon(painterResource(icon(tool)), null) }
                }
                Line()
                Step(R.drawable.ic_undo, R.string.undo, steps.canUndo, steps.undo)
                Step(R.drawable.ic_redo, R.string.redo, steps.canRedo, steps.redo)
                Line()
                case.quickColors.forEachIndexed { index, color ->
                    val isInHand = case.inHand?.look?.color == color
                    ColorChoice(stringResource(R.string.color, index + 1), inkOnPaper(color, dark), isInHand) {
                        onCard(if (isInHand) Card.QuickColor(index) else null)
                        if (case.inHand == null) case.pick(Tool.PEN)
                        case.pick(color)
                    }
                }
                ToolButton(stringResource(R.string.width), card == Card.Width, {
                    onCard(if (card == Card.Width) null else Card.Width)
                }) {
                    val height = 2.dp + 10.dp * (case.width / WIDTHS.last.toFloat())
                    Box(Modifier.size(24.dp, height).background(MaterialTheme.colorScheme.onSurface, CircleShape))
                }
                end()
            }
        }
    }
}

@Composable
private fun Step(@DrawableRes icon: Int, @StringRes name: Int, isPossible: Boolean, onClick: () -> Unit) {
    IconButton(onClick, enabled = isPossible) { Icon(painterResource(icon), stringResource(name)) }
}

@Composable
private fun Line() = VerticalDivider(Modifier.padding(horizontal = 6.dp).size(1.dp, 24.dp))

/** A round button; a lighter circle marks the chosen one. */
@Composable
fun ToolButton(name: String, selected: Boolean, onClick: () -> Unit, content: @Composable BoxScope.() -> Unit) {
    val fill = if (selected) MaterialTheme.colorScheme.surfaceContainerHighest else Color.Transparent
    Box(
        Modifier
            .padding(vertical = 3.dp)
            .size(46.dp)
            .padding(2.dp)
            .clip(CircleShape)
            .background(fill)
            .selectable(selected = selected, onClick = onClick)
            .semantics { contentDescription = name },
        Alignment.Center,
    ) {
        content()
    }
}

/** A dot of the colour [argb]; a ring marks the chosen one. */
@Composable
fun ColorChoice(name: String, argb: Int, selected: Boolean, onClick: () -> Unit) {
    val ring = if (selected) MaterialTheme.colorScheme.primary else Color.Transparent
    Box(
        Modifier
            .size(38.dp)
            .clip(CircleShape)
            .selectable(selected = selected, onClick = onClick)
            .border(2.dp, ring, CircleShape)
            .semantics { contentDescription = name },
        Alignment.Center,
    ) {
        Box(
            Modifier
                .size(26.dp)
                .background(Color(argb), CircleShape)
                .border(1.dp, MaterialTheme.colorScheme.outlineVariant, CircleShape),
        )
    }
}
