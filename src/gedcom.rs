//! Lossless GEDCOM reading and writing.
//!
//! A file is a sequence of records; a record starts at a level 0 line. TreeCraft never
//! normalises what it reads: `write_record(parse_record(text)) == text` holds for every
//! input, including unknown and custom tags, odd whitespace, empty lines, mixed line ends
//! and existing CONC/CONT splits. A line that is not in the plain form
//! `level [@xref@] tag [value]` keeps its original text until it is edited. Standard tags in
//! lower case are understood (`Node::tag` is upper case) and stay as they are in the file.

use crate::i18n::{t, tf};
use std::borrow::Cow;

/// Longest line (in characters, without the line end) written when text is wrapped.
/// The same limit as webtrees (GEDCOM 5.5.1 allows 255 including the line end).
pub const LINE_LENGTH: usize = 253;

/// Highest level number that is taken for one. "1850 in Wien" in a note with raw line breaks is
/// text, not a line of level 1850.
const MAX_LEVEL: u32 = 999;

/// Nesting deeper than this is kept flat (the written file is the same either way).
const MAX_DEPTH: usize = 200;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Eol {
    #[default]
    Lf,
    CrLf,
    Cr,
    /// Last line of a file without a line end.
    None,
}

impl Eol {
    pub fn as_str(self) -> &'static str {
        match self {
            Eol::Lf => "\n",
            Eol::CrLf => "\r\n",
            Eol::Cr => "\r",
            Eol::None => "",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Eol::Lf => "LF",
            Eol::CrLf => "CRLF",
            Eol::Cr => "CR",
            Eol::None => "",
        }
    }

    pub fn from_name(name: &str) -> Eol {
        match name {
            "CRLF" => Eol::CrLf,
            "CR" => Eol::Cr,
            _ => Eol::Lf,
        }
    }
}

/// One GEDCOM line with the lines below it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Node {
    pub level: u32,
    /// Cross reference of a record line without the `@` signs, else empty.
    pub xref: String,
    /// Empty for a line that is not GEDCOM (kept as `raw`).
    pub tag: String,
    pub value: String,
    /// The original line if it differs from the plain form.
    raw: Option<Box<str>>,
    pub eol: Eol,
    pub children: Vec<Node>,
}

/// Splits text into lines, each with its line end.
pub fn lines(text: &str) -> impl Iterator<Item = (&str, Eol)> {
    let bytes = text.as_bytes();
    let mut pos = 0;
    std::iter::from_fn(move || {
        if pos >= bytes.len() {
            return None;
        }
        let start = pos;
        while pos < bytes.len() && bytes[pos] != b'\n' && bytes[pos] != b'\r' {
            pos += 1;
        }
        let line = &text[start..pos];
        let eol = if pos >= bytes.len() {
            Eol::None
        } else if bytes[pos] == b'\n' {
            pos += 1;
            Eol::Lf
        } else if pos + 1 < bytes.len() && bytes[pos + 1] == b'\n' {
            pos += 2;
            Eol::CrLf
        } else {
            pos += 1;
            Eol::Cr
        };
        Some((line, eol))
    })
}

/// The line end used most in a text (new lines are written with it).
pub fn dominant_eol(text: &str) -> Eol {
    let (mut lf, mut crlf, mut cr) = (0usize, 0usize, 0usize);
    for (_, eol) in lines(text) {
        match eol {
            Eol::Lf => lf += 1,
            Eol::CrLf => crlf += 1,
            Eol::Cr => cr += 1,
            Eol::None => {}
        }
    }
    if crlf > lf && crlf >= cr {
        Eol::CrLf
    } else if cr > lf && cr > crlf {
        Eol::Cr
    } else {
        Eol::Lf
    }
}

struct Parsed<'a> {
    level: u32,
    xref: &'a str,
    tag: Cow<'a, str>,
    value: &'a str,
}

fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// Standard tags are upper case; some programs write them in lower case. Custom tags stay as
/// they are written.
fn standard_case(tag: &str) -> Cow<'_, str> {
    if tag.bytes().any(|b| b.is_ascii_lowercase()) && tag.bytes().all(|b| b.is_ascii_alphanumeric()) { Cow::Owned(tag.to_ascii_uppercase()) } else { Cow::Borrowed(tag) }
}

/// Parses one line leniently. `None` if it has no level number or no tag.
fn parse_line(line: &str) -> Option<Parsed<'_>> {
    let rest = line.trim_start_matches(|c: char| is_blank(c) || c == '\u{FEFF}');
    let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    let level: u32 = rest[..digits].parse().ok().filter(|l| *l <= MAX_LEVEL)?;
    let after = &rest[digits..];
    if !after.starts_with(is_blank) {
        return None;
    }
    let mut rest = after.trim_start_matches(is_blank);
    let mut xref = "";
    if rest.starts_with('@') {
        if let Some(end) = rest[1..].find('@') {
            let candidate = &rest[1..1 + end];
            let behind = &rest[end + 2..];
            // GEDCOM 5.5 allows blanks inside a cross reference ("0 @I 1@ INDI"). An empty one
            // ("0 @@ INDI") counts as none.
            if behind.starts_with(is_blank) && (level == 0 || !(candidate.is_empty() || candidate.contains(is_blank))) {
                xref = candidate.trim_matches(is_blank);
                rest = behind.trim_start_matches(is_blank);
            }
        }
    }
    let tag_end = rest.find(is_blank).unwrap_or(rest.len());
    let tag = &rest[..tag_end];
    if tag.is_empty() {
        return None;
    }
    let value = if tag_end < rest.len() { &rest[tag_end + 1..] } else { "" };
    Some(Parsed { level, xref, tag: standard_case(tag), value })
}

/// True if the line starts a record.
fn is_record_start(line: &str) -> bool {
    matches!(parse_line(line), Some(p) if p.level == 0)
}

