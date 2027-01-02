# Architecture

## Crates

```
crates/
├─ knowlify-core/   # data and rules, no window, no network
│  ├─ path.rs       # NotePath: the only way to name a note (`.md` or `.knowlify`); rules for new names
│  ├─ text.rs       # fold(): makes text comparable (case, umlauts)
│  ├─ parse.rs      # finds #tags and [[links]] in Markdown
│  ├─ index.rs      # Index: search by words and tags; Query
│  ├─ ink.rs        # Notebook: an open pen note (ink/model.rs, ink/file.rs, ink/notebook.rs)
│  ├─ samsung.rs    # turns a Samsung Notes file into a note and back (files in samsung/)
│  ├─ document.rs   # Document: text, undo/redo, line endings, saved state
│  ├─ settings.rs   # remembers the last vault
│  └─ vault.rs      # Vault: scan, read, create, atomic save. The only code that touches notes on disk
├─ knowlify-sync/   # exchanges notes with the user's other devices; the only crate that uses the network
│  ├─ version.rs    # which of two states of a note is newer (a counter per device)
│  ├─ store.rs      # what this device knows about its notes; careful changes to them
│  ├─ plan.rs       # what has to happen so that two devices are alike
│  ├─ channel.rs    # encrypted connection; pair.rs: getting to know a device by a 6-digit code
│  ├─ session.rs    # one round of making two devices alike
│  ├─ beacon.rs     # who is in the network; known.rs: who is known; timing.rs: when to connect
│  └─ engine.rs     # Engine: all of it together, on threads of its own
├─ knowlify-cli/    # binary `knowlify-cli`: command line and MCP server for Claude Code
│  ├─ notes.rs      # Notes: the vault with its texts; search, links, safe changes
│  ├─ tools.rs      # the tools, one table for both ways in
│  ├─ mcp.rs        # JSON-RPC over standard input and output
│  └─ main.rs       # command line, connect-claude
├─ knowlify-mobile/ # what the Android app calls (UniFFI): folder, notes, pages, strokes, save, devices
└─ knowlify-app/    # the window (egui/eframe), binary `knowlify`
   ├─ worker.rs     # one thread that owns Vault and Index; commands in, answers out
   ├─ app.rs        # App (tests in app/tests.rs): open documents, takes in answers, execute(Action)
   ├─ view.rs       # drawing; returns Actions
   ├─ tiles.rs      # the notes as tiles
   ├─ app/extract.rs # marked text becomes a linked note: first the new file, then the link
   ├─ tidying.rs    # menus and questions for renaming, moving, deleting; the bin (app/tidy.rs acts on them)
   ├─ folders.rs    # the folders: tree at the side, tiles, the way to the shown one
   ├─ previews.rs   # reads the beginning of each note for its tile, on a thread of its own
   ├─ pen_view.rs   # shows a pen note and follows the pointer on it
   ├─ curve.rs      # bends between the places of a stroke, for the screen only
   ├─ insert.rs     # reads pictures and PDFs for a pen note, on its own thread
   ├─ large.rs      # shows very large texts, which the text field cannot hold
   ├─ lasso.rs      # choosing things on a page: frame, handles, tools and keys
   ├─ sorting.rs    # the order of the notes
   ├─ lang.rs       # the words in German; `tr` finds them right before something is shown
   ├─ marks.rs      # pinned notes and colours of folders, known to this computer only
   ├─ page_menu.rs  # pages and paper of a pen note
   ├─ page_strip.rs # all its pages, small
   ├─ typing.rs     # typing text on a page, check lists
   ├─ pen_case.rs   # tools for writing, and the line being drawn
   ├─ pen_card.rs   # the tools above a pen note and their cards
   ├─ app/pens.rs   # open pen notes: writing, undo, saving
   ├─ pictures.rs   # makes pictures and PDF pages ready on a thread of its own
   ├─ monitor.rs    # lets Timesaver measure the window and the threads; on/off in the settings
   ├─ devices.rs    # owns the sync engine, on the worker; devices_page.rs draws its page
   ├─ look.rs       # fonts, colours, spacing
   ├─ icons.rs      # the signs on the buttons (SVG in assets/icons)
   ├─ claude.rs     # connects Claude Code by running knowlify-cli beside the program
   ├─ demo.rs       # --demo: a made-up vault in a private cache folder
   └─ main.rs       # command line, window, screenshot
```

`packaging/`, `scripts/` and `.github/workflows/installer.yml` make the installers.

Dependencies point one way: `knowlify-app` → `knowlify-core` ← `knowlify-cli`, and
`android/` → `knowlify-mobile` → `knowlify-core`. The window and `knowlify-mobile` also use `knowlify-sync` →
`knowlify-core`. The Android app is described in `android/README.md`.

## Data flow

```text
view ──Action──► App::execute ──Command──► worker (Vault + Index) ──► disk
  ▲                   │                        │
  └──── App state ◄───┴──────── Reply ◄────────┘
```

## Pen notes (`.knowlify`)

One ZIP file per note, version 1:

| Part | Content |
|---|---|
| `note.json` | `format` (`knowlify-note`), `version`, `needs`, the note's `id`, the list of pages (`id`, `pos`, `rev`, `deleted`) |
| `pages/<id>.json` | `width`, `height` (none = endless), `background`, `items` |
| `media/<SHA-256>.<ending>` | pictures (`jpg`, `png`, `gif`, `webp`) and PDFs |

- Lengths are in 1/100 mm. A stroke holds what the pen reported (`x`, `y`, `p` pressure 0–1000, `t`
  milliseconds), each as the difference to the number before; how it is drawn is up to the program.
