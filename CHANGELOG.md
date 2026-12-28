# Änderungen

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
