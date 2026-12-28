//! Character encodings of GEDCOM files.
//!
//! TreeCraft works with Unicode text internally. A file is decoded once on import and encoded
//! again on export. For UTF-8, UTF-16 and the single-byte encodings this is exact in both
//! directions, so an unchanged file comes out byte for byte as it went in. ANSEL is only read
//! (its combining characters have no unique reverse); such trees are exported as UTF-8.

use unicode_normalization::UnicodeNormalization;

use crate::encoding_tables as tables;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Encoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    Cp1252,
    Latin1,
    Latin2,
    Cp1250,
    Cp1251,
    Cp437,
    Cp850,
    MacRoman,
    Ansel,
}

impl Encoding {
    pub const ALL: [Encoding; 12] = [
        Encoding::Utf8,
        Encoding::Utf16Le,
        Encoding::Utf16Be,
        Encoding::Cp1252,
        Encoding::Latin1,
        Encoding::Latin2,
        Encoding::Cp1250,
        Encoding::Cp1251,
        Encoding::Cp437,
        Encoding::Cp850,
        Encoding::MacRoman,
        Encoding::Ansel,
    ];

    /// Name as stored in the database and shown to the user.
    pub fn name(self) -> &'static str {
        match self {
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf16Le => "UTF-16LE",
            Encoding::Utf16Be => "UTF-16BE",
            Encoding::Cp1252 => "Windows-1252",
            Encoding::Latin1 => "ISO-8859-1",
            Encoding::Latin2 => "ISO-8859-2",
            Encoding::Cp1250 => "Windows-1250",
            Encoding::Cp1251 => "Windows-1251",
            Encoding::Cp437 => "CP437",
            Encoding::Cp850 => "CP850",
            Encoding::MacRoman => "MacRoman",
            Encoding::Ansel => "ANSEL",
        }
    }

    pub fn from_name(name: &str) -> Option<Encoding> {
        Encoding::ALL.into_iter().find(|e| e.name() == name)
    }

    /// True if text can be written back in this encoding exactly as it was read.
    pub fn is_exact(self) -> bool {
        self != Encoding::Ansel
    }

    fn table(self) -> Option<&'static [char; 128]> {
        match self {
            Encoding::Cp1252 => Some(&tables::WINDOWS1252),
            Encoding::Latin2 => Some(&tables::ISO88592),
            Encoding::Cp1250 => Some(&tables::WINDOWS1250),
            Encoding::Cp1251 => Some(&tables::WINDOWS1251),
            Encoding::Cp437 => Some(&tables::CP437),
            Encoding::Cp850 => Some(&tables::CP850),
            Encoding::MacRoman => Some(&tables::MACROMAN),
            _ => None,
        }
    }
}

pub struct Decoded {
    pub text: String,
    pub encoding: Encoding,
    /// The file started with a byte order mark.
    pub bom: bool,
}

/// A byte that has no character in a single-byte table is kept as a private-use character,
/// so that encoding gives the same byte again.
const UNDEFINED_BASE: u32 = 0xF700;

fn table_char(table: &[char; 128], byte: u8) -> char {
    let c = table[(byte - 0x80) as usize];
    if c == '\u{FFFD}' { char::from_u32(UNDEFINED_BASE + byte as u32).unwrap() } else { c }
}

/// The value of `1 CHAR` in the header, upper case (bytes are read as ASCII).
pub fn declared_charset(bytes: &[u8]) -> Option<String> {
    let head = &bytes[..bytes.len().min(16 * 1024)];
    for line in head.split(|b| *b == b'\n' || *b == b'\r') {
        let line = String::from_utf8_lossy(line);
        let mut parts = line.split_whitespace();
        if parts.next() == Some("1") && matches!(parts.next(), Some("CHAR") | Some("CHARACTER")) {
            let rest: Vec<&str> = parts.collect();
            return Some(rest.join(" ").to_uppercase());
        }
        if line.trim_start().starts_with("0 ") && !line.contains("HEAD") {
            break;
        }
    }
    None
}