- `nib` of a pen stroke is `ball`, `calligraphy` or `pencil`; missing or unknown = a fountain pen, wider with more pressure.
- A clean shape made by holding the pen (`ink/shape.rs`) is an ordinary stroke.
- Typed text is an item of type `text`: `x`, `y`, `width`, `size` of the letters, `line` (height of a line),
  `color`, `text`.
- `ink::typed_text` reads only this text from the file, for the search.
- A picture or the page of a PDF is an item of type `picture`: `x`, `y`, `width`, `height`, `angle` (1/100
  degrees), `media`, `page` (PDF only, from 0), `crop` (pixels: left, top, right, bottom).
- Every item has a random `id` and a `rev` that grows with each change. Erased items stay as
  `{"type": "erased"}`, so another device does not bring them back.
- Merging two versions of a note keeps the items of both. For the same item the higher `rev` wins; if
  equal, kept beats erased. Both devices get the same bytes.
- Pages are sorted by `pos`; new numbers leave gaps, so a page put in between changes no other. Deleted pages
  stay in the file. When merging, one that the other side wrote on comes back.
- `background` has `kind` (`blank`, `ruled`, `grid`, `dots`), `spacing`, `color` (`rrggbbaa`; none = white, or dark while the app is dark) and a `rev` of its own: the newest paper wins.
- Limits: 128 MiB per JSON part and 1 GiB in all when unpacked, 256 MiB for the file. A note beyond them is
  not saved either, so whatever was saved can be opened.
- Unknown fields, items and parts are kept. A higher `version`, or anything in `needs`, means that the
  file is not opened, so an old program can never damage it.

## Sync in the same Wi-Fi

Only between devices that the user has connected, only while Knowlify is open on both (the tablet stays 30 seconds
longer after leaving the app), and only for the one vault it was turned on for.

- **Finding:** every 3 seconds a small UDP packet to port 47819 of every network the device is in, and to the
  last known address of each known device. It holds the device's id and a fingerprint of all notes, nothing readable.
  If the fingerprints differ, the device with the lower id connects by TCP; the other one after 4 seconds.
- **Trust:** every connection is encrypted with Noise (XX, 25519, ChaCha20-Poly1305, BLAKE2s). A device is known by
  its public key. Two devices meet with a code of 6 digits, valid for 5 minutes and 5 tries; SPAKE2 turns it into
  a key, so the code cannot be guessed by listening.
- **What is newer:** each note has a counter per device (`Version`). Newer beats older; edited beats deleted. If
  both changed it: pen notes are merged item by item; of a text both stay, one as `Name (copy).md`. A note
  deleted elsewhere goes to the bin here. A renamed note is recognized by its content.
- **Writing** goes through `Vault::save`, `create`, `delete_note` and `rename_note` only, and only if the file is still
  in the state the plan was made for. A round that breaks off leaves whole notes; the next one goes on.
- **Memory** (keys, known devices, versions) lies in the settings folder, `devices/`; on the tablet in the app's own
  folder. If it is lost, the devices are connected and compared anew. `.knowlify-id` in the vault holds a random
  name: if it is another one or gone, a missing note does not count as deleted (unplugged drive).
- The window's worker owns the `Engine` and gets each `Status` as a `Reply`; if notes changed, it scans again and
  reads the open note again. Unsaved text is never replaced: the usual question about a changed file comes.

## Deleted notes

`Vault::delete_note` moves a note to `.knowlify-bin/<time in ms>/<old path>`; the scanner skips hidden folders. The
empty files `.expired-<day>` beside it count the days on which it was seen older than 30 days; after 7 of them
`Vault::clean_bin` deletes it.

## Samsung Notes files (`.sdocx`)

- `App` queues the files and hands them to the worker one by one, so saves never wait for a whole import. The
  worker converts each with `samsung::import` and creates a new note in `Samsung Notes/`; if the name is
  taken, a copy. The original is only read.
- Only typed text: a `.md` note, with check boxes and lists. With handwriting, pictures or PDF pages: a pen
  note, with typed text on the pages.
- A table between the words becomes a Markdown table; its first row becomes the head.
- `samsung/flow.rs` computes where each typed line stands, because the file does not say it: empty lines count,
  and pictures push text down.
- What cannot be taken over is counted (`Lost`) and shown in the report. A file with a group of items or an
  unknown structure is refused as a whole, with the reason.
- `samsung/export.rs` writes a pen note as `.sdocx` (blocks and numbers: `samsung/out.rs`). What cannot go along is
  returned as `Losses`. The window saves it on its own thread (`samsung_file.rs`), always with the ending `.sdocx`, so a
  note is never replaced; Android hands it on like a PDF.
- `crates/knowlify-app/src/app/example.sdocx` is made by the ignored test `write_example`, not a real note.

## Command line and MCP

`knowlify-cli` works on the files, whether the window is open or not. It writes only through
`Vault::save` and `Vault::create`, so a change by another program is never overwritten. If the window
has unsaved text in the same note, it notices on its next save and asks. An assistant can replace a
whole note only with the `version` it got by reading all of it. There is no tool to delete or rename.

## Rules

1. The view never changes state: it returns `Action`s; `App::execute` is the only place that acts.
2. Only the worker thread touches the vault and the index. It handles commands in order, between
   scanned files, so a scan can never put an old text over a newer save.
3. `Vault::save` gets the bytes the note had when loaded. If the disk holds something else, nothing
   is written and the user decides.
4. A `Document` keeps its text until the worker confirms the save. It counts as saved only if it
   equals what was written, so text typed during a save stays unsaved.
5. Search is a linear scan over folded text in memory. It finds parts of words and needs no index
   file on disk. Besides notes, only the hidden bin
   and `.knowlify-id` are written into the vault.
6. A rescan re-reads only files whose time or size changed, and forgets notes only in folders that
   were read completely (an unplugged drive does not empty the list).
