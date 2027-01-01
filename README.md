# Knowlify

A fast, local notebook for knowledge and projects. Your notes are ordinary Markdown files (`.md`) in a
folder you choose (`Documents/Knowlify` at first). No account, no cloud, no lock-in.

**Status:** early development, see [ROADMAP.md](ROADMAP.md).

## Install

Download from the [newest release](https://github.com/spoerkfabian-oss/Knowlify/releases/latest):

- **Windows:** `Knowlify-setup.exe`. It is not signed, so Windows may warn: "More info", then "Run
  anyway". `Knowlify-portable.zip` runs without installing.
- **Zorin, Ubuntu, Mint, Debian:** `Knowlify-linux-amd64.deb`, open it with a double click.
- **Fedora:** `Knowlify-linux-x86_64.rpm`. **Others:** `Knowlify-linux-x86_64.tar.gz`, unpack and start
  `knowlify`.

Knowlify does not update itself yet: install the newer version over the old one.

## Bring in notes from Samsung Notes

1. In Samsung Notes, choose the notes, then share or save them as "Samsung Notes file" (`.sdocx`), and copy
   them to the computer.
2. In Knowlify, click "Import…" at the bottom left and choose all of them at once.

They end up in the folder `Samsung Notes`. Handwriting, typed text, tables, pictures and PDF pages come over; a
report lists what does not (such as shapes and recordings). Keep the originals until you have checked the result.

The other way: open a note and click the sheet at the top right → "Save note as Samsung Notes file…" (tablet: ⋮ at the top right → "Share as
Samsung Notes file"). Open that file in Samsung Notes to go on there. It is a copy; changes do not come back by themselves.

## Draw, write and type on the computer

The round button with the pencil makes a page to write on with a pen or the mouse; notes from the tablet and from Samsung Notes can be
written on too. Pick pen, marker or eraser and a colour at the top. Click the tool in your hand again for its card: kind of pen (fountain pen,
ballpoint, calligraphy, pencil), width, all colours, straight lines. Click the chosen colour again to put another in its place. Ctrl+Z takes a stroke back. Hold still at the end of a line, circle, ellipse, triangle or
rectangle, and it becomes a clean one (on the tablet, too). Saved by itself.
The "T" among the tools types on the page where you click; click a text again to change it, "Check box" makes a list to tick off. Typed
words are found by the search. The "T" at the top right of the list makes a
plain `.md` file instead, for Obsidian and Claude Code.
The sheet at the top right adds, moves and deletes pages and changes their paper and its colour.

## The same notes on tablet and computers

Knowlify exchanges notes directly between your devices, without account or cloud. They must be in the same Wi-Fi, and
Knowlify must be open on both.

1. On the computer, open the folder for your notes, click "Devices…" at the bottom left, then "Turn on". If Windows
   asks whether Knowlify may use the network, allow it for private networks.
2. On the tablet, tap the sign with the devices at the left (on a phone: ≡, then "My devices") and turn on the switch.
3. On one of them choose "Show a code here", type the code on the other and choose "Connect". This is needed once.

From then on every change goes over within seconds. If a text was changed on both, both versions stay (one as a copy);
pen notes are put together. Only notes are exchanged, not other files in the folder.

## Build and run

Needs [Rust](https://rustup.rs); the right version is installed automatically.

```sh
cargo run --release                          # start
cargo run --release -- --demo                # try it with made-up notes
cargo run --release -- --vault <folder> --open <note.md>
```

`--screenshot <file.png>` saves a picture of the window and quits.

On Linux: `sudo apt install libxkbcommon-dev libwayland-dev`.

The tablet app (a test version) is in [android/](android/README.md).

## Timesaver
Knowlify for Windows and Linux can be measured by [Timesaver](https://github.com/spoerkfabian-oss/Timesaver),
to find out why something is slow. This is on by default: Knowlify looks once a second for Timesaver on the
same computer (`127.0.0.1:47800`) and records nothing until it is open. Only names of tasks such as "Search"
and how long they take are passed on, never titles, texts or folders. To turn it off, click "Settings…" at the
bottom left. The tablet app does not have it.

## Claude Code and the command line

`knowlify-cli` lets Claude Code (or another assistant that speaks MCP) search, read, create and edit
your notes. Once per computer: open your notes folder in Knowlify, then click "Claude Code…" at the
bottom left and "Connect" (or run `knowlify-cli connect-claude`).

Then start a new Claude Code session and ask it about your notes. What Claude reads is sent to
Anthropic like the rest of the conversation. The same tools work by hand; `knowlify-cli help` lists
them. Notes cannot be deleted or renamed this way.

## Development

Rules: [CLAUDE.md](CLAUDE.md). Structure: [ARCHITECTURE.md](ARCHITECTURE.md). Decisions: [NOTES.md](NOTES.md).

## Licence

MIT or Apache-2.0, at your choice ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
