# Knowlify

English · [Deutsch](README.de.md)

A fast notebook for handwriting and Markdown that keeps everything in a folder on your own computer: no account, no cloud.
For everyone who writes with a pen or plans projects, on Windows 10/11 and Linux, with an Android app as a test version.

![A pen note with a plan, a list and a drawing](docs/images/pen-note.png)

## Download

Easiest with the [Creative Hub](https://github.com/spoerkfabian-oss/Creative-Hub), which also keeps Knowlify up to date. Or from
the [newest release](https://github.com/spoerkfabian-oss/Knowlify/releases/latest):

- **Windows:** `Knowlify-setup.exe`, or `Knowlify-portable.zip` to unpack anywhere
- **Ubuntu, Zorin, Mint, Debian:** `Knowlify-linux-amd64.deb`
- **Fedora:** `Knowlify-linux-x86_64.rpm`
- **Other Linux:** `Knowlify-linux-x86_64.tar.gz`, unpack and start `knowlify`
- **Android tablet and phone:** not in the releases yet; [build the test version](android/README.md)

> The Windows files are not signed, so Windows may warn you: "More info", then "Run anyway". Only do this with files
> from this repository's Releases page. GitHub Actions builds them from the source code here; compare the SHA-256 on
> the release page if you want to be sure.

## Highlights

- **Write by hand:** four kinds of pen, marker, eraser, any colour; hold still at the end of a shape and it becomes a clean one.
- **Your files stay yours:** text notes are plain `.md` files that Obsidian and every editor can open.
- **Samsung Notes:** bring in your notes with handwriting, pictures and PDF pages, or save a note back as a Samsung Notes file.
- **The same notes everywhere:** devices in the same Wi-Fi exchange them directly.
- **Nothing gets lost:** saved by itself, folders, a search through all typed text, and a bin that keeps deleted notes for 30 days.
- **Claude Code can help:** let it search, read and write your notes, if you connect it.

| ![All notes as tiles](docs/images/notes.png) | ![The card of the pen](docs/images/pen-card.png) |
|---|---|
| All notes | Pens, widths and colours |
| ![Squared paper with curves](docs/images/paper.png) | ![A text note](docs/images/text-note.png) |
| Pages and paper | A plain text note |

The pictures show made-up notes.

## Use

1. Click the round button with the pencil, give the note a name and write with a pen or the mouse.
2. Click the tool in your hand again for more: kind of pen, width, colours.
3. Go back with the arrow at the top left. ⋮ on a note renames, moves or deletes it.

Everything else is in the [guide](docs/GUIDE.md): Samsung Notes, connecting devices, Claude Code.

## Build from source

Needs [Rust](https://rustup.rs); the right version is installed automatically. On Linux first
`sudo apt install libxkbcommon-dev libwayland-dev`.

```sh
cargo run --release              # start
cargo run --release -- --demo    # try it with made-up notes
cargo run --release -- --vault <folder> --open <note.md>
```

`--screenshot <file.png>` saves a picture of the window and quits.

For developers: [ARCHITECTURE.md](ARCHITECTURE.md), [ROADMAP.md](ROADMAP.md), [NOTES.md](NOTES.md) (decisions),
[CLAUDE.md](CLAUDE.md) (rules), [android/](android/README.md).

## Timesaver

Knowlify for Windows and Linux can be measured by [Timesaver](https://github.com/spoerkfabian-oss/Timesaver),
to find out why something is slow. This is on by default: Knowlify looks once a second for Timesaver on the
same computer (`127.0.0.1:47800`) and sends nothing until it is open. In case of a crash, the last 30 to 60 seconds stay in Timesaver's folder on your
computer; they are deleted when Knowlify ends normally. Only names of tasks such as "Search"
and how long they take are recorded, never titles, texts or folders. To turn it off, click "Settings…" at the
bottom left. The tablet app does not have it.

## The suite

| App | What it is | Systems |
|---|---|---|
| [Creative Hub](https://github.com/spoerkfabian-oss/Creative-Hub) | Installs, updates and starts the suite | Windows, Linux |
| [Ungine](https://github.com/spoerkfabian-oss/Ungine) | Game engine with editor | Windows, Linux |
| [Musiton](https://github.com/spoerkfabian-oss/Musiton) | Digital audio workstation | Windows, Linux |
| [Soundify](https://github.com/spoerkfabian-oss/Soundify) | Wavetable synthesizer, app and plugin | Windows, Linux |
| [Ambiton](https://github.com/spoerkfabian-oss/Ambiton) | Foley and sound-effect synthesizer | Windows, Linux |
| [Timesaver](https://github.com/spoerkfabian-oss/Timesaver) | Profiler for code and frames | Windows, Linux |
| [Knowlify](https://github.com/spoerkfabian-oss/Knowlify) | Notes and canvas | Windows, Linux |
| [SysMon](https://github.com/spoerkfabian-oss/SysMon) | System monitor | Linux |
| [Vaultiton](https://github.com/spoerkfabian-oss/Vaultiton) | Archive for presets and assets | Windows, Linux |

## Licence

MIT or Apache-2.0, at your choice ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
