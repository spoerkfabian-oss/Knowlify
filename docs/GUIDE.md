# Knowlify guide

The short version is in the [README](../README.md).

## Where the notes are

Everything is in one folder, `Documents/Knowlify` at first; "Open folder…" at the bottom left takes another one. Text notes
are ordinary `.md` files that any editor opens. Pen notes are `.knowlify` files, one per note. Everything is saved by itself.

Knowlify speaks English or German, like your system. "Settings…" at the bottom left changes that on the computer.

## Keep the notes in order

- **New folder:** ⋮ at the top right, "New folder…". It is made where you are.
- **Rename, move, delete a note:** ⋮ on its tile, or a right click on it.
- **Rename or delete a folder:** a right click on it, or ⋮ at the top right while you are in it.
- **Keep a note at the top:** ⋮ on its tile, "Pin to the top".
- **Another order:** ⋮ at the top right, "Sort" (tablet: in the same menu): newest first, oldest first or by name.
- **Colour of a folder:** a right click on it, "Folder colour". Pins and colours stay on this device.
- **Bin:** deleted notes stay there for 30 days; "Put back" brings one back to where it was. "Empty the bin…" deletes them
  for good, after asking.

No note is ever replaced: if a name is taken, Knowlify says so. A folder with other files in it is kept.

## Draw, write and type on the computer

The round button with the pencil makes a page to write on with a pen or the mouse; notes from the tablet and from Samsung Notes can be
written on too. Pick pen, marker or eraser and a colour at the top. Click the tool in your hand again for its card: kind of pen (fountain pen,
ballpoint, calligraphy, pencil), width, all colours, straight lines. Click the chosen colour again to put another in its place. Ctrl+Z takes a stroke back. Hold still at the end of a line, circle, ellipse, triangle or
rectangle, and it becomes a clean one (on the tablet, too). Saved by itself.
The "T" among the tools types on the page where you click; click a text again to change it, drag the blue handle above it to move it, press Esc or click beside it when you are done, "Check box" makes a list to tick off. Typed
words are found by the search. The "T" at the top right of the list makes a
plain `.md` file instead, for Obsidian and Claude Code.
The sheet at the top right adds, moves and deletes pages and changes their paper and its colour.

- **Move what is written:** take the lasso and draw around it, or click it. Drag it to another place, or its corner to make it
  larger. Copy, duplicate and delete are beside the tools. Esc lets go of it.
- **Insert pictures and PDFs:** the picture sign at the top right, or drop files on the page. Ctrl+V inserts a copied picture.
  Every page of a PDF becomes a page to write on.
- **Favourite pens:** in the card of the pen, the star keeps the pen as it is now. Up to six stand in a row there.
- **All pages small:** the sign with four sheets at the top right; click a page to go to it.
- **Full screen:** the corners at the top right, or F11. Esc leaves it.

## A note out of a text

In a text note, mark some words and click the first sign at the top right (or press Ctrl+Shift+N). The marked text becomes a note of
its own in the same folder, named after its beginning, and a link like `[[Dragon]]` takes its place. Ctrl+Z brings the text
back; the new note stays until you delete it.

## Bring in notes from Samsung Notes

1. In Samsung Notes, choose the notes, then share or save them as "Samsung Notes file" (`.sdocx`), and copy
   them to the computer.
2. In Knowlify, click "Import…" at the bottom left and choose all of them at once.

They end up in the folder `Samsung Notes`. Handwriting, typed text, tables, pictures and PDF pages come over; a
report lists what does not (such as shapes and recordings). Keep the originals until you have checked the result.

The other way: open a note and click the sheet at the top right → "Save note as Samsung Notes file…" (tablet: ⋮ at the top right → "Share as
Samsung Notes file"). Open that file in Samsung Notes to go on there. It is a copy; changes do not come back by themselves.

## The same notes on tablet and computers

Knowlify exchanges notes directly between your devices, without account or cloud. They must be in the same Wi-Fi, and
Knowlify must be open on both.

1. On the computer, open the folder for your notes, click "Devices…" at the bottom left, then "Turn on". If Windows
   asks whether Knowlify may use the network, allow it for private networks.
2. On the tablet, tap the sign with the devices at the left (on a phone: ≡, then "My devices") and turn on the switch.
3. On one of them choose "Show a code here", type the code on the other and choose "Connect". This is needed once.

From then on every change goes over within seconds. If a text was changed on both, both versions stay (one as a copy);
pen notes are put together. Only notes are exchanged, not other files in the folder.

## Claude Code and the command line

`knowlify-cli` lets Claude Code (or another assistant that speaks MCP) search, read, create and edit
your notes. Once per computer: open your notes folder in Knowlify, then click "Claude Code…" at the
bottom left and "Connect" (or run `knowlify-cli connect-claude`).

Then start a new Claude Code session and ask it about your notes. What Claude reads is sent to
Anthropic like the rest of the conversation. The same tools work by hand; `knowlify-cli help` lists
them. Notes cannot be deleted or renamed this way.

## Update

With the [Creative Hub](https://github.com/spoerkfabian-oss/Creative-Hub): click "Update". Without it, install the newer
version over the old one; Knowlify does not update itself.
