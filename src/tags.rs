//! German names of GEDCOM tags and what may stand below what (for the "add line" menus).
//! Tags that are not listed here are shown and kept as they are.

use crate::model::RecordType;

/// German name of a tag; `parent` is the tag of the line above (some tags mean different
/// things in different places).
pub fn label(tag: &str, parent: &str) -> String {
    let name = match (parent, tag) {
        ("SOUR", "TITL") | ("OBJE", "TITL") | ("FILE", "TITL") => "Titel",
        ("INDI", "TITL") => "Titel (Adel, Amt)",
        ("REPO", "NAME") | ("SUBM", "NAME") | ("_LOC", "NAME") => "Name",
        ("SOUR", "EVEN") => "Ereignis",
        ("FORM", "TYPE") | ("FILE", "TYPE") => "Medienart",
        ("NAME", "TYPE") => "Art des Namens",
        ("SOUR", "DATA") => "Daten",
        ("HEAD", "SOUR") => "Programm",
        ("HEAD", "DATE") => "Erstellt am",
        ("HEAD", "FILE") => "Dateiname",
        _ => match tag {
            "INDI" => "Person",
            "FAM" => "Familie",
            "SOUR" => "Quelle",
            "REPO" => "Archiv",
            "NOTE" | "SNOTE" => "Notiz",
            "OBJE" => "Medienobjekt",
            "SUBM" => "Einsender",
            "SUBN" => "Einsendung",
            "HEAD" => "Dateikopf",
            "TRLR" => "Dateiende",
            "NAME" => "Name",
            "SEX" => "Geschlecht",
            "BIRT" => "Geburt",
            "CHR" => "Taufe",
            "BAPM" => "Taufe (Erwachsene)",
            "DEAT" => "Tod",
            "BURI" => "Beerdigung",
            "CREM" => "Einäscherung",
            "ADOP" => "Adoption",
            "CONF" => "Firmung/Konfirmation",
            "FCOM" => "Erstkommunion",
            "ORDN" => "Ordination",
            "NATU" => "Einbürgerung",
            "EMIG" => "Auswanderung",
            "IMMI" => "Einwanderung",
            "CENS" => "Volkszählung",
            "PROB" => "Testamentseröffnung",
            "WILL" => "Testament",
            "GRAD" => "Abschluss",
            "RETI" => "Ruhestand",
            "EVEN" => "Ereignis",
            "FACT" => "Merkmal",
            "CAST" => "Stand",
            "DSCR" => "Beschreibung",
            "EDUC" => "Ausbildung",
            "IDNO" => "Kennnummer",
            "NATI" => "Nationalität",
            "NCHI" => "Anzahl der Kinder",
            "NMR" => "Anzahl der Ehen",
            "OCCU" => "Beruf",
            "PROP" => "Besitz",
            "RELI" => "Religion",
            "RESI" => "Wohnort",
            "SSN" => "Sozialversicherungsnummer",
            "TITL" => "Titel",
            "BARM" => "Bar Mizwa",
            "BASM" => "Bat Mizwa",
            "BLES" => "Segnung",
            "CHRA" => "Erwachsenentaufe",
            "FAMC" => "Familie der Eltern",
            "FAMS" => "Eigene Familie",
            "ASSO" => "Verbundene Person",
            "ALIA" => "Alias",
            "RFN" => "Datensatznummer",
            "AFN" => "Ancestral File Number",
            "REFN" => "Referenznummer",
            "RIN" => "Datensatz-ID",
            "CHAN" => "Letzte Änderung",
            "RESN" => "Beschränkung",
            "HUSB" => "Ehemann",
            "WIFE" => "Ehefrau",
            "CHIL" => "Kind",
            "MARR" => "Heirat",
            "DIV" => "Scheidung",
            "ENGA" => "Verlobung",
            "MARB" => "Aufgebot",
            "MARC" => "Ehevertrag",
            "MARL" => "Heiratserlaubnis",
            "MARS" => "Ehevereinbarung",
            "ANUL" => "Annullierung",
            "DIVF" => "Scheidungsantrag",
            "DATE" => "Datum",
            "TIME" => "Uhrzeit",
            "PLAC" => "Ort",
            "TYPE" => "Art",
            "ADDR" => "Adresse",
            "ADR1" => "Adresszeile 1",
            "ADR2" => "Adresszeile 2",
            "ADR3" => "Adresszeile 3",
            "CITY" => "Stadt",
            "STAE" => "Bundesland",
            "POST" => "Postleitzahl",
            "CTRY" => "Land",
            "PHON" => "Telefon",
            "EMAIL" | "_EMAIL" => "E-Mail",
            "FAX" => "Fax",
            "WWW" => "Webseite",
            "AGE" => "Alter",
            "AGNC" => "Einrichtung",
            "CAUS" => "Ursache",
            "PAGE" => "Fundstelle",
            "QUAY" => "Qualität der Angabe",
            "DATA" => "Daten",
            "TEXT" => "Text",
            "ROLE" => "Rolle",
            "GIVN" => "Vornamen",
            "SURN" => "Nachname",
            "NPFX" => "Namenspräfix",
            "NSFX" => "Namenszusatz",
            "SPFX" => "Nachnamenspräfix",
            "NICK" => "Spitzname",
            "FORM" => "Format",
            "FILE" => "Datei",
            "MEDI" => "Medienart",
            "MAP" => "Koordinaten",
            "LATI" => "Breite",
            "LONG" => "Länge",
            "PEDI" => "Kindschaftsverhältnis",
            "STAT" => "Status",
            "ABBR" => "Kurztitel",
            "AUTH" => "Autor",
            "PUBL" => "Veröffentlichung",
            "CALN" => "Signatur",
            "RELA" => "Beziehung",
            "LANG" => "Sprache",
            "CHAR" => "Zeichensatz",
            "GEDC" => "GEDCOM",
            "VERS" => "Version",
            "CORP" => "Hersteller",
            "DEST" => "Ziel",
            "COPR" => "Copyright",
            "CONT" => "Fortsetzung (neue Zeile)",
            "CONC" => "Fortsetzung",
            "_MARNM" => "Ehename",
            "_AKA" => "Auch bekannt als",
            "_MILI" => "Militärdienst",
            "_UID" => "Eindeutige Kennung",
            "_WT_USER" => "webtrees-Benutzer",
            "_NMR" => "Nicht verheiratet",
            "_PRIM" => "Hauptbild",
            "_TODO" => "Forschungsaufgabe",
            "_LOC" => "Ortsdatensatz",
            "_POST" => "Postleitzahl",
            "_GOV" => "GOV-Kennung",
            "_FSFTID" => "FamilySearch-ID",
            "_HEB" => "Name auf Hebräisch",
            "ROMN" => "Umschrift",
            "FONE" => "Lautschrift",
            _ => return tag.to_string(),
        },
    };
    name.to_string()
}

