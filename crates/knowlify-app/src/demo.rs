//! `--demo`: made-up notes in a temporary folder.

use std::io;

use knowlify_core::path::NotePath;
use knowlify_core::vault::{SaveError, Vault};

/// The note the demo opens.
pub const FIRST_NOTE: &str = "Willkommen.md";

const NOTES: [(&str, &str); 5] = [
    (
        FIRST_NOTE,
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
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_vault_holds_every_note() {
        let dir = create().unwrap();
        assert_eq!(Vault::open(dir.path()).unwrap().scan().count(), NOTES.len());
        assert!(dir.path().join(FIRST_NOTE).is_file());
    }
}
