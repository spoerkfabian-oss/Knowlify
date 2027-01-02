# Notes

## Owner decisions
- 2026-12-23: Knowlify is written in Rust, Windows first, Linux too. Notes are plain `.md` files in a
  folder the user picks (no lock-in). The canvas is saved as versioned JSON.
- 2026-12-23: Licence MIT OR Apache-2.0 (like Musiton and Creative Hub).
- 2026-12-23: Knowlify is also the shared knowledge base of all suite projects. Each project's coder
  keeps one note in the private repo `spoerkfabian-oss/Knowledge`, about every 10 minutes while
  working (never woken up for it). Knowlify shows that folder locally.
- 2026-12-23: Wish: like Samsung Notes, with pen, on the Galaxy Tab S6 Lite, Zorin and Windows; import of
  all Samsung Notes; automatic sync.
- 2026-12-23: The tablet track comes before phases 1b–5. The owner moves to Knowlify completely: one
  import, then Samsung Notes is no longer used. First thing to try out: writing with the pen on the tablet.
- 2026-12-23: Sync goes directly between the devices in the same Wi-Fi: no account, no cloud.
- 2026-12-23: Wanted from Samsung Notes: everything except audio recording. Writing on PDFs, typed text
  and images on handwritten pages, and searching handwriting are required.
- 2026-12-23: Pen notes are their own kind of note: a separate file in the same list as the `.md` text notes,
  holding handwriting, typed text, images and PDF pages.
- 2026-12-23: Dark mode. The tablet app starts dark, a button switches to light. Dark ink is only *shown* light
  on dark paper; the stroke keeps the colour picked.
- 2026-12-23: Only one session works on Knowlify: "Knowlify mit Samsung-Notes-Import" (the owner's newest
  choice; it replaces "Rust Wissens-Notizbuch Projekt-Setup").
- 2026-12-23: A pen note is one single file, not a folder: easy to copy and send. Accepted price: every save
  writes the whole file, and damage can hit the whole note.
- 2026-12-23: On the tablet the notes lie visibly in `Documents/Knowlify` and survive uninstalling; the app
  asks once for access to all files.
- 2026-12-23: Every suite session builds the MCP server for its own program. This one was built by "Rust
  Wissens-Notizbuch Projekt-Setup"; everything else stays with "Knowlify mit Samsung-Notes-Import".
- 2026-12-24: The window takes over the basic idea of Musiton's look (flat, square, one blue; dark and
  light follow the system). A button connects Claude Code; Knowlify gets an installer with a window.

- 2026-12-24: Timesaver is built into Knowlify and on by default, but only on Windows and Linux, not on the
  tablet.
- 2026-12-26: Until 28 December only "Knowlify mit Samsung-Notes-Import" builds Knowlify, on
  `claude/keen-lamport-wwnzl5` (it holds everything from `claude/bold-franklin-ac2ko0` up to build-5). The other
  session's unsaved work on the tablet pages is given up; they are built anew here.
- 2027-01-01: PC: pictures and PDFs are inserted with a button, by dropping files on the window or with Ctrl+V (`insert.rs`,
  `app/inserts.rs`). Limits as on the tablet: 100 MB, 3000 pixels. Photos and pictures with EXIF data are written anew, upright and
  without the place where they were taken; other pictures stay as they are. The PDF pages come behind the page in view.
- 2027-01-02: PC and tablet (version 11): the order of the notes can be chosen; pinned ones stay first, and each device remembers its own.
  On the PC a search still shows the best matches first. Known: an imported note that gets the path of a
  deleted, pinned one is pinned, too.
- 2027-01-02: PC: German (`lang.rs`). The code stays English; every text shown goes through `tr`, which finds the German one, also for
  messages with names in them. In tests `tr` fails for a text without German. Messages of the operating system stay as they are.
- 2027-01-02: PC: all pages small (`page_strip.rs`) and full screen (pen notes only; Home leaves it). The small pages are drawn anew with every
  frame, without bends and joints: 1.1 ms more for ten visible pages with 400 strokes each.
