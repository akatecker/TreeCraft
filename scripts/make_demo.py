#!/usr/bin/env python3
"""Writes assets/beispiel.ged: an invented family (no real persons) used as the example
tree of the app and as test data. Run from the project folder: python3 scripts/make_demo.py"""

people = {}   # xref -> lines
families = {} # xref -> dict
order = []

def person(x, given, surname, sex, birth=None, death=None, extra=()):
    lines = [f"0 @{x}@ INDI", f"1 NAME {given} /{surname}/", f"2 GIVN {given}", f"2 SURN {surname}", f"1 SEX {sex}"]
    if birth:
        lines += ["1 BIRT", f"2 DATE {birth[0]}"] + ([f"2 PLAC {birth[1]}"] if len(birth) > 1 else [])
        if len(birth) > 2:
            lines += birth[2]
    if death:
        lines += ["1 DEAT", f"2 DATE {death[0]}"] + ([f"2 PLAC {death[1]}"] if len(death) > 1 else [])
        if len(death) > 2:
            lines += death[2]
    lines += list(extra)
    people[x] = lines
    order.append(x)

def family(f, husb, wife, children, marr=None, extra=()):
    families[f] = dict(husb=husb, wife=wife, children=children, marr=marr, extra=list(extra))

LINZ = "Linz, Oberösterreich, Österreich"
WIEN = "Wien, Österreich"
BRUENN = "Brünn, Mähren, Tschechien"
PRESSBURG = "Pressburg, Slowakei"
KRAKAU = "Krakau, Kleinpolen, Polen"
STEYR = "Steyr, Oberösterreich, Österreich"
GRAZ = "Graz, Steiermark, Österreich"
SALZBURG = "Salzburg, Österreich"
TREBITSCH = "Třebíč, Mähren, Tschechien"
GYOR = "Győr, Ungarn"

cite1 = ["2 SOUR @S1@", "3 PAGE Band IV, Seite 112", "3 QUAY 3"]
cite2 = ["2 SOUR @S2@", "3 PAGE fol. 87", "3 QUAY 2", "3 DATA", "4 TEXT Franciscus Baumgartner, viduus, et Catharina Dworzak, virgo"]
cite3 = ["2 SOUR @S3@", "3 QUAY 1"]

person("I1", "Johann", "Baumgartner", "M", ("12 MAR 1795", LINZ, cite1), ("3 NOV 1862", LINZ),
       ["1 OCCU Webermeister", "2 DATE FROM 1820 TO 1855", "2 PLAC " + LINZ, "1 RELI römisch-katholisch", "1 NOTE @N1@"])
person("I2", "Theresia", "Winkler", "F", ("ABT 1799", STEYR), ("21 JAN 1871", LINZ),
       ["1 _XYZ Eigener Tag, den TreeCraft nicht kennt", "2 _SUB bleibt beim Export erhalten"])
person("I3", "Franz", "Baumgartner", "M", ("4 JUL 1822", LINZ, cite1), ("17 FEB 1890", WIEN),
       ["1 CHR", "2 DATE 5 JUL 1822", "2 PLAC " + LINZ, "1 OCCU Tischler", "1 RESI", "2 DATE 1850", "2 PLAC " + WIEN, "2 ADDR Lerchenfelder Straße 12", "3 CITY Wien",
        "1 NOTE Franz zog 1847 als Geselle nach Wien und übernahm dort eine Werkstatt.", "2 CONT Die Meisterprüfung legte er 1852 ab.",
        "2 CONC  Ein langer Absatz wird im GEDCOM mit CONC fortgesetzt, damit keine Zeile zu lang wird; beim Lesen entsteht daraus wieder ein Text ohne Bruch."])
