package io.github.spoerkfabian.knowlify

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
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
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView

private val COLORS = listOf(
    Color.Black,
    Color(0xFF1E5BD0),
    Color(0xFFD32F2F),
    Color(0xFF2E7D32),
    Color(0xFFFFC107),
)

/** The pen test: one page to write on. Nothing is saved. */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            var dark by rememberSaveable { mutableStateOf(true) }
            LaunchedEffect(dark) {
                val none = android.graphics.Color.TRANSPARENT
                val bars = if (dark) SystemBarStyle.dark(none) else SystemBarStyle.light(none, none)
                enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
            }
            MaterialTheme(if (dark) darkColorScheme() else lightColorScheme()) {
                Surface(Modifier.fillMaxSize()) { PenTest(dark) { dark = it } }
            }
        }
    }
}

@StringRes
private fun label(tool: Tool): Int = when (tool) {
    Tool.PEN -> R.string.pen
    Tool.MARKER -> R.string.marker
    Tool.ERASER -> R.string.eraser
}

@Composable
private fun PenTest(dark: Boolean, onDark: (Boolean) -> Unit) {
    var tool by remember { mutableStateOf(Tool.PEN) }
    var color by remember { mutableStateOf(COLORS.first()) }
    var canUndo by remember { mutableStateOf(false) }
    var canRedo by remember { mutableStateOf(false) }
    val context = LocalContext.current
    val view = remember {
        lateinit var created: PenView
        created = PenView(context) {
            canUndo = created.sheet.canUndo
            canRedo = created.sheet.canRedo
        }
        created
    }
    Column(Modifier.safeDrawingPadding()) {
        Row(
            Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            for (choice in Tool.entries) {
                FilterChip(
                    selected = tool == choice,
                    onClick = { tool = choice },
                    label = { Text(stringResource(label(choice))) },
                )
            }
            COLORS.forEachIndexed { index, choice ->
                val shown = Color(inkOnPaper(choice.toArgb(), dark))
                ColorDot(stringResource(R.string.color, index + 1), shown, color == choice) {
                    color = choice
                }
            }
            TextButton(onClick = view::undo, enabled = canUndo) { Text(stringResource(R.string.undo)) }
            TextButton(onClick = view::redo, enabled = canRedo) { Text(stringResource(R.string.redo)) }
            FilterChip(
                selected = dark,
                onClick = { onDark(!dark) },
                label = { Text(stringResource(R.string.dark)) },
            )
            Text(stringResource(R.string.not_saved), style = MaterialTheme.typography.labelMedium)
        }
        AndroidView(
            factory = { view },
            modifier = Modifier.weight(1f).fillMaxSize(),
            update = {
                it.tool = tool
                it.penColor = color.toArgb()
                it.darkPaper = dark
            },
        )
    }
}

@Composable
private fun ColorDot(name: String, color: Color, selected: Boolean, onClick: () -> Unit) {
    val ring = if (selected) MaterialTheme.colorScheme.primary else Color.Transparent
    Box(
        Modifier
            .size(44.dp)
            .clip(CircleShape)
            .selectable(selected = selected, onClick = onClick)
            .border(3.dp, ring, CircleShape)
            .padding(8.dp)
            .background(color, CircleShape)
            .semantics { contentDescription = name },
    )
}
