# TreeCraft mit einer KI steuern (MCP-Server und API)

TreeCraft kann ohne Fenster arbeiten und dabei von anderen Programmen gesteuert werden, vor
allem von KI-Programmen wie Claude. Die KI kann dann Personen suchen, Fakten eintragen und
ändern, Quellen angeben, Fehler suchen und den GEDCOM-Text bearbeiten.

Wie man damit Ahnenforschung betreibt, Schritt für Schritt und mit fertigen Prompts, steht in
[Ahnenforschung mit KI](Ahnenforschung-mit-KI.md).

Es gibt zwei Wege, beide im selben Programm:

- **MCP-Server** `treecraft mcp`: für KI-Programme. MCP (Model Context Protocol) ist der
  Standard, über den sie Werkzeuge anderer Programme benutzen.
- **Befehlszeile** `treecraft call <Werkzeug> '<JSON>'`: für Skripte und zum Ausprobieren.

## Datenschutz zuerst lesen

TreeCraft selbst schickt aus deinen Stammbäumen nichts an eine KI. **Was ein Werkzeug antwortet, geht aber an den
Anbieter der KI, die du verbunden hast** – auch Namen, Geburtsdaten, Orte und Notizen
**lebender Personen**. Es wird nichts herausgefiltert. Bei Personen, die vermutlich leben, steht
in der Antwort `"living": true`; das ist ein Hinweis an die KI, kein Schutz.

- Verbinde den Server nur, wenn das für deine Daten in Ordnung ist.
- `--read-only` verhindert jede Änderung (auch an der Datenbank selbst), **nicht** das Lesen.
- `--tree NAME` gibt nur einen Stammbaum frei. Damit lässt sich zum Beispiel ein Stammbaum ohne
  lebende Personen freigeben.
- `import_gedcom` liest GEDCOM-Dateien, `export_file` schreibt `.ged`-Dateien, jeweils an dem
  Ort, den die KI nennt. Mit `--tree` gibt es `import_gedcom` nicht, mit `--read-only` keines
  von beiden.

## Sprache

Beschreibungen, Antworten und Fehlermeldungen gibt es auf Deutsch und Englisch. Es gilt die
in TreeCraft eingestellte Sprache, ohne Einstellung die des Computers; ist sie nicht Deutsch, wird
Englisch verwendet. `TREECRAFT_LANG=de` oder `TREECRAFT_LANG=en` geht vor. Namen der Werkzeuge und Felder sind immer gleich. Änderungen der KI stehen im
Änderungsprotokoll mit „KI: “ oder „AI: “ davor; beide werden als Änderungen der KI erkannt.

## Einrichten

Am einfachsten über „Mit KI verbinden …“ links unten in TreeCraft: „In Claude Code einrichten“ ruft den
folgenden Befehl selbst auf (ein vorhandener Eintrag `treecraft` wird ersetzt); für andere Programme
stellt das Fenster die Angaben mit dem richtigen Pfad zum Kopieren zusammen.

Der Pfad ist der des Programms **im** Paket. Hier steht TreeCraft in „Programme“; liegt es
woanders, den Pfad anpassen.

**Claude Code** (im Terminal):

```sh
claude mcp add treecraft -- /Applications/TreeCraft.app/Contents/MacOS/TreeCraft mcp
```

Das gilt für den Ordner, in dem man gerade ist; mit `--scope user` hinter `add` gilt es überall.

Nur lesen und nur ein Stammbaum:

```sh
claude mcp add treecraft -- /Applications/TreeCraft.app/Contents/MacOS/TreeCraft mcp --read-only --tree Familie
```

**Claude Desktop**: Einstellungen → Entwickler → Konfiguration bearbeiten, diesen Block eintragen
und Claude Desktop neu starten:

```json
{
  "mcpServers": {
    "treecraft": {
      "command": "/Applications/TreeCraft.app/Contents/MacOS/TreeCraft",
      "args": ["mcp"]
    }
  }
}
```

**ChatGPT** (App für den Computer): Einstellungen → „MCP servers“ → „Add server“, Art STDIO, mit
demselben Befehl und dem Argument `mcp`; danach neu starten.

Andere MCP-Programme brauchen dieselben Angaben: Befehl, Argument `mcp`, Übertragung „stdio“.

