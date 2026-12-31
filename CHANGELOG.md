# Änderungen

## 0.6.1 – 2026-12-31

- **„Mit KI verbinden …“** links unten: richtet TreeCraft nach einer Rückfrage in Claude Code ein und
  stellt für Claude Desktop, ChatGPT und andere KI-Programme die Angaben zum Einfügen zusammen, auf
  Wunsch nur zum Lesen oder nur für einen Stammbaum.
- **Behoben:** Unmögliche Datumsangaben mit Schrägstrichen wie „31/2/1995“ oder „45/13/1850“ galten als
  Jahr 31 oder 45. Sie bleiben jetzt stehen, wie sie getippt sind, werden orange markiert und beim
  Sichern und in der Prüfung gemeldet; ein Jahr wird daraus nicht mehr gelesen.
- **⌘Z / Strg+Z** nimmt die letzte Änderung auch dann zurück, wenn die Schreibmarke in einem Feld des
  Stammbaums steht und dort nichts Ungesichertes getippt ist.
- **Alte Landkarte:** Namen von Gebirgen und Flüssen haben auch an Biegungen gleichmäßige Abstände. Die
  Zeichenerklärung heißt auf Englisch „Legend“.
- **Kupferstich-Stammbaum:** Die Zweige neben dem Titel berühren auf kleinen Blättern die
  Eckverzierungen nicht mehr.
- **KI-Schnittstelle:** Zwei Texte waren auf Englisch noch deutsch.

## 0.6.0 – 2026-12-29

- **Updates mit einem Klick:** TreeCraft fragt beim Start bei GitHub nach einer neuen Version. Gibt es
  eine, steht links oben „Update auf …“; ein Klick zeigt, was neu ist, ein zweiter lädt sie, tauscht das
  Programm aus und startet es neu. Abschalten und von Hand suchen: „Stammbäume → Einstellungen“.
- **Fertiges Paket für den Mac** mit Apple-Prozessor (M1 oder neuer).
- **Anleitung „Ahnenforschung mit KI“:** Vorfahren mit Claude Code oder ChatGPT erforschen, mit fertigen
  Prompts.

## 0.5.0 – 2026-12-29

- **14 Sprachen:** Deutsch, Englisch, Französisch, Spanisch, Italienisch, Ungarisch, Tschechisch,
  Slowakisch, Polnisch, Ukrainisch, Rumänisch, Kroatisch, Serbisch (kyrillisch und lateinisch) und
  Slowenisch – Oberfläche, Mouseover-Hilfen, Diagramme, Berichte, Lebenswelt mit Zeitgeschehen,
  Datumsangaben (Anzeige und Eingabe), Verwandtschaftsnamen und die Namen auf der Alten Landkarte.
- **Sprachwahl** unter „Stammbäume → Einstellungen" und auf der Willkommensseite; ohne Wahl gilt die
  Sprache des Computers. Die Daten bleiben unverändert.
- **⌥← und ⌥→** gehen eine Ansicht zurück und vor, auf jeder Tastatur (⌘Ö/⌘Ä und ⌘[/⌘] bleiben).
- **KI-Schnittstelle und Befehlszeile** sprechen Deutsch oder, in jeder anderen Sprache, Englisch.
- **Drucken** direkt aus Berichten und Diagrammen, über das Druckfenster des Systems.
- **Behoben:** Manche Schriften brachten PDF und Bild bei hebräischen Namen zum Absturz.
- **Windows:** fertiges Paket mit `TreeCraft.exe`, Tasten heißen dort `Strg+…`.

## 0.4.2 – 2026-12-29

- **Neues Programmsymbol:** ein Ahnenfächer als Baumkrone. Der Name TreeCraft bleibt.

## 0.4.1 – 2026-12-29

- **Koordinaten beim Export:** Zu jeder Ortsangabe kommen die Koordinaten aus der Ortsliste in die
  GEDCOM-Datei (`MAP`, `LATI`, `LONG`; so liest sie auch webtrees). Vorhandene bleiben, nur
  ungefähr bekannte Orte bekommen keine. Abschaltbar unter „Stammbäume → Einstellungen".

## 0.4.0 – 2026-12-29

Quellen, Steuerung durch eine KI, gründliche Prüfung.

- **Quellen neu:** Unter jeder Angabe steht ihre Quelle als Zeile; Fundstelle, Wortlaut und
  Verlässlichkeit werden dort eingetragen, entfernt wird sie auch dort. Auch der Name und die
  Person als Ganzes können Quellen haben.
- **Pfeile in den Diagrammen** zu Kindern, Partnern, Geschwistern oder Eltern und zu weiteren
  Generationen; die Angaben daneben lassen sich einklappen.
- **Datumshilfe:** Nach kurzer Zeit im Datumsfeld erscheinen alle Schreibweisen mit Erklärung.
  Auch `seit 1850`, `1850-03-12` und `1850-60` werden verstanden.
- **Beruf** hat Datum und Ort, auch nachträglich. „Gestorben, Datum unbekannt" unter „+ Angabe".
- **GEDCOM-Text** im Bereich der Angaben, mit „Kopieren" und „Bearbeiten …".
- **MCP-Server und Befehlszeile** (`treecraft mcp`, `call`, `tools`): 41 Werkzeuge zum Lesen,
  Ändern und für rohes GEDCOM; jede Änderung ein Schritt, im Protokoll mit „KI:". Fenster und
  KI dürfen gleichzeitig arbeiten.
- **Nichts Getipptes geht still verloren:** Rückfrage bei halb eingegebenen Personen und
  ungesicherten Texten, auch beim Schließen des Fensters und wenn ein anderes Programm
  denselben Datensatz geändert hat.
