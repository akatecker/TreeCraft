# TreeCraft für Entwickler

Rust, Oberfläche mit egui, Daten in SQLite. Was das Programm kann, steht in der
[README](../README.de.md), die Schnittstelle für Programme und KI in [API.md](API.md).

## Bauen und starten

Voraussetzung: [Rust](https://rustup.rs) (getestet mit 1.98).

```bash
cargo run --release
```

Als Programm für den Finder (legt `dist/TreeCraft.app` an):

```bash
scripts/bundle.sh
```

Mit `UNIVERSAL=1` davor läuft das Programm auf Apple-Prozessoren und auf Intel.

## Neue Version veröffentlichen

1. Version in `Cargo.toml` erhöhen, in `CHANGELOG.md` den Abschnitt `## <Version> – <Datum>` schreiben
   (er wird zum Text des Releases und erscheint im Programm beim Update).
2. Tag `v<Version>` übertragen. `.github/workflows/release.yml` testet unter Windows, baut das Paket
   für Windows und legt damit einen Entwurf unter „Releases“ an.
3. Auf einem Mac das zweite Paket bauen und an den Entwurf hängen:
   `scripts/bundle.sh && ditto -c -k --keepParent dist/TreeCraft.app dist/TreeCraft-<Version>-macOS.zip`
4. Den Entwurf veröffentlichen. Ab da bieten ihn die laufenden Programme als Update an.

`src/update.rs` fragt die Schnittstelle von GitHub nach dem neuesten Release und nimmt die Datei, deren
Name auf `-macOS.zip` bzw. `-Windows-x64.zip` endet. Geladen wird nur über HTTPS und nur aus diesem
Repository; die SHA-256-Summe muss die sein, die GitHub nennt. Danach wird das Programm ausgetauscht
(`TreeCraft.app` bzw. `TreeCraft.exe`) und neu gestartet; geht etwas schief, bleibt das alte. Ein selbst
gebautes Programm sucht nicht und lässt sich so nicht erneuern. Für Versuche nennt die Einstellung
`update_server` in der Datenbank eine andere Adresse.

## Wo die Daten liegen

| | |
|---|---|
| macOS | `~/Library/Application Support/TreeCraft/treecraft.sqlite` |
| Windows | `%APPDATA%\TreeCraft\treecraft.sqlite` |
| Kartenbilder (nur mit Online-Karte) | Unterordner `tiles` daneben |

Alle Stammbäume, das Änderungsprotokoll, die Ortskoordinaten und die Einstellungen stehen in
dieser einen SQLite-Datei. Zur Sicherung genügt eine Kopie davon (bei beendetem Programm)
oder ein GEDCOM-Export. Vor einer Umstellung auf eine neue Datenbankversion legt TreeCraft
daneben `treecraft-sicherung-….sqlite` an (die letzten drei bleiben). Eine ältere Fassung des
Programms kann die umgestellte Datenbank nicht mehr öffnen. Mit der Umgebungsvariable `TREECRAFT_DATA=/ein/ordner` arbeitet
TreeCraft in einem anderen Ordner – zum Ausprobieren, ohne die eigenen Bäume zu berühren.

Medien: GEDCOM-Dateien nennen nur Dateinamen. TreeCraft sucht die Bilder neben der
importierten Datei oder im Medienordner, der sich je Stammbaum festlegen lässt.

## Tests

```bash
cargo test
```

- `tests/roundtrip.rs`: Import → Export ist byte-gleich (Beispielbaum, absichtlich schwierige
  Dateien: CRLF, BOM, ANSEL, Latin-1, eigene Kennzeichen, leere Zeilen, überlange Texte);
  nach einer Änderung an einer Stelle bleibt der Rest unverändert; Rückgängig stellt die Datei
  wieder her. Stehen in `private/gedcom.txt` (nicht im
  Repository) Pfade eigener GEDCOM-Dateien, werden auch sie geprüft –
  sonst wird dieser Teil übersprungen. Echte Daten stehen nie im Repository.
- `tests/coordinates.rs`: Koordinaten im Export; außer ihren Zeilen ändert sich nichts, auch bei
  den echten Dateien (gerechnet mit erfundenen Koordinaten).
- `tests/ui.rs`: bedient das Fenster ohne Bildschirm (Klicks, Tippen): laden, bearbeiten,
  sichern, rückgängig, Kind anlegen, GEDCOM-Text, löschen, zusammenführen, alle Ansichten,
  Diagramme als PDF/PNG/SVG; im Stammbaum: Vater über das leere Kästchen anlegen, Ort aus
  den Vorschlägen, Feld verlassen sichert, Quelle für alle weiteren Eingaben, Kinderzeile, erste
  Person in einem leeren Baum; Diagramme mit Angaben daneben, GeoMap, Lebenswelt,
  Kupferstich-Stammbaum und Alte Landkarte (auch auf Plotterrolle), Koordinatensuche gegen
  einen Test-Suchdienst auf dem eigenen Rechner (nichts geht ins Internet). Mit
  `TREECRAFT_TEST_OUT=/ordner` entsteht je Schritt ein Bild.
  Ein Zufallstest klickt und tippt wahllos im Eingabeformular und nimmt danach alles zurück
  (länger: `TREECRAFT_MONKEY=4000`, anderer Startwert: `TREECRAFT_MONKEY_SEED=7`).
- `tests/ui_traps.rs`: Fallstricke der Bedienung – ungesicherte Änderungen, Doppelklicks,
  kleine Fenster, lange Namen, unverständliche Dateien.
- `tests/robustness.rs`: kaputte Dateien, widersprüchliche Daten, zufällige Bearbeitungen;
  große Bäume mit `cargo test --release --test robustness -- --ignored --nocapture`.
- `tests/charts_robustness.rs`: Diagramme und Berichte mit denselben Schwierigkeiten.
- `tests/languages.rs`: Jede Sprache hat jeden Text, mit denselben Platzhaltern und der
  richtigen Zahl von Mehrzahlformen; nichts Überzähliges.
- `tests/languages_ui.rs`: jede Ansicht, jedes Diagramm und beide Berichte in jeder Sprache;
  nichts bleibt deutsch, Knöpfe liegen im kleinen Fenster nicht übereinander, jedes Datum wird
  so verstanden, wie es angezeigt wird. Nur eine Sprache: `TREECRAFT_ONLY_LANG=hu`.
- `tests/api.rs`, `tests/mcp.rs`: jedes Werkzeug der Schnittstelle, das Protokoll, mehrere
  Programme gleichzeitig auf einer Datenbank.
- Die Tests in `src/` prüfen Datumsangaben, Kodierungen, Prüfregeln, Verwandtschaft, Orte
  und das Eingabeformular: Es zeigt jede Person der echten Dateien, ohne eine Zeile zu
  ändern, und ein getipptes Feld ändert nur seine eigenen Zeilen (übersprungen, wenn die
  Dateien fehlen). Die Berichte und Diagramme werden auch mit den echten Dateien gezeichnet,
  geprüft wird dabei nur Technisches (nichts außerhalb des Blatts, kein Text über dem Rand
  seiner Kartusche); ausgegeben oder gesichert wird davon nichts.
- Eine einzelne Anfrage an den öffentlichen Suchdienst (Ortsname „Steyr") prüft
  `cargo test --lib public_service -- --ignored`; sie läuft nicht mit den anderen Tests.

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
| `src/date.rs` | GEDCOM-Datumsangaben lesen, prüfen, in jeder Sprache anzeigen und verstehen, sortieren |
| `src/model.rs` | Stammbaum im Speicher: Personen, Familien, Verknüpfungen |
| `src/store.rs` | SQLite: Bäume, Datensätze, Änderungsprotokoll, Orte, Einstellungen |
| `src/edit.rs` | Bearbeiten: sichern, anlegen, verknüpfen, löschen, zusammenführen |
| `src/i18n.rs`, `macros/`, `assets/lang/` | Sprachen (siehe unten) |
| `src/tags.rs` | Bezeichnungen und erlaubte Unterzeilen (aus webtrees) |
| `src/checks.rs`, `stats.rs`, `relation.rs`, `places.rs` | Auswertungen |
| `src/printing.rs` | Druckfenster von macOS und Windows |
| `src/chart.rs`, `render.rs` | Diagramme zeichnen (auch Kompakte Ahnentafel, Zeitfächer), als SVG/PDF/PNG ausgeben |
| `src/geomap.rs` | GeoMap: wer wann wo war, Wege, Kreise (ohne Oberfläche) |
| `src/lebenswelt.rs`, `src/lebenswelt/` | Lebenswelt: Kreis, Erzählung, Lebenssituation, Zeitgeschehen |
| `src/kupferstich.rs`, `src/kupferstich/` | Kupferstich-Stammbaum |
| `src/oldmap.rs`, `src/oldmap/`, `assets/oldmap/` | Alte Landkarte mit Flüssen, Seen, Küsten, Städten |
| `src/paper.rs` | Blätter für die Plotterrolle |
| `src/update.rs` | Neue Version suchen, laden, prüfen, austauschen |
| `src/geocode.rs` | Koordinatensuche bei einem Ortssuchdienst |
| `src/fonts.rs`, `assets/fonts/` | Schriften der Berichte (EB Garamond, Pinyon Script) |
| `src/api/`, `src/mcp.rs`, `src/cli.rs` | Schnittstelle für Programme und KI: Werkzeuge, MCP-Server, Befehlszeile |
| `src/connect.rs` | Mit KI verbinden: Claude Code einrichten, Angaben für andere KI-Programme |
| `src/ui/` | Oberfläche; `workspace.rs` ist der Stammbaum mit dem Eingabeformular |

### Sprachen

Der deutsche Text im Quellcode ist der Schlüssel: `t!("Öffnen")`, mit Werten `tf!("{n} Orte in {}", x)`,
mit Mehrzahl `tn!(n, "1 Ort", "{n} Orte")`. `mark!` kennzeichnet Texte in Tabellen, die erst bei
der Verwendung übersetzt werden, `ta!` technische Meldungen (Schnittstelle, Befehlszeile), die es nur
deutsch und englisch gibt. Die Übersetzungen stehen in `assets/lang/<Sprache>.json`, dazu
`story/` (Erzählung der Lebenswelt), `events/` (Zeitgeschehen) und `map/` (Alte Landkarte). Fehlt ein
Text, erscheint er englisch. Nach einer Änderung sagt `cargo test --test languages`, was fehlt oder
überzählig ist. Lateinisches Serbisch entsteht aus dem kyrillischen. `TREECRAFT_LANG=hu` startet das
Programm in einer Sprache, ohne die Einstellung zu ändern.

## Bekannte Grenzen

- **Übersetzungen:** Außer Deutsch hat sie eine KI geschrieben, gestützt auf die Fachwörter von
  webtrees; Muttersprachler haben sie nicht durchgesehen. Eingesetzte Namen und Orte werden
  nicht gebeugt. Meldungen der KI-Schnittstelle und der Befehlszeile gibt es nur deutsch und
  englisch. Die Dateidialoge kommen vom Betriebssystem und folgen dessen Sprache.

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
- **Karte ohne Internet** zeigt nur Gradnetz und Orte (auch in der GeoMap). Orte ohne
  Koordinaten erscheinen auf keiner Karte.
- **Koordinaten** stehen in der Ortsliste neben den Stammbäumen (wie in webtrees). Beim Export
  kommen sie zu jeder Ortsangabe in die Datei (`PLAC`/`MAP`/`LATI`/`LONG`, seit GEDCOM 5.5.1),
  abschaltbar unter „Stammbäume → Einstellungen". Geschrieben wird nur die Lage genau dieses
  Ortes, nie die des übergeordneten. Steht in der Datei schon eine, gilt sie: Eine Berichtigung
  in der Ortsliste ändert sie weder auf den Karten noch im Export; dann die Zeilen unter „Alle
  Angaben" ändern. webtrees liest die Zeilen, schreibt aber selbst keine in seine Exporte. Die Sicherungen aus webtrees enthalten deshalb keine Koordinaten: Ortsliste aus webtrees
  als CSV einlesen oder im Internet suchen.
- **Koordinatensuche:** Alte Namen von Ländern und Regionen kennt der Dienst oft nicht; dann
  wird mit Ort und Staat, zuletzt mit dem Ort allein gesucht, und der Treffer ist mit
  „bitte prüfen" markiert. Gleichnamige Orte bleiben eine Entscheidung von Hand.
- **Plotterrolle:** Die Seite ist genau so breit wie die Rolle (914 oder 610 mm), die
  Zeichnung des A0- bzw. A1-Blatts ist darin vergrößert. Angenommen sind 5 mm Druckerrand
  je Seite; beim Kupferstich liegt der Zierrahmen 8 mm vom Seitenrand (5 mm + 3 mm Reserve,
  wie bei den bisherigen Druckdateien), bei der Landkarte liegt das ganze Blatt innerhalb
  der 5 mm. Die Werte stehen in `src/paper.rs`. Mit 100 % drucken.
- **Kupferstich-Stammbaum und Alte Landkarte** folgen den Regeln der webtrees-Module, samt
  ihrer Schwächen: einseitige Kronen, wenn nur eine Linie tief bekannt ist; Schnörkel
  benachbarter Kartuschen können sich berühren; auf der Karte können Städtenamen auf einem
  Fluss liegen. Die Landkarte kennt
  Mitteleuropa (Länder, Gebirge, Städte); Flüsse, Seen und Küsten gibt es weltweit.
- **Lebenswelt:** Das Zeitgeschehen ist eine feste Liste (Welt, Europa, Österreich, Böhmen
  und Mähren, Deutschland). Eine geschiedene Partnerin heißt weiter „Ehefrau".
- **Sehr große Bäume:** Die Nachkommentafel zeigt höchstens 10 000 Kästchen, der Kupferstich
  höchstens 250 Personen und 8 Partner je Kartusche; beides steht dann auf dem Blatt. Bilder
  (PNG) haben höchstens 80 Millionen Bildpunkte. Beim Kupferstich können sich Kartuschen ab
  etwa 100 Personen auf A1 überlappen; dann ein größeres Blatt oder weniger Generationen nehmen.
- **Zwei Programme zugleich** (Fenster und KI): Das Fenster übernimmt fremde Änderungen nach
  etwa einer Sekunde. Wurde dieselbe Zeile auf beiden Seiten geändert, gilt die im Baum; das
  Getippte steht in der Meldung. Alle Beteiligten müssen Fassung 0.4 oder neuer sein.
- **Koordinaten** und das Löschen ganzer Stammbäume lassen sich nicht rückgängig machen; vorher
  wird gefragt.
- **Schrift:** Zusammengesetzte Emoji erscheinen als Kästchen; gespeichert werden sie richtig.
- **Medien** an Internetadressen werden nicht geladen; angezeigt werden Bilddateien am Rechner.
- **„Vermutlich lebend"** ist eine Schätzung: kein Tod vermerkt und Geburt vor weniger als
  100 Jahren. Fehlt die Geburt, wird nach Heirat, Kindern, Eltern und Partnern geschätzt;
  wer gar keine Daten hat, zählt als lebend.
- **Windows:** Die `.exe` ist nicht signiert; Windows warnt deshalb beim ersten Start
  („Weitere Informationen“ → „Trotzdem ausführen“). In der Eingabeaufforderung erscheint die
  Ausgabe der Befehlszeile nur, wenn sie weitergeleitet wird (`TreeCraft.exe tools | more`).
- **Drucken:** immer ein Blatt. Auf mehrere Blätter verteilt druckt es ein PDF-Programm.
