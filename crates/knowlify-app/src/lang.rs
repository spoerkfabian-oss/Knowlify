//! The words of the window in the user's language. The code is written in English; [`tr`] finds the German words
//! right before something is shown.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;

use knowlify_core::settings::Language;

/// For the whole program: the background thread opens dialogs, too.
#[cfg(not(test))]
mod chosen {
    use std::sync::atomic::{AtomicBool, Ordering};

    static IS_GERMAN: AtomicBool = AtomicBool::new(false);

    pub fn set(is_german: bool) {
        IS_GERMAN.store(is_german, Ordering::Relaxed);
    }

    pub fn get() -> bool {
        IS_GERMAN.load(Ordering::Relaxed)
    }
}

/// Every test has a thread and a window of its own.
#[cfg(test)]
mod chosen {
    use std::cell::Cell;

    thread_local!(static IS_GERMAN: Cell<bool> = const { Cell::new(false) });

    pub fn set(is_german: bool) {
        IS_GERMAN.set(is_german);
    }

    pub fn get() -> bool {
        IS_GERMAN.get()
    }
}

/// From now on, the words are in this language; `None` = that of the system.
pub fn choose(language: Option<Language>) {
    let is_german = match language {
        Some(language) => language == Language::German,
        None => sys_locale::get_locale().is_some_and(|name| name.to_lowercase().starts_with("de")),
    };
    chosen::set(is_german);
}

/// Whether the words are German now.
pub fn is_german() -> bool {
    chosen::get()
}

/// `text` as the user reads it. Without a translation it stays English; the tests find that.
pub fn tr<'a>(text: impl Into<Cow<'a, str>>) -> String {
    let text = text.into();
    if is_german() {
        return german(&text).unwrap_or_else(|| text.into_owned());
    }
    #[cfg(test)]
    assert!(german(&text).is_some(), "there is no German for {text:?}");
    text.into_owned()
}

/// A text with gaps: what stands around them, and the German one.
struct Gapped {
    parts: Vec<&'static str>,
    german: &'static str,
}

fn german(text: &str) -> Option<String> {
    type Words = (HashMap<&'static str, &'static str>, Vec<Gapped>);
    static WORDS: OnceLock<Words> = OnceLock::new();
    let (whole, gapped) = WORDS.get_or_init(|| {
        let (gapped, whole): (Vec<_>, Vec<_>) = GERMAN
            .iter()
            .copied()
            .partition(|(english, _)| english.contains("{}"));
        let gapped = gapped.into_iter().map(|(english, german)| Gapped {
            parts: english.split("{}").collect(),
            german,
        });
        (whole.into_iter().collect(), gapped.collect())
    });
    if let Some(german) = whole.get(text) {
        return Some((*german).to_owned());
    }
    gapped.iter().find_map(|gapped| gapped.fill(text))
}

impl Gapped {
    /// The German text, if `text` is this one.
    fn fill(&self, text: &str) -> Option<String> {
        let (first, rest) = self.parts.split_first()?;
        let (last, middle) = rest.split_last()?;
        let mut left = text.strip_prefix(first)?.strip_suffix(last)?;
        let mut gaps = Vec::new();
        for part in middle {
            let (gap, after) = left.split_once(part)?;
            gaps.push(gap);
            left = after;
        }
        gaps.push(left);
        let mut german = String::new();
        let mut rest = self.german;
        for gap in gaps {
            let (before, after) = rest.split_once('{')?;
            let (kind, after) = after.split_once('}')?;
            german.push_str(before);
            match kind {
                "#" if !gap.bytes().all(|b| b.is_ascii_digit()) => return None,
                "*" => german.push_str(&self::german(gap)?),
                "?" => german.push_str(&self::german(gap).unwrap_or_else(|| gap.to_owned())),
                _ => german.push_str(gap),
            }
            rest = after;
        }
        Some(german + rest)
    }
}