| Option | Bedeutung |
|---|---|
| `--tree NAME` | nur dieser Stammbaum; neue Stammbäume lassen sich dann nicht anlegen |
| `--read-only` | nur lesen |
| `--data ORDNER` | Ordner mit `treecraft.sqlite`, sonst `TREECRAFT_DATA` oder der Benutzerordner |

## Was dabei sicher ist

- **Jede Änderung ist ein Schritt**, den man im Programm rückgängig machen kann. Im
  Änderungsprotokoll steht „KI:“ davor (bei `treecraft call` „API:“).
- `undo` nimmt von sich aus nur Schritte zurück, die über diese Schnittstelle kamen. Einen
  Schritt von dir nimmt es nur zurück, wenn die KI ihn mit seiner Nummer nennt.
- Fenster und KI dürfen **gleichzeitig** laufen. Hat das andere Programm den Stammbaum
  inzwischen geändert, wird er neu gelesen, bevor geschrieben wird; keine Änderung überschreibt
  still eine andere. Alle beteiligten Programme müssen dafür TreeCraft mit dieser Schnittstelle
  sein: Eine ältere Fassung (0.3 und früher) vorher beenden. Sie kann die Datenbank danach auch
  nicht mehr öffnen.
- Ein Datum, das TreeCraft nicht versteht, wird **abgelehnt** und nicht als etwas anderes
  gespeichert. Ebenso Verweise auf Datensätze, die es nicht gibt.
- **Nicht rückgängig** machen lassen sich `import_gedcom` und `create_tree` (den neuen Stammbaum
  löschst du im Programm) und `export_file` mit `overwrite`. Ein Werkzeug, das einen ganzen
  Stammbaum löscht, gibt es absichtlich nicht.

## Werkzeuge

`treecraft tools` zeigt die Liste, `treecraft tools add_fact` alle Parameter eines Werkzeugs.
Gibt es mehrere Stammbäume, braucht jeder Aufruf `tree` (den Namen aus `list_trees`).

### Lesen

| Werkzeug | Wozu |
|---|---|
| `list_trees` | Stammbäume und ihr Umfang |
| `search_persons` | Personen nach Name, Geburts- und Sterbejahren, Ort |
| `get_person` | alles zu einer Person, mit Eltern, Geschwistern, Partnern, Kindern |
| `get_family` | eine Familie mit Heirat, Scheidung, Kindern |
| `list_records` | Quellen, Archive, Notizen, Medien, Familien … auflisten |
| `get_entry` | eine Quelle, ein Archiv, eine Notiz, und wer darauf verweist |
| `relationship` | wie zwei Personen verwandt sind |
| `ancestors` | Vorfahren nach Generationen |
| `descendants` | Nachkommen nach Generationen |
| `run_checks` | Fehler und Unstimmigkeiten |
| `find_duplicates` | Personen, die doppelt sein könnten |
| `statistics` | Zahlen zum Stammbaum |
| `list_places` | Orte mit Häufigkeit und Koordinaten |
| `change_log` | die letzten Änderungen |

### Ändern

| Werkzeug | Wozu |
|---|---|
| `create_person` | Person ohne Verwandte anlegen |
| `add_relative` | Vater, Mutter, Partner, Kind oder Geschwister hinzufügen (neu oder vorhanden) |
| `update_person` | Name und Geschlecht |
| `add_fact` | Angabe hinzufügen: Geburt, Beruf, Wohnort, Notiz, Heirat … |
| `change_fact` | Angabe ändern; ein leerer Text entfernt den Teil |
| `remove_fact` | Angabe entfernen |
| `cite_source` | Quelle angeben, mit Fundstelle, Güte und Wortlaut |
| `uncite_source` | Quellenangabe entfernen |
| `create_source` | Quelle anlegen |
| `create_repository` | Archiv anlegen |
| `create_note` | eigenständige Notiz anlegen |
| `update_note` | Text einer Notiz ersetzen |
| `link_person` | vorhandene Person in eine vorhandene Familie aufnehmen |
| `unlink_person` | Person aus einer Familie lösen |
| `sort_children` | Kinder nach Geburt ordnen |
| `delete_record` | Datensatz samt Verweisen löschen |
| `merge_records` | zwei Datensätze zusammenführen |
| `undo` | letzten Schritt zurücknehmen |
| `redo` | zurückgenommenen Schritt wiederholen |

### GEDCOM

