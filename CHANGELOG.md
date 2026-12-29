# Änderungen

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