- 2027-01-02: PC: pinned notes and folder colours (`marks.rs`), kept per vault in `marks.txt` beside the other settings, so each
  device has its own, as on the tablet. They follow when something is renamed or moved inside Knowlify, not by other programs.
- 2027-01-02: PC: up to six favourite pens, kept with the star in the card of pen and marker and remembered in `pens.txt`, as on the tablet.
- 2027-01-02: GitHub checks the tablet app too (`android.yml`): build, lint and unit tests, and the device tests in a simulated tablet.
  The permissions were looked at after the audit, and all are needed. Access to all files: the owner wants the notes visible in
  `Documents/Knowlify`, also those another program or an earlier installation put there, and a safe save (write beside, then rename) needs
  real paths, which Android's folder picker does not give. The other three are for the sync in the Wi-Fi.
- 2027-01-02: inserting takes at most 200 MB at once (what a note holds) and PDFs with up to 2000 pages.
- Releases will come from `main` as soon as it is the default branch on GitHub; the workflows are ready for both names.
- 2027-01-02: fixes after the code audit. Text notes over 5 MB could be saved, but not opened again. Now texts up to 64 MB are read, and
  nothing larger is ever written. Measured: egui's text field needs about 250 times the text's size in memory (40 MB of text: 9.7 GB),
  so texts over 5 MB are only shown, row by row (`large.rs`; 0.4 GB), and cannot be pasted.
  Devices with an older version get such notes, but cannot open them: update all. Also: the list of notes in the sync is at most 32 MB, a message
  to the MCP server at most 128 MB, GitHub Actions are pinned to commits, and a release needs the tests of both systems.
  Left as it is: the moment between looking at a file and replacing it. Only a program that changes the notes folder in that very
  moment could use it, and such a program can change the notes anyway.
- 2027-01-01: the system's clipboard was never switched on in the PC app (feature `clipboard` of `eframe`), so text could not be copied
  to or from other programs. It is on now. Lesson: tests that put events in by hand do not show that the system sends them.
- 2027-01-01: PC: the lasso (`lasso.rs`). Draw around things or click one; inside the frame they are moved, the full dot scales, the
  ring turns (not text). Colours, duplicate, copy, paste (also into another note), delete; Ctrl+A/C/X/V/D, Del, Esc. Every change is
  one undo step. Copying also gives other programs the chosen text, or `[Knowlify drawing]`: Ctrl+V takes our things only while that is
  still the last thing copied. A copy at the lower edge of a page with a fixed height goes above the original (on the tablet since version 10). Unlike on the tablet a click also takes a stroke, because a mouse hits it easily.
- 2027-01-01: PC: smoother pen lines. A mouse moved quickly leaves places far apart, which were joined by straight lines. Now
  they are joined by bends (`curve.rs`), only while drawing on the screen: the file keeps the places as they were. A line is evened
  out while it is drawn, so it does not jump any more when the pen is lifted.
- 2026-12-31: that session stopped with a handover; "Rust Wissens-Notizbuch Projekt-Setup" goes on, on
  `claude/bold-franklin-ac2ko0`.
- 2026-12-26: Tablet and PC get the layout of Samsung Notes (folders at the side, notes as tiles with a preview,
  tools at the top), with our own icons and name. This replaces Musiton's layout on the PC.
- 2027-01-01: The PC shows only notes the owner made, not every `.md` file on the computer.
- 2027-01-01: The owner sent 32 pictures of Samsung Notes on phone, tablet and laptop as the template: Knowlify takes
  over that arrangement, with its own icons and name. The pictures are private and not in this repo.
- 2027-01-01: Wishes that the Musiton and Creative Hub sessions pass on are to be done without asking again, unless the
  wish itself says that the owner must agree first.

## Contracts with the other suite apps
- Timesaver: the crate `trace-client`, pinned to a tag. Its session tells when to change something, such as a
  field for the program's name. Timesaver shows one program at a time, the first that connects.
