package io.github.spoerkfabian.knowlify

import androidx.annotation.StringRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

/** Columns and rows of the ready colours. The first column is gray. */
private const val COLUMNS = 13
private const val ROWS = 13

/** The row with the full colours; above it they are paler, below it darker. */
private const val FULL_ROW = 6

private fun hsv(hue: Float, saturation: Float, value: Float) =
    android.graphics.Color.HSVToColor(floatArrayOf(hue, saturation, value))

/** The ready colour at this place. */
fun readyColor(column: Int, row: Int): Int {
    if (column == 0) return hsv(0f, 0f, 1 - row / (ROWS - 1f))
    val hue = (column - 1) * 360f / (COLUMNS - 1)
    return if (row <= FULL_ROW) {
        hsv(hue, 0.1f + 0.9f * row / FULL_ROW, 1f)
    } else {
        hsv(hue, 1f, 1 - 0.75f * (row - FULL_ROW) / (ROWS - 1 - FULL_ROW))
    }
}

/** Lets the user choose any colour, or one of [own]. */
@Composable
fun ColorDialog(start: Int, own: List<Int>, dark: Boolean, onClose: () -> Unit, onColor: (Int) -> Unit) {
    // Not made from the colour each time: gray has no hue, and the mark would jump.
    var parts by remember { mutableStateOf(partsOf(start)) }
    var hex by remember { mutableStateOf(hexOf(start)) }
    var isSpectrum by remember { mutableStateOf(false) }
    val typed = colorOf(hex)

    fun take(new: FloatArray) {
        parts = new
        hex = hexOf(android.graphics.Color.HSVToColor(new))
    }

    AlertDialog(
        onDismissRequest = onClose,
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(14.dp)) {
                Row(Modifier.fillMaxWidth()) {
                    Tab(R.string.swatches, !isSpectrum, Modifier.weight(1f)) { isSpectrum = false }
                    Tab(R.string.spectrum, isSpectrum, Modifier.weight(1f)) { isSpectrum = true }
                }
                if (isSpectrum) {
                    Field(R.string.spectrum, { x, y -> take(floatArrayOf(x * 360f, y, parts[2])) }) { spectrum(parts) }
                    val name = stringResource(R.string.brightness)
                    Slider(
                        parts[2],
                        { take(floatArrayOf(parts[0], parts[1], it)) },
                        Modifier.semantics { contentDescription = name },
                    )
                } else {
                    Field(R.string.swatches, { x, y ->
                        val column = (x * COLUMNS).toInt().coerceAtMost(COLUMNS - 1)
                        val row = (y * ROWS).toInt().coerceAtMost(ROWS - 1)
                        take(partsOf(readyColor(column, row)))
                    }) { swatches(typed) }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.CenterVertically) {
                    // Before and after, as they look on the paper.
                    Canvas(Modifier.size(64.dp, 44.dp).clip(RoundedCornerShape(10.dp))) {
                        drawRect(Color(inkOnPaper(start, dark)))
                        drawRect(Color(inkOnPaper(typed ?: start, dark)), Offset(size.width / 2, 0f))
                    }
                    OutlinedTextField(
                        hex,
                        {
                            hex = it
                            colorOf(it)?.let { color -> parts = partsOf(color) }
                        },
                        label = { Text(stringResource(R.string.color_code)) },
                        isError = typed == null,
                        singleLine = true,
                    )
                }
                if (own.isNotEmpty()) {
                    Row {
                        own.take(6).forEachIndexed { index, color ->
                            ColorChoice(stringResource(R.string.color, index + 1), inkOnPaper(color, dark), color == typed) {
                                take(partsOf(color))
                            }
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton({ typed?.let(onColor) }, enabled = typed != null) { Text(stringResource(R.string.ok)) }
        },
        dismissButton = { TextButton(onClose) { Text(stringResource(R.string.cancel)) } },
        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
    )
}

/** Hue, saturation and brightness. */
private fun partsOf(color: Int) = FloatArray(3).also { android.graphics.Color.colorToHSV(color, it) }

@Composable
private fun Tab(@StringRes name: Int, selected: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val fill = if (selected) MaterialTheme.colorScheme.surfaceContainerHighest else Color.Transparent
    TextButton(onClick, modifier.background(fill, CircleShape)) {
        Text(stringResource(name), color = MaterialTheme.colorScheme.onSurface)
    }
}

/** A square to touch and drag in; [onPlace] gets parts of its width and height. */
@Composable
private fun Field(@StringRes name: Int, onPlace: (Float, Float) -> Unit, draw: DrawScope.() -> Unit) {
    val description = stringResource(name)
    val place by rememberUpdatedState(onPlace)
    Canvas(
        Modifier
            .fillMaxWidth()
            .aspectRatio(1.1f)
            .clip(RoundedCornerShape(8.dp))
            .semantics { contentDescription = description }
            .pointerInput(Unit) {
                fun tell(at: Offset) =
                    place((at.x / size.width).coerceIn(0f, 1f), (at.y / size.height).coerceIn(0f, 1f))
                awaitEachGesture {
                    val down = awaitFirstDown()
                    down.consume() // Or the dialog would scroll.
                    tell(down.position)
                    while (true) {
                        val change = awaitPointerEvent().changes.find { it.id == down.id } ?: break
                        if (!change.pressed) break
                        change.consume()
                        tell(change.position)
                    }
                }
            },
    ) { draw() }
}

private fun DrawScope.swatches(chosen: Int?) {
    // A little larger than needed, or thin lines would show between them.
    val cell = Size(size.width / COLUMNS, size.height / ROWS)
    fun place(column: Int, row: Int) = Offset(column * cell.width, row * cell.height)
    val places = (0 until COLUMNS).flatMap { column -> (0 until ROWS).map { column to it } }
    for ((column, row) in places) {
        drawRect(Color(readyColor(column, row)), place(column, row), Size(cell.width + 1, cell.height + 1))
    }
    val (column, row) = places.find { (column, row) -> readyColor(column, row) == chosen } ?: return
    drawRect(Color.White, place(column, row), cell, style = Stroke(3.dp.toPx()))
}

/** Hues from left to right, paler at the top. */
private fun DrawScope.spectrum(parts: FloatArray) {
    drawRect(Brush.horizontalGradient((0..6).map { Color(hsv(it * 60f, 1f, 1f)) }))
    drawRect(Brush.verticalGradient(listOf(Color.White, Color.White.copy(alpha = 0f))))
    val mark = Offset(parts[0] / 360f * size.width, parts[1] * size.height)
    drawCircle(Color(android.graphics.Color.HSVToColor(parts)), 12.dp.toPx(), mark)
    drawCircle(Color.White, 12.dp.toPx(), mark, style = Stroke(3.dp.toPx()))
}
