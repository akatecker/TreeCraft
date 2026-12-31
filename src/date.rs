//! GEDCOM dates: reading, comparing and showing them in the language of the user.
//!
//! A date value is never changed by TreeCraft; this module only interprets it. Text that is
//! not a GEDCOM date is shown as it is.

use crate::i18n::{self, Lang, mark, t, tf, tr, tr_in};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Calendar {
    #[default]
    Gregorian,
    Julian,
    Hebrew,
    French,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DatePart {
    pub calendar: Calendar,
    /// 0 = not given.
    pub day: u32,
    /// 1-based month of the calendar, 0 = not given.
    pub month: u32,
    /// Negative for years B.C.
    pub year: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind {
    #[default]
    Exact,
    About,
    Calculated,
    Estimated,
    Before,
    After,
    Between,
    From,
    To,
    FromTo,
    Interpreted,
    /// Free text only.
    Phrase,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct GedDate {
    pub kind: Kind,
    pub first: Option<DatePart>,
    pub second: Option<DatePart>,
    pub phrase: String,
    /// The value as written in the file.
    pub raw: String,
}

const MONTHS: [&str; 12] = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
const MONTHS_HEBREW: [&str; 13] = ["TSH", "CSH", "KSL", "TVT", "SHV", "ADR", "ADS", "NSN", "IYR", "SVN", "TMZ", "AAV", "ELL"];
const MONTHS_FRENCH: [&str; 13] = ["VEND", "BRUM", "FRIM", "NIVO", "PLUV", "VENT", "GERM", "FLOR", "PRAI", "MESS", "THER", "FRUC", "COMP"];
/// The names of the months, in the cases the Slavic languages need for them.
const MONTH_NAMES: [[&str; 12]; 4] = [
    [mark!("Januar"), mark!("Februar"), mark!("März"), mark!("April"), mark!("Mai"), mark!("Juni"), mark!("Juli"), mark!("August"), mark!("September"), mark!("Oktober"), mark!("November"), mark!("Dezember")],
    [mark!("Januar##Genitiv"), mark!("Februar##Genitiv"), mark!("März##Genitiv"), mark!("April##Genitiv"), mark!("Mai##Genitiv"), mark!("Juni##Genitiv"), mark!("Juli##Genitiv"), mark!("August##Genitiv"), mark!("September##Genitiv"), mark!("Oktober##Genitiv"), mark!("November##Genitiv"), mark!("Dezember##Genitiv")],
    [mark!("Januar##Lokativ"), mark!("Februar##Lokativ"), mark!("März##Lokativ"), mark!("April##Lokativ"), mark!("Mai##Lokativ"), mark!("Juni##Lokativ"), mark!("Juli##Lokativ"), mark!("August##Lokativ"), mark!("September##Lokativ"), mark!("Oktober##Lokativ"), mark!("November##Lokativ"), mark!("Dezember##Lokativ")],
    [mark!("Januar##Instrumental"), mark!("Februar##Instrumental"), mark!("März##Instrumental"), mark!("April##Instrumental"), mark!("Mai##Instrumental"), mark!("Juni##Instrumental"), mark!("Juli##Instrumental"), mark!("August##Instrumental"), mark!("September##Instrumental"), mark!("Oktober##Instrumental"), mark!("November##Instrumental"), mark!("Dezember##Instrumental")],
];
const MONTHS_SHORT: [&str; 12] = [mark!("Jan##kurz"), mark!("Feb##kurz"), mark!("Mär##kurz"), mark!("Apr##kurz"), mark!("Mai##kurz"), mark!("Jun##kurz"), mark!("Jul##kurz"), mark!("Aug##kurz"), mark!("Sep##kurz"), mark!("Okt##kurz"), mark!("Nov##kurz"), mark!("Dez##kurz")];
const MONTHS_HEBREW_NAMES: [&str; 13] = [mark!("Tischri"), mark!("Cheschwan"), mark!("Kislew"), mark!("Tewet"), mark!("Schwat"), mark!("Adar"), mark!("Adar II"), mark!("Nisan"), mark!("Ijjar"), mark!("Siwan"), mark!("Tammus"), mark!("Aw"), mark!("Elul")];
const MONTHS_FRENCH_NAMES: [&str; 13] = [mark!("Vendémiaire"), mark!("Brumaire"), mark!("Frimaire"), mark!("Nivôse"), mark!("Pluviôse"), mark!("Ventôse"), mark!("Germinal"), mark!("Floréal"), mark!("Prairial"), mark!("Messidor"), mark!("Thermidor"), mark!("Fructidor"), mark!("Ergänzungstage")];

/// The grammatical case of a month: "březen", "12. března", "po březnu", "před březnem".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Case {
    Nominative,
    Genitive,
    Locative,
    Instrumental,
}

fn in_case(month: u32, case: Case) -> &'static str {
    tr(MONTH_NAMES[case as usize][(month.clamp(1, 12) - 1) as usize])
}

/// "März"
pub fn month_name(month: u32) -> &'static str {
    in_case(month, Case::Nominative)
}

