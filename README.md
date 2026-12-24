# Knowlify

A fast, local notebook for knowledge and projects. Your notes are ordinary Markdown files (`.md`) in a
folder you choose. No account, no cloud, no lock-in.

**Status:** early development, see [ROADMAP.md](ROADMAP.md). There are no installers yet.

## Build and run

Needs [Rust](https://rustup.rs); the right version is installed automatically.

```sh
cargo run --release                          # start, then choose a folder
cargo run --release -- --demo                # try it with made-up notes
cargo run --release -- --vault <folder> --open <note.md>
```

`--screenshot <file.png>` saves a picture of the window and quits.

On Linux: `sudo apt install libxkbcommon-dev libwayland-dev`.

The tablet app (so far a pen test that saves nothing) is in [android/](android/README.md).

## Claude Code and the command line

`knowlify-cli` lets Claude Code (or another assistant that speaks MCP) search, read, create and edit
your notes. Once per computer, after opening your notes folder in Knowlify:

```sh
cargo run --release -p knowlify-cli -- connect-claude
```

Then start a new Claude Code session and ask it about your notes. What Claude reads is sent to
Anthropic like the rest of the conversation. The same tools work by hand; `knowlify-cli help` lists
them. Notes cannot be deleted or renamed this way.

## Development

Rules: [CLAUDE.md](CLAUDE.md). Structure: [ARCHITECTURE.md](ARCHITECTURE.md). Decisions: [NOTES.md](NOTES.md).

## Licence

MIT or Apache-2.0, at your choice ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