/// Lines that can be added directly below a record of this type.
pub fn record_lines(rtype: RecordType) -> &'static [&'static str] {
    match rtype {
        RecordType::Individual => &[
            "NAME", "BIRT", "CHR", "BAPM", "DEAT", "BURI", "CREM", "OCCU", "RESI", "EDUC", "RELI", "NATI", "TITL", "GRAD", "CONF", "FCOM", "EMIG", "IMMI", "NATU", "CENS", "ADOP", "RETI", "WILL", "PROB", "ORDN", "DSCR", "PROP", "IDNO", "NCHI",
            "_MILI", "EVEN", "FACT", "NOTE", "SOUR", "OBJE", "ASSO", "REFN", "RESN",
        ],
        RecordType::Family => &["MARR", "DIV", "ENGA", "MARB", "MARC", "MARL", "MARS", "ANUL", "DIVF", "CENS", "RESI", "NCHI", "EVEN", "NOTE", "SOUR", "OBJE", "REFN", "RESN"],
        RecordType::Source => &["TITL", "ABBR", "AUTH", "PUBL", "TEXT", "REPO", "DATA", "NOTE", "OBJE", "REFN"],
        RecordType::Repository => &["NAME", "ADDR", "PHON", "EMAIL", "WWW", "NOTE", "REFN"],
        RecordType::Note => &["SOUR", "REFN"],
        RecordType::Media => &["FILE", "TITL", "NOTE", "SOUR", "REFN"],
        RecordType::Submitter => &["NAME", "ADDR", "PHON", "EMAIL", "WWW", "LANG", "NOTE"],
        _ => &["NOTE"],
    }
}

