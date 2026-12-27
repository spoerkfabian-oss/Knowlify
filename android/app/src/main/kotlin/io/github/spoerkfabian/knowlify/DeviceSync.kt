package io.github.spoerkfabian.knowlify

import android.content.Context
import android.net.wifi.WifiManager
import android.os.Build
import android.provider.Settings
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import io.github.spoerkfabian.knowlify.core.Devices
import io.github.spoerkfabian.knowlify.core.DevicesState
import io.github.spoerkfabian.knowlify.core.DevicesWatcher
import io.github.spoerkfabian.knowlify.core.NotesFolder
import io.github.spoerkfabian.knowlify.core.Problem
import java.io.File
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val DEVICES = "devices"

/** The last changes still go to the other devices this long after the app was left. */
private const val STAY_MS = 30_000L
private const val TRY_AGAIN_MS = 3_000L

/**
 * Exchanges the notes with the user's other devices while the app is on the screen. Used on the main thread;
 * everything slow happens on [files].
 */
class DeviceSync(private val context: Context, private val scope: CoroutineScope, private val files: CoroutineDispatcher) {
    private val settings = settings(context)

    /** The user wants it. */
    var isOn by mutableStateOf(settings.getBoolean(DEVICES, false))
        private set

    /** Null while nothing is running. */
    var state: DevicesState? by mutableStateOf(null)
        private set

    /** Why it is not running although it should. */
    var problem: String? by mutableStateOf(null)
        private set

    /** Called when notes were changed for another device. */
    var onNotes: () -> Unit = {}

    private var folder: NotesFolder? = null
    private var isShown = false
    private var running: Devices? = null
    private var watcher: Watcher? = null
    private var job: Job? = null

    /** Without this, many devices do not hear what is sent to all in the Wi-Fi. */
    private val hearsAll by lazy {
        val wifi = context.applicationContext.getSystemService(WifiManager::class.java)
        wifi?.createMulticastLock("knowlify")?.apply { setReferenceCounted(false) }
    }

    /** The notes to exchange. */
    fun use(folder: NotesFolder) {
        this.folder = folder
        update()
    }

    fun turn(on: Boolean) {
        isOn = on
        settings.edit { putBoolean(DEVICES, on) }
        update()
    }

    /** The app came to the screen or left it. */
    fun shown(isShown: Boolean) {
        this.isShown = isShown
        update()
    }

    /** Starts or stops. One job at a time: the next one waits until the one before is through. */
    private fun update() {
        val before = job
        before?.cancel()
        job = scope.launch {
            before?.join()
            val folder = folder
            if (isOn && isShown && folder != null) {
                start(folder)
            } else {
                if (isOn) delay(STAY_MS)
                stop()
            }
        }
    }

    private suspend fun start(folder: NotesFolder) {
        while (running == null) {
            try {
                val new = Watcher()
                watcher = new
                // Not to be cancelled, or what was started would never be stopped.
                withContext(NonCancellable) {
                    running = withContext(files) {
                        Devices.start(folder, File(context.filesDir, DEVICES).path, name(), new)
                    }
                }
                problem = null
                hearsAll?.acquire()
            } catch (e: Problem) {
                problem = e.message
                delay(TRY_AGAIN_MS)
            }
        }
    }

    private suspend fun stop() {
        val devices = running
        running = null
        watcher = null
        state = null
        problem = null
        hearsAll?.release()
        withContext(NonCancellable + files) { devices?.close() }
    }

    private inner class Watcher : DevicesWatcher {
        override fun changed(state: DevicesState) {
            // What was sent before it was stopped may arrive afterwards.
            scope.launch { if (watcher === this@Watcher) take(state) }
        }
    }

    private fun take(new: DevicesState) {
        val before = state?.changes ?: 0uL
        state = new
        if (new.changes > before) onNotes()
    }

    /** Something was written into the folder. */
    fun noteChanged() {
        running?.noteChanged()
    }

    fun showCode() = ask { it.showCode() }

    fun enterCode(code: String, address: String) = ask { it.enterCode(code, address) }

    fun endPairing() = ask { it.endPairing() }

    fun forget(id: String) = ask { it.forget(id) }

    private fun ask(what: (Devices) -> Unit) {
        val devices = running ?: return
        scope.launch {
            try {
                withContext(files) { what(devices) }
            } catch (e: Problem) {
                problem = e.message
            }
        }
    }

    /** What the other devices call this one. */
    private fun name(): String =
        Settings.Global.getString(context.contentResolver, Settings.Global.DEVICE_NAME)?.takeIf { it.isNotBlank() } ?: Build.MODEL
}
