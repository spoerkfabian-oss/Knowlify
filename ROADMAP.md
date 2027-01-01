# Roadmap

| Phase | Content | Status |
|---|---|---|
| 0 | Project setup | done |
| 1 | Vault, search index, editing notes | in progress |
| 1b | Shared knowledge of the coders | open |
| 2 | Live preview, links, backlinks, tags | open |
| 3 | Infinite canvas | open |
| 4 | Suite links and comfort | open |
| 4b | Command line and Claude Code (MCP) | in progress, by the owner's wish ahead of its turn |
| 5 | Installers and automatic updates | open |
| T1–T4 | Tablet, handwriting, Samsung Notes import, sync | next, before 1b–5; first try-out: writing with the pen on the tablet |

A phase starts only when every box of the phase before it is ticked.

## Phase 0 – Project setup
- [x] Pinned Rust version, Cargo workspace, project docs, agents and skills
- [x] CI definition: formatter, clippy and tests on Windows and Linux

## Phase 1 – Vault, search index, editing notes
- [x] The vault folder is scanned in the background; the window never freezes
- [x] Full-text search (ignores case, handles umlauts) and `#tag` filter, tested
- [x] Search in 10 000 notes takes under 50 ms (measured, see `NOTES.md`)
- [x] Open, edit and save a note; atomic save; undo and redo
- [x] Changes by other programs, failed saves and closing with unsaved text never lose a note (tested)
- [x] Line endings and BOM survive; non-UTF-8 files are refused with a message
- [x] Simple window: note list, search box, editor, save status, new note, choose folder
- [x] `--demo` and `--screenshot` work; headless UI tests cover the buttons

## Phase 1b – Shared knowledge of the coders
- [x] Private repo `Knowledge` with rules, overview and one note per project
- [ ] Knowlify fetches that repo into a local folder on request and about every 10 minutes while open
- [ ] Own edits are never lost or overwritten by a fetch; no connection gives a plain message
- [ ] The sign-in to GitHub is never stored in the vault, logs or settings in plain text

## Phase 2 – Live preview, links, backlinks, tags
- [ ] Rendered Markdown beside the editor: headings, lists, code blocks, tables
- [ ] Checklists can be ticked in the preview
- [ ] `[[Wiki links]]` open the note, or offer to create it; suggestions while typing
- [ ] Backlinks list for the open note
- [ ] Tag list with counts; a click filters
- [ ] Tags in the header block (`tags:` between `---`) count too
- [ ] Rename a note and update the links to it

## Phase 3 – Infinite canvas
- [ ] Versioned JSON format, decided with the owner; old files keep loading (stored sample file)
- [ ] Pan and zoom; note cards, text boxes and groups can be created, moved and resized
- [ ] Arrows between items
- [ ] Undo and redo for every canvas change; atomic save
- [ ] 1 000 items stay smooth

## Phase 4 – Suite links and comfort
- [ ] Links to project files of the other suite apps open the right app
- [ ] Vault changes are noticed without pressing F5
- [ ] Settings: font size, light and dark

## Phase 4b – Command line and Claude Code (MCP)
- [x] `knowlify-cli`: search, read, tags, links, create, append, edit, replace; the same tools over MCP
- [x] A note changed by others is never overwritten; line endings survive (tested)
- [x] `connect-claude` adds it to Claude Code
- [x] A button in the window does the same; the installers contain `knowlify-cli`
- [ ] Pen notes: read their typed text (the search finds it already)

## Phase 5 – Installers and automatic updates
- [x] `Knowlify-setup.exe`, `Knowlify-portable.zip`, `.deb`, `.rpm`, `.tar.gz`; releases `build-<n>`
- [x] `build.txt` next to the program (contract with Creative Hub)
- [ ] The program updates itself (guide, section 7)

## Tablet track (owner's wish of 2026-12-23: like Samsung Notes, on Tab S6 Lite, Zorin and Windows)

One product and one notes folder: a native Android app for the pen, the desktop program shows and
edits the same notes. Both use `knowlify-core`.

### T1 – Handwriting in the core and on the desktop
- [x] Versioned file format for pen notes, one file per note: strokes with pressure, pages, undo and redo,
      merging two versions; old files keep loading (stored sample file)
- [x] The format holds typed text
- [x] The format holds images and PDF pages too
- [x] The vault lists, creates and saves pen notes beside the `.md` files, as safely as those
- [x] Desktop shows handwritten notes
- [x] Desktop can write and erase with mouse or pen