- **Hilfe unter der Maus** statt Erklärtexten in der Oberfläche; gesperrte Knöpfe sagen, warum.
- **Robuster:** Beschädigte und abgeschnittene Dateien, falsche Angaben zum Zeichensatz und
  GEDCOM 7 werden gelesen; Dateien ohne GEDCOM werden mit Begründung abgelehnt. Zirkelbezüge
  und doppelte Verknüpfungen werden verhindert, vorhandene gemeldet.
- **Diagramme und Berichte** kommen mit Zirkelbezügen, Hunderten Kindern, endlosen Namen und
  unsinnigen Daten zurecht; vorher konnten Nachkommentafel und GeoMap abstürzen oder hängen.
- **Behoben:** Rückgängig und Wiederholen stellten Datensätze an die falsche Stelle oder
  versagten nach dem Import eines weiteren Baums; der zweite Klick eines Doppelklicks traf die
  neue Ansicht; ein misslungener Export zerstörte die alte Datei; der GEDCOM-Editor verschluckte
  Leerzeichen vor `CONC`; das Löschen einer Quelle konnte eine Familie mitnehmen.
- **Schnell auch bei großen Bäumen:** Prüfung, Übersicht und Jahrestage rechnen nur noch, wenn
  sich etwas geändert hat.
- Schrift für hebräische, arabische, chinesische, japanische und koreanische Namen.
- Datenbank: neue Spalte, die Änderungen zählt. Vor der Umstellung entsteht eine Sicherungskopie.
  **Fassung 0.3 und älter kann die Datenbank danach nicht mehr öffnen.**

## 0.3.0 – 2026-12-29

Neue Diagramme, Berichte zum Aufhängen, Koordinaten.

- **Stammbaum:** Wird eine Person per Doppelklick in die Mitte geholt, gleitet der Baum
  dorthin, statt zu springen.
- **Diagramme mit Angaben:** Rechts neben Ahnentafel, Nachkommen, Fächer und Verwandtschaft
  stehen die Angaben der angeklickten Person zum Bearbeiten. Ein Klick wählt, ein
  Doppelklick macht zur Ausgangsperson.
- Neu: **Kompakte Ahnentafel**, **Zeitfächer** (Schalter im Fächer), **GeoMap**,
  **Lebenswelt** (im webtrees-Modul „Subjektiv").
- Neu unter „Berichte": **Kupferstich-Stammbaum** und **Alte Landkarte**, als PDF in
  Blattgröße, PNG oder SVG; A4 bis A0 und **Plotterrolle 914 mm / 610 mm** (Seite in
  Rollenbreite, A0 bzw. A1 vergrößert, 5 mm Druckerrand).
- **Koordinaten:** Suche im Internet (Ortssuchdienst von OpenStreetMap, nur Ortsnamen, mit
  Vorschlägen zum Bestätigen) und Import einfacher Tabellen `Ort;Breite;Länge` neben der
  Ortsliste von webtrees.
- Datenbank: neue Tabelle für gemerkte Antworten des Suchdienstes (wird beim ersten Start
  angelegt).

## 0.2.0 – 2026-12-28

Eingabe im Stammbaum.

- Neue Hauptansicht **Stammbaum**: links der Baum um eine Person (Ahnen, Geschwister,
  Partner, Kinder), rechts ihre Angaben. Leere Kästchen („+ Vater", „+ Kind" …) legen
  Verwandte an der richtigen Stelle an; Nachname und Geschlecht sind vorbelegt, schon
  vorhandene Personen mit gleichem Namen werden zum Verknüpfen angeboten.
- Festes Formular statt Zeilenliste: Vornamen, Nachname, Geschlecht, Geburt, Tod, Beruf,
  weitere Angaben über „+ Angabe". Datum so tippen, wie man es schreibt (`12.3.1850`,
  `um 1850`, `vor 1900`, `1850 - 1860`); Orte werden aus den Orten des Baums vorgeschlagen.
- Jede Eingabe wird gesichert, sobald die Zeile verlassen wird – ein Schritt je Zeile,
  mit „Rückgängig" zurückzunehmen. Kein „Sichern" mehr in dieser Ansicht.
- **Quelle für neue Angaben**: einmal gewählt, wird sie an alles gehängt, was danach
  eingegeben wird, bis sie weggelegt wird. Quellen einer Angabe über das Buchzeichen.
- Kinderzeile: Vornamen, Geburtsdatum, Ort, Eingabetaste – das nächste Kind.
- Personen öffnen sich aus Listen, Suche und Diagrammen im Stammbaum; die bisherige Seite
  mit allen Zeilen und dem GEDCOM-Text bleibt unter „Alle Angaben".

## 0.1.0 – 2026-12-28

Erste Fassung.

- Verlustfreier GEDCOM-Import und -Export (UTF-8, UTF-16, ANSEL, Latin-1, Codepages),
  mehrere Stammbäume in einer SQLite-Datei.
- Listen, Datensatzansicht, Bearbeiten in Feldern und als GEDCOM-Text, Verwandte hinzufügen,
  verknüpfen, löschen, Rückgängig/Wiederholen über Neustarts hinweg, Änderungsprotokoll.
- Suche, Ahnentafel, Nachkommentafel, Fächer, Verwandtschaft; Ausgabe als PDF, PNG, SVG.
- Orte mit Koordinaten, Karte (ohne Internet; Online-Karte auf Wunsch), Ortsliste im
  webtrees-Format ein- und auslesen.
- Statistik, Jahrestage, Prüfung, Dubletten mit Zusammenführen.
- Beispielbaum mit einer erfundenen Familie.