/// "Mär"
pub fn month_short(month: u32) -> &'static str {
    tr(MONTHS_SHORT[(month.clamp(1, 12) - 1) as usize])
}

/// The number of the day; the first of a month is "1er" in French.
fn day_name(day: u32) -> String {
    if day == 1 && i18n::lang() == Lang::Fr { "1er".into() } else { day.to_string() }
}

/// "12. März", without a year.
pub fn day_and_month(day: u32, month: u32) -> String {
    let (day, month) = (day_name(day), in_case(month, Case::Genitive));
    tf!("{day}. {month}")
}

/// "12. März 1850" for a day of the Gregorian calendar.
pub fn day_text(year: i32, month: u32, day: u32) -> String {
    DatePart { calendar: Calendar::Gregorian, day, month, year }.display()
}

/// "12.3.1850" with the year as it is written.
pub fn day_short(day: u32, month: u32, year: &str) -> String {
    tf!("{day}.{month}.{year}##Eingabe")
}

/// "1850", "44 v. Chr."
pub fn year_name(year: i32) -> String {
    let n = year.unsigned_abs();
    if year < 0 { tf!("{n} v. Chr.") } else { year.to_string() }
}

/// Julian day number of a Gregorian calendar date.
pub fn gregorian_to_jd(year: i32, month: u32, day: u32) -> i32 {
    // Astronomical year numbering: 1 B.C. is year 0.
    let y = if year < 0 { year + 1 } else { year };
    let a = (14 - month as i32) / 12;
    let yy = y + 4800 - a;
    let m = month as i32 + 12 * a - 3;
    day as i32 + (153 * m + 2).div_euclid(5) + 365 * yy + yy.div_euclid(4) - yy.div_euclid(100) + yy.div_euclid(400) - 32045
}

/// Julian day number of a Julian calendar date.
pub fn julian_to_jd(year: i32, month: u32, day: u32) -> i32 {
    let y = if year < 0 { year + 1 } else { year };
    let a = (14 - month as i32) / 12;
    let yy = y + 4800 - a;
    let m = month as i32 + 12 * a - 3;
    day as i32 + (153 * m + 2).div_euclid(5) + 365 * yy + yy.div_euclid(4) - 32083
}

/// Gregorian date (year, month, day) of a Julian day number.
pub fn jd_to_gregorian(jd: i32) -> (i32, u32, u32) {
    let a = jd + 32044;
    let b = (4 * a + 3).div_euclid(146097);
    let c = a - (146097 * b).div_euclid(4);
    let d = (4 * c + 3).div_euclid(1461);
    let e = c - (1461 * d).div_euclid(4);
    let m = (5 * e + 2).div_euclid(153);
    let day = e - (153 * m + 2).div_euclid(5) + 1;
    let month = m + 3 - 12 * m.div_euclid(10);
    let year = 100 * b + d - 4800 + m.div_euclid(10);
    (if year <= 0 { year - 1 } else { year }, month as u32, day as u32)
}

fn days_in_month(calendar: Calendar, year: i32, month: u32) -> u32 {
    match calendar {
        Calendar::Gregorian | Calendar::Julian => match month {
            4 | 6 | 9 | 11 => 30,
            2 => {
                let y = if year < 0 { year + 1 } else { year };
                let leap = if calendar == Calendar::Julian { y.rem_euclid(4) == 0 } else { (y.rem_euclid(4) == 0 && y.rem_euclid(100) != 0) || y.rem_euclid(400) == 0 };
                if leap { 29 } else { 28 }
            }
            _ => 31,
        },
        _ => 30,
    }
}

impl DatePart {
    /// First and last Julian day this (possibly incomplete) date can mean.
    pub fn jd_range(&self) -> (i32, i32) {
        // Hebrew and French republican dates are only placed by their year.
        let (calendar, year, month, day) = match self.calendar {
            Calendar::Hebrew => (Calendar::Gregorian, self.year - 3760, 0, 0),
            Calendar::French => (Calendar::Gregorian, self.year + 1791, 0, 0),
            c => (c, self.year, self.month, self.day),
        };
        // "31 FEB" counts as the last day of the month.
        let day = if month > 0 { day.min(days_in_month(calendar, year, month)) } else { day };
        let to_jd = |m: u32, d: u32| if calendar == Calendar::Julian { julian_to_jd(year, m, d) } else { gregorian_to_jd(year, m, d) };
        if month == 0 {
            (to_jd(1, 1), to_jd(12, 31))
        } else if day == 0 {
            (to_jd(month, 1), to_jd(month, days_in_month(calendar, year, month)))
        } else {
            let jd = to_jd(month, day);
            (jd, jd)
        }
    }

    /// The text for the user, e.g. "12. März 1850".
    pub fn display(&self) -> String {
        self.in_case(Case::Nominative)
    }