| Werkzeug | Wozu |
|---|---|
| `get_record` | GEDCOM-Text eines Datensatzes lesen (`HEAD` = Dateikopf) |
| `search_text` | in allen GEDCOM-Zeilen suchen |
| `replace_record` | ganzen Text eines Datensatzes ersetzen, wird vorher geprüft |
| `create_record` | Datensatz aus GEDCOM-Text anlegen |
| `export_text` | ganzer Stammbaum als Text (nur kleine Stammbäume) |
| `export_file` | Stammbaum als `.ged`-Datei schreiben, mit den Koordinaten der Ortsliste (wenn eingeschaltet) |
| `import_gedcom` | Datei oder Text als neuen Stammbaum einlesen |
| `create_tree` | leeren Stammbaum anlegen |

## Beispiele

So redet man mit der KI, wenn der Server verbunden ist:

- „Wer sind die Großeltern von Franz Baumgartner, und wo wurden sie geboren?“
- „Trag bei Lena Baumgartner als Beruf Ärztin seit 2015 ein, Quelle ist die Familienbibel, Seite 4.“
- „Such alle, die vor 1850 in Linz geboren sind, und sag mir, bei wem das Sterbedatum fehlt.“
- „Prüf den Stammbaum und erklär mir die Fehler. Ändere noch nichts.“

Dieselben Schritte auf der Befehlszeile:

```sh
TC=/Applications/TreeCraft.app/Contents/MacOS/TreeCraft

$TC call search_persons '{"name": "baumgartner", "born_to": 1800}'
$TC call get_person '{"person": "I1"}'
$TC call add_fact '{"record": "I31", "tag": "OCCU", "value": "Ärztin", "date": "2015",
                    "sources": [{"source": "S3", "page": "4", "quality": 2}]}'
$TC call add_relative '{"person": "I1", "relation": "father", "given": "Matthias",
                        "surname": "Baumgartner", "birth_date": "um 1760"}'
$TC call undo

# lange Parameter über die Standardeingabe
$TC call replace_record - < parameter.json
```

Die Antwort ist JSON. Bei einem Fehler steht der Text auf dem Fehlerkanal und das Programm endet
mit 1. Eine Änderung antwortet zum Beispiel so (gekürzt):

```json
{
  "changed": true,
  "id": "I31",
  "fact": { "tag": "OCCU", "nth": 0, "label": "Beruf", "value": "Ärztin", "date": "2015", "check": "…" },
  "step": 12,
  "label": "API: Beruf hinzugefügt: Lena Baumgartner",
  "records": [{ "id": "I31", "action": "changed" }]
}
```

`changed: false` heißt: Es stand schon so da, es gibt keinen neuen Schritt. `findings` nennt
Unstimmigkeiten an den geänderten Datensätzen, etwa einen Tod vor der Geburt.

## Einzelheiten

**Kennungen.** Jeder Datensatz hat eine: `I1` Person, `F1` Familie, `S1` Quelle. `@I1@` geht auch.

**Adresse einer Angabe.** `record` + `tag` + `nth` (die wievielte mit diesem Kennzeichen, ab 0).
`check` ist ein Prüfwert aus der letzten Antwort: Gibt man ihn mit, wird nichts geändert, wenn die
Angabe inzwischen anders lautet.

**Daten** schreibt man wie im Formular (`12.3.1850`, `3.1850`, `um 1850`, `vor 1900`,
`1850 - 1860`) oder in GEDCOM (`12 MAR 1850`, `ABT 1850`, `@#DJULIAN@ 12 MAR 1650`). Worte stehen
in Klammern: `(Ostern 1850)`. Auch `1850-03-12` und `1850-03` werden verstanden.

**Seiten.** Lange Listen kommen in Seiten: `total` ist die Gesamtzahl, `next_offset` der Wert für
`offset` beim nächsten Aufruf, `null` am Ende.

**Protokoll.** Der Server spricht MCP 2026-07-28 und mit älteren Programmen 2025-11-25,
2025-06-18, 2025-03-26 und 2024-11-05. Er bietet nur Werkzeuge an, keine Ressourcen oder
Prompts. Eine Nachricht darf höchstens 128 MB lang sein.

**Windows.** Das fertige Programm hat kein Konsolenfenster. `mcp` funktioniert; die Ausgabe von
`call` und `tools` sieht man nur, wenn man sie umleitet (`treecraft tools > liste.txt`).

**In Rust** ist es dieselbe Schnittstelle: `treecraft::api::Api::new(store, None, false)` und
`api.call("get_person", &json!({"person": "I1"}))`.
