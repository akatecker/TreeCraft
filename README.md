# TreeCraft

Familienforschung am eigenen Rechner: Stammbäume ansehen, bearbeiten und auswerten –
ohne Server, ohne Anmeldung, ohne Internet. TreeCraft liest und schreibt GEDCOM-Dateien
und übernimmt die wesentlichen Funktionen von [webtrees](https://webtrees.net).

Version 0.2.0 · Rust, Oberfläche mit egui, Daten in SQLite · Lizenz GPL-3.0-or-later

## Was es kann

- **GEDCOM-Import und -Export, verlustfrei.** Eine importierte Datei kommt beim Export
  Byte für Byte wieder heraus, solange nichts geändert wurde: unbekannte und eigene
  Kennzeichen (`_XYZ`), Kennungen, Reihenfolge, lange Texte (CONC/CONT), Umlaute, Zeilenenden
  und BOM bleiben erhalten. Wird ein Datensatz bearbeitet, ändern sich nur seine geänderten
  Zeilen (und, wenn eingeschaltet, sein Änderungsdatum).
- **Mehrere Stammbäume** nebeneinander.
- **Eingabe im Stammbaum:** Der Baum um eine Person (Ahnen, Geschwister, Partner, Kinder)
  steht neben ihren Angaben. Ein Klick auf ein leeres Kästchen („+ Vater", „+ Kind" …) legt
  die Person an der richtigen Stelle an. Datum tippen wie geschrieben (`12.3.1850`,
  `um 1850`), Orte werden vorgeschlagen, jede Zeile wird beim Verlassen gesichert. Eine
  einmal gewählte „Quelle für neue Angaben" wird an alles Weitere gehängt.
- **Personen, Familien, Quellen, Archive, Notizen, Medien**: sortierbare Listen mit Filter,
  Datensatzansicht mit Familie („Alle Angaben"), Bearbeiten in Feldern oder direkt als
  GEDCOM-Text.
- **Verwandte hinzufügen** (Eltern, Geschwister, Partner, Kinder), vorhandene Personen
  verknüpfen, Verknüpfungen lösen, Kinder nach Geburt ordnen, Datensätze löschen.
- **Rückgängig und Wiederholen** für jeden Schritt, auch nach einem Neustart; die Ansicht
  „Änderungen" zeigt, was sich geändert hat.
- **Suche** über alle Datensätze (Akzente und Groß-/Kleinschreibung spielen keine Rolle).
- **Diagramme:** Ahnentafel, Nachkommentafel, Fächer, Verwandtschaft zwischen zwei Personen –
  zum Verschieben und Vergrößern, als PDF (auch auf A4 bis A0), PNG oder SVG.
- **Orte und Karte:** Ortsliste mit Koordinaten, Karte der Orte. Die Ortsliste von webtrees
  (Verwaltung → Geografische Daten → CSV) lässt sich einlesen und wieder schreiben.
- **Auswertung:** Statistik, Jahrestage, Prüfung auf Unstimmigkeiten, Suche nach Dubletten
  mit Zusammenführen.

Nicht enthalten: Benutzer und Rechte, Freigabe ausstehender Änderungen, Module, Themen –
das braucht ein Programm für eine Person am eigenen Rechner nicht.

## Bauen und starten

Voraussetzung: [Rust](https://rustup.rs) (getestet mit 1.98).

```bash
cargo run --release
```

Als Programm für den Finder (legt `dist/TreeCraft.app` an):

```bash
scripts/bundle.sh
```

Beim ersten Start: „GEDCOM-Datei importieren …" oder „Beispielbaum laden" (eine erfundene
Familie mit 33 Personen). Die importierte Datei selbst wird nie verändert; TreeCraft arbeitet
auf seiner eigenen Kopie und schreibt erst beim Export wieder eine Datei.

## Wo die Daten liegen

| | |
|---|---|
| macOS | `~/Library/Application Support/TreeCraft/treecraft.sqlite` |
| Windows | `%APPDATA%\TreeCraft\treecraft.sqlite` |
| Kartenbilder (nur mit Online-Karte) | Unterordner `tiles` daneben |

Alle Stammbäume, das Änderungsprotokoll, die Ortskoordinaten und die Einstellungen stehen in
dieser einen SQLite-Datei. Zur Sicherung genügt eine Kopie davon (bei beendetem Programm)
oder ein GEDCOM-Export. Mit der Umgebungsvariable `TREECRAFT_DATA=/ein/ordner` arbeitet
TreeCraft in einem anderen Ordner – zum Ausprobieren, ohne die eigenen Bäume zu berühren.

Medien: GEDCOM-Dateien nennen nur Dateinamen. TreeCraft sucht die Bilder neben der
importierten Datei oder im Medienordner, der sich je Stammbaum festlegen lässt.

## Internet

TreeCraft arbeitet ohne Internet und schickt keine Daten weg. Einzige Ausnahme, und nur auf
Wunsch: Die **Online-Karte** (Haken in der Kartenansicht, anfangs aus) lädt Kartenbilder von
`tile.openstreetmap.org`. Der Dienst erfährt dabei den gezeigten Kartenausschnitt, aber keine
Namen, Daten oder Ortsnamen aus dem Stammbaum. Ohne Haken zeigt die Karte ein Gradnetz mit
den Orten. Ortsnamen werden nirgends nachgeschlagen: Koordinaten kommen aus der GEDCOM-Datei
(`MAP`/`LATI`/`LONG`), aus einer eingelesenen Ortsliste oder werden von Hand eingetragen.

## Tests

```bash
cargo test
```

- `tests/roundtrip.rs`: Import → Export ist byte-gleich (Beispielbaum, absichtlich schwierige
  Dateien: CRLF, BOM, ANSEL, Latin-1, eigene Kennzeichen, leere Zeilen, überlange Texte);
  nach einer Änderung an einer Stelle bleibt der Rest unverändert; Rückgängig stellt die Datei
  wieder her. Liegen die echten Sicherungsdateien an ihrem Ort, werden auch sie geprüft –
  sonst wird dieser Teil übersprungen. Echte Daten stehen nie im Repository.
- `tests/ui.rs`: bedient das Fenster ohne Bildschirm (Klicks, Tippen): laden, bearbeiten,
  sichern, rückgängig, Kind anlegen, GEDCOM-Text, löschen, zusammenführen, alle Ansichten,
  Diagramme als PDF/PNG/SVG; im Stammbaum: Vater über das leere Kästchen anlegen, Ort aus
  den Vorschlägen, Feld verlassen sichert, Quelle für neue Angaben, Kinderzeile, erste
  Person in einem leeren Baum. Mit `TREECRAFT_TEST_OUT=/ordner` entsteht je Schritt ein Bild.
- Die Tests in `src/` prüfen Datumsangaben, Kodierungen, Prüfregeln, Verwandtschaft, Orte
  und das Eingabeformular: Es zeigt jede Person der echten Dateien, ohne eine Zeile zu
  ändern, und ein getipptes Feld ändert nur seine eigenen Zeilen (übersprungen, wenn die
  Dateien fehlen).

Die laufende App lässt sich für Tests fernsteuern, ohne Rechte für Bildschirmaufnahmen:

```bash
TREECRAFT_DATA=/tmp/tc TREECRAFT_SHOT_DIR=/tmp/tc/bilder TREECRAFT_SCRIPT="wait:10;go:demo;wait:10;go:persons;wait:5;shot:personen;quit" cargo run
```

Die Schritte stehen am Anfang von `src/ui/script.rs`.

## Aufbau

| Datei | Inhalt |
|---|---|
| `src/gedcom.rs` | Zeilen und Datensätze lesen und schreiben, ohne etwas zu verlieren |
| `src/encoding.rs` | Kodierungen: UTF-8, UTF-16, ANSEL, Latin-1, Windows-1252, Codepages |
| `src/date.rs` | GEDCOM-Datumsangaben lesen, prüfen, deutsch anzeigen, sortieren |
| `src/model.rs` | Stammbaum im Speicher: Personen, Familien, Verknüpfungen |
| `src/store.rs` | SQLite: Bäume, Datensätze, Änderungsprotokoll, Orte, Einstellungen |
| `src/edit.rs` | Bearbeiten: sichern, anlegen, verknüpfen, löschen, zusammenführen |
| `src/tags.rs` | Deutsche Bezeichnungen und erlaubte Unterzeilen (aus webtrees) |
| `src/checks.rs`, `stats.rs`, `relation.rs`, `places.rs` | Auswertungen |
| `src/chart.rs`, `render.rs` | Diagramme zeichnen, als SVG/PDF/PNG ausgeben |
| `src/ui/` | Oberfläche; `workspace.rs` ist der Stammbaum mit dem Eingabeformular |

## Bekannte Grenzen

- **ANSEL** wird gelesen, aber nicht geschrieben: Ein solcher Baum wird als UTF-8 exportiert
  (der Kopf der Datei wird angepasst). Für jede andere Kodierung gilt: Kommt durch eine
  Änderung ein Zeichen dazu, das die Kodierung nicht kennt, wird als UTF-8 exportiert und
  das beim Export gemeldet.
- **Änderungsdatum:** Beim Bearbeiten ersetzt TreeCraft die `CHAN`-Zeilen des Datensatzes
  (wie webtrees); der dort vermerkte webtrees-Benutzer (`_WT_USER`) entfällt dabei. In
  „Stammbäume → Einstellungen" lässt sich das abschalten.
- **Familienverknüpfungen** (`FAMC`, `FAMS`, `HUSB`, `WIFE`, `CHIL`) werden über die
  Familienkarten geändert, nicht in den Feldern – so bleiben beide Seiten im Einklang. Im
  GEDCOM-Text lassen sie sich ändern; die Prüfung meldet einseitige Verknüpfungen.
- **Jüdische und französisch-republikanische Datumsangaben** werden angezeigt, aber nur nach
  dem Jahr eingeordnet (Sortierung, Jahrestage, Alter).
- **Karte ohne Internet** zeigt nur Gradnetz und Orte. Orte ohne Koordinaten erscheinen nicht;
  ein automatisches Nachschlagen von Ortsnamen gibt es bewusst nicht.
- **Medien** an Internetadressen werden nicht geladen; angezeigt werden Bilddateien am Rechner.
- **„Vermutlich lebend"** ist eine Schätzung: kein Tod vermerkt und Geburt vor weniger als
  100 Jahren. Fehlt die Geburt, wird nach Heirat, Kindern, Eltern und Partnern geschätzt;
  wer gar keine Daten hat, zählt als lebend.
- **Windows:** Der Code ist dafür vorbereitet (Schriften, Pfade, kein Konsolenfenster), ein
  Windows-Paket gibt es noch nicht.
- Kein Drucken direkt aus dem Programm: Diagramme als PDF sichern und von dort drucken.

## Lizenz und Herkunft

GPL-3.0-or-later, siehe `LICENSE`. Bezeichnungen der GEDCOM-Kennzeichen, die Regeln für
erlaubte Unterzeilen und die Zeichentabellen für ANSEL und die Codepages stammen aus
webtrees (© webtrees development team, GPL-3.0-or-later). Die Kartenbilder der Online-Karte
stammen von den OpenStreetMap-Mitwirkenden (ODbL).
