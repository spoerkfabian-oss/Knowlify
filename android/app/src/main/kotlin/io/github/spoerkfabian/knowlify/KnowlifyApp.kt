package io.github.spoerkfabian.knowlify

import android.app.Application
import android.content.Context
import android.content.SharedPreferences
import java.util.concurrent.Executors
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.asCoroutineDispatcher

/** What the user set up in this app. */
fun settings(context: Context): SharedPreferences = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

/** The app's process. */
class KnowlifyApp : Application() {
    private fun thread() = Executors.newSingleThreadExecutor().asCoroutineDispatcher()

    /** All state; see [Desk]. */
    val desk by lazy {
        val scope = MainScope()
        val store = settings(this)
        Desk(scope, thread(), thread(), cacheDir, Pins(store), FolderColors(store), Order(store), DeviceSync(this, scope, thread()))
    }
}
