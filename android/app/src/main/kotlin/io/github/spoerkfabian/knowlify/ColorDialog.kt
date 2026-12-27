package io.github.spoerkfabian.knowlify

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

private const val HUES = 10

/** Saturation and brightness of the rows, from pale to dark. */
private val SHADES = listOf(0.35f to 1f, 0.65f to 0.95f, 0.9f to 0.85f, 0.95f to 0.6f, 0.9f to 0.35f)

private fun hsv(hue: Float, saturation: Float, value: Float) =
    android.graphics.Color.HSVToColor(floatArrayOf(hue, saturation, value))

private val GRAYS = (0 until HUES).map { hsv(0f, 0f, it / (HUES - 1f)) }

/** Ready colours, from pale to dark, the last row gray. */
private val READY = SHADES.map { (s, v) -> (0 until HUES).map { hsv(it * 360f / HUES, s, v) } } + listOf(GRAYS)

/** Lets the user choose any colour. Colours are shown as they look on the paper. */
@Composable
fun ColorDialog(start: Int, dark: Boolean, onClose: () -> Unit, onColor: (Int) -> Unit) {
    // Not made from the colour each time: gray has no hue, and the slider would jump.
    var parts by remember { mutableStateOf(FloatArray(3).also { android.graphics.Color.colorToHSV(start, it) }) }
    var hex by remember { mutableStateOf(hexOf(start)) }
    val typed = colorOf(hex)

    fun take(new: FloatArray) {
        parts = new
        hex = hexOf(android.graphics.Color.HSVToColor(new))
    }

    fun take(color: Int) = take(FloatArray(3).also { android.graphics.Color.colorToHSV(color, it) })

    AlertDialog(
        onDismissRequest = onClose,
        title = { Text(stringResource(R.string.any_color)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(4.dp)) {
                for (row in READY) {
                    Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                        for (color in row) Swatch(color, dark) { take(color) }
                    }
                }
                Part(R.string.hue, parts[0] / 360f) { take(floatArrayOf(it * 360f, parts[1], parts[2])) }
                Part(R.string.saturation, parts[1]) { take(floatArrayOf(parts[0], it, parts[2])) }
                Part(R.string.brightness, parts[2]) { take(floatArrayOf(parts[0], parts[1], it)) }
                Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) {
                    val shown = Color(inkOnPaper(typed ?: start, dark))
                    Box(Modifier.size(48.dp).background(shown, CircleShape))
                    OutlinedTextField(
                        hex,
                        {
                            hex = it
                            colorOf(it)?.let { color ->
                                parts = FloatArray(3).also { new -> android.graphics.Color.colorToHSV(color, new) }
                            }
                        },
                        label = { Text(stringResource(R.string.color_code)) },
                        isError = typed == null,
                        singleLine = true,
                    )
                }
            }
        },
        confirmButton = {
            TextButton({ typed?.let(onColor) }, enabled = typed != null) { Text(stringResource(R.string.use_color)) }
        },
        dismissButton = { TextButton(onClose) { Text(stringResource(R.string.cancel)) } },
    )
}

@Composable
private fun Swatch(color: Int, dark: Boolean, onClick: () -> Unit) {
    val name = hexOf(color)
    Box(
        Modifier
            .size(24.dp)
            .background(Color(inkOnPaper(color, dark)), MaterialTheme.shapes.extraSmall)
            .clickable(onClick = onClick)
            .semantics { contentDescription = name },
    )
}

@Composable
private fun Part(@StringRes label: Int, value: Float, onChange: (Float) -> Unit) {
    val name = stringResource(label)
    Column {
        Text(name, style = MaterialTheme.typography.labelMedium)
        Slider(value, onChange, Modifier.height(32.dp).semantics { contentDescription = name })
    }
}