fn encoding_for_name(name: &str) -> Option<Encoding> {
    let n: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    Some(match n.as_str() {
        "UTF8" => Encoding::Utf8,
        "UNICODE" | "UTF16" | "UTF16LE" => Encoding::Utf16Le,
        "UTF16BE" => Encoding::Utf16Be,
        "ANSEL" => Encoding::Ansel,
        "ANSI" | "WINDOWS1252" | "CP1252" | "WINDOWS" | "IBMWINDOWS" | "ASCII" => Encoding::Cp1252,
        "ISO88591" | "LATIN1" => Encoding::Latin1,
        "ISO88592" | "LATIN2" => Encoding::Latin2,
        "WINDOWS1250" | "CP1250" => Encoding::Cp1250,
        "WINDOWS1251" | "CP1251" => Encoding::Cp1251,
        "IBMPC" | "IBM" | "IBMDOS" | "MSDOS" | "CP437" | "OEM" => Encoding::Cp437,
        "CP850" => Encoding::Cp850,
        "MACINTOSH" | "MACROMAN" | "MAC" => Encoding::MacRoman,
        _ => return None,
    })
}

/// Finds the encoding of a GEDCOM file and decodes it.
pub fn decode(bytes: &[u8]) -> Decoded {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        if let Ok(text) = std::str::from_utf8(rest) {
            return Decoded { text: text.to_string(), encoding: Encoding::Utf8, bom: true };
        }
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return Decoded { text: decode_utf16(rest, true), encoding: Encoding::Utf16Le, bom: true };
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return Decoded { text: decode_utf16(rest, false), encoding: Encoding::Utf16Be, bom: true };
    }
    if bytes.len() >= 2 && bytes[0] == b'0' && bytes[1] == 0 {
        return Decoded { text: decode_utf16(bytes, true), encoding: Encoding::Utf16Le, bom: false };
    }
    if bytes.len() >= 2 && bytes[0] == 0 && bytes[1] == b'0' {
        return Decoded { text: decode_utf16(bytes, false), encoding: Encoding::Utf16Be, bom: false };
    }
    // Text in an 8-bit encoding is practically never valid UTF-8, so valid UTF-8 wins over a
    // wrong header.
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Decoded { text: text.to_string(), encoding: Encoding::Utf8, bom: false };
    }
    let declared = declared_charset(bytes).and_then(|n| encoding_for_name(&n));
    let encoding = match declared {
        Some(Encoding::Utf8) | Some(Encoding::Utf16Le) | Some(Encoding::Utf16Be) | None => Encoding::Cp1252,
        Some(e) => e,
    };
    Decoded { text: decode_as(bytes, encoding), encoding, bom: false }
}

/// Decodes bytes in a given 8-bit encoding (UTF encodings: lossy).
pub fn decode_as(bytes: &[u8], encoding: Encoding) -> String {
    match encoding {
        Encoding::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
        Encoding::Utf16Le => decode_utf16(bytes, true),
        Encoding::Utf16Be => decode_utf16(bytes, false),
        Encoding::Latin1 => bytes.iter().map(|b| *b as char).collect(),
        Encoding::Ansel => decode_ansel(bytes),
        _ => {
            let table = encoding.table().expect("single-byte table");
            bytes.iter().map(|b| if *b < 0x80 { *b as char } else { table_char(table, *b) }).collect()
        }
    }
}

fn decode_utf16(bytes: &[u8], little: bool) -> String {
    let units = bytes.chunks_exact(2).map(|c| if little { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) });
    char::decode_utf16(units).map(|r| r.unwrap_or('\u{FFFD}')).collect()
}

/// ANSEL puts combining marks before the letter, Unicode after it.
fn decode_ansel(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    let mut marks: Vec<char> = Vec::new();
    for &b in bytes {
        if b >= 0xE0 {
            marks.push(tables::ANSEL[(b - 0x80) as usize]);
            continue;
        }
        out.push(if b < 0x80 { b as char } else { tables::ANSEL[(b - 0x80) as usize] });
        out.extend(marks.drain(..));
    }
    out.extend(marks);
    out.nfc().collect()
}