    /// The same after a word like "vor", which changes the month in some languages.
    fn in_case(&self, case: Case) -> String {
        let (day, year) = (self.day, year_name(self.year));
        let case = if day > 0 && case == Case::Nominative { Case::Genitive } else { case };
        let month = match self.calendar {
            Calendar::Hebrew => MONTHS_HEBREW_NAMES.get((self.month as usize).wrapping_sub(1)).map_or("?", |m| tr(m)),
            Calendar::French => MONTHS_FRENCH_NAMES.get((self.month as usize).wrapping_sub(1)).map_or("?", |m| tr(m)),
            _ => in_case(self.month, case),
        };
        let mut out = match (self.day, self.month) {
            (0, 0) => year,
            (0, _) => tf!("{month} {year}"),
            _ => {
                let day = day_name(self.day);
                tf!("{day}. {month} {year}")
            }
        };
        out.push_str(match self.calendar {
            Calendar::Julian => t!(" (jul.)"),
            Calendar::Hebrew => t!(" (jüd.)"),
            Calendar::French => t!(" (frz. Rep.)"),
            Calendar::Gregorian => "",
        });
        out
    }

    /// False for a day its month does not have (31 February). Hebrew and French months are
    /// not looked at closely.
    pub fn exists(&self) -> bool {
        self.month == 0 || self.day <= days_in_month(self.calendar, self.year, self.month)
    }

    /// Gregorian day and month if the date is complete in the Gregorian or Julian calendar.
    pub fn day_month(&self) -> Option<(u32, u32)> {
        (self.day > 0 && self.month > 0 && matches!(self.calendar, Calendar::Gregorian | Calendar::Julian)).then_some((self.day, self.month))
    }
}

/// Reads "[@#D…@] [day] [month] year[/yy] [B.C.]" from the front of the tokens.
fn parse_part(tokens: &mut &[&str]) -> Option<DatePart> {
    let mut t = *tokens;
    let mut calendar = Calendar::Gregorian;
    if let Some(first) = t.first() {
        if let Some(esc) = first.strip_prefix("@#D") {
            // "@#DFRENCH R@" is two tokens.
            let mut name = esc.to_string();
            t = &t[1..];
            if !name.ends_with('@') {
                if let Some(next) = t.first() {
                    name.push(' ');
                    name.push_str(next);
                    t = &t[1..];
                }
            }
            calendar = match name.trim_end_matches('@').to_uppercase().as_str() {
                "GREGORIAN" => Calendar::Gregorian,
                "JULIAN" => Calendar::Julian,
                "HEBREW" => Calendar::Hebrew,
                "FRENCH R" | "FRENCH" => Calendar::French,
                _ => return None,
            };
        } else if let Some(named) = match first.to_uppercase().as_str() {
            // GEDCOM 7 names the calendar without the signs around it.
            "GREGORIAN" => Some(Calendar::Gregorian),
            "JULIAN" => Some(Calendar::Julian),
            "HEBREW" => Some(Calendar::Hebrew),
            "FRENCH_R" => Some(Calendar::French),
            _ => None,
        } {
            calendar = named;
            t = &t[1..];
        }
    }
    let month_of = |s: &str| -> Option<u32> {
        let up = s.to_uppercase();
        let list: &[&str] = match calendar {
            Calendar::Hebrew => &MONTHS_HEBREW,
            Calendar::French => &MONTHS_FRENCH,
            _ => &MONTHS,
        };
        list.iter().position(|m| *m == up).map(|i| i as u32 + 1)
    };
    let number = |s: &str| -> Option<u32> { if !s.is_empty() && s.len() <= 4 && s.bytes().all(|b| b.is_ascii_digit()) { s.parse().ok() } else { None } };
    let (mut day, mut month) = (0, 0);
    // day month year | month year | year
    if t.len() >= 3 && number(t[0]).is_some() && month_of(t[1]).is_some() {
        day = number(t[0])?;
        month = month_of(t[1])?;
        t = &t[2..];
    } else if t.len() >= 2 && month_of(t[0]).is_some() {
        month = month_of(t[0])?;
        t = &t[1..];
    }
    let year_token = t.first()?;
    // "1699/00": the first year counts. "31/2/1995" and "13/1850" are no double years.
    let year_text = match year_token.split_once('/') {
        Some((first, second)) if first.len() >= 3 && number(second).is_some() => first,
        Some(_) => return None,
        None => year_token,
    };
    // There is no year 0: 1 B.C. is followed by A.D. 1.
    let mut year = number(year_text).filter(|y| *y > 0)? as i32;
    t = &t[1..];
    if let Some(next) = t.first() {
        let up = next.to_uppercase();
        if up == "B.C." || up == "BC" || up == "BCE" {
            year = -year;
            t = &t[1..];
        }
    }
    if day > 31 || (day > 0 && month == 0) {
        return None;
    }
    *tokens = t;
    Some(DatePart { calendar, day, month, year })
}