/// English and German; the first line that fits is taken. `{}` is a gap that stays as it is, e.g. a name. The German
/// says what else a gap is: `{#}` a number, `{?}` a text that is translated if it is known, `{*}` one that must be.
#[rustfmt::skip]
const GERMAN: &[(&str, &str)] = &[
    // The list of notes
    ("All notes", "Alle Notizen"),
    ("Folders", "Ordner"),
    ("Bin", "Papierkorb"),
    ("Hide folders", "Ordner ausblenden"),
    ("Only the signs", "Nur die Zeichen"),
    ("Show folders", "Ordner zeigen"),
    ("All folders and names", "Alle Ordner und Namen"),
    ("Devices…", "Geräte…"),
    ("Keep the notes alike on your tablet and computers", "Dieselben Notizen auf Tablet und Computern"),
    ("Import…", "Importieren…"),
    ("Bring in notes from Samsung Notes", "Notizen aus Samsung Notes holen"),
    ("Open folder…", "Ordner öffnen…"),
    ("Claude Code…", "Claude Code…"),
    ("Let Claude Code use your notes", "Claude Code deine Notizen benutzen lassen"),
    ("Settings…", "Einstellungen…"),
    ("1 note", "1 Notiz"),
    ("{} notes", "{#} Notizen"),
    ("Reading the folder…", "Der Ordner wird gelesen…"),
    ("New text file", "Neue Textdatei"),
    ("New text file: plain words in a .md file, for Obsidian and Claude Code", "Neue Textdatei: einfacher Text in einer .md-Datei, für Obsidian und Claude Code"),
    ("Create your first note with the pencil at the bottom right.", "Leg deine erste Notiz mit dem Bleistift unten rechts an."),
    ("Nothing found.", "Nichts gefunden."),
    ("Search words or #tags", "Wörter oder #Tags suchen"),
    ("New note", "Neue Notiz"),
    ("New note: draw, write and type (Ctrl+N)", "Neue Notiz: zeichnen, schreiben und tippen (Strg+N)"),
    ("Welcome to Knowlify", "Willkommen bei Knowlify"),
    ("Your notes are ordinary Markdown files in a folder of your choice.", "Deine Notizen sind einfache Dateien in einem Ordner, den du auswählst."),
    ("{} files or folders could not be read", "{#} Dateien oder Ordner konnten nicht gelesen werden"),
    ("To the outermost folders", "Zu den äußersten Ordnern"),
    ("Go to page {}", "Zu Seite {#}"),
    ("Go to {}", "Zu {}"),
    ("{}, folder", "{}, Ordner"),
    ("{}, pen note, pinned", "{}, Stiftnotiz, angeheftet"),
    ("{}, pen note", "{}, Stiftnotiz"),
    ("{}, pinned", "{}, angeheftet"),
    ("More: {}", "Mehr: {}"),
    // Tidying up
    ("Pin to the top", "Oben anheften"),
    ("Unpin", "Nicht mehr anheften"),
    ("Rename…", "Umbenennen…"),
    ("Move…", "Verschieben…"),
    ("Delete", "Löschen"),
    ("Folder colour", "Farbe des Ordners"),
    ("Usual colour", "Übliche Farbe"),
    ("Rename folder…", "Ordner umbenennen…"),
    ("Delete folder…", "Ordner löschen…"),
    ("More", "Mehr"),
    ("New folder…", "Neuer Ordner…"),
    ("New folder, and more", "Neuer Ordner und mehr"),
    ("Sort", "Sortieren"),
    ("Newest first", "Neueste zuerst"),
    ("Oldest first", "Älteste zuerst"),
    ("By name", "Nach Namen"),
    ("Rename", "Umbenennen"),
    ("New folder", "Neuer Ordner"),
    ("Rename folder", "Ordner umbenennen"),
    ("Delete folder", "Ordner löschen"),
    ("Move {}", "„{}“ verschieben"),
    ("Delete for good", "Endgültig löschen"),
    ("The notes in it and below it go into the bin for 30 days.", "Die Notizen darin und darunter kommen für 30 Tage in den Papierkorb."),
    ("Empty the bin", "Papierkorb leeren"),
    ("All notes in the bin are deleted for good. They cannot be brought back.", "Alle Notizen im Papierkorb werden endgültig gelöscht. Sie können nicht zurückgeholt werden."),
    ("Cancel", "Abbrechen"),
    ("Name", "Name"),
    ("OK", "OK"),
    ("There are no folders yet. \"New folder…\" is in the menu at the top right.", "Es gibt noch keine Ordner. „Neuer Ordner…“ steht im Menü oben rechts."),
    ("Not in a folder", "In keinem Ordner"),
    ("Deleted notes stay here for 30 days.", "Gelöschte Notizen bleiben hier 30 Tage."),
    ("Empty the bin…", "Papierkorb leeren…"),
    ("The bin is empty.", "Der Papierkorb ist leer."),
    ("One moment…", "Einen Moment…"),
    ("Put back", "Zurückholen"),
    ("Put back {}", "{} zurückholen"),
    ("1 day left", "noch 1 Tag"),
    ("{} days left", "noch {#} Tage"),
    ("\"{}\" has changes that are not saved yet. Please try again in a moment, or open it.", "„{}“ hat Änderungen, die noch nicht gespeichert sind. Versuch es gleich noch einmal, oder öffne die Notiz."),
    ("The bin could not be read: {}", "Der Papierkorb konnte nicht gelesen werden: {?}"),
    // An open note
    ("Back", "Zurück"),
    ("Back to the notes (Alt+Left)", "Zurück zu den Notizen (Alt+Links)"),
    ("Full screen", "Vollbild"),
    ("Full screen (F11)", "Vollbild (F11)"),
    ("Leave full screen", "Vollbild beenden"),
    ("Leave full screen (F11)", "Vollbild beenden (F11)"),
    ("All pages", "Alle Seiten"),
    ("All pages, small", "Alle Seiten klein"),
    ("1 page", "1 Seite"),
    ("{} pages", "{#} Seiten"),
    ("Insert", "Einfügen"),
    ("Insert pictures or PDFs", "Bilder oder PDFs einfügen"),
    ("Pictures and PDFs", "Bilder und PDFs"),
    ("Try again", "Noch einmal versuchen"),
    ("Not saved", "Nicht gespeichert"),
    ("Saving…", "Wird gespeichert…"),
    ("Unsaved", "Ungespeichert"),
    ("Saved", "Gespeichert"),
    ("Redo", "Wiederholen"),
    ("Redo (Ctrl+Y)", "Wiederholen (Strg+Y)"),
    ("Undo", "Rückgängig"),
    ("Undo (Ctrl+Z)", "Rückgängig (Strg+Z)"),
    ("New note from the marked text", "Neue Notiz aus dem markierten Text"),
    ("New note from the marked text, with a link to it here (Ctrl+Shift+N)", "Neue Notiz aus dem markierten Text, mit einem Link dorthin (Strg+Umschalt+N)"),
    ("Mark some text first: it becomes a new, linked note", "Markiere zuerst Text: Daraus wird eine neue, verlinkte Notiz"),
    ("Write something…", "Schreib etwas…"),
    ("Another program changed this note while you were writing.", "Ein anderes Programm hat diese Notiz geändert, während du geschrieben hast."),
    ("Keep both", "Beide behalten"),
    ("Use the other version", "Die andere Fassung nehmen"),
    ("Use my version", "Meine Fassung nehmen"),
    ("The file of this note was deleted or moved.", "Die Datei dieser Notiz wurde gelöscht oder verschoben."),
    ("Save it again", "Wieder speichern"),
    ("Close note", "Notiz schließen"),
    ("Save as copy", "Als Kopie speichern"),
    ("Name (use / for folders, e.g. Projects/Idea):", "Name (mit / für Ordner, z. B. Projekte/Idee):"),
    ("Create", "Anlegen"),
    ("This note has unsaved text", "Diese Notiz hat ungespeicherten Text"),
    ("Its file is gone. If you close the note now, the text is lost.", "Ihre Datei ist weg. Wenn du die Notiz jetzt schließt, ist der Text verloren."),
    ("Go back", "Zurückgehen"),
    ("Close without saving", "Ohne Speichern schließen"),
    ("Some notes are not saved", "Einige Notizen sind nicht gespeichert"),
    ("• {} (deleted; “Try again” writes it again)", "• {} (gelöscht; „Noch einmal versuchen“ schreibt sie wieder)"),
    ("… and {} more", "… und {#} weitere"),
    ("This note is very large ({} MB). You can read it here, but not change it. To edit it, split it into smaller notes with another program.", "Diese Notiz ist sehr groß ({#} MB). Du kannst sie hier lesen, aber nicht ändern. Teile sie dafür mit einem anderen Programm in kleinere Notizen."),
    ("The copied text is too large to paste (more than 5 MB). Save it as a .md file in your notes folder instead; then you can read it here.", "Der kopierte Text ist zu groß zum Einfügen (mehr als 5 MB). Speichere ihn als .md-Datei in deinem Notizordner; dann kannst du ihn hier lesen."),
    // Pages
    ("Page", "Seite"),
    ("Page and paper", "Seite und Papier"),
    ("Page {} of {}", "Seite {#} von {#}"),
    ("New page", "Neue Seite"),
    ("Move page up", "Seite nach oben"),
    ("Move page down", "Seite nach unten"),
    ("Delete page", "Seite löschen"),
    ("Delete with everything on it", "Mit allem darauf löschen"),
    ("On all pages", "Auf allen Seiten"),
    ("Save note as Samsung Notes file…", "Als Samsung-Notes-Datei speichern…"),
    ("Blank", "Leer"),
    ("Lines", "Linien"),
    ("Squares", "Kariert"),
    ("Dots", "Punkte"),
    ("Narrow", "Eng"),
    ("Medium", "Mittel"),
    ("Wide", "Weit"),
    ("Usual", "Üblich"),
    ("Cream", "Creme"),
    ("Yellow paper", "Gelbes Papier"),
    ("Green paper", "Grünes Papier"),
    ("Blue paper", "Blaues Papier"),
    ("Blackboard", "Tafel"),
    ("Black paper", "Schwarzes Papier"),
    // Pens
    ("Pen", "Stift"),
    ("Marker", "Marker"),
    ("Eraser", "Radierer"),
    ("Text", "Text"),
    ("Lasso", "Lasso"),
    ("{}: click again for more", "{?}: noch einmal klicken für mehr"),
    ("Close", "Schließen"),
    ("Marker pen", "Textmarker"),
    ("Fountain pen", "Füller"),
    ("Ballpoint", "Kugelschreiber"),
    ("Calligraphy", "Kalligrafie"),
    ("Pencil", "Bleistift"),
    ("Straight lines", "Gerade Linien"),
    ("Every line goes straight from its beginning to its end", "Jede Linie geht gerade vom Anfang zum Ende"),
    ("Remove from favourites", "Aus den Lieblingsstiften entfernen"),
    ("Keep as favourite", "Als Lieblingsstift merken"),
    ("There is no room for more favourites", "Für mehr Lieblingsstifte ist kein Platz"),
    ("Favourite {}: {}, width {}", "Lieblingsstift {}: {?}, Breite {}"),
    ("Whole strokes", "Ganze Striche"),
    ("Erases every stroke it touches", "Löscht jeden Strich, den er berührt"),
    ("Exact", "Genau"),
    ("Erases only what it touches", "Löscht nur, was er berührt"),
    ("Only the marker", "Nur den Marker"),
    ("Erase the page", "Seite leeren"),
    ("Erases all strokes on the page in view. Undo brings them back.", "Löscht alle Striche auf der gezeigten Seite. „Rückgängig“ holt sie zurück."),
    ("Small", "Klein"),
    ("Large", "Groß"),
    ("Thinner", "Dünner"),
    ("Thicker", "Dicker"),
    ("Width", "Breite"),
    ("Another colour", "Andere Farbe"),
    ("Quick colour {}", "Schnellfarbe {#}"),
    ("Colour", "Farbe"),
    ("More colours", "Mehr Farben"),
    // Colours
    ("Black", "Schwarz"),
    ("Red", "Rot"),
    ("Orange", "Orange"),
    ("Yellow", "Gelb"),
    ("Green", "Grün"),
    ("Turquoise", "Türkis"),
    ("Blue", "Blau"),
    ("Purple", "Lila"),
    ("Gray", "Grau"),
    ("Pink", "Rosa"),
    ("Rust", "Rost"),
    ("Lime", "Limette"),
    ("Sea green", "Seegrün"),
    ("Petrol", "Petrol"),
    ("Bright blue", "Leuchtend Blau"),
    ("Brown", "Braun"),
    ("Light gray", "Hellgrau"),
    ("Light pink", "Hellrosa"),
    ("Light orange", "Hellorange"),
    ("Light yellow", "Hellgelb"),
    ("Light green", "Hellgrün"),
    ("Light turquoise", "Helltürkis"),
    ("Light blue", "Hellblau"),
    ("Light purple", "Helllila"),
    ("Slate", "Schiefer"),
    ("Dark red", "Dunkelrot"),
    ("Dark orange", "Dunkelorange"),
    ("Olive", "Oliv"),
    ("Dark green", "Dunkelgrün"),
    ("Dark turquoise", "Dunkeltürkis"),
    ("Dark blue", "Dunkelblau"),
    ("Dark purple", "Dunkellila"),
    // The lasso and typing
    ("Draw around things, or click one", "Zieh einen Kreis um etwas, oder klick es an"),
    ("Duplicate", "Verdoppeln"),
    ("Duplicate (Ctrl+D)", "Verdoppeln (Strg+D)"),
    ("Copy", "Kopieren"),
    ("Copy (Ctrl+C)", "Kopieren (Strg+C)"),
    ("Delete (Del)", "Löschen (Entf)"),
    ("Paste", "Einsetzen"),
    ("Paste (Ctrl+V)", "Einsetzen (Strg+V)"),
    ("This text is too long for a page. Put it into a text note instead.", "Dieser Text ist zu lang für eine Seite. Lege ihn stattdessen in eine Textnotiz."),
    ("Click on the page to type", "Klick auf die Seite, um zu tippen"),
    ("Check box", "Kästchen"),
    ("For a list to tick off", "Für eine Liste zum Abhaken"),
    ("Move text", "Text verschieben"),
    ("Drag to move the text", "Ziehen, um den Text zu verschieben"),
    ("This picture cannot be shown", "Dieses Bild kann nicht gezeigt werden"),
    // Inserting
    ("Not inserted: {}", "Nicht eingefügt: {}"),
    ("the note was closed meanwhile", "die Notiz wurde inzwischen geschlossen"),
    ("too much at once, a note holds up to 200 MB of files", "zu viel auf einmal, in eine Notiz passen bis zu 200 MB an Dateien"),
    ("it is damaged", "es ist beschädigt"),
    ("it is larger than 100 MB", "es ist größer als 100 MB"),
    ("it is damaged or protected with a password", "es ist beschädigt oder mit einem Passwort geschützt"),
    ("it has more than {} pages", "es hat mehr als {#} Seiten"),
    ("it has no pages", "es hat keine Seiten"),
    ("it is no picture that can be read ({})", "es ist kein lesbares Bild ({})"),
    ("it has too many pixels", "es hat zu viele Bildpunkte"),
    ("it is empty", "es ist leer"),
    ("The copied picture: {}", "Das kopierte Bild: {?}"),
    ("Reading it stopped. Please try again.", "Das Lesen wurde unterbrochen. Versuch es bitte noch einmal."),
    ("Something is still being inserted. Wait for it, or close again to go without it.", "Es wird noch etwas eingefügt. Warte darauf, oder schließ noch einmal, um ohne es zu gehen."),
    // Settings, Claude and Samsung Notes
    ("Settings", "Einstellungen"),
    ("Language", "Sprache"),
    ("As the system", "Wie das System"),
    ("English", "English"),
    ("Deutsch", "Deutsch"),
    ("Let Timesaver measure Knowlify", "Timesaver darf Knowlify messen"),
    ("Helps to find out why something is slow. It measures only while Timesaver is open on this computer. Your notes are not passed on, only how long the work takes.", "Hilft herauszufinden, warum etwas langsam ist. Gemessen wird nur, während Timesaver auf diesem Computer offen ist. Deine Notizen werden nicht weitergegeben, nur wie lange die Arbeit dauert."),
    ("Claude Code", "Claude Code"),
    ("Claude Code on this computer can then search, read, write and change your notes. It cannot delete or rename them.\n\nWhat Claude reads is sent to Anthropic, like everything you write to Claude.", "Claude Code auf diesem Computer kann dann deine Notizen durchsuchen, lesen, schreiben und ändern. Löschen oder umbenennen kann es sie nicht.\n\nWas Claude liest, wird an Anthropic gesendet, wie alles, was du Claude schreibst."),
    ("Connect", "Verbinden"),
    ("Connecting…", "Wird verbunden…"),
    ("Connected. Start Claude Code anew and ask it about your notes.", "Verbunden. Starte Claude Code neu und frag es nach deinen Notizen."),
    ("That did not work. {}", "Das hat nicht geklappt. {?}"),
    ("Connecting stopped. Please try again.", "Das Verbinden wurde unterbrochen. Versuch es bitte noch einmal."),
    ("A part of Knowlify is missing (knowlify-cli). Please install it again.", "Ein Teil von Knowlify fehlt (knowlify-cli). Bitte installiere es noch einmal."),
    ("Import from Samsung Notes", "Aus Samsung Notes importieren"),
    ("{} files to go, please wait…", "Noch {#} Dateien, bitte warten…"),
    ("{} files", "{#} Dateien"),
    ("{} imported into the folder “Samsung Notes”, {} of them completely.", "{#} in den Ordner „Samsung Notes“ importiert, {#} davon vollständig."),
    ("Keep the notes in Samsung Notes until you have checked them here.", "Behalte die Notizen in Samsung Notes, bis du sie hier geprüft hast."),
    ("{}: without {}", "{}: ohne {}"),
    ("Samsung Notes file", "Samsung-Notes-Datei"),
    ("Saved as Samsung Notes file: {}, without {}", "Als Samsung-Notes-Datei gespeichert: {}, ohne {}"),
    ("Saved as Samsung Notes file: {}", "Als Samsung-Notes-Datei gespeichert: {}"),
    ("The Samsung Notes file was not saved. Please try again.", "Die Samsung-Notes-Datei wurde nicht gespeichert. Versuch es bitte noch einmal."),
    ("The Samsung Notes file was not saved: {}", "Die Samsung-Notes-Datei wurde nicht gespeichert: {?}"),
    ("Save as Samsung Notes file", "Als Samsung-Notes-Datei speichern"),
    ("Samsung Notes", "Samsung Notes"),
    ("Choose the folder with your notes", "Wähle den Ordner mit deinen Notizen"),
    ("Choose the exported notes", "Wähle die exportierten Notizen"),
    ("colours and styles of typed text", "Farben und Formatierung von getipptem Text"),
    ("1 picture", "1 Bild"),
    ("{} pictures", "{#} Bilder"),
    ("1 special paper", "1 besonderes Papier"),
    ("{} special papers", "{#} besondere Papiere"),
    ("1 PDF page", "1 PDF-Seite"),
    ("{} PDF pages", "{#} PDF-Seiten"),
    ("1 shape", "1 Form"),
    ("{} shapes", "{#} Formen"),
    ("1 voice recording", "1 Sprachaufnahme"),
    ("{} voice recordings", "{#} Sprachaufnahmen"),
    ("1 strip of tape", "1 Klebestreifen"),
    ("{} strips of tape", "{#} Klebestreifen"),
    ("1 unknown item", "1 unbekanntes Teil"),
    ("{} unknown items", "{#} unbekannte Teile"),
    // Devices
    ("My devices", "Meine Geräte"),
    ("Your tablet and your computers can have the same notes. They exchange them directly with each other when they are in the same Wi-Fi and Knowlify is open on both. There is no account, and nothing goes to the internet.", "Dein Tablet und deine Computer können dieselben Notizen haben. Sie tauschen sie direkt miteinander aus, wenn sie im selben WLAN sind und Knowlify auf beiden offen ist. Es gibt kein Konto, und nichts geht ins Internet."),
    ("If your computer asks whether Knowlify may use the network, please allow it.", "Wenn dein Computer fragt, ob Knowlify das Netzwerk benutzen darf, erlaube es bitte."),
    ("Turn on", "Einschalten"),
    ("Turn off", "Ausschalten"),
    ("The notes that are the same on all devices are in the folder {}. This is another folder.", "Die Notizen, die auf allen Geräten gleich sind, liegen im Ordner {}. Das hier ist ein anderer Ordner."),
    ("Use this folder instead", "Stattdessen diesen Ordner nehmen"),
    ("Forget", "Vergessen"),
    ("Never exchange notes with it again. Its notes stay as they are.", "Nie wieder Notizen mit ihm austauschen. Seine Notizen bleiben, wie sie sind."),
    ("Open Knowlify on the other device, go to “My devices” and type this code:", "Öffne Knowlify auf dem anderen Gerät, geh zu „Meine Geräte“ und tipp diesen Code ein:"),
    ("If it is not found there, type this address too: {}", "Wird es dort nicht gefunden, tipp auch diese Adresse ein: {}"),
    (" or ", " oder "),
    ("Looking for the other device…", "Das andere Gerät wird gesucht…"),
    ("Connected with {}. The notes are now exchanged.", "Mit {} verbunden. Die Notizen werden jetzt ausgetauscht."),
    ("Connect your first device: show a code on one device and type it on the other.", "Verbinde dein erstes Gerät: Zeig auf einem Gerät einen Code und tipp ihn auf dem anderen ein."),
    ("Connect another device: show a code on one device and type it on the other.", "Verbinde noch ein Gerät: Zeig auf einem Gerät einen Code und tipp ihn auf dem anderen ein."),
    ("Show a code here", "Hier einen Code zeigen"),
    ("Code from the other device", "Code vom anderen Gerät"),
    ("Its address, only if it is not found", "Seine Adresse, nur wenn es nicht gefunden wird"),
    ("exchanging notes…", "tauscht Notizen aus…"),
    ("connected, last exchange {}", "verbunden, zuletzt ausgetauscht {?}"),
    ("not there right now, last exchange {}", "gerade nicht da, zuletzt ausgetauscht {?}"),
    ("connected", "verbunden"),
    ("not there right now", "gerade nicht da"),
    ("just now", "gerade eben"),
    ("a minute ago", "vor einer Minute"),
    ("{} minutes ago", "vor {#} Minuten"),
    ("an hour ago", "vor einer Stunde"),
    ("{} hours ago", "vor {#} Stunden"),
    ("{} days ago", "vor {#} Tagen"),
    ("The other device sent something unexpected.", "Das andere Gerät hat etwas Unerwartetes gesendet."),
    ("Please update Knowlify on both devices.", "Bitte aktualisiere Knowlify auf beiden Geräten."),
    ("The devices do not trust each other. Was the code right?", "Die Geräte kennen sich nicht. War der Code richtig?"),
    ("The other device is busy.", "Das andere Gerät ist beschäftigt."),
    ("Another window of Knowlify is already exchanging the notes.", "Ein anderes Fenster von Knowlify tauscht die Notizen schon aus."),
    // What went wrong
    ("The background part of Knowlify stopped. Press F5 to restart it, then try again.", "Der Teil von Knowlify im Hintergrund ist stehen geblieben. Starte ihn mit F5 neu und versuch es noch einmal."),
    ("This note is still open with unsaved changes. Save or close it first.", "Diese Notiz ist noch mit ungespeicherten Änderungen offen. Speichere oder schließ sie zuerst."),
    ("Knowlify cannot remember this setting: {}", "Knowlify kann sich diese Einstellung nicht merken: {}"),
    ("Knowlify cannot remember this folder for the next start: {}", "Knowlify kann sich diesen Ordner nicht für den nächsten Start merken: {}"),
    ("Knowlify now has a folder of its own for your notes. {} were copied from {}, where nothing was changed. {} files or folders there could not be read. The exchange with your other devices is paused: they still have the files of the old folder.", "Knowlify hat jetzt einen eigenen Ordner für deine Notizen. {} wurden aus {} kopiert, dort wurde nichts geändert. {} Dateien oder Ordner dort konnten nicht gelesen werden. Der Austausch mit deinen anderen Geräten pausiert: Sie haben noch die Dateien des alten Ordners."),
    ("Knowlify now has a folder of its own for your notes. {} were copied from {}, where nothing was changed. {} files or folders there could not be read.", "Knowlify hat jetzt einen eigenen Ordner für deine Notizen. {} wurden aus {} kopiert, dort wurde nichts geändert. {} Dateien oder Ordner dort konnten nicht gelesen werden."),
    ("Knowlify now has a folder of its own for your notes. {} were copied from {}, where nothing was changed. The exchange with your other devices is paused: they still have the files of the old folder.", "Knowlify hat jetzt einen eigenen Ordner für deine Notizen. {} wurden aus {} kopiert, dort wurde nichts geändert. Der Austausch mit deinen anderen Geräten pausiert: Sie haben noch die Dateien des alten Ordners."),
    ("Knowlify now has a folder of its own for your notes. {} were copied from {}, where nothing was changed.", "Knowlify hat jetzt einen eigenen Ordner für deine Notizen. {} wurden aus {} kopiert, dort wurde nichts geändert."),
    ("Your notes could not be copied from {}: {}", "Deine Notizen konnten nicht aus {} kopiert werden: {?}"),
    ("This folder holds all kinds of files, not only your notes. Please choose a folder that is only for notes, or make a new one in the dialog.", "In diesem Ordner liegen alle möglichen Dateien, nicht nur deine Notizen. Bitte wähle einen Ordner nur für Notizen, oder leg im Dialog einen neuen an."),
    ("The copy could not be saved. {}", "Die Kopie konnte nicht gespeichert werden. {?}"),
    ("Your text was saved as {}. {}: {}", "Dein Text wurde gespeichert als {}. {}: {?}"),
    ("Your text was saved as {}", "Dein Text wurde gespeichert als {}"),
    ("No free name was found for the new note.", "Für die neue Notiz wurde kein freier Name gefunden."),
    ("The new note could not be made: {}", "Die neue Notiz konnte nicht angelegt werden: {?}"),
    ("\"{}\" was made, but the text here was changed meanwhile and stays.", "„{}“ wurde angelegt, aber der Text hier wurde inzwischen geändert und bleibt."),
    ("The marked text is now the note \"{}\".", "Der markierte Text ist jetzt die Notiz „{}“."),
    ("This was not written: {}", "Das wurde nicht geschrieben: {?}"),
    ("This was not changed: {}", "Das wurde nicht geändert: {?}"),
    ("The page was not changed: {}", "Die Seite wurde nicht geändert: {?}"),
    ("{} is not saved yet. {}", "{} ist noch nicht gespeichert. {?}"),
    ("{} is now something else. Saved as {}", "{} ist jetzt etwas anderes. Gespeichert als {}"),
    ("This file is not UTF-8 text, so Knowlify does not open it (editing could damage it).", "Diese Datei ist kein UTF-8-Text, deshalb öffnet Knowlify sie nicht (Bearbeiten könnte sie beschädigen)."),
    ("The folder {} cannot be opened: {}", "Der Ordner {} kann nicht geöffnet werden: {}"),
    ("The note no longer exists.", "Die Notiz gibt es nicht mehr."),
    ("The notes folder cannot be reached. Is its drive connected?", "Der Notizordner ist nicht erreichbar. Ist sein Laufwerk verbunden?"),
    ("The note is larger than {} MB and cannot be opened here.", "Die Notiz ist größer als {#} MB und kann hier nicht geöffnet werden."),
    ("The note is a link to another place. Please open the original file.", "Die Notiz ist eine Verknüpfung zu einem anderen Ort. Bitte öffne die echte Datei."),
    ("The note could not be read: {}", "Die Notiz konnte nicht gelesen werden: {}"),
    ("Another program changed this note.", "Ein anderes Programm hat diese Notiz geändert."),
    ("The notes folder cannot be reached. Connect its drive, then try again.", "Der Notizordner ist nicht erreichbar. Verbinde sein Laufwerk und versuch es noch einmal."),
    ("A note with this name already exists.", "Eine Notiz mit diesem Namen gibt es schon."),
    ("The file is read-only. Remove the write protection, then try again.", "Die Datei ist schreibgeschützt. Nimm den Schreibschutz weg und versuch es noch einmal."),
    ("Another program is using the file. Close it there, then try again.", "Ein anderes Programm benutzt die Datei. Schließ sie dort und versuch es noch einmal."),
    ("The note is a link to another place and cannot be saved here.", "Die Notiz ist eine Verknüpfung zu einem anderen Ort und kann hier nicht gespeichert werden."),
    ("The note would be larger than {} MB and could not be opened again. Please make it shorter.", "Die Notiz wäre größer als {#} MB und könnte nicht wieder geöffnet werden. Bitte kürze sie."),
    ("The note could not be saved: {}", "Die Notiz konnte nicht gespeichert werden: {}"),
    ("The file could not be read: {}", "Die Datei konnte nicht gelesen werden: {}"),
    ("This is not a Samsung Notes file (.sdocx).", "Das ist keine Samsung-Notes-Datei (.sdocx)."),
    ("This note is locked. Unlock it in Samsung Notes and export it again.", "Diese Notiz ist gesperrt. Entsperre sie in Samsung Notes und exportiere sie noch einmal."),
    ("This file is damaged or from an unknown version of Samsung Notes ({}).", "Diese Datei ist beschädigt oder aus einer unbekannten Version von Samsung Notes ({})."),
    ("Please type a name.", "Bitte tipp einen Namen ein."),
    ("The note must be inside the vault folder.", "Die Notiz muss im Notizordner liegen."),
    ("Only files ending in .md or .knowlify are notes.", "Nur Dateien mit der Endung .md oder .knowlify sind Notizen."),
    ("The name must not contain {}.", "Der Name darf {} nicht enthalten."),
    ("Windows does not allow the name {}. Please choose another one.", "Windows erlaubt den Namen {} nicht. Bitte nimm einen anderen."),
    ("A name must not start with a dot or end with a dot or space.", "Ein Name darf nicht mit einem Punkt anfangen und nicht mit Punkt oder Leerzeichen aufhören."),
    ("The name is too long.", "Der Name ist zu lang."),
    ("Another program keeps changing this note. Please try again.", "Ein anderes Programm ändert diese Notiz dauernd. Versuch es bitte noch einmal."),
    ("There is already something called {}. Please choose another name.", "Etwas mit dem Namen {} gibt es schon. Bitte nimm einen anderen Namen."),
    ("The folder no longer exists.", "Den Ordner gibt es nicht mehr."),
    ("The notes are in the bin. The folder stays, because there are other files in it.", "Die Notizen sind im Papierkorb. Der Ordner bleibt, weil andere Dateien darin liegen."),
    ("A folder cannot be moved into itself.", "Ein Ordner kann nicht in sich selbst verschoben werden."),
    ("This kind of file cannot be put into a note.", "Diese Art von Datei kann nicht in eine Notiz."),
    ("The note would get too large with this file. Please make a new note for it.", "Die Notiz würde mit dieser Datei zu groß. Bitte leg dafür eine neue an."),
    ("This note was made with a newer Knowlify. Please update Knowlify to open it.", "Diese Notiz kommt aus einem neueren Knowlify. Bitte aktualisiere Knowlify, um sie zu öffnen."),
    ("This pen note is damaged and was not opened: {}", "Diese Stiftnotiz ist beschädigt und wurde nicht geöffnet: {}"),
    ("This pen note is too large. Please continue in a new note.", "Diese Stiftnotiz ist zu groß. Bitte mach in einer neuen weiter."),
    ("This page no longer exists.", "Diese Seite gibt es nicht mehr."),
    ("The system could not create a new name: {}", "Das System konnte keinen neuen Namen erzeugen: {?}"),
    ("The Samsung Notes file could not be made: {}", "Die Samsung-Notes-Datei konnte nicht erstellt werden: {?}"),
    ("The note {} was just being changed.", "Die Notiz {} wurde gerade geändert."),
    ("The name {} cannot be used on this device.", "Der Name {} kann auf diesem Gerät nicht benutzt werden."),
    // These would fit many others, so they come last.
    ("Delete {}", "„{}“ löschen"),
    ("Close {}", "{} schließen"),
    ("Open {}", "{} öffnen"),
    ("{}: {}", "{}: {*}"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_with_gaps_are_translated() {
        let is = |english: &str, wanted: &str| assert_eq!(german(english).as_deref(), Some(wanted));
        is("Bin", "Papierkorb");
        is("Page 3 of 12", "Seite 3 von 12");
        is(
            "Eraser: click again for more",
            "Radierer: noch einmal klicken für mehr",
        );
        is(
            "a/b.md: The name is too long.",
            "a/b.md: Der Name ist zu lang.",
        );
        is(
            "connected, last exchange 5 hours ago",
            "verbunden, zuletzt ausgetauscht vor 5 Stunden",
        );
        // Names stay as they are.
        is("More: Meeting notes", "Mehr: Meeting notes");
        is("Delete 3 files", "„3 files“ löschen");
        is("3 PDF pages", "3 PDF-Seiten");
        is(
            "That did not work. Broken pipe",
            "Das hat nicht geklappt. Broken pipe",
        );
        assert_eq!(german("a: something else"), None);
        assert_eq!(german("words nobody knows"), None);
    }

    #[test]
    fn every_line_keeps_its_gaps() {
        for (english, german) in GERMAN {
            let gaps = german.matches('{').count();
            assert_eq!(english.matches("{}").count(), gaps, "{english}");
            let twice = GERMAN.iter().filter(|(other, _)| other == english).count();
            assert_eq!(twice, 1, "{english}");
            // No line before it takes its place.
            let (mut filled, mut wanted, mut rest) = (english.to_string(), String::new(), *german);
            while let Some((before, (kind, after))) = rest
                .split_once('{')
                .and_then(|(before, after)| Some((before, after.split_once('}')?)))
            {
                let (gap, in_german) = match kind {
                    "*" | "?" => ("just now", "gerade eben"),
                    "#" => ("7", "7"),
                    _ => ("Ü", "Ü"),
                };
                filled = filled.replacen("{}", gap, 1);
                wanted = wanted + before + in_german;
                rest = after;
            }
            assert_eq!(super::german(&filled), Some(wanted + rest));
        }
    }
}
