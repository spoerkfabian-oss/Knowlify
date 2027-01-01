package io.github.spoerkfabian.knowlify

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.core.content.edit
import androidx.lifecycle.withResumed

private const val DARK = "dark"

private val DARK_COLORS = darkColorScheme(
    primary = Color(0xFF6CB2FF),
    onPrimary = Color(0xFF00315C),
    primaryContainer = Color(0xFF1F5FA8),
    onPrimaryContainer = Color.White,
    background = Color.Black,
    surface = Color.Black,
    onSurface = Color(0xFFF2F2F2),
    surfaceContainer = Color(0xFF242426),
    surfaceContainerHigh = Color(0xFF2E2E30),
    surfaceContainerHighest = Color(0xFF4A4A4D),
    secondaryContainer = Color(0xFF4A4A4D),
)
private val LIGHT_COLORS = lightColorScheme(
    primary = Color(0xFF1767C2),
    primaryContainer = Color(0xFF1767C2),
    onPrimaryContainer = Color.White,
    background = Color(0xFFF4F4F7),
    surface = Color(0xFFF4F4F7),
    surfaceContainer = Color.White,
    surfaceContainerHigh = Color.White,
    surfaceContainerHighest = Color(0xFFE1E1E6),
    secondaryContainer = Color(0xFFE1E1E6),
)

/** The app's window: the list of notes, or the open note. */
class MainActivity : ComponentActivity() {
    private val desk by lazy { (application as KnowlifyApp).desk }
    private val storage = StorageRequest(this)
    private val settings by lazy { settings(this) }
    private val case by lazy { PenCase(settings, hasPen(this)) }
    private var mayUseFolder by mutableStateOf(false)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        var dark by mutableStateOf(settings.getBoolean(DARK, true))
        setContent {
            LaunchedEffect(dark) {
                val none = android.graphics.Color.TRANSPARENT
                val bars = if (dark) SystemBarStyle.dark(none) else SystemBarStyle.light(none, none)
                enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
            }
            MaterialTheme(if (dark) DARK_COLORS else LIGHT_COLORS) {
                Surface(Modifier.fillMaxSize()) {
                    Screen(dark) {
                        dark = it
                        settings.edit { putBoolean(DARK, it) }
                    }
                }
            }
        }
    }

    @Composable
    private fun Screen(dark: Boolean, onDark: (Boolean) -> Unit) {
        val open = desk.open
        val shared = desk.shared
        LaunchedEffect(shared) {
            // Android opens nothing while the app is in the background, so the file waits for the user.
            if (shared != null) withResumed {
                desk.handedOn()
                share(this@MainActivity, shared)
            }
        }
        if (desk.isExporting) {
            AlertDialog({}, confirmButton = {}, text = { Text(stringResource(R.string.making_file)) })
        }
        when {
            open != null -> key(open) { NoteScreen(desk, open, case, dark, onDark) }
            desk.isReady -> NoteListScreen(desk, dark, onDark)
            !mayUseFolder -> AccessScreen(storage::ask)
            else -> StartScreen(desk) { desk.start(notesFolder()) }
        }
    }

    override fun onStart() {
        super.onStart()
        desk.sync.shown(true)
    }

    override fun onStop() {
        desk.sync.shown(false)
        super.onStop()
    }

    override fun onResume() {
        super.onResume()
        mayUseFolder = mayUseNotesFolder(this)
        when {
            desk.open != null -> {}
            desk.isReady -> desk.refresh()
            mayUseFolder -> desk.start(notesFolder())
        }
    }
}
