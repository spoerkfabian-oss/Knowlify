package io.github.spoerkfabian.knowlify

import android.app.Application
import java.util.concurrent.Executors
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.asCoroutineDispatcher

/** The app's process. */
class KnowlifyApp : Application() {
    /** All state; see [Desk]. */
    val desk by lazy { Desk(MainScope(), Executors.newSingleThreadExecutor().asCoroutineDispatcher()) }
}
