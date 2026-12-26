//! `--demo`: made-up notes in a temporary folder.

use std::io;

use knowlify_core::ink::{InkError, Notebook, Point, Stroke, Tool};
use knowlify_core::path::NotePath;
use knowlify_core::vault::{SaveError, Vault};

/// The demo's pen note.
const PEN_NOTE: &str = "Projekte/Skizze.knowlify";

const NOTES: [(&str, &str); 5] = [
    (
        "Willkommen.md",
        "# Willkommen bei Knowlify\n\n#start\n\nDas ist eine Notiz. Schreib einfach los, gespeichert wird von selbst.\n\n- [x] Demo starten\n- [ ] Links nach etwas suchen, zum Beispiel `drache` oder `#projekt`\n- [ ] Eine neue Notiz anlegen\n\nMehr dazu: [[Spielidee]]\n",
    ),
    (
        "Projekte/Spielidee.md",
        "# Spielidee\n\n#projekt/spiel\n\nEin kleiner Drache sucht im Wald seine Höhle.\n\n## Aufgaben\n- [ ] Figur zeichnen\n- [ ] Musik: siehe [[Songideen]]\n",
    ),
    (
        "Projekte/Songideen.md",
        "# Songideen\n\n#projekt/musik\n\nRuhiges Thema für den Wald, 90 BPM, viel Hall.\n",
    ),
    (
        "Wissen/Markdown.md",
        "# Markdown\n\n#wissen\n\n```\n# Überschrift\n- Liste\n**fett**\n```\n",
    ),
    ("Einkaufen.md", "# Einkaufen\n\n- [ ] Äpfel\n- [ ] Brot\n"),
];

/// Creates the demo vault. The folder is deleted when the returned value is dropped.
pub fn create() -> io::Result<tempfile::TempDir> {
    let dir = tempfile::Builder::new()
        .prefix("knowlify-demo-")
        .tempdir()?;
    let vault = Vault::open(dir.path()).map_err(io::Error::other)?;
    for (path, text) in NOTES {
        let path = NotePath::existing(path).map_err(io::Error::other)?;
        vault
            .create(&path, text.as_bytes())
            .map_err(|e: SaveError| io::Error::other(e))?;
    }
    let path = NotePath::existing(PEN_NOTE).map_err(io::Error::other)?;
    let bytes = sketch().map_err(io::Error::other)?;
    vault.create(&path, &bytes).map_err(io::Error::other)?;
    Ok(dir)
}

/// Waves, one of them marked.
fn sketch() -> Result<Vec<u8>, InkError> {
    let mut note = Notebook::new()?;
    let page = note.pages()[0].id.clone();
    let wave = |tool, color, width, top: f32| {
        let points = (0..200).map(|i| {
            let x = i as f32;
            Point {
                x: 2_000 + i * 85,
                y: (top + (x * 0.12).sin() * 900.0) as i32,
                pressure: 500 + (400.0 * (x * 0.05).sin()) as i32,
                time: i * 8,
            }
        });
        Stroke::new(tool, color, width, points.collect())
    };
    let strokes = [
        wave(Tool::Marker, [255, 193, 7, 112], 588, 4_000.0),
        wave(Tool::Pen, [0, 0, 0, 255], 63, 4_000.0),
        wave(Tool::Pen, [30, 91, 208, 255], 63, 7_000.0),
        wave(Tool::Pen, [211, 47, 47, 255], 126, 10_000.0),
    ];
    for stroke in strokes {
        note.add_stroke(&page, stroke, 0)?;
    }
    note.to_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_vault_holds_every_note() {
        let dir = create().unwrap();
        assert_eq!(
            Vault::open(dir.path()).unwrap().scan().count(),
            NOTES.len() + 1
        );
        assert!(dir.path().join(PEN_NOTE).is_file());
    }
}
