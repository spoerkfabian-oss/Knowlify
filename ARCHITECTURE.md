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
│  ├─ samsung.rs    # turns a Samsung Notes file into a note (files in samsung/)
│  ├─ document.rs   # Document: text, undo/redo, line endings, saved state
│  ├─ settings.rs   # remembers the last vault
│  └─ vault.rs      # Vault: scan, read, create, atomic save. The only code that touches notes on disk
├─ knowlify-cli/    # binary `knowlify-cli`: command line and MCP server for Claude Code
│  ├─ notes.rs      # Notes: the vault with its texts; search, links, safe changes
│  ├─ tools.rs      # the tools, one table for both ways in
│  ├─ mcp.rs        # JSON-RPC over standard input and output
│  └─ main.rs       # command line, connect-claude
├─ knowlify-mobile/ # what the Android app calls (UniFFI): folder, notes, pages, strokes, save
└─ knowlify-app/    # the window (egui/eframe), binary `knowlify`
   ├─ worker.rs     # one thread that owns Vault and Index; commands in, answers out
   ├─ app.rs        # App (tests in app/tests.rs): open documents, takes in answers, execute(Action)
   ├─ view.rs       # drawing; returns Actions
   ├─ tiles.rs      # the notes as tiles, the folders beside them
   ├─ previews.rs   # reads the beginning of each note for its tile, on a thread of its own
   ├─ pen_view.rs   # shows a pen note
   ├─ pictures.rs   # makes pictures and PDF pages ready on a thread of its own
   ├─ monitor.rs    # lets Timesaver measure the window and the threads; on/off in the settings
   ├─ look.rs       # fonts, colours, spacing
   ├─ claude.rs     # connects Claude Code by running knowlify-cli beside the program
   ├─ demo.rs       # --demo: a made-up vault in a private cache folder
   └─ main.rs       # command line, window, screenshot
```

`packaging/`, `scripts/` and `.github/workflows/installer.yml` make the installers.

Dependencies point one way: `knowlify-app` → `knowlify-core` ← `knowlify-cli`, and
`android/` → `knowlify-mobile` → `knowlify-core`. The Android app is described in `android/README.md`.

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
- Typed text is an item of type `text`: `x`, `y`, `width`, `size` of the letters, `line` (height of a line),
  `color`, `text`.
- A picture or the page of a PDF is an item of type `picture`: `x`, `y`, `width`, `height`, `angle` (1/100
  degrees), `media`, `page` (PDF only, from 0), `crop` (pixels: left, top, right, bottom).
- Every item has a random `id` and a `rev` that grows with each change. Erased items stay as
  `{"type": "erased"}`, so another device does not bring them back.
- Merging two versions of a note keeps the items of both. For the same item the higher `rev` wins; if
  equal, kept beats erased. Both devices get the same bytes.
- Pages are sorted by `pos`; new numbers leave gaps, so a page put in between changes no other. Deleted pages
  stay in the file. When merging, one that the other side wrote on comes back.
- `background` has `kind` (`blank`, `ruled`, `grid`, `dots`), `spacing` and a `rev` of its own: the newest paper wins.
- Limits: 128 MiB per JSON part and 1 GiB in all when unpacked, 256 MiB for the file. A note beyond them is
  not saved either, so whatever was saved can be opened.
- Unknown fields, items and parts are kept. A higher `version`, or anything in `needs`, means that the
  file is not opened, so an old program can never damage it.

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
   file on disk. Nothing but notes is ever written into the vault.
6. A rescan re-reads only files whose time or size changed, and forgets notes only in folders that
   were read completely (an unplugged drive does not empty the list).