/// Encodes text. `None` if a character does not exist in the encoding (or for ANSEL).
pub fn encode(text: &str, encoding: Encoding, bom: bool) -> Option<Vec<u8>> {
    match encoding {
        Encoding::Utf8 => {
            let mut out = Vec::with_capacity(text.len() + 3);
            if bom {
                out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            }
            out.extend_from_slice(text.as_bytes());
            Some(out)
        }
        Encoding::Utf16Le | Encoding::Utf16Be => {
            let little = encoding == Encoding::Utf16Le;
            let mut out = Vec::with_capacity(text.len() * 2 + 2);
            if bom {
                out.extend_from_slice(if little { &[0xFF, 0xFE] } else { &[0xFE, 0xFF] });
            }
            for unit in text.encode_utf16() {
                out.extend_from_slice(&if little { unit.to_le_bytes() } else { unit.to_be_bytes() });
            }
            Some(out)
        }
        Encoding::Latin1 => text.chars().map(|c| u8::try_from(c as u32).ok()).collect(),
        Encoding::Ansel => None,
        _ => {
            let table = encoding.table().expect("single-byte table");
            let mut reverse = std::collections::HashMap::with_capacity(128);
            for b in 0x80..=0xFFu8 {
                reverse.insert(table_char(table, b), b);
            }
            text.chars().map(|c| if (c as u32) < 0x80 { Some(c as u8) } else { reverse.get(&c).copied() }).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_byte_tables_are_reversible() {
        let all: Vec<u8> = (0..=255u8).collect();
        for enc in [Encoding::Cp1252, Encoding::Latin1, Encoding::Latin2, Encoding::Cp1250, Encoding::Cp1251, Encoding::Cp437, Encoding::Cp850, Encoding::MacRoman] {
            let text = decode_as(&all, enc);
            assert_eq!(encode(&text, enc, false).as_deref(), Some(&all[..]), "{}", enc.name());
        }
    }

    #[test]
    fn detects_utf8_with_and_without_bom() {
        let d = decode("0 HEAD\n1 CHAR UTF-8\n1 NOTE Müller\n".as_bytes());
        assert_eq!((d.encoding, d.bom), (Encoding::Utf8, false));
        let mut b = vec![0xEF, 0xBB, 0xBF];
        b.extend_from_slice("0 HEAD\n".as_bytes());
        let d = decode(&b);
        assert_eq!((d.encoding, d.bom, d.text.as_str()), (Encoding::Utf8, true, "0 HEAD\n"));
        assert_eq!(encode(&d.text, d.encoding, d.bom).unwrap(), b);
    }

    #[test]
    fn detects_ansi_and_keeps_bytes() {
        let bytes = b"0 HEAD\r\n1 CHAR ANSI\r\n0 @I1@ INDI\r\n1 NAME J\xFCrgen /M\xFCller/\r\n0 TRLR\r\n";
        let d = decode(bytes);
        assert_eq!(d.encoding, Encoding::Cp1252);
        assert!(d.text.contains("Jürgen /Müller/"));
        assert_eq!(encode(&d.text, d.encoding, d.bom).unwrap(), bytes);
    }

    #[test]
    fn utf16_roundtrip() {
        for little in [true, false] {
            let enc = if little { Encoding::Utf16Le } else { Encoding::Utf16Be };
            let bytes = encode("0 HEAD\n1 CHAR UNICODE\n1 NOTE Größe 😀\n0 TRLR\n", enc, true).unwrap();
            let d = decode(&bytes);
            assert_eq!((d.encoding, d.bom), (enc, true));
            assert!(d.text.contains("Größe 😀"));
            assert_eq!(encode(&d.text, d.encoding, d.bom).unwrap(), bytes);
        }
    }

    #[test]
    fn ansel_combining_marks_follow_the_letter() {
        // "Müller", "Dvořák", "Straße" in ANSEL.
        let bytes = b"0 HEAD\n1 CHAR ANSEL\n1 NOTE M\xE8uller Dvo\xE9r\xE2ak Stra\xCFe \xA1\xB1\n";
        let d = decode(bytes);
        assert_eq!(d.encoding, Encoding::Ansel);
        assert!(d.text.contains("Müller Dvořák Straße Łł"), "{}", d.text);
    }

    #[test]
    fn invalid_utf8_declared_as_utf8_is_kept_byte_exact() {
        let bytes = b"0 HEAD\n1 CHAR UTF-8\n1 NOTE M\xFCller\n0 TRLR\n";
        let d = decode(bytes);
        assert_eq!(d.encoding, Encoding::Cp1252);
        assert_eq!(encode(&d.text, d.encoding, d.bom).unwrap(), bytes);
    }
}
