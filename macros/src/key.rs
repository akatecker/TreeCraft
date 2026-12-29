//! From the literal in the source to the key of the translation. The test `languages` includes
//! this file too, so that both find the same keys.

/// The text of a literal, given with its quotes.
pub fn unescape(source: &str) -> String {
    let inner = source.strip_prefix('"').and_then(|s| s.strip_suffix('"')).expect("a plain string literal");
    let mut out = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next().expect("something after the backslash") {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            '0' => out.push('\0'),
            'u' => {
                let hex: String = chars.by_ref().skip(1).take_while(|c| *c != '}').collect();
                out.push(char::from_u32(u32::from_str_radix(&hex, 16).unwrap()).unwrap());
            }
            '\n' => {
                while chars.peek().is_some_and(|c| c.is_whitespace()) {
                    chars.next();
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// The key and its placeholders: (name in the key, name or number, format).
pub fn key_of(text: &str, next: &mut usize, holes: &mut Vec<(String, String)>) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if (c == '{' || c == '}') && chars.peek() == Some(&c) {
            chars.next();
            out.push(c);
            out.push(c);
        } else if c == '{' {
            let inner: String = chars.by_ref().take_while(|c| *c != '}').collect();
            let (name, spec) = inner.split_once(':').map(|(n, s)| (n.trim(), format!(":{s}"))).unwrap_or((inner.trim(), String::new()));
            let name = if name.is_empty() {
                *next += 1;
                (*next - 1).to_string()
            } else {
                name.to_string()
            };
            out.push_str(&format!("{{{name}}}"));
            if !holes.iter().any(|(n, _)| *n == name) {
                holes.push((name, spec));
            }
        } else {
            out.push(c);
        }
    }
    out
}