- Creative Hub (from its `NOTES.md` and catalog): program `Knowlify.exe` / `knowlify`; folders
  `%LOCALAPPDATA%\Knowlify` and `/opt/knowlify`; `build.txt` (build number and newline) next to the
  program; releases `build-<n>`; files `Knowlify-setup.exe`, `Knowlify-portable.zip`,
  `Knowlify-linux-amd64.deb`, `Knowlify-linux-x86_64.rpm`, `Knowlify-linux-x86_64.tar.gz`.
- Creative Hub (its session, 2026-12-23) lists Knowlify as sixth app. It expects a per-user Windows setup
  made with cargo-packager (NSIS; `uninstall.exe` next to the program, `/P` updates silently), releases
  marked "latest", and the Linux package name `knowlify`.
- Ambiton (its session, 2026-12-23): presets are `.json` with `"format": "ambiton-preset"`; it ignores
  command-line arguments, so a link cannot open a preset yet.
- Command line for other apps: `knowlify --vault <folder> --open <note path inside the vault>`.

## Technical decisions
- The PC starts in `Documents/Knowlify`, like the tablet. Drives, the home folder (and what is around it), desktop, documents and
  downloads are refused as notes folder: the owner had opened the home folder and saw 2956 foreign `.md` files. Who
  has such a folder open is moved at the next start; pen notes and the text notes directly in it are copied
  (`own_folder.rs`), nothing is deleted. `--vault` still opens everything.
- Sync is off until the user turns it on, and belongs to one folder: opening another folder must not mix its notes
  into the tablet's. Versions are a counter per device and not the file time, because clocks differ and copying a
  file changes its time.
- `knowlify-cli` works on the files instead of talking to the window: it needs no running program, and the
  window already handles changes by others. The window shows them after F5 (phase 4 makes that automatic).
- `knowlify-cli` lists pen notes by name only. Reading their typed text comes with that part of the format (T1).
- Autosave 2 s after the last edit, on Ctrl+S, and when switching notes.
- Search ignores case, treats `ß` as `ss` and matches both ways of storing an umlaut. `ö` is not `o`.
- `#a` also finds `#a/b`. A tag needs at least one character that is not a digit.
- The scanner skips symbolic links and hidden files and folders (`.git`, `.obsidian`).
- Text notes over 5 MiB and pen notes over 256 MiB are listed but not opened or searched.
- Undo is our own (per note), not the text field's, so it can never mix up two notes.
- Characters the built-in font lacks (emoji, other scripts) come from the system's fonts.
- Backlinks and `[[links]]` are not parsed yet; that starts with phase 2.
- egui 0.37 like Creative Hub, so both projects stay alike.
- Measured 2026-12-23 (cloud machine, release build): 10 000 notes of 5 KB are indexed in 0.33 s; the
  slowest search takes 8 ms.
- Tablet: a native Android app on top of `knowlify-core`, because the Rust window library cannot tell pen
  and palm apart there. Samsung offers no way to sync with Samsung Notes itself, so notes come over by
  importing exported `.sdocx` files.

- Pen notes: format in `ARCHITECTURE.md`. A stroke that is moved, scaled, recoloured or shortened stays the
  same item with a higher `rev`, so two devices changing it do not end up with two; one that is cut in two
  becomes new items at the old place in the order. Moving a stroke on one device and erasing it on the other
  keeps it. Known: if a stroke is cut in two on both devices, or cut on one and moved on the other, the
  pieces of both sides stay after merging; nothing is lost, but some ink is there twice. Measured 2026-12-23 (cloud machine, release build): 25 000 strokes make 1.1 MB, written in 0.20 s and read in 0.23 s.
  The tablet is slower, so saving must not happen on its UI thread.

- Bin: a deleted note is moved to `.knowlify-bin/<time in ms>/<old path>` in the notes folder, never deleted
  directly. After 30 days it goes for good, but only once it was seen as too old on 7 different days, so a wrong
  clock empties nothing.
- Pinned notes are remembered by the tablet's app only, not in the note. Sync will not carry them over yet.
- Pages: a deleted page stays in the file, and it comes back if another device wrote on it in the meantime or
  something is put on it. The paper has a `rev` of its own: the newest one wins.