/// Splits a file into records. The pieces put together give the text again. Text before the
/// first level 0 line (normally none) is the first piece.
pub fn split_records(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut pos = 0;
    for (line, eol) in lines(text) {
        if pos > start && is_record_start(line) {
            out.push(&text[start..pos]);
            start = pos;
        }
        pos += line.len() + eol.as_str().len();
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

fn plain_line(level: u32, xref: &str, tag: &str, value: &str) -> String {
    let mut s = String::with_capacity(8 + xref.len() + tag.len() + value.len());
    s.push_str(&level.to_string());
    s.push(' ');
    if !xref.is_empty() {
        s.push('@');
        s.push_str(xref);
        s.push_str("@ ");
    }
    s.push_str(tag);
    if !value.is_empty() {
        s.push(' ');
        s.push_str(value);
    }
    s
}

/// Parses one record (a piece from `split_records`).
pub fn parse_record(text: &str) -> Node {
    let mut flat: Vec<Node> = Vec::new();
    let mut last_level: u32 = 0;
    for (line, eol) in lines(text) {
        match parse_line(line) {
            Some(p) => {
                let raw = if plain_line(p.level, p.xref, &p.tag, p.value) == line { None } else { Some(line.into()) };
                last_level = p.level;
                flat.push(Node { level: p.level, xref: p.xref.to_string(), tag: p.tag.to_string(), value: p.value.to_string(), raw, eol, children: Vec::new() });
            }
            None => flat.push(Node { level: last_level.saturating_add(1), raw: Some(line.into()), eol, ..Node::default() }),
        }
    }
    let mut iter = flat.into_iter().peekable();
    let Some(mut root) = iter.next() else { return Node::default() };
    root.children = build(&mut iter, -1, 1);
    root
}

fn build(iter: &mut std::iter::Peekable<std::vec::IntoIter<Node>>, parent_level: i64, depth: usize) -> Vec<Node> {
    let mut out = Vec::new();
    while let Some(next) = iter.peek() {
        if (next.level as i64) <= parent_level {
            break;
        }
        let mut node = iter.next().unwrap();
        if depth < MAX_DEPTH {
            node.children = build(iter, node.level as i64, depth + 1);
        }
        out.push(node);
    }
    out
}

/// Writes a record exactly as it was read (or as it was edited).
pub fn write_record(node: &Node) -> String {
    let mut out = String::new();
    node.write_into(&mut out);
    out
}

impl Node {
    pub fn new(level: u32, tag: &str, value: &str) -> Node {
        Node { level, tag: tag.to_string(), value: value.to_string(), ..Node::default() }
    }

    pub fn with_eol(mut self, eol: Eol) -> Node {
        self.eol = eol;
        self
    }

    /// A new record line: `0 @xref@ TAG`.
    pub fn record(xref: &str, tag: &str) -> Node {
        Node { xref: xref.to_string(), tag: tag.to_string(), ..Node::default() }
    }

    fn write_into(&self, out: &mut String) {
        match &self.raw {
            Some(raw) if self.raw_is_current(raw) => out.push_str(raw),
            _ => out.push_str(&plain_line(self.level, &self.xref, &self.tag, &self.value)),
        }
        out.push_str(self.eol.as_str());
        for child in &self.children {
            child.write_into(out);
        }
    }

    /// The original text of a line only counts while the line still says the same; a line
    /// whose fields were changed is written in plain form.
    fn raw_is_current(&self, raw: &str) -> bool {
        match parse_line(raw) {
            Some(p) => p.level == self.level && p.xref == self.xref && p.tag == self.tag && p.value == self.value,
            None => self.tag.is_empty(),
        }
    }

    /// True for a line that is not GEDCOM (empty line, text without a level).
    pub fn is_junk(&self) -> bool {
        self.tag.is_empty()
    }

    /// The xref this line points to (`@I12@` gives `I12`). Lines that can only hold text
    /// never point anywhere, whatever the text looks like.
    pub fn pointer(&self) -> Option<&str> {
        match self.tag.as_str() {
            "CONT" | "CONC" | "NAME" | "GIVN" | "SURN" | "NPFX" | "NSFX" | "SPFX" | "NICK" | "PLAC" | "DATE" | "TEXT" | "PAGE" | "TITL" | "TYPE" | "FILE" => None,
            // These hold nothing but references, so one with a blank in it is meant as one.
            "FAMC" | "FAMS" | "HUSB" | "WIFE" | "CHIL" => pointer_of(&self.value).or_else(|| {
                let inner = self.value.trim().strip_prefix('@')?.strip_suffix('@')?.trim();
                (!inner.is_empty() && inner != "VOID" && !inner.starts_with('#') && !inner.contains('@')).then_some(inner)
            }),
            _ => pointer_of(&self.value),
        }
    }

    pub fn child(&self, tag: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.tag == tag)
    }

    pub fn child_mut(&mut self, tag: &str) -> Option<&mut Node> {
        self.children.iter_mut().find(|c| c.tag == tag)
    }

    pub fn children_of<'a>(&'a self, tag: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |c| c.tag == tag)
    }

    /// Follows a path of tags, taking the first match on each level.
    pub fn find(&self, path: &[&str]) -> Option<&Node> {
        let mut node = self;
        for tag in path {
            node = node.child(tag)?;
        }
        Some(node)
    }

    /// The value with its CONT (new line) and CONC (same line) lines. Some programs write
    /// them one below the other instead of side by side; they count all the same.
    pub fn text(&self) -> String {
        fn collect(node: &Node, out: &mut String) {
            for child in &node.children {
                match child.tag.as_str() {
                    "CONT" => out.push('\n'),
                    "CONC" => {}
                    _ => continue,
                }
                out.push_str(&child.value);
                collect(child, out);
            }
        }
        let mut out = self.value.clone();
        collect(self, &mut out);
        out
    }

    /// Text of the first child with this tag, or "".
    pub fn child_text(&self, tag: &str) -> String {
        self.child(tag).map(|c| c.text()).unwrap_or_default()
    }

    /// Text at a path of tags, or "".
    pub fn text_at(&self, path: &[&str]) -> String {
        self.find(path).map(|c| c.text()).unwrap_or_default()
    }

    /// Sets the value. Line breaks become CONT lines, long lines are split with CONC.
    /// Other lines below this one stay untouched. Control characters, which GEDCOM does not
    /// allow, are left out.
    pub fn set_text(&mut self, text: &str, eol: Eol) {
        let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
        text.retain(|c| c == '\n' || c == '\t' || !c.is_ascii_control());
        self.drop_continuations();
        self.raw = None;
        if self.eol == Eol::None {
            self.eol = eol;
        }
        let child_level = self.level + 1;
        let mut extra: Vec<Node> = Vec::new();
        for (i, line) in text.split('\n').enumerate() {
            // Characters taken by "level [@xref@ ]TAG " in front of the value.
            let head = if i == 0 { plain_line(self.level, &self.xref, &self.tag, "").chars().count() + 1 } else { child_level.to_string().len() + 6 };
            let conc_head = child_level.to_string().len() + 6;
            let mut pieces = wrap(line, LINE_LENGTH.saturating_sub(head), LINE_LENGTH.saturating_sub(conc_head)).into_iter();
            let first = pieces.next().unwrap_or_default();
            if i == 0 {
                self.value = first;
            } else {
                extra.push(Node::new(child_level, "CONT", &first).with_eol(eol));
            }
            for piece in pieces {
                extra.push(Node::new(child_level, "CONC", &piece).with_eol(eol));
            }
        }
        self.children.splice(0..0, extra);
    }

    /// Removes the CONT and CONC lines. What else hangs below them moves up to this line.
    fn drop_continuations(&mut self) {
        let level = self.level + 1;
        let mut kept = Vec::with_capacity(self.children.len());
        for mut child in std::mem::take(&mut self.children) {
            if child.tag == "CONT" || child.tag == "CONC" {
                child.drop_continuations();
                for mut below in child.children {
                    below.set_level(level);
                    kept.push(below);
                }
            } else {
                kept.push(child);
            }
        }
        self.children = kept;
    }

    /// True if there is a CONC line somewhere below.
    pub fn has_conc(&self) -> bool {
        self.children.iter().any(|c| c.tag == "CONC" || c.has_conc())
    }

    /// Puts CONC lines back into the line they continue: GEDCOM 7 has no CONC and no limit
    /// for the length of a line.
    pub fn join_conc(&mut self) {
        let mut out: Vec<Node> = Vec::with_capacity(self.children.len());
        for mut child in std::mem::take(&mut self.children) {
            child.join_conc();
            if child.tag == "CONC" && child.children.is_empty() {
                match out.iter_mut().rfind(|c| c.tag == "CONT") {
                    Some(line) => line.value.push_str(&child.value),
                    None => self.value.push_str(&child.value),
                }
            } else {
                out.push(child);
            }
        }
        self.children = out;
    }

    /// Sets the text of the first child with this tag; adds the child if it is missing and
    /// removes it if the text is empty and nothing else hangs below it.
    pub fn set_child_text(&mut self, tag: &str, text: &str, eol: Eol) {
        if let Some(pos) = self.children.iter().position(|c| c.tag == tag) {
            let has_other = self.children[pos].children.iter().any(|c| c.tag != "CONT" && c.tag != "CONC");
            if text.is_empty() && !has_other {
                self.children.remove(pos);
            } else {
                self.children[pos].set_text(text, eol);
            }
        } else if !text.is_empty() {
            self.add(tag, text, eol);
        }
    }

    /// Appends a child line and returns it.
    pub fn add(&mut self, tag: &str, text: &str, eol: Eol) -> &mut Node {
        let mut node = Node::new(self.level + 1, tag, "").with_eol(eol);
        node.set_text(text, eol);
        if self.eol == Eol::None {
            self.eol = eol;
        }
        self.children.push(node);
        self.children.last_mut().unwrap()
    }

    /// Puts this line and everything below it on a new level.
    pub fn set_level(&mut self, level: u32) {
        self.level = level;
        for child in &mut self.children {
            child.set_level(level + 1);
        }
    }

    /// Changes the tag (the line is written in plain form afterwards).
    pub fn set_tag(&mut self, tag: &str) {
        self.tag = tag.to_string();
        self.raw = None;
    }

    /// All lines of this node, depth first.
    pub fn walk<'a>(&'a self, f: &mut dyn FnMut(&'a Node)) {
        f(self);
        for child in &self.children {
            child.walk(f);
        }
    }

    pub fn walk_mut(&mut self, f: &mut dyn FnMut(&mut Node)) {
        f(self);
        for child in &mut self.children {
            child.walk_mut(f);
        }
    }

    /// Sets the line end of every line that has none (after text was appended behind the
    /// former last line of a file).
    pub fn fix_eol(&mut self, eol: Eol) {
        self.walk_mut(&mut |n| {
            if n.eol == Eol::None {
                n.eol = eol;
            }
        });
    }
}

