package io.github.spoerkfabian.knowlify

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Environment
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.net.toUri
import java.io.File

/** The notes: visible to the user, and still there after the app is uninstalled. */
fun notesFolder(): File =
    File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOCUMENTS), "Knowlify")

/** Whether the app may use [notesFolder]. */
fun mayUseNotesFolder(context: Context): Boolean = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
    Environment.isExternalStorageManager()
} else {
    context.checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED
}

/** Asks for the access. Create together with the activity; the answer shows when it is resumed. */
class StorageRequest(private val activity: ComponentActivity) {
    private val permission = activity.registerForActivityResult(ActivityResultContracts.RequestPermission()) {}

    fun ask() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
            permission.launch(Manifest.permission.WRITE_EXTERNAL_STORAGE)
            return
        }
        val app = "package:${activity.packageName}".toUri()
        try {
            activity.startActivity(Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, app))
        } catch (_: ActivityNotFoundException) {
            // Some devices only have the page that lists all apps.
            activity.startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
        }
    }
}