### T2 – Samsung Notes import
- [x] Reads exported `.sdocx` files (many at once): handwriting, typed text
- [x] Pictures and PDF pages
- [x] Tables (as Markdown)
- [ ] Shapes, tape, groups, colours in typed text, pictures in Samsung's own format (SPI)
- [x] What cannot be read is listed; the original file is never changed
- [x] A note can be saved as a Samsung Notes file (`.sdocx`)
- [ ] The owner has opened such a file in Samsung Notes
- [x] Only MIT/Apache-licensed sources are used (`sdocx2pdf`, `samsung-notes-format`), not the GPL `sdocx` crate

### T3 – Android app for the Tab S6 Lite
- [ ] Pen with pressure and little delay; palm on the screen does not write; eraser, colours, marker
- [ ] Typed text, images and PDF pages to write on; searching handwriting
- [ ] Note list, search, folders; installable `.apk` (sent to the owner on 2026-12-27; not tried on the real tablet yet)

### T4 – Automatic sync between tablet, Zorin and Windows
- [x] Directly between the devices in the same Wi-Fi: no account, no cloud (tried with a simulated tablet; the owner's devices are still to come)
- [x] Changes on two devices at once never lose text or strokes (keep both)

## Samsung Notes features (list the owner sent on 2026-12-26)

The owner wants all of them except audio (decided on 2026-12-23). Order: what is used daily comes first. Knowlify's own words
and icons, not Samsung's.

Block A was finished on 2026-12-27. Sync (T4) was built the same day. Next: block B.

| Area | Works (tablet) | Block B – more tools | Block C – big or unclear |
|---|---|---|---|
| Pens | fountain pen, ballpoint, calligraphy, pencil, marker, widths from 1 to 100, any colour, quick colours, favourite pens, writing with the finger (switch), held lines and shapes snap (line, circle, ellipse, triangle, rectangle), straight lines (switch), eraser (whole strokes, exact, marker only, all of a page), pen button erases, lasso for strokes, text and pictures (move, scale, turn, duplicate, recolour, delete, copy to another page or note) | shading with a tilted pencil, mosaic pen, pipette, laser pointer | |
| Shapes, text | text typed on the page in 3 sizes, check lists | bold/italic/lists, writing pad with magnifier | handwriting to text, solving sums |
| Pages, PDF | add, move, delete pages; paper (blank, lines, squares, dots; 3 distances, 9 colours); insert pictures and PDFs, writing on them; all pages small; full screen | tape to cover words, sticky notes, covers, two pages side by side, PDF links, document scanner, video | text in pictures |
| Notes | tiles, folders (make, rename, delete, colours), German or English, search in titles, dark mode, rename, move, delete with a 30-day bin, pin, reading mode, share as PDF | tags, sorting, export as picture and text | search in handwriting, lock with password, export to Word and PowerPoint |
| Devices | sync in the same Wi-Fi with other tablets and computers | | |

Not possible, or only in another way (to be told to the owner, not dropped silently): writing on the switched-off
screen and Samsung's cloud belong to Samsung's own app; the "Galaxy AI" helpers need an AI service (on the PC,
Claude Code can already read and write text notes); working on one note at the same time over the internet needs a
server, and the owner chose sync without account or cloud.

The owner wants both to be one (2026-12-31): the PC gets what is missing first.
Tablet, phone and PC have the arrangement of the owner's pictures (2027-01-01): strip and folder tree, folder tiles, the
way at the top, cards for the tools.

On the PC: the same pens, marker, held shapes, eraser (whole strokes, exact, marker only, all of a page), widths from 1 to 100, straight lines, any colour, quick colours, undo, new notes, pages and paper,
typing on the page with check lists, search in typed text. Still only on the tablet: lasso, favourite pens, all pages small, full screen, folder colours, German, inserting pictures and PDFs, pin.
Renaming, moving and the 30-day bin work on the PC since 2027-01-01, for notes and folders.

## Wishes, not planned yet
Reported by other sessions as the owner's choice of 2026-12-26; to be confirmed with the owner before work starts.
- Look at older versions of a note and bring one back (where they are stored is a file format decision)
- Own window buttons like Musiton's (`crates/musiton-ui/src/window_bar.rs` there)
- A well-made page to learn from, like a small book, with everything important
- More, finer and more varied settings
- From 2027-01-01, by way of the Creative Hub session: README in the suite's common layout (also in German); marked text
  becomes a new, linked note; text boxes that are easier to move and close, with size and colour; smoother pen lines and an eraser
  size on the PC; Timesaver build-24 and steps recorded for it
- Also by way of it: separators in the toolbar between pens, colours and actions; title and top right buttons easier to read;
  description and topics for the GitHub page (to be entered only after the owner's yes here)