person("I4", "Maria", "Baumgartner", "F", ("30 SEP 1825", LINZ), ("8 MAY 1901", GRAZ), ["1 NAME Maria /Steiner/", "2 TYPE married"])
person("I5", "Anton", "Baumgartner", "M", ("2 FEB 1828", LINZ), ("19 DEC 1831", LINZ, ["2 CAUS Scharlach", "2 AGE 3y"]))
person("I6", "Katharina", "Dvořák", "F", ("@#DGREGORIAN@ 14 APR 1826", BRUENN), ("2 OCT 1899", WIEN),
       ["1 NAME Kateřina /Dvořáková/", "2 TYPE birth", "1 BAPM", "2 DATE 15 APR 1826", "2 PLAC " + BRUENN])
person("I7", "Josef", "Steiner", "M", ("BET 1818 AND 1820", GRAZ), ("AFT 1880",))
person("I8", "Václav", "Dvořák", "M", ("1798", TREBITSCH), ("BEF 1860", BRUENN), ["1 OCCU Müller"])
person("I9", "Barbora", "Novotná", "F", ("EST 1802",), ("1870", BRUENN))
person("I10", "Karl", "Baumgartner", "M", ("23 AUG 1850", WIEN, cite3), ("11 NOV 1921", WIEN),
       ["1 OCCU Buchhalter", "1 EDUC Handelsschule", "1 OBJE @M1@", "1 EVEN", "2 TYPE Auszeichnung", "2 DATE 1908", "2 NOTE Goldenes Verdienstkreuz", "1 _MILI Infanterieregiment Nr. 4", "2 DATE FROM 1870 TO 1873"])
person("I11", "Anna", "Baumgartner", "F", ("9 JAN 1853", WIEN), ("27 JUN 1925", WIEN))
person("I12", "Leopold", "Baumgartner", "M", ("16 MAY 1857", WIEN), ("3 MAR 1915", SALZBURG))
person("I13", "Rosalia", "Nagy", "F", ("7 DEC 1855", PRESSBURG), ("20 APR 1930", WIEN), ["1 NAME Rozália /Nagy/", "2 TYPE birth"])
person("I14", "Emilie", "Hofer", "F", ("1861", SALZBURG), ("1940", SALZBURG))
person("I15", "István", "Nagy", "M", ("CAL 1825", GYOR), ("1888", PRESSBURG))
person("I16", "Erzsébet", "Kovács", "F", ("1830", GYOR), ("1902", PRESSBURG))
person("I17", "Friedrich", "Baumgartner", "M", ("18 OCT 1878", WIEN), ("5 APR 1944", WIEN), ["1 OCCU Ingenieur", "1 GRAD Dipl.-Ing.", "2 DATE 1903", "2 AGNC Technische Hochschule Wien"])
person("I18", "Elisabeth", "Baumgartner", "F", ("2 MAR 1881", WIEN), ("14 AUG 1968", WIEN), ["1 NICK Lisl"])
person("I19", "Ludwig", "Baumgartner", "M", ("29 JUL 1885", WIEN), ("24 OCT 1917", "Isonzo, Slowenien", ["2 CAUS gefallen"]))
person("I20", "Hermine", "Kowalski", "F", ("11 JUN 1882", KRAKAU), ("30 JAN 1960", WIEN))
person("I21", "Walter", "Baumgartner", "M", ("6 FEB 1907", WIEN), ("19 SEP 1985", LINZ), ["1 OCCU Arzt"])
person("I22", "Hilde", "Baumgartner", "F", ("25 NOV 1910", WIEN), ("12 MAR 2001", WIEN))
person("I23", "Gertrude", "Lang", "F", ("3 MAY 1911", LINZ), ("28 DEC 1999", LINZ))
person("I24", "Peter", "Baumgartner", "M", ("14 JUL 1938", LINZ), ("9 OCT 2015", LINZ))
person("I25", "Helga", "Baumgartner", "F", ("1 APR 1942", LINZ))
person("I26", "Ingrid", "Moser", "F", ("22 AUG 1941", SALZBURG))
person("I27", "Thomas", "Baumgartner", "M", ("10 JUN 1966", LINZ))
person("I28", "Susanne", "Baumgartner", "F", ("15 FEB 1969", LINZ))
person("I29", "Claudia", "Berger", "F", ("4 SEP 1968", GRAZ))
person("I30", "Lukas", "Baumgartner", "M", ("21 MAR 1995", LINZ))
person("I31", "Lena", "Baumgartner", "F", ("8 NOV 1998", LINZ))
person("I32", "Magdalena", "Huber", "F", ("1830", WIEN), ("12 JAN 1847", WIEN))
person("I33", "Paul", "Steiner", "M", ("1852", GRAZ), None, ["1 NOTE Von Maria und Josef Steiner an Kindes statt angenommen."])

