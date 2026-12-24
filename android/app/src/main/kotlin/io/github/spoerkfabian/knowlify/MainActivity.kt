package io.github.spoerkfabian.knowlify

import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.core.content.edit

private const val DARK = "dark"

/** The app's window: the list of notes, or the open note. */
class MainActivity : ComponentActivity() {
    private val desk by lazy { (application as KnowlifyApp).desk }
    private val storage = StorageRequest(this)
    private val settings by lazy { getSharedPreferences("settings", MODE_PRIVATE) }
    private var mayUseFolder by mutableStateOf(false)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        var dark by mutableStateOf(settings.getBoolean(DARK, true))
        setContent {
            LaunchedEffect(dark) {
                val none = Color.TRANSPARENT
                val bars = if (dark) SystemBarStyle.dark(none) else SystemBarStyle.light(none, none)
                enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
            }
            MaterialTheme(if (dark) darkColorScheme() else lightColorScheme()) {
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
        when {
            open != null -> key(open) { NoteScreen(desk, open, dark, onDark) }
            desk.isReady -> NoteListScreen(desk, dark, onDark)
            !mayUseFolder -> AccessScreen(storage::ask)
            else -> StartScreen(desk) { desk.start(notesFolder()) }
        }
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
