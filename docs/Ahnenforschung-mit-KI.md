# Ahnenforschung mit KI

So findest du mit Claude Code oder ChatGPT mehr über deine Vorfahren heraus. Du trägst ein, was die
Familie weiß; die KI sieht im Stammbaum nach, was fehlt, sucht, liest alte Schriften und trägt
Gefundenes mit Quelle ein. Du entscheidest, was stimmt.

**Der Weg in Kürze**

1. [Stammbaum anlegen und alles Bekannte von Hand eintragen](#1-stammbaum-anlegen)
2. [Einen Ordner und eine Sitzung für die Forschung einrichten](#2-die-ki-einrichten)
3. [TreeCraft mit der KI verbinden](#3-treecraft-verbinden)
4. [Der KI deinen Browser geben](#4-den-browser-dazunehmen)
5. [Eine Linie nach der anderen erforschen](#5-forschen)

## Bevor du anfängst: Wer liest mit?

Was die KI in deinem Stammbaum liest, geht an ihren Anbieter – auch Angaben über **lebende
Verwandte**. Wenn du das nicht möchtest, leg für die Forschung einen eigenen Stammbaum an, der erst bei
den Verstorbenen beginnt, etwa bei den Urgroßeltern, und gib nur diesen frei (Schritt 3).

Ob und wie du ein Archiv, ein Portal oder dessen Bilder mit einer KI nutzen darfst, legt der jeweilige
Anbieter fest, und das ändert sich. **Prüfe die Bedingungen selbst, bevor du loslegst.** Diese Anleitung
macht dazu keine Angaben.

## 1. Stammbaum anlegen

„Neuer leerer Stammbaum“, dich oder deine Großeltern eintragen, dann über „+ Vater“, „+ Mutter“ und
„+ Kind“ weiter. Trag **alles, was in der Familie bekannt ist, von Hand** ein.

**Mindestens bis vor 1930 zurück.** Jüngere Geburten, Heiraten und Sterbefälle sind in vielen Archiven
gesperrt. Was danach geschah, weiß nur die Familie, und dort kann auch die KI nichts finden. Sie
braucht einen sicheren Ausgangspunkt davor: eine Person mit vollem Namen, ungefährem Geburtsjahr und
**Ort**. Am Ort hängt alles, denn Kirchenbücher sind nach Pfarren geordnet.

Wo das Wissen steckt:

- **Menschen:** Frag die Ältesten zuerst. Auch „der Opa kam aus der Gegend von Znaim“ hilft.
- **Papiere:** Geburts-, Heirats- und Sterbeurkunden, Familienbuch, Ahnenpass, Meldezettel,
  Arbeits- und Wehrpässe, Heimatscheine, Partezettel.
- **Dinge:** Fotos (Rückseite!), Briefe, Feldpost, Grabsteine, Widmungen in Büchern.

Gewohnheiten, die sich später auszahlen:

- **Unsicheres als unsicher eintragen:** `um 1870`, `vor 1900`. Ein geratenes genaues Datum führt die
  Suche in die Irre.
- **Quelle dazu**, auch wenn sie „Erzählung von Tante Maria, 2026“ heißt.
- **Geburtsnamen** der Frauen und **alle Schreibweisen** notieren (Maier, Mayr, Meyer).
- **Ortsnamen so, wie sie damals hießen**, mit Land oder Region: Viele Orte haben heute einen anderen
  Namen.

Zum Schluss **sichern**: Stammbäume → „Exportieren …“.

## 2. Die KI einrichten

Leg auf deinem Computer einen Ordner an, zum Beispiel `Ahnenforschung`. Dort sammeln sich Scans,
Abschriften und Notizen.

| | Was du brauchst |
|---|---|
| **Claude Code** | Die [Claude-App](https://claude.com/download) für Mac oder Windows und ein bezahltes Claude-Abo. Im Bereich „Code“ eine neue Sitzung beginnen und den Ordner öffnen. Wer lieber im Terminal arbeitet, startet dort im Ordner `claude`. |
| **ChatGPT** | Die ChatGPT-App für den Computer. Auf der Webseite chatgpt.com geht es nicht: Sie erreicht keine Programme auf deinem Rechner. |

Lass die KI als Erstes die Spielregeln in den Ordner schreiben. Claude Code liest sie bei jeder neuen
Sitzung aus der Datei `CLAUDE.md`, ChatGPT aus `AGENTS.md`:

> Schreib in diesen Ordner eine Datei CLAUDE.md mit den Regeln für unsere Ahnenforschung:
> Der Stammbaum in TreeCraft ist die einzige Wahrheit. Jede neue Angabe bekommt eine Quelle mit
> Fundstelle und Link. Erfinde nichts; was nicht sicher ist, kommt als Notiz mit dem Wort „Vermutung“
> hinein, nicht als Tatsache. Bevor du Personen anlegst oder änderst, zeig mir deine Funde und warte auf
> mein Ja. Halte in `forschung.md` fest, wo du schon gesucht hast, auch wenn nichts da war.

Die letzte Regel ist Gold wert: Nächsten Monat sucht niemand noch einmal im selben Buch.

## 3. TreeCraft verbinden

TreeCraft bringt einen **MCP-Server** mit. Das ist die Steckdose, über die eine KI andere Programme
bedient. Einmal einrichten genügt.

In TreeCraft links unten auf **„Mit KI verbinden …“** klicken. Für Claude Code genügt dort **„In Claude
Code einrichten“**. Für Claude Desktop und ChatGPT stehen die Angaben schon mit dem richtigen Pfad deines
Rechners zum Kopieren bereit; wohin sie gehören, sagt das Fragezeichen daneben. Von Hand geht es so:

### Claude Code

Am einfachsten lässt du es Claude selbst machen:

> Richte den MCP-Server von TreeCraft für alle meine Ordner ein. Er heißt treecraft, der Befehl ist
> /Applications/TreeCraft.app/Contents/MacOS/TreeCraft mit dem Argument mcp.

Unter Windows nennst du stattdessen den Ort deiner `TreeCraft.exe`, zum Beispiel
`C:\Programme\TreeCraft\TreeCraft.exe`. Selbst im Terminal geht es so:

```sh
claude mcp add --scope user treecraft -- /Applications/TreeCraft.app/Contents/MacOS/TreeCraft mcp
```

Danach eine **neue Sitzung** beginnen. `/mcp` zeigt, ob `treecraft` verbunden ist.

### ChatGPT

Einstellungen → „MCP servers“ → „Add server“: Name `treecraft`, Art **STDIO**, als Befehl derselbe Pfad
wie oben, als Argument `mcp`. Sichern und ChatGPT neu starten.

### Nur einen Stammbaum freigeben, oder nur lesen lassen

Nach `mcp` lassen sich zwei Wörter ergänzen:

- `--tree Forschung` – die KI sieht nur den Stammbaum mit dem Kurznamen „Forschung“
- `--read-only` – sie darf nachsehen, aber nichts ändern

### Probe

> Welche Stammbäume siehst du in TreeCraft? Wie viele Personen sind darin, und wie weit reicht jede
> Linie zurück?

TreeCraft darf dabei offen sein. Änderungen der KI erscheinen sofort, stehen unter „Änderungen“ mit
„KI:“ davor und lassen sich einzeln **rückgängig** machen.

## 4. Den Browser dazunehmen

Die besten Ergebnisse gibt es, wenn die KI deinen eigenen Browser bedienen kann. Viele Datenbanken
zeigen erst nach einer Anmeldung etwas, und Suchmasken lassen sich nur im Browser ausfüllen.

- **Claude Code:** Die Erweiterung **„Claude in Chrome“** aus dem Chrome Web Store installieren (geht
  auch in Edge, Brave und anderen Browsern auf Chromium-Basis) und dort mit deinem Claude-Konto
  anmelden. Im Terminal mit `claude --chrome` starten; `/chrome` zeigt, ob es verbunden ist.
- **ChatGPT:** Einstellungen → „Computer Use“ → Browser wählen → „Install“.

So arbeitet ihr zusammen:

- **Du meldest dich selbst an**, in deinem Browser. Gib der KI nie ein Kennwort.
- Die KI fragt bei jeder neuen Seite um Erlaubnis. Erlaube nur, was du für die Suche brauchst.
- Kommt eine Abfrage wie „Bist du ein Mensch?“, löst du sie.
- Geht eine Seite nur von Hand: Bild ansehen, Ausschnitt als Datei in den Ordner legen und die KI lesen
  lassen.

## 5. Forschen

**Eine Linie, eine Frage, ein Schritt nach dem anderen.** „Finde alle meine Vorfahren“ bringt
Fantasie. „Finde die Taufe von Franz Baumgartner, um 1822, Pfarre Linz“ bringt ein Taufbuch.

Vom Bekannten ins Unbekannte geht es fast immer gleich:

> **Heirat** → nennt oft Alter, Herkunft und Eltern beider Brautleute → **Taufe** der Braut und des
> Bräutigams → nennt die Eltern → deren **Heirat** → und so weiter

### Typische Prompts

Die Namen stammen aus dem Beispielbaum; setz deine eigenen ein.

**Überblick und Plan**

> Sieh dir den Stammbaum an und zeig mir für jede Linie die älteste bekannte Person: Name, Daten, Ort.
> Sag mir, bei welchen drei sich die Suche am meisten lohnt, und warum.

> Mach einen Forschungsplan für Rosalia Nagy: Was wissen wir, was fehlt, welche Bücher und
> Datenbanken kommen für Ort und Zeit in Frage, in welcher Reihenfolge? Noch nichts suchen.

**Ort und Archiv finden**

> Franz Baumgartner wurde 1822 in Linz geboren, katholisch. Welche Pfarre war zuständig, wie hieß der
> Ort damals, und wo liegen die Bücher heute? Gib mir die Links.

**Suchen**

> Such im Browser die Heirat von Franz Baumgartner und Katharina Dvořák, etwa 1845 bis 1850, Brünn. Probier
> auch andere Schreibweisen der Namen. Zeig mir alle Treffer in einer Tabelle mit Link und sag bei
> jedem, was dafür und was dagegen spricht. Trag noch nichts ein.

> Such in alten Zeitungen nach Karl Baumgartner, Buchhalter in Wien, 1900 bis 1921: Todesanzeige,
> Auszeichnung, Vereine, Adressen.

**Alte Handschrift lesen**

> In `scans/taufe-1822.jpg` ist ein Taufeintrag in Kurrent. Schreib ihn Zeile für Zeile ab, setz
> unsichere Wörter in eckige Klammern mit Fragezeichen. Danach erst die Übersetzung in heutiges Deutsch
> und eine Liste: Täufling, Datum, Eltern, Beruf, Wohnort, Paten.

**Eintragen**

> Trag den zweiten Treffer ein: Franz als Kind von Johann Baumgartner und Theresia Winkler, geboren am
> 4. Juli 1822. Quelle: Taufbuch Linz, Band und Seite wie gefunden, mit Link und dem Wortlaut der
> Abschrift. Zeig mir danach die Person.

> Bei der Mutter bin ich nicht sicher. Schreib die Vermutung als Notiz zu Franz, leg sie aber nicht als
> Person an.

**Prüfen**

> Prüf alles, was du heute eingetragen hast: Passt das Alter der Eltern, stimmen die Orte, hat jede
> Angabe eine Quelle? Lass auch die Prüfung und die Suche nach Dubletten von TreeCraft laufen.

> Spiel den Zweifler: Warum könnte dieser Franz Baumgartner ein anderer mit gleichem Namen sein? Welcher
> Beleg würde es entscheiden?

**Abschließen**

> Schreib in `forschung.md`, was wir heute gesucht und gefunden haben, was ergebnislos war und was der
> nächste Schritt ist.

**Erzählen**

> Schreib aus dem, was belegt ist, eine Seite über das Leben von Karl Baumgartner für seine Urenkel. Kein
> erfundenes Detail; wo etwas unklar ist, sag es.

### Glauben oder nachsehen?

Eine KI klingt auch dann sicher, wenn sie sich irrt. Drei Fehler kommen immer wieder vor:

1. **Gleicher Name, andere Person.** Verlang mindestens zwei Übereinstimmungen neben dem Namen, etwa
   Ort und Beruf oder Ort und Name der Ehefrau.
2. **Falsch gelesene Schrift.** Vergleich Namen und Zahlen immer mit dem Bild.
3. **Abgeschriebene Stammbäume.** Fremde Stammbäume im Internet sind Hinweise, keine Belege. Es zählt
   der Eintrag im Buch.

Klick deshalb bei jedem Fund einmal auf den Link. Stimmt etwas nicht, nimm es in TreeCraft unter
„Änderungen“ zurück. Und exportiere den Stammbaum vor jedem größeren Forschungstag als Sicherung.

## Wo man suchen kann

Eine Auswahl für Mitteleuropa. Frag die KI nach weiteren Quellen für deinen Ort.

| Portal | Was es dort gibt |
|---|---|
| [Matricula](https://data.matricula-online.eu) | Kirchenbücher, vor allem Österreich, Deutschland, Slowenien, Polen |
| [GenTeam](https://www.genteam.at) | Datenbanken und Register, Schwerpunkt Österreich und Nachbarländer |
| [ANNO](https://anno.onb.ac.at) | historische österreichische Zeitungen, mit Volltextsuche |
| [FamilySearch](https://www.familysearch.org) | Register und Bilder aus aller Welt |
| [Archion](https://www.archion.de) | evangelische Kirchenbücher aus Deutschland |
| [CompGen](https://www.compgen.de) | Datenbanken, Ortsverzeichnis und Wiki des Vereins für Computergenealogie |
| [Porta fontium](https://www.portafontium.eu) | Matriken und Chroniken aus Westböhmen und Bayern |
| [Acta Publica](https://www.mza.cz/actapublica) | Matriken aus Mähren |
| [Hungaricana](https://hungaricana.hu) | Archive, Karten und Bibliotheken aus Ungarn |
| [Geneteka](https://geneteka.genealodzy.pl) | Register polnischer Kirchenbücher |
| [JewishGen](https://www.jewishgen.org) | jüdische Familienforschung |

## Wenn etwas nicht klappt

| | |
|---|---|
| Die KI sieht TreeCraft nicht | Neue Sitzung beginnen. Stimmt der Pfad? TreeCraft muss dort liegen, wo du es angegeben hast. |
| Sie findet den falschen Stammbaum | Nenn ihn beim Namen: „Arbeite nur im Stammbaum Forschung.“ |
| Sie trägt ungefragt etwas ein | Rückgängig machen, die Regel in `CLAUDE.md` verschärfen oder mit `--read-only` verbinden. |
| Sie dreht sich im Kreis | Neue Sitzung, eine kleinere Frage, und zuerst `forschung.md` lesen lassen. |
| Der Browser reagiert nicht | In Claude Code `/chrome` eingeben und neu verbinden. |

Alle Werkzeuge, die die KI in TreeCraft hat, stehen in [API.md](API.md).

Hilfeseiten der Anbieter:
[Claude Code im Browser](https://code.claude.com/docs/en/chrome) ·
[MCP in Claude Code](https://code.claude.com/docs/en/mcp) ·
[MCP in ChatGPT](https://learn.chatgpt.com/docs/extend/mcp) ·
[ChatGPT im Browser](https://learn.chatgpt.com/codex/chrome-extension)