- Inserted pictures are made upright, at most 3000 pixels long, and saved as JPEG (PNG if see-through). A PDF may
  have 100 MB, all pictures and PDFs of a note 200 MB. Known: the files of deleted or undone pictures and PDFs stay
  in the note and count towards that.
- Check boxes are the characters U+2610 and U+2611 at the beginning of a line of typed text, so every version
  and the Samsung import can show them. A tap ticks them with the text tool and while reading.
- The lasso never takes PDF pages: they are paper. Text cannot be turned.

- Samsung Notes import: checked against eight notes of the owner (Tab S6 Lite; with photos, a PDF and a table)
  and five public examples. None has a shape, recording or group, so those are only tested with made-up
  files. The owner's notes are private: never put them or their text into this repo.
- Typed text in an imported pen note: line height 1.45 times the text size, found by fitting a real note whose
  text stands between handwriting. It can be off by a line.
- Pictures in Samsung's own format (`.spi`) are reported as missing: the only known decoder is not on crates.io.
- Measured 2026-12-24 (cloud machine, debug build): with Timesaver not open, measuring costs about 0.1 % of one
  processor core and 3 MB of memory.
- PDF pages are drawn with `hayro` (pure Rust, MIT/Apache). A page with a PDF stays white in dark mode, or dark
  ink on it would become invisible.
- Pen width: 40 to 100 % of the full width, by pressure. Exported notes of the owner have full pressure only.