impl GedDate {
    pub fn parse(value: &str) -> GedDate {
        let raw = value.to_string();
        let mut text = value.trim();
        let mut phrase = String::new();
        // A phrase in parentheses at the end.
        if text.ends_with(')') {
            if let Some(open) = text.find('(') {
                phrase = text[open + 1..text.len() - 1].trim().to_string();
                text = text[..open].trim();
            }
        }
        let invalid = |raw: String| GedDate { kind: Kind::Phrase, first: None, second: None, phrase: raw.trim().to_string(), raw };
        if text.is_empty() {
            return GedDate { kind: Kind::Phrase, first: None, second: None, phrase, raw };
        }
        let all: Vec<&str> = text.split_whitespace().collect();
        let mut tokens: &[&str] = &all;
        let keyword = tokens[0].to_uppercase();
        let kind = match keyword.trim_end_matches('.') {
            "ABT" | "ABOUT" | "CIRCA" | "CA" | "C" => Kind::About,
            "CAL" => Kind::Calculated,
            "EST" => Kind::Estimated,
            "BEF" | "BEFORE" => Kind::Before,
            "AFT" | "AFTER" => Kind::After,
            "BET" | "BETWEEN" => Kind::Between,
            "FROM" => Kind::From,
            "TO" => Kind::To,
            "INT" => Kind::Interpreted,
            _ => Kind::Exact,
        };
        if kind != Kind::Exact {
            tokens = &tokens[1..];
        }
        let Some(first) = parse_part(&mut tokens) else { return invalid(raw) };
        let mut second = None;
        let mut kind = kind;
        match kind {
            Kind::Between => {
                if tokens.first().map(|t| t.to_uppercase()).as_deref() != Some("AND") {
                    return invalid(raw);
                }
                tokens = &tokens[1..];
                let Some(part) = parse_part(&mut tokens) else { return invalid(raw) };
                second = Some(part);
            }
            Kind::From => {
                if tokens.first().map(|t| t.to_uppercase()).as_deref() == Some("TO") {
                    tokens = &tokens[1..];
                    let Some(part) = parse_part(&mut tokens) else { return invalid(raw) };
                    second = Some(part);
                    kind = Kind::FromTo;
                }
            }
            _ => {}
        }
        if !tokens.is_empty() {
            return invalid(raw);
        }
        GedDate { kind, first: Some(first), second, phrase, raw }
    }

    pub fn is_empty(&self) -> bool {
        self.raw.trim().is_empty()
    }

    /// False for text that is not a GEDCOM date.
    pub fn is_valid(&self) -> bool {
        self.first.is_some() || self.is_empty() || (self.kind == Kind::Phrase && self.raw.trim().starts_with('('))
    }

    /// False for text that is not a date and for a day the calendar does not have.
    pub fn is_real(&self) -> bool {
        self.is_valid() && [self.first, self.second].into_iter().flatten().all(|part| part.exists())
    }

    /// True for a range that ends before it begins.
    pub fn is_reversed(&self) -> bool {
        matches!((self.first, self.second), (Some(a), Some(b)) if b.jd_range().1 < a.jd_range().0)
    }

    /// Earliest and latest Julian day of the date itself (BEF/AFT: the named date).
    pub fn jd_range(&self) -> Option<(i32, i32)> {
        let (a, b) = self.first?.jd_range();
        match self.second {
            Some(second) => {
                let (c, d) = second.jd_range();
                Some(if self.is_reversed() { (c, b) } else { (a, d) })
            }
            None => Some((a, b)),
        }
    }

    /// Value for sorting: the earliest day, dates without a day last.
    pub fn sort_key(&self) -> i32 {
        self.jd_range().map(|r| r.0).unwrap_or(i32::MAX)
    }

    pub fn year(&self) -> Option<i32> {
        let part = self.first?;
        Some(match part.calendar {
            Calendar::Hebrew => part.year - 3760,
            Calendar::French => part.year + 1791,
            _ => part.year,
        })
    }

    /// The text for the user.
    pub fn display(&self) -> String {
        let Some(first) = self.first else { return self.phrase.clone() };
        let case = match self.kind {
            Kind::Exact | Kind::Interpreted | Kind::Phrase | Kind::Calculated | Kind::Estimated => Case::Nominative,
            Kind::About | Kind::From | Kind::To | Kind::FromTo => Case::Genitive,
            Kind::After => Case::Locative,
            Kind::Before | Kind::Between => Case::Instrumental,
        };
        let a = first.in_case(case);
        let b = self.second.map(|p| p.in_case(case)).unwrap_or_default();
        let mut out = match self.kind {
            Kind::Exact | Kind::Interpreted | Kind::Phrase => a,
            Kind::About => tf!("um {a}"),
            Kind::Calculated => tf!("berechnet {a}"),
            Kind::Estimated => tf!("geschätzt {a}"),
            Kind::Before => tf!("vor {a}"),
            Kind::After => tf!("nach {a}"),
            Kind::Between => tf!("zwischen {a} und {b}"),
            Kind::From => tf!("ab {a}"),
            Kind::To => tf!("bis {a}"),
            Kind::FromTo => tf!("von {a} bis {b}"),
        };
        if !self.phrase.is_empty() {
            out.push_str(&format!(" ({})", self.phrase));
        }
        out
    }

    /// Short form for lists and charts: the year with a mark for uncertain dates.
    pub fn short(&self) -> String {
        let Some(year) = self.year() else { return String::new() };
        let y = year_name(year);
        match self.kind {
            Kind::About | Kind::Calculated | Kind::Estimated => format!("~{y}"),
            Kind::Before | Kind::To => format!("<{y}"),
            Kind::After | Kind::From => format!(">{y}"),
            _ => y,
        }
    }
}