family("F1", "I1", "I2", ["I3", "I4", "I5"], ("15 MAY 1820", LINZ, cite1))
family("F2", "I3", "I6", ["I10", "I11", "I12"], ("8 OCT 1848", BRUENN, cite2))
family("F3", "I7", "I4", ["I33"], ("1849", GRAZ))
family("F4", "I8", "I9", ["I6"], ("ABT 1824",))
family("F5", "I10", "I13", ["I17", "I18", "I19"], ("3 JUN 1876", WIEN))
family("F6", "I12", "I14", [], ("1884", SALZBURG), ["1 DIV", "2 DATE 1890"])
family("F7", "I15", "I16", ["I13"], None)
family("F8", "I17", "I20", ["I21", "I22"], ("17 SEP 1905", WIEN))
family("F9", "I21", "I23", ["I24", "I25"], ("20 APR 1935", LINZ))
family("F10", "I24", "I26", ["I27", "I28"], ("5 SEP 1964", SALZBURG))
family("F11", "I27", "I29", ["I30", "I31"], ("12 AUG 1993", LINZ))
family("F12", "I3", "I32", [], ("1845", WIEN), ["1 NOTE Erste Ehe; Magdalena starb im Kindbett."])

# Family links of the persons.
for f, fam in families.items():
    for role in ("husb", "wife"):
        if fam[role]:
            people[fam[role]].append(f"1 FAMS @{f}@")
    for c in fam["children"]:
        people[c].append(f"1 FAMC @{f}@")
        if c == "I33":
            people[c].append("2 PEDI adopted")

chan = ["1 CHAN", "2 DATE 1 DEC 2026", "3 TIME 10:15:00", "2 _WT_USER beispiel"]
out = ["0 HEAD", "1 SOUR TreeCraft", "2 NAME TreeCraft", "2 VERS 0.1.0", "1 DATE 1 DEC 2026", "2 TIME 10:15:00", "1 GEDC", "2 VERS 5.5.1", "2 FORM LINEAGE-LINKED", "1 CHAR UTF-8",
       "1 FILE beispiel.ged", "1 SUBM @U1@", "1 NOTE Erfundene Familie Baumgartner als Beispiel für TreeCraft. Keine echten Personen.",
       "0 @U1@ SUBM", "1 NAME TreeCraft Beispiel"]
for x in order:
    out += people[x] + chan
for f, fam in families.items():
    out.append(f"0 @{f}@ FAM")
    if fam["husb"]:
        out.append(f"1 HUSB @{fam['husb']}@")
    if fam["wife"]:
        out.append(f"1 WIFE @{fam['wife']}@")
    for c in fam["children"]:
        out.append(f"1 CHIL @{c}@")
    if fam["marr"]:
        out += ["1 MARR", f"2 DATE {fam['marr'][0]}"]
        if len(fam["marr"]) > 1:
            out.append(f"2 PLAC {fam['marr'][1]}")
        if len(fam["marr"]) > 2:
            out += fam["marr"][2]
    out += fam["extra"] + chan
