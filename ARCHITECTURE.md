# Architecture

## Crates

```
crates/
├─ knowlify-core/   # data and rules, no window, no network
│  ├─ path.rs       # NotePath: the only way to name a note; rules for new names
│  ├─ text.rs       # fold(): makes text comparable (case, umlauts)
│  ├─ parse.rs      # finds #tags in Markdown
│  ├─ index.rs      # Index: search by words and tags; Query
│  ├─ document.rs   # Document: text, undo/redo, line endings, saved state
│  └─ vault.rs      # Vault: scan, read, create, atomic save. The only code that touches notes on disk
└─ knowlify-app/    # the window (egui/eframe), binary `knowlify`
   ├─ worker.rs     # one thread that owns Vault and Index; commands in, answers out
   ├─ app.rs        # App (tests in app/tests.rs): open documents, takes in answers, execute(Action)
   ├─ view.rs       # drawing; returns Actions
   ├─ settings.rs   # remembers the last vault
   ├─ demo.rs       # --demo: a made-up vault in a private cache folder
   └─ main.rs       # command line, window, screenshot
```

Dependencies point one way: `knowlify-app` → `knowlify-core`.

## Data flow

```text
view ──Action──► App::execute ──Command──► worker (Vault + Index) ──► disk
  ▲                   │                        │
  └──── App state ◄───┴──────── Reply ◄────────┘
```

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