/// True for events and attributes of a person or family (lines that take date and place).
pub fn is_event(tag: &str) -> bool {
    matches!(
        tag,
        "BIRT"
            | "CHR"
            | "BAPM"
            | "DEAT"
            | "BURI"
            | "CREM"
            | "ADOP"
            | "CONF"
            | "FCOM"
            | "ORDN"
            | "NATU"
            | "EMIG"
            | "IMMI"
            | "CENS"
            | "PROB"
            | "WILL"
            | "GRAD"
            | "RETI"
            | "EVEN"
            | "FACT"
            | "CAST"
            | "DSCR"
            | "EDUC"
            | "IDNO"
            | "NATI"
            | "NCHI"
            | "NMR"
            | "OCCU"
            | "PROP"
            | "RELI"
            | "RESI"
            | "SSN"
            | "TITL"
            | "BARM"
            | "BASM"
            | "BLES"
            | "CHRA"
            | "MARR"
            | "DIV"
            | "ENGA"
            | "MARB"
            | "MARC"
            | "MARL"
            | "MARS"
            | "ANUL"
            | "DIVF"
            | "_MILI"
    )
}

/// Lines that can be added below a line with this tag (`parent` is the tag above it,
/// `pointer` says whether the line refers to another record).
pub fn sub_lines(parent: &str, tag: &str, pointer: bool) -> &'static [&'static str] {
    match tag {
        "NAME" if parent == "INDI" => &["TYPE", "NPFX", "GIVN", "NICK", "SPFX", "SURN", "NSFX", "_MARNM", "_AKA", "NOTE", "SOUR"],
        "SOUR" if pointer => &["PAGE", "QUAY", "DATA", "EVEN", "NOTE", "OBJE"],
        "SOUR" if parent == "HEAD" => &["NAME", "VERS", "CORP"],
        "DATA" => &["DATE", "TEXT", "EVEN", "AGNC", "NOTE"],
        "PLAC" => &["MAP", "NOTE"],
        "MAP" => &["LATI", "LONG"],
        "ADDR" => &["ADR1", "ADR2", "CITY", "STAE", "POST", "CTRY"],
        "FILE" => &["FORM", "TITL"],
        "FORM" => &["TYPE", "MEDI"],
        "REPO" if pointer => &["CALN", "NOTE"],
        "CALN" => &["MEDI"],
        "FAMC" => &["PEDI", "NOTE"],
        "FAMS" => &["NOTE"],
        "ASSO" => &["RELA", "NOTE", "SOUR"],
        "DATE" => &["TIME"],
        "CHAN" => &["DATE", "NOTE"],
        "EVEN" if parent == "SOUR" => &["ROLE"],
        "NOTE" | "OBJE" | "TEXT" | "PAGE" | "QUAY" | "TYPE" | "AGE" | "CAUS" | "AGNC" | "GIVN" | "SURN" | "NICK" | "NPFX" | "NSFX" | "SPFX" | "LATI" | "LONG" | "TIME" | "PEDI" => &[],
        t if is_event(t) => &["TYPE", "DATE", "PLAC", "ADDR", "AGE", "AGNC", "CAUS", "RELI", "NOTE", "SOUR", "OBJE", "RESN"],
        _ => &["NOTE", "SOUR"],
    }
}

/// How the value of a line is edited.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ValueKind {
    /// One line of text.
    Text,
    /// Several lines.
    LongText,
    Date,
    Place,
    /// A reference to a record of this type.
    Pointer(RecordType),
    /// One of a few values: (GEDCOM value, German label).
    Choice(&'static [(&'static str, &'static str)]),
}

