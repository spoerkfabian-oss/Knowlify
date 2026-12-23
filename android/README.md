# Android app

The tablet version of Knowlify for the pen (Galaxy Tab S6 Lite and similar, Android 10 or newer).
Written in Kotlin with Compose; strokes are drawn by Google's `androidx.ink` (Apache-2.0).

**So far this is only a pen test:** one page to write on, nothing is saved. It installs beside the later
app ("Knowlify pen test").

| File | Content |
|---|---|
| `PenInput.kt` | Rules: only the pen writes, fingers move the page, the pen's button erases |
| `PaperColor.kt` | How ink looks on dark paper (black is shown white, but kept as black) |
| `Sheet.kt` | The strokes of a page with undo and redo |
| `PenView.kt` | Turns touches into strokes and draws the page |
| `MainActivity.kt` | Toolbar and window |

Build (needs JDK 21, Gradle 8.14 and the Android SDK 36, `ANDROID_HOME` set):

```sh
cd android
gradle :app:testDebugUnitTest :app:lintDebug :app:assembleDebug
```

The app lands in `app/build/outputs/apk/debug/`. The emulator needs `-PemulatorAbi=x86_64`.

With a device or emulator connected, `gradle :app:connectedDebugAndroidTest` writes, marks, erases and moves
the page with made-up pen and finger events. (`adb shell input stylus` is no use on Android 11: its events
do not say that they come from a pen.)