- Creating a note where the file system cannot rename without replacing (probably Android's shared storage):
  the name is first taken with an empty file, then replaced. A crash in between leaves an empty file.

- 2027-01-02, attack round: saving locks the vault for other programs while it compares and replaces (`vault.rs`, `lock`; Linux and
  Android: the folder itself, Windows: an empty file in the temporary folder). Only normal files are opened
  (`open_file`). A PDF page gets 20 seconds on a thread of its own. Settings are replaced atomically. Attacks on the window:
  `app/attacks.rs`, more rounds with `KNOWLIFY_ROUNDS` and `KNOWLIFY_FIRST`, random clicks with `-- --ignored`.

## Open issues
- A made-up pen note of 0.5 MB whose page holds 128 MB of unknown data needs 3 GB for a moment. Notes come from the user or
  from paired devices, so this stays.
- A PDF page that never ends keeps one thread busy until the program is closed; after two of them no more PDF pages are
  drawn until then.
- Sync: only notes (`.md`, `.knowlify`) are exchanged, no empty folders, no pictures beside a `.md`; pins and folder
  colours stay on each device. Both devices must have Knowlify open. A pen note that is renamed on one tablet while it is open and
  written on another ends up under both names.
- Sync: some routers (guest networks) keep devices apart; then nothing helps but another network. On Windows the
  firewall asks once; if that was refused, the computer cannot be found, but can still find others.
- A PDF page that takes very long to draw keeps the other pictures of that note waiting. There is no time limit.
- The installers are not signed: Windows warns before the first start. Uninstalling leaves the entry
  `knowlify` in Claude Code (`claude mcp remove --scope user knowlify` takes it out).
- The installer's window was never looked at on a real Windows computer; CI installs, updates and
  uninstalls it silently.
- Between the last comparison and the rename, another program could still write the file. The gap is
  tiny but cannot be closed completely.
- A drive that is unplugged but leaves its empty mount folder behind looks like an emptied vault. "Save it
  again" then writes into that empty folder.
- Links are checked before a file is opened, not in the same step. A program on the same computer that swaps
  a folder for a link in that moment could redirect a read or write out of the vault (reported by a static
  review, confirmed in `Vault::look`; low risk, open).

- Writing on the PC: every touch writes, also a finger, because the window library does not tell a finger from a pen.
  Pressure only comes with touch events (Windows pens; X11 pens arrive as a mouse). Not tried with a real pen.

## History

- 2027-01-01: typed text on a page has a handle to move it (size, colour, Esc and a click beside it were there already).
- 2027-01-01: marked text becomes a linked note; the text is taken out only after the new file is written. Timesaver's client
  build-24 with crash memory (on with the same switch); `monitor::finish` ends it, or a normal end would look like a crash.
- 2027-01-01: README in the suite's layout, also in German (`README.de.md`, change both together); the manual is now
  `docs/GUIDE.md`. Title and buttons above an open note are easier to read, with separators.
- 2027-01-01: notes and folders can be renamed, moved and deleted on the PC (⋮ on a tile, right click, ⋮ at the top right);
  the bin is in the side. Not while a touched note has unsaved changes. Lesson: an egui menu belongs to an id, so tiles are
  named after their note; ids by position let an open menu go over to another note when the list changed.
- 2027-01-01: the PC is arranged like the tablet: a side that folds to a strip of signs, a folder tree, folder tiles, the way to
  the shown folder, and cards for the tools (click the tool in the hand again). A folder shows only its own notes; a
  search looks below it too. Pens, widths, colours and quick colours are remembered in `pens.txt` in the settings folder.
  Not taken over yet: favourite pens, small pictures of all pages, full screen, folder colours, German texts.
- 2027-01-01: tablet version 9, arranged like the owner's pictures of Samsung Notes: a strip at the side that opens
  into the folder tree, folders as coloured tiles above square note tiles, the way to a folder at the top, which shows
  only its own notes ("All notes" shows every one; the search looks everywhere). In a note: one row of menus and one of
  tools, on phones at the bottom; a second tap on a tool opens its card. Widths go from 1 to 100 (30 = the usual one; the old
  three are read as 18, 30 and 60). New: folder colours, three quick colours, four pages of colours, straight lines, small
  pictures of all pages, full screen, erasing a page's handwriting, German texts. Folder colours lie in the app's own settings, so they
  do not go to other devices. Left for later: laser pointer, tape, formatted text, tables, camera.
- 2026-12-31, owner's wish "the app should look like Samsung Notes": PC: signs instead of words on the buttons (the
  tablet's drawings), folders and everything else in a round box at the left, a round button with a pencil for a new
  note, dates below the tiles, all tools in one round bar. The line at the bottom only appears when something went wrong.
- 2026-12-31: pages and paper on the PC ("Page" menu). It acts on the page in the middle of the window and changes the
  paper at once; Ctrl+Z takes it back. Tablet and PC share the page functions in `Notebook`.
- 2026-12-30: four kinds of pen (`Nib`). Older versions draw the new ones as a fountain pen and keep them. The width
  of each is drawn in three places that must agree: `Nib::look` (PC), `brushOf` (tablet), `lookOf` (PDF). The pencil
  gets darker with pressure (on the tablet's screen the whole stroke at once, as Android before 14 cannot do more); it
  has no paper grain and no tilt yet. Samsung's pencil, ballpoint and slanted pen are imported as such (names not
  checked with a real note yet). `androidx.ink` 1.0.0 still calls custom tips internal: look at `StrokeFile.kt` before
  updating it.
- 2026-12-30: holding the pen still for 0.6 s at the end of a stroke makes a clean shape (`ink/shape.rs`, tablet and
  PC). It is an ordinary stroke in the file; undo first brings back the drawn one. Things under 10 mm stay writing.
- 2026-12-30: coloured paper (tablet: Page > Paper; the PC shows it). It keeps its colour in light and dark mode; ink
  on it is shown light or dark to fit the paper, not the mode. PDF pages stay white; an exported PDF keeps the colour.
  Older versions show the usual paper.
- 2026-12-30: tablet: share a note as PDF. White paper (or its own colour), strokes stay sharp lines; an endless page is cut between two
  ruled lines. Android keeps the whole PDF in memory, so pictures share 256 MB and get smaller when there are many
  (up to about 270); inserted PDF pages become pictures.
- 2026-12-30: writing on pen notes on the PC. `Vault::save_pen` is now the one way to save a pen note, for PC and
  tablet: it merges with a changed file instead of asking.
- 2026-12-27: sync in the same Wi-Fi (phase T4), on PC and tablet. The review found two ways to move notes into
  the bin wrongly (drive unplugged during a scan; renaming only the capital letters on Android), both fixed. Lesson:
  a check must never create what it checks for.
- 2026-12-31: "Save as Samsung Notes file" (PC: menu "Page"; Android: share). The format, its checksums and the end mark
  come from the MIT-licensed `TypeToInk`; the code is our own. Tested only with our own import: **not yet opened in the
  real Samsung Notes** (the owner must try). Least sure: the pen names other than `InkPen2`, typed boxes, PDF pages.
  Not kept: height of typed lines, plain list marks stay letters, paper distances become the nearest of three.
- 2026-12-31: Knowlify tells Timesaver its name and build (`build.txt`; "own" without one).
- 2026-12-31: Android: windows narrower than 600 dp (phones) show the buttons of a note in two rows, and the title of the
  list opens the folders. Before, title and "Saved" had no room there.
- 2026-12-31: Android: "write with the finger" as in Samsung Notes ("Drawing with finger"): on = one finger does what
  the tool does, two move and zoom, the pen writes too; off = only the pen writes, one finger moves. On at first where the device
  has no pen (e.g. Galaxy A55, which has no S Pen). A second finger within 0.4 s, before the first went far, drops the
  begun stroke; later it counts as a palm.
- 2026-12-31: A text that is being typed and was changed on another device: shown anew if nothing was typed since the last save, or
  else both texts stay.
- 2026-12-31: PC: typing on the page. The text being typed lives in `OpenPen::typing` until a save, undo or the end of typing
  puts it into the note, so one text is few undo steps. egui's fonts with check box signs are built in
  (`monochrome_emoji_fonts`).
- 2026-12-31, owner's wish "every note can do everything": "New note" makes a `.knowlify` note everywhere; `.md` files
  stay as "New text file", because Obsidian and Claude Code need them. Asked for `.sdocx` as the format: no, it is
  Samsung's undocumented format, a wrong byte could cost a note, and it has no place for what the sync needs (item
  ids and revisions). Import stays, and a note can be saved as `.sdocx` (next entry).