pub const SEX_CHOICES: &[(&str, &str)] = &[("M", "männlich"), ("F", "weiblich"), ("X", "divers"), ("U", "unbekannt")];
const QUAY_CHOICES: &[(&str, &str)] = &[("0", "0 – unzuverlässig"), ("1", "1 – fragwürdig"), ("2", "2 – Sekundärquelle"), ("3", "3 – Primärquelle")];
const PEDI_CHOICES: &[(&str, &str)] = &[("birth", "leiblich"), ("adopted", "adoptiert"), ("foster", "Pflegekind"), ("sealing", "gesiegelt")];
const RESN_CHOICES: &[(&str, &str)] = &[("none", "öffentlich"), ("privacy", "privat"), ("confidential", "vertraulich"), ("locked", "gesperrt")];
const NAME_TYPE_CHOICES: &[(&str, &str)] = &[("birth", "Geburtsname"), ("married", "Ehename"), ("aka", "auch bekannt als"), ("maiden", "Mädchenname"), ("immigrant", "Name nach Einwanderung"), ("religious", "Ordensname"), ("adopted", "Adoptivname")];

/// `value` is the current value (a NOTE or SOUR line can be text or a reference).
pub fn value_kind(record: &str, parent: &str, tag: &str, value: &str) -> ValueKind {
    let is_pointer = crate::gedcom::pointer_of(value).is_some();
    match tag {
        "DATE" if record != "HEAD" => ValueKind::Date,
        "PLAC" => ValueKind::Place,
        "NOTE" if is_pointer => ValueKind::Pointer(RecordType::Note),
        "NOTE" | "TEXT" | "ADDR" | "PUBL" | "CONT" | "CONC" => ValueKind::LongText,
        "TITL" | "AUTH" if record == "SOUR" => ValueKind::LongText,
        "SOUR" if record != "HEAD" && (is_pointer || value.is_empty()) => ValueKind::Pointer(RecordType::Source),
        "OBJE" if is_pointer || value.is_empty() => ValueKind::Pointer(RecordType::Media),
        "REPO" => ValueKind::Pointer(RecordType::Repository),
        "FAMC" | "FAMS" => ValueKind::Pointer(RecordType::Family),
        "HUSB" | "WIFE" if record == "FAM" && parent == "FAM" => ValueKind::Pointer(RecordType::Individual),
        "CHIL" | "ASSO" | "ALIA" => ValueKind::Pointer(RecordType::Individual),
        "SUBM" if record != "SUBM" => ValueKind::Pointer(RecordType::Submitter),
        "SEX" => ValueKind::Choice(SEX_CHOICES),
        "QUAY" => ValueKind::Choice(QUAY_CHOICES),
        "PEDI" => ValueKind::Choice(PEDI_CHOICES),
        "RESN" => ValueKind::Choice(RESN_CHOICES),
        "TYPE" if parent == "NAME" => ValueKind::Choice(NAME_TYPE_CHOICES),
        _ => ValueKind::Text,
    }
}

/// German label of a choice value ("M" → "männlich"); the value itself if it is not listed.
pub fn choice_label(choices: &[(&str, &str)], value: &str) -> String {
    choices.iter().find(|(v, _)| v.eq_ignore_ascii_case(value.trim())).map(|(_, l)| l.to_string()).unwrap_or_else(|| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_and_kinds() {
        assert_eq!(label("BIRT", "INDI"), "Geburt");
        assert_eq!(label("_XYZ", "INDI"), "_XYZ");
        assert_eq!(label("NAME", "REPO"), "Name");
        assert_eq!(value_kind("INDI", "BIRT", "DATE", ""), ValueKind::Date);
        assert_eq!(value_kind("INDI", "INDI", "NOTE", "@N1@"), ValueKind::Pointer(RecordType::Note));
        assert_eq!(value_kind("INDI", "INDI", "NOTE", "Text"), ValueKind::LongText);
        assert_eq!(value_kind("HEAD", "HEAD", "SOUR", "webtrees"), ValueKind::Text);
        assert_eq!(choice_label(SEX_CHOICES, "f"), "weiblich");
        assert!(sub_lines("INDI", "BIRT", false).contains(&"PLAC"));
        assert!(sub_lines("BIRT", "SOUR", true).contains(&"PAGE"));
    }
}