/// `@I12@` gives `I12`; escapes like `@#DJULIAN@`, plain text and `@VOID@` (GEDCOM 7: points
/// to nobody) give `None`.
pub fn pointer_of(value: &str) -> Option<&str> {
    let inner = value.strip_prefix('@')?.strip_suffix('@')?;
    if inner.is_empty() || inner.starts_with('#') || inner.contains('@') || inner.contains(' ') || inner == "VOID" {
        return None;
    }
    Some(inner)
}

/// Splits one line of text so that no piece is longer than allowed. A piece never ends with
/// a space (a reader would lose it), so the following piece may start with one.
fn wrap(line: &str, first_max: usize, next_max: usize) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut start = 0;
    let mut max = first_max.max(1);
    while chars.len() - start > max {
        let mut end = start + max;
        while end > start && chars[end - 1] == ' ' {
            end -= 1;
        }
        if end == start {
            // Nothing but spaces: cannot be split.
            break;
        }
        out.push(chars[start..end].iter().collect());
        start = end;
        max = next_max.max(1);
    }
    out.push(chars[start..].iter().collect());
    out
}

/// Parses text typed by the user as one record. Returns an error text (German) if the first
/// line is not a level 0 line or a level jumps by more than one.
pub fn parse_edited_record(text: &str, eol: Eol) -> Result<Node, String> {
    let mut normal = String::with_capacity(text.len() + 2);
    let mut typed = lines(text).map(|(line, _)| line).filter(|line| !line.trim().is_empty()).peekable();
    while let Some(line) = typed.next() {
        // Blanks at the end count if a CONC line goes on with the same text.
        let continued = typed.peek().and_then(|next| parse_line(next)).is_some_and(|p| p.tag == "CONC");
        normal.push_str(if continued { line } else { line.trim_end_matches(is_blank) });
        normal.push_str(eol.as_str());
    }
    if normal.is_empty() {
        return Err(t!("Der Datensatz ist leer.").into());
    }
    let mut previous: Option<u32> = None;
    for (n, (line, _)) in lines(&normal).enumerate() {
        let Some(p) = parse_line(line) else { return Err(tf!("Zeile {}: keine gültige GEDCOM-Zeile („{line}“).", n + 1)) };
        if p.tag.contains('@') {
            return Err(tf!("Zeile {}: Die Kennung ist nicht richtig geschrieben („{line}“).", n + 1));
        }
        match previous {
            None if p.level != 0 => return Err(t!("Die erste Zeile muss mit Ebene 0 beginnen.").into()),
            Some(_) if p.level == 0 => return Err(tf!("Zeile {}: Ebene 0 ist nur in der ersten Zeile erlaubt.", n + 1)),
            Some(prev) if p.level > prev + 1 => return Err(tf!("Zeile {}: Ebene {} folgt auf Ebene {prev}.", n + 1, p.level)),
            _ => {}
        }
        previous = Some(p.level);
    }
    Ok(parse_record(&normal))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(text: &str) {
        let pieces = split_records(text);
        assert_eq!(pieces.concat(), text, "split_records loses text");
        for piece in pieces {
            assert_eq!(write_record(&parse_record(piece)), piece);
        }
    }

    #[test]
    fn plain_file_roundtrips() {
        roundtrip("0 HEAD\n1 GEDC\n2 VERS 5.5.1\n0 @I1@ INDI\n1 NAME Jörg /Müller/\n1 _XYZ eigener Tag\n2 _SUB @I1@\n0 TRLR\n");
    }

    #[test]
    fn odd_lines_roundtrip() {
        for text in [
            "",
            "\n",
            "0 HEAD",
            "0 HEAD\r\n1 CHAR UTF-8\r\n0 TRLR\r\n",
            "0 HEAD\r1 CHAR UTF-8\r0 TRLR\r",
            "0 HEAD\n1 NOTE mixed\r\n2 CONT ends\r0 TRLR",
            "Text vor dem Kopf\n\n0 HEAD\n0 TRLR\n",
            "  0 HEAD\n    1 NOTE eingerückt\n\t2 CONT tab\n0 TRLR\n",
            "0 HEAD\n1 NOTE \n1 NOTE  zwei Leerzeichen\n1 NOTE am Ende  \n2 CONC  führend\n",
            "0 HEAD\n\n\n1 NOTE a\n\nkeine Ebene\n2 CONT b\n0 TRLR\n",
            "0 @I1@ INDI\n3 DATE Sprung\n1 BIRT\n5 X y\n2 DATE 1900\n",
            "0 @N1@ NOTE Notiz mit Text\n1 CONT zweite Zeile\n1 CONC  angehängt\n",
            "0  @I1@  INDI\n1  NAME  x\n",
            "0 @I 1@ INDI\n0 @@ INDI\n0 @I2@\n0 INDI @I3@\n",
            "0 head\n1 name klein\n",
            "00 HEAD\n01 NOTE führende Null\n",
            "0 HEAD\n1 NOTE Zeile\u{2028}Trenner und @@ und @ allein\n",
            "\u{FEFF}0 HEAD\n0 TRLR\n",
            "0 TRLR\nText nach dem Ende\n0 @X1@ _LOC\n1 NAME Ort\n",
            "99999999999999999999 X\n4294967296 Y\n4294967295 Z\n",
        ] {
            roundtrip(text);
        }
    }

    #[test]
    fn deep_nesting_does_not_overflow() {
        let mut text = String::from("0 @I1@ INDI\n");
        for level in 1..5000 {
            text.push_str(&format!("{level} X {level}\n"));
        }
        roundtrip(&text);
    }

    #[test]
    fn random_line_soup_roundtrips() {
        // Small fixed-seed generator: the result must be the same on every run.
        let mut seed = 0x2545F4914F6CDD1Du64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let parts = ["0", "1", "2", "3", " ", "  ", "\t", "@I1@", "@", "@@", "INDI", "NAME", "_XYZ", "CONC", "CONT", "ä", "ß€", "/Müller/", "\n", "\r\n", "\r", "x", ""];
        for _ in 0..500 {
            let mut text = String::new();
            for _ in 0..(next() % 60) {
                text.push_str(parts[(next() % parts.len() as u64) as usize]);
            }
            roundtrip(&text);
        }
    }

    #[test]
    fn splits_records_at_level_zero() {
        let text = "0 HEAD\n1 SOUR x\n0 @I1@ INDI\n1 NAME a\n0 TRLR\n";
        assert_eq!(split_records(text), vec!["0 HEAD\n1 SOUR x\n", "0 @I1@ INDI\n1 NAME a\n", "0 TRLR\n"]);
        let node = parse_record("0 @I1@ INDI\n1 NAME a\n2 GIVN a\n1 SEX M\n");
        assert_eq!((node.xref.as_str(), node.tag.as_str(), node.children.len()), ("I1", "INDI", 2));
        assert_eq!(node.find(&["NAME", "GIVN"]).unwrap().value, "a");
    }

    #[test]
    fn text_joins_cont_and_conc() {
        let node = parse_record("1 NOTE Erste\n2 CONC  Zeile\n2 CONT\n2 CONT Dritte\n2 CONC !\n2 SOUR @S1@\n");
        assert_eq!(node.text(), "Erste Zeile\n\nDritte!");
    }

    #[test]
    fn set_text_wraps_and_reads_back() {
        let long: String = (0..90).map(|i| format!("Wort{i} ")).collect::<String>() + "Ende";
        let text = format!("Kurz\n\n{long}\nä{}ö", " ".repeat(100));
        let mut node = parse_record("1 NOTE alt\n2 CONT weg\n2 SOUR @S1@\n3 PAGE 5\n");
        node.set_text(&text, Eol::Lf);
        assert_eq!(node.text(), text);
        let written = write_record(&node);
        assert!(written.contains("\n2 CONC "), "long line must be split");
        for (line, _) in lines(&written) {
            assert!(line.chars().count() <= LINE_LENGTH, "line too long: {}", line.chars().count());
            assert!(!line.ends_with(' '), "piece ends with a space: {line:?}");
        }
        // Nothing but spaces cannot be split; the text still reads back.
        let spaces = format!("ä{}ö", " ".repeat(600));
        let mut odd = Node::new(1, "NOTE", "");
        odd.set_text(&spaces, Eol::Lf);
        assert_eq!(parse_record(&write_record(&odd)).text(), spaces);
        assert!(written.ends_with("2 SOUR @S1@\n3 PAGE 5\n"), "other lines must stay");
        // A record line (level 0 note) gets level 1 continuation lines.
        let mut note = parse_record("0 @N1@ NOTE alt\n");
        note.set_text("eins\nzwei", Eol::CrLf);
        assert_eq!(write_record(&note), "0 @N1@ NOTE eins\n1 CONT zwei\r\n");
        assert_eq!(parse_record(&written).text(), text);
    }

    #[test]
    fn editing_one_line_keeps_the_others_as_they_were() {
        let text = "0 @I1@ INDI\n1  NAME  Odd /Spacing/\n1 BIRT\n2 DATE 1 JAN 1900 \n1 _XYZ keep\n";
        let mut node = parse_record(text);
        node.child_mut("BIRT").unwrap().set_child_text("PLAC", "Wien", Eol::Lf);
        assert_eq!(write_record(&node), "0 @I1@ INDI\n1  NAME  Odd /Spacing/\n1 BIRT\n2 DATE 1 JAN 1900 \n2 PLAC Wien\n1 _XYZ keep\n");
        node.child_mut("BIRT").unwrap().set_child_text("PLAC", "", Eol::Lf);
        assert_eq!(write_record(&node), text);
    }

    #[test]
    fn changed_fields_win_over_the_original_text() {
        let mut node = parse_record("0  @I1@  INDI\n1  NAME  alt\n");
        assert_eq!(write_record(&node), "0  @I1@  INDI\n1  NAME  alt\n");
        node.xref = "I9".into();
        node.children[0].value = "neu".into();
        assert_eq!(write_record(&node), "0 @I9@ INDI\n1 NAME neu\n");
    }

    #[test]
    fn pointers() {
        assert_eq!(pointer_of("@I12@"), Some("I12"));
        assert_eq!(pointer_of("@#DJULIAN@"), None);
        assert_eq!(pointer_of("a@b.c"), None);
        assert_eq!(pointer_of("@@"), None);
    }

    #[test]
    fn edited_record_is_checked() {
        assert!(parse_edited_record("1 NAME x", Eol::Lf).is_err());
        assert!(parse_edited_record("0 @I1@ INDI\n2 DATE x", Eol::Lf).is_err());
        assert!(parse_edited_record("0 @I1@ INDI\n0 @I2@ INDI", Eol::Lf).is_err());
        let node = parse_edited_record("0 @I1@ INDI\n\n1 NAME x  \n", Eol::CrLf).unwrap();
        assert_eq!(write_record(&node), "0 @I1@ INDI\r\n1 NAME x\r\n");
    }
}