/// Whole years between two dates (by their earliest day). `None` if one is missing.
pub fn years_between(from: &GedDate, to: &GedDate) -> Option<i32> {
    let (a, b) = (from.jd_range()?.0, to.jd_range()?.0);
    let (y1, m1, d1) = jd_to_gregorian(a);
    let (y2, m2, d2) = jd_to_gregorian(b);
    // There is no year 0.
    let (y1, y2) = (y1 + (y1 < 0) as i32, y2 + (y2 < 0) as i32);
    let mut years = y2 - y1;
    if (m2, d2) < (m1, d1) {
        years -= 1;
    }
    Some(years)
}

/// Today's date as a Julian day number and as (year, month, day).
pub fn today() -> (i32, (i32, u32, u32)) {
    use chrono::Datelike;
    let now = chrono::Local::now().date_naive();
    let ymd = (now.year(), now.month(), now.day());
    (gregorian_to_jd(ymd.0, ymd.1, ymd.2), ymd)
}

/// GEDCOM form of a calendar day, e.g. "28 DEC 2026".
pub fn gedcom_day(year: i32, month: u32, day: u32) -> String {
    format!("{day} {} {year}", MONTHS[(month.clamp(1, 12) - 1) as usize])
}

/// How dates that are not one exact day are typed: the first way is the one shown, the others
/// (after a "|") are understood as well.
const TYPED: [(&str, &str); 9] = [
    ("ABT", mark!("um {a}|ca. {a}|ca {a}|circa {a}##Eingabe")),
    ("BEF", mark!("vor {a}##Eingabe")),
    ("AFT", mark!("nach {a}##Eingabe")),
    ("FROM", mark!("ab {a}|von {a}|seit {a}##Eingabe")),
    ("TO", mark!("bis {a}##Eingabe")),
    ("EST", mark!("geschätzt {a}##Eingabe")),
    ("CAL", mark!("berechnet {a}##Eingabe")),
    ("FROM TO", mark!("von {a} bis {b}|{a} bis {b}|von {a} - {b}|von {a}-{b}##Eingabe")),
    ("BET AND", mark!("zwischen {a} und {b}|{a} und {b}|zwischen {a} - {b}|zwischen {a}-{b}##Eingabe")),
];
/// Understood in every language.
const TYPED_RANGES: [&str; 5] = ["{a} - {b}", "{a}-{b}", "{a} – {b}", "{a}–{b}", "{a} — {b}"];

/// The date in "vor {a}": what is typed without the words around it.
fn between_words<'a>(text: &'a str, pattern: &str) -> Option<&'a str> {
    let (before, after) = pattern.split_once("{a}")?;
    Some(text.strip_prefix(before.to_lowercase().as_str())?.strip_suffix(after.to_lowercase().as_str())?.trim())
}

fn typed_single(text: &str, pattern: &str) -> Option<String> {
    simple_date(between_words(text, pattern)?)
}

fn typed_range(text: &str, pattern: &str) -> Option<(String, String)> {
    let (before, rest) = pattern.split_once("{a}")?;
    let (mid, after) = rest.split_once("{b}")?;
    let inner = text.strip_prefix(before.to_lowercase().as_str())?.strip_suffix(after.to_lowercase().as_str())?;
    let mid = mid.to_lowercase();
    inner.match_indices(&mid).find_map(|(at, _)| Some((simple_date(inner[..at].trim())?, simple_date(inner[at + mid.len()..].trim())?)))
}

/// The languages a date can be typed in. That of the user first: "do 1900" and the like can
/// mean something else elsewhere.
fn typing_languages() -> [Lang; 3] {
    [i18n::lang(), Lang::De, Lang::En]
}

/// Turns what a user types into a GEDCOM date where that is safe: "12.3.1850", "3.1850",
/// "12. März 1850", "um 1850", "vor 1900", "1850-1860". Anything else is returned unchanged.
/// The words are those of the language of the program; German and English ones always work.
pub fn normalise_input(input: &str) -> String {
    let text = input.trim();
    // Written as GEDCOM does it. ("before May 1850" is read too, but is not what the standard
    // wants to see in a file.)
    let numbers = text.contains('/') && !text.chars().any(char::is_alphabetic);
    if text.is_empty() || (GedDate::parse(text).first.is_some() && !numbers && !text.chars().any(char::is_lowercase)) {
        return text.to_string();
    }
    if let Some(date) = iso_date(text) {
        return date;
    }
    let mut lower = text.to_lowercase();
    if i18n::lang() == Lang::Fr {
        // "d’avril 1850"
        lower = lower.replace(['\'', '’'], "’").replace("d’", "de ");
    }
    for lang in typing_languages() {
        for (keyword, key) in TYPED {
            for way in tr_in(lang, key).split('|') {
                match keyword.split_once(' ') {
                    None => {
                        if let Some(date) = typed_single(&lower, way) {
                            return format!("{keyword} {date}");
                        }
                    }
                    Some((from, to)) => {
                        if let Some((a, b)) = typed_range(&lower, way) {
                            return format!("{from} {a} {to} {b}");
                        }
                    }
                }
            }
        }
    }
    for way in TYPED_RANGES {
        if let Some((a, b)) = typed_range(&lower, way) {
            return format!("BET {a} AND {b}");
        }
    }
    simple_date(text).unwrap_or_else(|| text.to_string())
}

