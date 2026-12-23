# CLAUDE.md — Rules for this repo

You are building **Knowlify**, a fast, local knowledge notebook with an infinite canvas (inspired by
Obsidian) in **Rust**. The owner does not program; you write all the code.
Read `ARCHITECTURE.md`, `ROADMAP.md` and `NOTES.md` before every session.
`Projekt-Leitfaden.md` is the owner's general guide (German); this file is its version for this repo.

## Workflow
- Work phase by phase from `ROADMAP.md`. Never start phase N+1 while phase N's acceptance
  criteria are unmet.
- Small, logical commits (Conventional Commits: `feat:`, `fix:`, `refactor:`, `test:`, `docs:`).
- Before every commit: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` must pass.
- Look at every visible change first: `knowlify --demo --screenshot shot.png`.
- At the end of each phase: tick the boxes in `ROADMAP.md`, add a short entry to `NOTES.md`
  (what was built, decisions, known issues), push.
- Only ask the owner when a decision is irreversible (file format, licence, public API),
  costs money, or something is truly blocking. Otherwise decide and record it in `NOTES.md`.
- Agents: `planner` plans non-trivial tasks; always one `code-reviewer` after every change;
  all three reviewers (`team-review` skill) only when the owner asks; `coder-a` + `coder-b`
  (`pair-coding` skill) only for very big and difficult tasks.
- Explain user-visible results in plain language (what to click to test it).
- Work on a branch; `main` only with the owner's explicit OK. Never force-push.

## Hard rules: never lose a note
- Notes are plain `.md` files. Never rewrite a file the user did not edit, and never add
  app-specific data to it.
- Every write is atomic: temporary file in the same folder, sync, rename (`Vault::save`). No other
  code writes into the vault.
- Before replacing a file, compare it with what was loaded. If another program changed it, ask;
  never overwrite silently.
- Creating a note never replaces an existing file.
- Unsaved text stays in memory until the save is confirmed; a failed save is always shown.
- Line endings and a BOM survive editing. Files that are not UTF-8 are never opened for editing.
- Note paths never leave the vault (`NotePath` is the only way to name a note).

## Hard rules: stay fast
- No file access on the UI thread. The worker thread does it and answers over a channel.
- The note list draws only its visible rows. Target: 10 000 notes, search under 50 ms.

## Code conventions
- Rust stable, edition 2021, version pinned in `rust-toolchain.toml`. `unsafe` is forbidden.
- Crate boundaries as in `ARCHITECTURE.md`. `knowlify-core` never depends on the UI or on network code.
- Errors: `thiserror` in the library, `anyhow` only in the app binary. No crashes on bad input:
  show a message that says what the user can do.
- Public items get doc comments. No dead code, no commented-out code.
- IDs are typed (`NotePath`), never raw strings or indices across boundaries.
- The UI never changes state directly: it returns `Action`s that `App::execute` carries out.
- Tests never use `sleep`, the real network or the wall clock.

## Shared knowledge
- The suite's coders keep one note per project in the private repo `spoerkfabian-oss/Knowledge`
  (rules there: `Rules.md`). While working, update `Knowlify.md` about every 10 minutes and when a
  task ends. Never wake up or schedule only for that. No secrets.

## Platform
- Windows 10/11 x64 first, Linux too. CI builds and tests both.

## Documentation
- Keep `README.md`, `ARCHITECTURE.md`, `ROADMAP.md` and `NOTES.md` current whenever behaviour,
  structure or decisions change. Every non-code folder has a short `README.md`.
- Documentation in English. Answers to the owner in German, in simple words.
