# TreeCraft

[English](README.md) · **Deutsch**

**Die Geschichte deiner Familie, auf deinem eigenen Computer.** Mit TreeCraft hältst du fest, wer
deine Vorfahren waren, wo sie lebten und woher du das weißt – und machst daraus Bilder, die man
sich an die Wand hängt. Kostenlos, ohne Anmeldung, ohne Abo.

![Der Stammbaum mit den Angaben einer Person daneben](docs/bilder/baum-de.png)

## Herunterladen

**[Neueste Version herunterladen](https://github.com/akatecker/TreeCraft/releases/latest)** – für
Windows und Mac. Eine Installation ist nicht nötig.

| | |
|---|---|
| **Windows** (10 oder neuer) | `TreeCraft-…-Windows-x64.zip` laden, auspacken, `TreeCraft.exe` starten. Windows warnt beim ersten Mal: „Weitere Informationen“ → „Trotzdem ausführen“. |
| **Mac** (mit Apple-Prozessor, M1 oder neuer) | `TreeCraft-…-macOS.zip` laden, öffnen und TreeCraft in den Ordner „Programme“ ziehen. Beim ersten Start blockiert macOS das Programm: Systemeinstellungen → Datenschutz & Sicherheit → „Dennoch öffnen“. |

Die Warnungen kommen, weil das Programm nicht kostenpflichtig bei Microsoft und Apple angemeldet ist.
Neue Versionen meldet TreeCraft selbst: Links oben erscheint „Update auf …“, ein Klick genügt.

## So fängst du an

1. **Ausprobieren:** „Beispielbaum laden“ zeigt eine erfundene Familie mit 33 Personen.
2. **Eigene Familie:** „Neuer leerer Stammbaum“, dich selbst eintragen und auf die leeren Kästchen
   „+ Vater“, „+ Mutter“, „+ Kind“ klicken. Daten schreibst du, wie du sie kennst: `12.3.1850`,
   `um 1850`, `vor 1900`. Gesichert wird von selbst, und jeder Schritt lässt sich zurücknehmen.
3. **Schon einen Stammbaum?** „GEDCOM-Datei importieren …“ übernimmt ihn aus webtrees, Ancestry,
   MyHeritage, Gramps und fast jedem anderen Programm.

Wenn du mit der Maus auf etwas stehen bleibst, erklärt TreeCraft, was es tut.

## Was du damit machen kannst

**Festhalten, was du weißt – und woher.** Zu jeder Angabe gehört eine Quelle: das Taufbuch, die
Familienbibel, das Gespräch mit der Großtante. TreeCraft weist auf Unstimmigkeiten hin und findet
Personen, die doppelt eingetragen sind.

**Sehen, wie jemand seine Familie erlebt hat.** Die *Lebenswelt* zeigt den Kreis der Verwandten, wie
eine Person ihn mit zehn oder mit vierzig Jahren kannte, erzählt in der Ich-Form und mit dem, was
damals in der Welt geschah.

![Lebenswelt: die Familie aus der Sicht eines Zehnjährigen](docs/bilder/lebenswelt-de.png)

**Etwas zum Aufhängen und Verschenken.** Der Stammbaum als alter Kupferstich, die Orte der Vorfahren
als alte Landkarte: als PDF bis A0, für den Plotter oder direkt zum Drucker.

| | |
|---|---|
| ![Kupferstich-Stammbaum](docs/bilder/kupferstich-de.png) | ![Alte Landkarte](docs/bilder/landkarte-de.png) |

**Wege nachverfolgen.** Die *GeoMap* spielt ab, wer wann wo lebte. Dazu Ahnentafel, Nachkommen,
Fächer, Verwandtschaft zweier Personen, Statistik und Jahrestage.

**Mit einer KI forschen.** Über „Mit KI verbinden …“ können Claude oder ChatGPT in deinem
Stammbaum nachsehen, Lücken finden, alte Handschriften lesen und Gefundenes mit Quelle eintragen. Wie das geht, Schritt für Schritt und
mit fertigen Prompts: **[Ahnenforschung mit KI](docs/Ahnenforschung-mit-KI.md)**.

**In deiner Sprache.** Deutsch, Englisch, Französisch, Spanisch, Italienisch, Ungarisch, Tschechisch,
Slowakisch, Polnisch, Ukrainisch, Rumänisch, Kroatisch, Serbisch und Slowenisch.

## Deine Daten gehören dir

- Alles liegt auf deinem Computer. TreeCraft hat keinen Server und kein Benutzerkonto.
- **Sichern:** Stammbäume → „Exportieren …“ schreibt eine GEDCOM-Datei, die jedes andere
  Ahnenprogramm lesen kann. Eine importierte Datei kommt unverändert wieder heraus, solange du
  nichts änderst.
- **Internet** braucht TreeCraft nur hierfür:
  - Beim Start fragt es bei GitHub nach einer neuen Version (abschaltbar unter „Stammbäume →
    Einstellungen“). Aus deinen Stammbäumen wird dabei nichts gesendet.
  - Die Online-Karte lädt Kartenbilder von OpenStreetMap, wenn du sie einschaltest.
  - Die Koordinatensuche schickt nach einer Rückfrage Ortsnamen an einen Suchdienst, sonst nichts.
- Verbindest du eine KI, bekommt ihr Anbieter, was sie im Stammbaum liest.
  Mehr dazu in der [Anleitung](docs/Ahnenforschung-mit-KI.md#bevor-du-anfängst-wer-liest-mit).

## Mehr

- [Ahnenforschung mit KI](docs/Ahnenforschung-mit-KI.md) – Anleitung für Claude Code und ChatGPT
- [Schnittstelle für Programme und KI](docs/API.md) – alle Werkzeuge
- [Für Entwickler](docs/ENTWICKLUNG.md) – selbst bauen, Aufbau, Tests, bekannte Grenzen
- [Änderungen](CHANGELOG.md)

Die Übersetzungen hat eine KI geschrieben. Wenn in deiner Sprache etwas seltsam klingt oder etwas
nicht klappt, [sag Bescheid](https://github.com/akatecker/TreeCraft/issues).

## Lizenz und Herkunft

TreeCraft ist freie Software und übernimmt die wesentlichen Funktionen von
[webtrees](https://webtrees.net) für den eigenen Rechner.

© 2026 akatecker. GPL-3.0-or-later, siehe [LICENSE](LICENSE). Bezeichnungen der GEDCOM-Kennzeichen, die Regeln für
erlaubte Unterzeilen und die Zeichentabellen für ANSEL und die Codepages stammen aus
webtrees (© webtrees development team, GPL-3.0-or-later). GeoMap, Lebenswelt, Zeitfächer,
Kupferstich-Stammbaum und Alte Landkarte sind Übertragungen der gleichnamigen webtrees-Module
des Autors (dort „GeoMap", „Subjektiv", „Zeitfächer", „Kupferstich", „OldMap"). Flüsse, Seen
und Küsten der Alten Landkarte stammen von Natural Earth (gemeinfrei). Die Schriften EB
Garamond und Pinyon Script stehen unter der SIL Open Font License (`assets/fonts/`). Die
Kartenbilder der Online-Karte und die Treffer der Koordinatensuche stammen von den
OpenStreetMap-Mitwirkenden (ODbL).
