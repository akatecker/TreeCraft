//! German names of GEDCOM tags and what may stand below what (for the "add line" menus).
//! Tags that are not listed here are shown and kept as they are.

use crate::i18n::{mark, t, tr};
use crate::model::RecordType;

/// German name of a tag; `parent` is the tag of the line above (some tags mean different
/// things in different places).
pub fn label(tag: &str, parent: &str) -> String {
    let name = match (parent, tag) {
        ("SOUR", "TITL") | ("OBJE", "TITL") | ("FILE", "TITL") => t!("Titel"),
        ("INDI", "TITL") => t!("Titel (Adel, Amt)"),
        ("REPO", "NAME") | ("SUBM", "NAME") | ("_LOC", "NAME") => t!("Name"),
        ("SOUR", "EVEN") => t!("Ereignis"),
        ("FORM", "TYPE") | ("FILE", "TYPE") => t!("Medienart"),
        ("NAME", "TYPE") => t!("Art des Namens"),
        ("SOUR", "DATA") => t!("Daten"),
        ("HEAD", "SOUR") => t!("Programm"),
        ("HEAD", "DATE") => t!("Erstellt am"),
        ("HEAD", "FILE") => t!("Dateiname"),
        _ => match tag {
            "INDI" => t!("Person"),
            "FAM" => t!("Familie"),
            "SOUR" => t!("Quelle"),
            "REPO" => t!("Archiv"),
            "NOTE" | "SNOTE" => t!("Notiz"),
            "OBJE" => t!("Medienobjekt"),
            "SUBM" => t!("Einsender"),
            "SUBN" => t!("Einsendung"),
            "HEAD" => t!("Dateikopf"),
            "TRLR" => t!("Dateiende"),
            "NAME" => t!("Name"),
            "SEX" => t!("Geschlecht"),
            "BIRT" => t!("Geburt"),
            "CHR" => t!("Taufe"),
            "BAPM" => t!("Taufe (Erwachsene)"),
            "DEAT" => t!("Tod"),
            "BURI" => t!("Beerdigung"),
            "CREM" => t!("Einäscherung"),
            "ADOP" => t!("Adoption"),
            "CONF" => t!("Firmung/Konfirmation"),
            "FCOM" => t!("Erstkommunion"),
            "ORDN" => t!("Ordination"),
            "NATU" => t!("Einbürgerung"),
            "EMIG" => t!("Auswanderung"),
            "IMMI" => t!("Einwanderung"),
            "CENS" => t!("Volkszählung"),
            "PROB" => t!("Testamentseröffnung"),
            "WILL" => t!("Testament"),
            "GRAD" => t!("Abschluss"),
            "RETI" => t!("Ruhestand"),
            "EVEN" => t!("Ereignis"),
            "FACT" => t!("Merkmal"),
            "CAST" => t!("Stand"),
            "DSCR" => t!("Beschreibung"),
            "EDUC" => t!("Ausbildung"),
            "IDNO" => t!("Kennnummer"),
            "NATI" => t!("Nationalität"),
            "NCHI" => t!("Anzahl der Kinder"),
            "NMR" => t!("Anzahl der Ehen"),
            "OCCU" => t!("Beruf"),
            "PROP" => t!("Besitz"),
            "RELI" => t!("Religion"),
            "RESI" => t!("Wohnort"),
            "SSN" => t!("Sozialversicherungsnummer"),
            "TITL" => t!("Titel"),
            "BARM" => t!("Bar Mizwa"),
            "BASM" => t!("Bat Mizwa"),
            "BLES" => t!("Segnung"),
            "CHRA" => t!("Erwachsenentaufe"),
            "FAMC" => t!("Familie der Eltern"),
            "FAMS" => t!("Eigene Familie"),
            "ASSO" => t!("Verbundene Person"),
            "ALIA" => t!("Alias"),
            "RFN" => t!("Datensatznummer"),
            "AFN" => t!("Ancestral File Number"),
            "REFN" => t!("Referenznummer"),
            "RIN" => t!("Datensatz-ID"),
            "CHAN" => t!("Letzte Änderung"),
            "RESN" => t!("Beschränkung"),
            "HUSB" => t!("Ehemann"),
            "WIFE" => t!("Ehefrau"),
            "CHIL" => t!("Kind"),
            "MARR" => t!("Heirat"),
            "DIV" => t!("Scheidung"),
            "ENGA" => t!("Verlobung"),
            "MARB" => t!("Aufgebot"),
            "MARC" => t!("Ehevertrag"),
            "MARL" => t!("Heiratserlaubnis"),
            "MARS" => t!("Ehevereinbarung"),
            "ANUL" => t!("Annullierung"),
            "DIVF" => t!("Scheidungsantrag"),
            "DATE" => t!("Datum"),
            "TIME" => t!("Uhrzeit"),
            "PLAC" => t!("Ort"),
            "TYPE" => t!("Art"),
            "ADDR" => t!("Adresse"),
            "ADR1" => t!("Adresszeile 1"),
            "ADR2" => t!("Adresszeile 2"),
            "ADR3" => t!("Adresszeile 3"),
            "CITY" => t!("Stadt"),
            "STAE" => t!("Bundesland"),
            "POST" => t!("Postleitzahl"),
            "CTRY" => t!("Land"),
            "PHON" => t!("Telefon"),
            "EMAIL" | "_EMAIL" => t!("E-Mail"),
            "FAX" => t!("Fax"),
            "WWW" => t!("Webseite"),
            "AGE" => t!("Alter"),
            "AGNC" => t!("Einrichtung"),
            "CAUS" => t!("Ursache"),
            "PAGE" => t!("Fundstelle"),
            "QUAY" => t!("Qualität der Angabe"),
            "DATA" => t!("Daten"),
            "TEXT" => t!("Text"),
            "ROLE" => t!("Rolle"),
            "GIVN" => t!("Vornamen"),
            "SURN" => t!("Nachname"),
            "NPFX" => t!("Namenspräfix"),
            "NSFX" => t!("Namenszusatz"),
            "SPFX" => t!("Nachnamenspräfix"),
            "NICK" => t!("Spitzname"),
            "FORM" => t!("Format"),
            "FILE" => t!("Datei"),
            "MEDI" => t!("Medienart"),
            "MAP" => t!("Koordinaten"),
            "LATI" => t!("Breite"),
            "LONG" => t!("Länge"),
            "PEDI" => t!("Kindschaftsverhältnis"),
            "STAT" => t!("Status"),
            "ABBR" => t!("Kurztitel"),
            "AUTH" => t!("Autor"),
            "PUBL" => t!("Veröffentlichung"),
            "CALN" => t!("Signatur"),
            "RELA" => t!("Beziehung"),
            "LANG" => t!("Sprache"),
            "CHAR" => t!("Zeichensatz"),
            "GEDC" => "GEDCOM",
            "VERS" => t!("Version"),
            "CORP" => t!("Hersteller"),
            "DEST" => t!("Ziel"),
            "COPR" => t!("Copyright"),
            "CONT" => t!("Fortsetzung (neue Zeile)"),
            "CONC" => t!("Fortsetzung"),
            "_MARNM" => t!("Ehename"),
            "_AKA" => t!("Auch bekannt als"),
            "_MILI" => t!("Militärdienst"),
            "_UID" => t!("Eindeutige Kennung"),
            "_WT_USER" => t!("webtrees-Benutzer"),
            "_NMR" => t!("Nicht verheiratet"),
            "_PRIM" => t!("Hauptbild"),
            "_TODO" => t!("Forschungsaufgabe"),
            "_LOC" => t!("Ortsdatensatz"),
            "_POST" => t!("Postleitzahl"),
            "_GOV" => t!("GOV-Kennung"),
            "_FSFTID" => t!("FamilySearch-ID"),
            "_HEB" => t!("Name auf Hebräisch"),
            "ROMN" => t!("Umschrift"),
            "FONE" => t!("Lautschrift"),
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

pub const SEX_CHOICES: &[(&str, &str)] = &[("M", mark!("männlich")), ("F", mark!("weiblich")), ("X", mark!("divers")), ("U", mark!("unbekannt"))];
const QUAY_CHOICES: &[(&str, &str)] = &[("0", mark!("0 – unzuverlässig")), ("1", mark!("1 – fragwürdig")), ("2", mark!("2 – Sekundärquelle")), ("3", mark!("3 – Primärquelle"))];
const PEDI_CHOICES: &[(&str, &str)] = &[("birth", mark!("leiblich")), ("adopted", mark!("adoptiert")), ("foster", mark!("Pflegekind")), ("sealing", mark!("gesiegelt"))];
const RESN_CHOICES: &[(&str, &str)] = &[("none", mark!("öffentlich")), ("privacy", mark!("privat")), ("confidential", mark!("vertraulich")), ("locked", mark!("gesperrt"))];
const NAME_TYPE_CHOICES: &[(&str, &str)] = &[("birth", mark!("Geburtsname")), ("married", mark!("Ehename")), ("aka", mark!("auch bekannt als")), ("maiden", mark!("Mädchenname")), ("immigrant", mark!("Name nach Einwanderung")), ("religious", mark!("Ordensname")), ("adopted", mark!("Adoptivname"))];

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
pub fn choice_label(choices: &[(&str, &'static str)], value: &str) -> String {
    choices.iter().find(|(v, _)| v.eq_ignore_ascii_case(value.trim())).map(|(_, l)| tr(l).to_string()).unwrap_or_else(|| value.to_string())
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