out += [
    "0 @S1@ SOUR", "1 TITL Tauf-, Trauungs- und Sterbebuch Linz St. Josef 1790–1830", "1 ABBR Matriken Linz St. Josef", "1 AUTH Pfarre Linz St. Josef",
    "1 PUBL Handschrift, eingesehen als Digitalisat", "1 REPO @R1@", "2 CALN 101/04", "1 TEXT Die Bände sind nach Jahrgängen geordnet.", "2 CONT Register am Ende jedes Bandes.",
    "0 @S2@ SOUR", "1 TITL Trauungsbuch Brünn St. Jakob 1840–1855", "1 ABBR Trauungen Brünn St. Jakob", "1 REPO @R2@",
    "0 @S3@ SOUR", "1 TITL Familienbibel Baumgartner", "1 AUTH Franz Baumgartner", "1 NOTE Im Besitz der Familie; Einträge von 1848 bis 1921.", "1 OBJE @M2@",
    "0 @R1@ REPO", "1 NAME Diözesanarchiv Linz", "1 ADDR Harrachstraße 7", "2 CITY Linz", "2 CTRY Österreich", "1 WWW https://example.org/archiv-linz",
    "0 @R2@ REPO", "1 NAME Mährisches Landesarchiv Brünn", "1 ADDR Palachovo náměstí 1", "2 CITY Brno", "2 CTRY Tschechien",
    "0 @N1@ NOTE Die Familie Baumgartner ist in Linz seit dem 18. Jahrhundert als Webermeister nachweisbar.",
    "1 CONT Diese Notiz ist ein eigener Datensatz und kann bei mehreren Personen verwendet werden.", "1 CONT", "1 CONT Umlaute und Sonderzeichen: ä ö ü ß – „Anführung“ – ř š ž ő.",
    "0 @M1@ OBJE", "1 FILE fotos/karl-baumgartner.jpg", "2 FORM jpg", "3 TYPE photo", "2 TITL Karl Baumgartner um 1900",
    "0 @M2@ OBJE", "1 FILE dokumente/familienbibel-seite-1.png", "2 FORM png", "3 TYPE document", "2 TITL Familienbibel, erste Seite",
    "0 @L1@ _LOC", "1 NAME Linz", "2 DATE FROM 1500", "1 _POST 4020", "1 MAP", "2 LATI N48.30639", "2 LONG E14.28611",
    "0 TRLR",
]
open("assets/beispiel.ged", "w", encoding="utf-8", newline="\n").write("\n".join(out) + "\n")

# Coordinates in the CSV format of webtrees (Level;Place0;Place1;Place2;Longitude;Latitude;Zoom;Icon).
places = [
    (["Österreich"], 14.55, 47.52), (["Österreich", "Wien"], 16.37208, 48.20849), (["Österreich", "Oberösterreich"], 14.0, 48.2),
    (["Österreich", "Oberösterreich", "Linz"], 14.28611, 48.30639), (["Österreich", "Oberösterreich", "Steyr"], 14.42127, 48.04274),
    (["Österreich", "Steiermark"], 14.9, 47.25), (["Österreich", "Steiermark", "Graz"], 15.45, 47.06667), (["Österreich", "Salzburg"], 13.04399, 47.79941),
    (["Tschechien"], 15.5, 49.75), (["Tschechien", "Mähren"], 17.0, 49.4), (["Tschechien", "Mähren", "Brünn"], 16.60796, 49.19522),
    (["Tschechien", "Mähren", "Třebíč"], 15.88166, 49.21492), (["Slowakei"], 19.5, 48.7), (["Slowakei", "Pressburg"], 17.10674, 48.14816),
    (["Polen"], 19.4, 52.1), (["Polen", "Kleinpolen"], 20.3, 49.9), (["Polen", "Kleinpolen", "Krakau"], 19.93658, 50.06143),
    (["Ungarn"], 19.5, 47.2), (["Ungarn", "Győr"], 17.63512, 47.68333), (["Slowenien"], 14.8, 46.1), (["Slowenien", "Isonzo"], 13.63, 46.0),
]
rows = ["Level;Place0;Place1;Place2;Longitude;Latitude;Zoom;Icon"]
for path, lon, lat in places:
    rows.append(";".join([str(len(path) - 1)] + path + [""] * (3 - len(path)) + [f"E{lon}", f"N{lat}", "", ""]))
open("assets/beispiel-orte.csv", "w", encoding="utf-8", newline="\n").write("\n".join(rows) + "\n")
print(len(out), "Zeilen,", len(order), "Personen,", len(families), "Familien")
