# Android app

The tablet version of Knowlify for the pen (Galaxy Tab S6 Lite and similar, Android 10 or newer).
Written in Kotlin with Compose; strokes are drawn by Google's `androidx.ink` (Apache-2.0).

It keeps pen notes as `.knowlify` files in `Documents/Knowlify`, so it asks once for access to all files.
Files are read, changed and saved by the Rust crate `knowlify-mobile`; there is no file format in Kotlin.
The test version is called "Knowlify (test)" and installs beside the later app.

| Module / file | Content |
|---|---|
| `core/` | Builds `crates/knowlify-mobile` with `cargo ndk` and writes its Kotlin side |
| `KnowlifyApp.kt`, `MainActivity.kt` | Start, window, colours |
| `StorageAccess.kt` | The notes' folder and the permission for it |
| `Desk.kt` | State of the app: list, open note, saving by itself |
| `NoteList.kt`, `Folders.kt`, `Preview.kt` | Folders and notes as tiles with previews; the folder tree at the side, a drawer on phones |
| `StartScreens.kt` | Asks for access; reports a folder that cannot be opened |
| `DeviceSync.kt`, `DevicesScreen.kt` | Exchanging notes with other devices in the same Wi-Fi; the page to connect them |
| `Tidying.kt`, `Pins.kt` | Renaming, moving, deleting and pinning notes; folders and their colours; the bin |
| `NoteScreen.kt`, `Toolbar.kt` | The open note: menus at the top, the tools below them, or at the bottom on phones |
| `ToolCards.kt`, `ColorDialog.kt` | What a second tap on a tool opens: kind, width, colour; any colour |
| `PageStrip.kt` | All pages of a note small |
| `PageMenu.kt`, `TextDialog.kt`, `Insert.kt` | Pages and paper; typing text and check lists; reading pictures and PDFs to insert |
| `PenCase.kt` | What was picked last: tool, colours, widths, kind of eraser, favourite pens, what was copied |
| `Sheet.kt`, `StrokeFile.kt` | The note's pages and strokes, between the file's units and the screen's |
| `PenInput.kt` | Rules: the pen writes and fingers move the page, or one finger writes and two move it; the pen's button erases |
| `PenView.kt` | Turns touches into strokes and draws the pages |
| `Eraser.kt`, `Lasso.kt` | Erasing (whole strokes or only what is touched); choosing, moving, turning, scaling, changing and copying strokes, text and pictures |
| `PdfExport.kt` | A note as PDF, handed to another app |
| `PageArt.kt`, `PaperColor.kt`, `Images.kt` | Paper, typed text, pictures and PDF pages |

Texts are in `res/values` (English) and `res/values-de` (German); the device's language decides.

Build (needs JDK 21, Gradle 8.14, the Android SDK 36 with an NDK, `ANDROID_HOME` set, `cargo-ndk` and the
Rust target `aarch64-linux-android`):

```sh
cd android
gradle :app:testDebugUnitTest :app:lintDebug :app:assembleDebug
```

The app lands in `app/build/outputs/apk/debug/`. The emulator needs `-PemulatorAbi=x86_64`.

With a device or emulator connected, `gradle :app:connectedDebugAndroidTest` writes, erases, chooses
with the lasso, types, inserts pages, pictures and a PDF, tidies up, saves and opens again with made-up pen and finger events. (`adb shell input stylus` is no use on Android 11: its events
do not say that they come from a pen.)
