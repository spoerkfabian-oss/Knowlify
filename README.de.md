# Knowlify

[English](README.md) · Deutsch

Ein schnelles Notizbuch für Handschrift und Markdown, das alles in einem Ordner auf deinem eigenen Computer aufhebt: kein
Konto, keine Cloud. Für alle, die mit dem Stift schreiben oder Projekte planen, auf Windows 10/11 und Linux, dazu eine
Android-App als Testversion.

![Eine Stiftnotiz mit Plan, Liste und Zeichnung](docs/images/pen-note.png)

## Download

Am einfachsten mit dem [Creative Hub](https://github.com/spoerkfabian-oss/Creative-Hub), der Knowlify auch aktuell hält. Oder von
der [neuesten Version](https://github.com/spoerkfabian-oss/Knowlify/releases/latest):

- **Windows:** `Knowlify-setup.exe`, oder `Knowlify-portable.zip` zum Entpacken an einem beliebigen Ort
- **Ubuntu, Zorin, Mint, Debian:** `Knowlify-linux-amd64.deb`
- **Fedora:** `Knowlify-linux-x86_64.rpm`
- **Anderes Linux:** `Knowlify-linux-x86_64.tar.gz`, entpacken und `knowlify` starten
- **Android-Tablet und -Handy:** noch nicht dabei; [die Testversion selbst bauen](android/README.md) (Englisch)

> Die Windows-Dateien sind nicht signiert, deshalb kann Windows warnen: „Weitere Informationen“, dann „Trotzdem
> ausführen“. Mach das nur mit Dateien von der Release-Seite dieses Repositorys. GitHub Actions baut sie aus dem
> Quellcode hier; wer sichergehen will, vergleicht die SHA-256-Prüfsumme auf der Release-Seite.

## Highlights

- **Mit der Hand schreiben:** vier Stiftarten, Marker, Radierer, jede Farbe; halte am Ende einer Form still, und sie wird sauber.
- **Deine Dateien bleiben deine:** Textnotizen sind einfache `.md`-Dateien, die Obsidian und jeder Editor öffnen.
- **Samsung Notes:** hol deine Notizen mit Handschrift, Bildern und PDF-Seiten herüber, oder speichere eine Notiz wieder als Samsung-Notes-Datei.
- **Überall dieselben Notizen:** Geräte im selben WLAN tauschen sie direkt aus.
- **Nichts geht verloren:** speichert von selbst, mit Ordnern, einer Suche in allem getippten Text und einem Papierkorb, der gelöschte Notizen 30 Tage aufhebt.
- **Claude Code kann helfen:** lass es deine Notizen durchsuchen, lesen und schreiben, wenn du es verbindest.

| ![Alle Notizen als Kacheln](docs/images/notes.png) | ![Die Karte des Stifts](docs/images/pen-card.png) |
|---|---|
| Alle Notizen | Stifte, Breiten und Farben |
| ![Kariertes Papier mit Kurven](docs/images/paper.png) | ![Eine Textnotiz](docs/images/text-note.png) |
| Seiten und Papier | Eine einfache Textnotiz |

Die Bilder zeigen erfundene Notizen. Das Programm spricht Deutsch und Englisch.

## Benutzen

1. Klick auf den runden Knopf mit dem Bleistift, gib der Notiz einen Namen und schreib mit Stift oder Maus.
2. Klick das Werkzeug in der Hand noch einmal an, dann gibt es mehr: Stiftart, Breite, Farben.
3. Zurück geht es mit dem Pfeil oben links. Mit ⋮ auf einer Notiz kannst du sie umbenennen, verschieben oder löschen.

Alles Weitere steht in der [Anleitung](docs/GUIDE.md) (Englisch): Samsung Notes, Geräte verbinden, Claude Code.

## Aus dem Quellcode bauen

Nötig ist [Rust](https://rustup.rs); die richtige Version wird von selbst installiert. Auf Linux zuerst
`sudo apt install libxkbcommon-dev libwayland-dev`.

```sh
cargo run --release              # starten
cargo run --release -- --demo    # mit erfundenen Notizen ausprobieren
cargo run --release -- --vault <Ordner> --open <Notiz.md>
```

`--screenshot <Datei.png>` speichert ein Bild des Fensters und beendet das Programm.

Für Entwickler (Englisch): [ARCHITECTURE.md](ARCHITECTURE.md), [ROADMAP.md](ROADMAP.md), [NOTES.md](NOTES.md)
(Entscheidungen), [CLAUDE.md](CLAUDE.md) (Regeln), [android/](android/README.md).

## Timesaver

[Timesaver](https://github.com/spoerkfabian-oss/Timesaver) kann Knowlify auf Windows und Linux messen, um herauszufinden,
warum etwas langsam ist. Das ist von Anfang an eingeschaltet: Knowlify sucht einmal pro Sekunde auf demselben Computer nach
Timesaver (`127.0.0.1:47800`) und sendet nichts, bis es offen ist. Für den Fall eines Absturzes liegen die
letzten 30 bis 60 Sekunden in Timesavers Ordner auf deinem Computer; endet Knowlify normal, werden sie gelöscht. Aufgezeichnet werden nur Namen von Aufgaben wie
„Search“ und wie lange sie dauern, nie Titel, Texte oder Ordner. Ausschalten kannst du es unten links unter „Settings…“.
Die Tablet-App hat es nicht.

## Die Suite

| App | Was sie ist | Systeme |
|---|---|---|
| [Creative Hub](https://github.com/spoerkfabian-oss/Creative-Hub) | Installiert, aktualisiert und startet die Suite | Windows, Linux |
| [Ungine](https://github.com/spoerkfabian-oss/Ungine) | Game-Engine mit Editor | Windows, Linux |
| [Musiton](https://github.com/spoerkfabian-oss/Musiton) | Musikstudio (DAW) | Windows, Linux |
| [Soundify](https://github.com/spoerkfabian-oss/Soundify) | Wavetable-Synthesizer, App und Plugin | Windows, Linux |
| [Ambiton](https://github.com/spoerkfabian-oss/Ambiton) | Synthesizer für Geräusche und Soundeffekte | Windows, Linux |
| [Timesaver](https://github.com/spoerkfabian-oss/Timesaver) | Profiler für Code und Bilder | Windows, Linux |
| [Knowlify](https://github.com/spoerkfabian-oss/Knowlify) | Notizen und Zeichenfläche | Windows, Linux |
| [SysMon](https://github.com/spoerkfabian-oss/SysMon) | Systemmonitor | Linux |
| [Vaultiton](https://github.com/spoerkfabian-oss/Vaultiton) | Archiv für Presets und Dateien | Windows, Linux |

## Lizenz

MIT oder Apache-2.0, nach deiner Wahl ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