/// The way a date is typed: "vor 1850" for "BEF" and "1850".
pub fn typed(keyword: &str, a: &str, b: &str) -> String {
    let Some((_, key)) = TYPED.iter().find(|t| t.0 == keyword) else { return a.to_string() };
    let way = tr(key).split('|').next().unwrap_or("{a}");
    way.replace("{a}", a).replace("{b}", b)
}

/// "1850-03-12" and "1850-03", as computers write dates; "1850-60" means 1850 to 1860.
fn iso_date(text: &str) -> Option<String> {
    let parts: Vec<&str> = text.split('-').collect();
    if !parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit())) || parts.first()?.len() != 4 || parts[1..].iter().any(|p| p.len() != 2) {
        return None;
    }
    match parts.as_slice() {
        [y, m, d] => simple_date(&format!("{d}.{m}.{y}")),
        [y, m] if (1..=12).contains(&m.parse::<u32>().ok()?) => simple_date(&format!("{m}.{y}")),
        [y, end] if *end > &y[2..] => Some(format!("BET {y} AND {}{end}", &y[..2])),
        _ => None,
    }
}

/// A GEDCOM date the way a person types it ("12.3.1850", "um 1850", "1850 - 1860"), as long
/// as typing exactly that gives the same GEDCOM date again; otherwise the GEDCOM text itself.
pub fn for_input(value: &str) -> String {
    let value = value.trim();
    match typed_form(value) {
        Some(text) if normalise_input(&text) == value => text,
        _ => value.to_string(),
    }
}

fn typed_form(value: &str) -> Option<String> {
    let simple = |text: &str| -> Option<String> {
        let parts: Vec<&str> = text.split_whitespace().collect();
        let month = |m: &str| MONTHS.iter().position(|x| *x == m).map(|i| i + 1);
        let number = |n: &str| (!n.is_empty() && n.len() <= 4 && n.chars().all(|c| c.is_ascii_digit())).then(|| n.to_string());
        match parts.as_slice() {
            [y] => number(y),
            [m, y] => {
                let (month, year) = (month(m)?, number(y)?);
                Some(tf!("{month}.{year}##Eingabe"))
            }
            [d, m, y] => Some(day_short(number(d)?.parse().ok()?, month(m)? as u32, &number(y)?)),
            _ => None,
        }
    };
    if let Some(rest) = value.strip_prefix("BET ") {
        let (a, b) = rest.split_once(" AND ")?;
        return Some(format!("{} - {}", simple(a)?, simple(b)?));
    }
    if let Some(rest) = value.strip_prefix("FROM ") {
        if let Some((a, b)) = rest.split_once(" TO ") {
            return Some(typed("FROM TO", &simple(a)?, &simple(b)?));
        }
    }
    if let Some((keyword, rest)) = value.split_once(' ') {
        if TYPED.iter().any(|t| t.0 == keyword) {
            return Some(typed(keyword, &simple(rest)?, ""));
        }
    }
    simple(value)
}

/// The number of a month by its name in the language of the user (in any case, or its first
/// letters if they fit no other month), in German or as in GEDCOM.
fn month_by_name(name: &str) -> Option<u32> {
    let long = name.chars().count() >= 3;
    let month = typing_languages().into_iter().find_map(|lang| {
        let local = |case: usize, i: usize| tr_in(lang, MONTH_NAMES[case][i]).to_lowercase();
        let exact = (0..12).find(|i| (0..4).any(|case| local(case, *i) == name) || tr_in(lang, MONTHS_SHORT[*i]).to_lowercase() == name);
        exact.or_else(|| {
            // The beginning of a name, if it fits only one.
            let mut fits = (0..12).filter(|i| long && (0..4).any(|case| local(case, *i).starts_with(name)));
            fits.next().filter(|_| fits.next().is_none())
        })
    });
    month.or_else(|| MONTHS.iter().position(|m| m.to_lowercase() == name)).map(|i| i as u32 + 1)
}