- 2026-12-27: tablet: lasso (move, scale, recolour, duplicate, delete), exact and marker-only eraser, any
  colour; tool, colours and widths are remembered. The lasso does not take pictures or typed text yet.
- 2026-12-26: PC: notes as tiles with previews, folders at the side, an open note has the whole window. Tablet:
  note list, saving, all pages with typed text, pictures and PDF pages. Lesson: in an `inner class` of a view,
  `top` and `left` mean that inner view's own, so everything further down was not drawn after scrolling.
- 2026-12-24: Timesaver built in, with a switch in the new settings; tables in the import.
- 2026-12-24: pictures and PDF pages in pen notes: format, import, shown on the desktop.
- 2026-12-24: Samsung Notes import and pen notes shown on the desktop. Lesson of the review: everything that is
  dropped must be counted, or the report says "completely" although pictures are missing.
- 2026-12-24: Musiton's look, the button for Claude Code, installers (`installer.yml`). Lesson: an update
  must end `knowlify-cli.exe` first, because Claude Code keeps it running and Windows locks it.
- 2026-12-23: pen test: dark mode, and five findings of the review fixed (crash at some window widths, resting
  palm, Samsung's pen button, turning while writing, undo of quick strokes). The pen button is untested: only
  a real Samsung tablet sends those events.
- 2026-12-23: pen test for the tablet (`android/`), tried on a simulated Android 11 tablet; the feel of the
  real S Pen is for the owner to judge. Lesson: call `eagerInit()` on ink's drawing view, or a quick first
  stroke gets lost.
- 2026-12-23: review of phase 1: ten findings fixed, each with a test where possible. Most important: before
  every retry of a locked save (Windows) the file is compared again; odd line endings are never "repaired";
  the text of a deleted note is never dropped without asking; a vanished vault folder is not recreated.
- 2026-12-23: fixed two ways to lose unsaved text of a note whose file was deleted (new note with the
  same name; "Close note" now asks first).
- 2026-12-23: phase 0 (workspace, CI, docs, agents).
- 2026-12-23: phase 1: worker thread with vault and index, window with list, search, editor, autosave,
  undo, conflict handling, `--demo`, `--screenshot`.