/// "12.3.1850", "3.1850", "12. März 1850", "März 1850", "1850" as GEDCOM; also with the year
/// first ("1850.3.12") and with small words in between ("12 de marzo de 1850").
fn simple_date(text: &str) -> Option<String> {
    const SMALL_WORDS: [&str; 16] = ["de", "del", "di", "of", "the", "in", "roku", "r", "rok", "god", "godine", "leta", "року", "р", "рік", "године"];
    let lower = text.to_lowercase();
    let cleaned = lower.replace(['.', '/', ',', '\u{a0}'], " ");
    let mut parts: Vec<&str> = cleaned.split_whitespace().collect();
    if parts.len() > 1 {
        parts.retain(|p| !SMALL_WORDS.contains(p));
    }
    // "1er mars", "12th March"
    if parts.len() == 3 {
        for part in &mut parts {
            if let Some(n) = ["er", "st", "nd", "rd", "th", "º", "°"].iter().find_map(|end| part.strip_suffix(end)).filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
                *part = n;
            }
        }
    }
    let num = |s: &str| s.parse::<u32>().ok();
    let month = |s: &str| match num(s) {
        Some(n) => (1..=12).contains(&n).then_some(n),
        None => month_by_name(s),
    };
    let is_year = |s: &str| s.len() == 4 && num(s).is_some();
    // The year first, or an English "March 12 1850".
    match parts.as_slice() {
        [y, m, d] if is_year(y) && !is_year(d) => parts = vec![d, m, y],
        [y, m] if is_year(y) && !is_year(m) => parts = vec![m, y],
        [m, d, y] if num(m).is_none() && num(d).is_some() => parts = vec![d, m, y],
        _ => {}
    }
    let year = |s: &str| num(s).filter(|_| s.len() <= 4);
    match parts.as_slice() {
        [y] => Some(year(y)?.to_string()),
        [m, y] => Some(format!("{} {}", MONTHS[month(m)? as usize - 1], year(y)?)),
        [d, m, y] => {
            // A day that does not exist stays as typed and is shown as not understood.
            let (day, month, year) = (num(d)?, month(m)?, year(y)?);
            (1..=days_in_month(Calendar::Gregorian, year as i32, month)).contains(&day).then(|| format!("{day} {} {year}", MONTHS[month as usize - 1]))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn dates_are_shown_the_way_they_are_typed() {
        for (gedcom, typed) in [
            ("12 MAR 1850", "12.3.1850"),
            ("MAR 1850", "3.1850"),
            ("1850", "1850"),
            ("ABT 1850", "um 1850"),
            ("BEF 3 NOV 1900", "vor 3.11.1900"),
            ("AFT 1900", "nach 1900"),
            ("BET 1850 AND 1860", "1850 - 1860"),
            ("FROM 1820 TO 1855", "von 1820 bis 1855"),
            ("FROM 1820", "ab 1820"),
            ("TO 1855", "bis 1855"),
            ("EST 1700", "geschätzt 1700"),
            ("", ""),
        ] {
            assert_eq!(for_input(gedcom), typed);
            assert_eq!(normalise_input(typed), gedcom, "typing {typed}");
        }
        // What cannot be typed back the same way stays as it is.
        for gedcom in ["05 MAR 1850", "@#DJULIAN@ 12 MAR 1650", "BETETEN 1940 AND 1945", "INT 1850 (geschätzt)", "12 MAR 1850/51"] {
            assert_eq!(for_input(gedcom), gedcom);
        }
    }
    use super::*;

    #[test]
    fn julian_day_numbers() {
        assert_eq!(gregorian_to_jd(2000, 1, 1), 2451545);
        assert_eq!(gregorian_to_jd(1582, 10, 15), 2299161);
        assert_eq!(julian_to_jd(1582, 10, 4), 2299160);
        for jd in [1721426, 2299161, 2451545, 2461038, 1000000] {
            let (y, m, d) = jd_to_gregorian(jd);
            assert_eq!(gregorian_to_jd(y, m, d), jd);
        }
    }

    #[test]
    fn parses_gedcom_dates() {
        let d = GedDate::parse("12 MAR 1850");
        assert_eq!((d.kind, d.first), (Kind::Exact, Some(DatePart { calendar: Calendar::Gregorian, day: 12, month: 3, year: 1850 })));
        assert_eq!(d.display(), "12. März 1850");
        assert_eq!(GedDate::parse("ABT 1850").display(), "um 1850");
        assert_eq!(GedDate::parse("BET 1850 AND MAY 1860").display(), "zwischen 1850 und Mai 1860");
        assert_eq!(GedDate::parse("FROM 1 JAN 1900 TO 1910").display(), "von 1. Januar 1900 bis 1910");
        assert_eq!(GedDate::parse("FROM 1900").display(), "ab 1900");
        assert_eq!(GedDate::parse("@#DJULIAN@ 4 OCT 1582").display(), "4. Oktober 1582 (jul.)");
        assert_eq!(GedDate::parse("@#DFRENCH R@ 1 VEND 3").year(), Some(1794));
        assert_eq!(GedDate::parse("BET JULIAN 4 OCT 1582 AND FRENCH_R 1 VEND 3").display(), "zwischen 4. Oktober 1582 (jul.) und 1. Vendémiaire 3 (frz. Rep.)");
        assert_eq!(GedDate::parse("INT 1850 (Taufbuch)").display(), "1850 (Taufbuch)");
        assert_eq!(GedDate::parse("(unbekannt)").display(), "unbekannt");
        assert_eq!(GedDate::parse("44 B.C.").year(), Some(-44));
        assert_eq!(GedDate::parse("1699/00").year(), Some(1699));
        assert_eq!(GedDate::parse("bef 1900").short(), "<1900");
    }

    #[test]
    fn a_date_with_strokes_is_no_double_year() {
        // What cannot be a date stays as typed; its first number is not taken for the year.
        for typed in ["31/2/1995", "45/13/1850", "2/31/1995", "13/1850", "um 31/2/1995", "31/2/1995 - 1999", "1995/2/31", "31/2/95"] {
            let date = GedDate::parse(&normalise_input(typed));
            assert!(!date.is_valid() && date.year().is_none(), "{typed}: {date:?}");
            assert_eq!(date.display(), typed);
        }
        assert_eq!(normalise_input("28/2/1995"), "28 FEB 1995");
        for (double, year) in [("1699/00", 1699), ("1699/1700", 1699), ("11 FEB 1731/32", 1731), ("BET 1699/00 AND 1701", 1699), ("988/89", 988)] {
            assert_eq!(GedDate::parse(double).year(), Some(year), "{double}");
        }
    }

    #[test]
    fn a_day_the_calendar_does_not_have_is_not_real() {
        for text in ["31 FEB 1995", "ABT 30 FEB 1900", "BET 1 JAN 1900 AND 31 APR 1901", "31/2/1995", "irgendwann"] {
            assert!(!GedDate::parse(text).is_real(), "{text}");
        }
        for text in ["", "28 FEB 1995", "29 FEB 2000", "1995", "(Ostern 1850)", "@#DJULIAN@ 29 FEB 1900"] {
            assert!(GedDate::parse(text).is_real(), "{text}");
        }
    }

    #[test]
    fn text_that_is_no_date_is_kept() {
        for text in ["irgendwann", "32 JAN 1900", "12 MAR", "1850 1851", "BET 1850", "ABT"] {
            let d = GedDate::parse(text);
            assert!(d.first.is_none(), "{text}");
            assert!(!d.is_valid(), "{text}");
            assert_eq!(d.display(), text);
        }
        assert!(GedDate::parse("").is_valid());
    }

    #[test]
    fn ranges_and_ages() {
        assert_eq!(GedDate::parse("1900").jd_range(), Some((gregorian_to_jd(1900, 1, 1), gregorian_to_jd(1900, 12, 31))));
        assert_eq!(GedDate::parse("FEB 1900").jd_range().unwrap().1, gregorian_to_jd(1900, 2, 28));
        assert_eq!(GedDate::parse("FEB 2000").jd_range().unwrap().1, gregorian_to_jd(2000, 2, 29));
        let birth = GedDate::parse("15 JUN 1900");
        assert_eq!(years_between(&birth, &GedDate::parse("14 JUN 1950")), Some(49));
        assert_eq!(years_between(&birth, &GedDate::parse("15 JUN 1950")), Some(50));
        assert!(GedDate::parse("1 JAN 1850").sort_key() < GedDate::parse("1850").sort_key() + 1);
    }

    #[test]
    fn impossible_days_and_reversed_ranges() {
        let last_of_february = gregorian_to_jd(1900, 2, 28);
        let d = GedDate::parse("31 FEB 1900");
        assert!(d.is_valid() && !d.first.unwrap().exists(), "the year still counts");
        assert_eq!(d.jd_range(), Some((last_of_february, last_of_february)));
        assert!(!GedDate::parse("29 FEB 1900").first.unwrap().exists());
        assert!(GedDate::parse("@#DJULIAN@ 29 FEB 1900").first.unwrap().exists());
        assert!(!GedDate::parse("0").is_valid() && !GedDate::parse("1 JAN 0").is_valid());
        assert_eq!(normalise_input("31.2.1900"), "31.2.1900", "not taken for a date");
        let reversed = GedDate::parse("BET 1860 AND 1850");
        assert!(reversed.is_reversed());
        assert_eq!(reversed.jd_range(), GedDate::parse("BET 1850 AND 1860").jd_range());
        assert!(!GedDate::parse("BET 1850 AND MAR 1850").is_reversed());
        // From 5 B.C. to A.D. 5 it is nine years.
        assert_eq!(years_between(&GedDate::parse("5 B.C."), &GedDate::parse("5")), Some(9));
    }

    #[test]
    fn typed_dates_become_gedcom() {
        assert_eq!(normalise_input("12.3.1850"), "12 MAR 1850");
        assert_eq!(normalise_input("3.1850"), "MAR 1850");
        assert_eq!(normalise_input("12. März 1850"), "12 MAR 1850");
        assert_eq!(normalise_input("um 1850"), "ABT 1850");
        assert_eq!(normalise_input("vor 1.1.1900"), "BEF 1 JAN 1900");
        assert_eq!(normalise_input("1850-1860"), "BET 1850 AND 1860");
        assert_eq!(normalise_input("von 1850 bis 1860"), "FROM 1850 TO 1860");
        // An open period, as it is natural for an occupation.
        assert_eq!(normalise_input("von 2015"), "FROM 2015");
        assert_eq!(normalise_input("Seit 3.2015"), "FROM MAR 2015");
        assert_eq!(normalise_input("ab 2015"), "FROM 2015");
        assert_eq!(normalise_input("von 12.3.1850 - 1860"), "FROM 12 MAR 1850 TO 1860");
        assert_eq!(normalise_input("ABT 1850"), "ABT 1850");
        assert_eq!(normalise_input("Ostern 1850"), "Ostern 1850");
        assert_eq!(gedcom_day(2026, 12, 28), "28 DEC 2026");
    }
}
