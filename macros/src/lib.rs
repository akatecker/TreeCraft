//! `tf!` and `tn!`: like `format!`, but the text can be translated.
//!
//! The German text in the source is the key of the translation. Placeholders lose their format
//! in the key (`{size:.1}` is `{size}`) and nameless ones get numbers (`{}` is `{0}`), so a
//! translation can put them in another order.

use proc_macro::{Delimiter, Group, Literal, Span, TokenStream, TokenTree};

/// Splits at the commas of the outer level.
fn split(input: TokenStream) -> Vec<Vec<TokenTree>> {
    let mut parts = vec![Vec::new()];
    for token in input {
        match &token {
            TokenTree::Punct(p) if p.as_char() == ',' => parts.push(Vec::new()),
            _ => parts.last_mut().unwrap().push(token),
        }
    }
    parts.retain(|p| !p.is_empty());
    parts
}

fn literal(tokens: &[TokenTree]) -> (String, Span) {
    match tokens {
        [TokenTree::Literal(l)] => (unescape(&l.to_string()), l.span()),
        // A literal passed on by another macro.
        [TokenTree::Group(g)] => literal(&g.stream().into_iter().collect::<Vec<_>>()),
        _ => panic!("a string literal is needed here"),
    }
}

fn unescape(source: &str) -> String {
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
fn key_of(text: &str, next: &mut usize, holes: &mut Vec<(String, String)>) -> String {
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

fn arguments(holes: &[(String, String)], rest: &[Vec<TokenTree>], span: Span) -> TokenStream {
    let mut positional: Vec<TokenStream> = Vec::new();
    let mut named: Vec<(String, TokenStream)> = Vec::new();
    for part in rest {
        match part.as_slice() {
            [TokenTree::Ident(name), TokenTree::Punct(p), value @ ..] if p.as_char() == '=' && !matches!(value.first(), Some(TokenTree::Punct(q)) if q.as_char() == '=') => {
                named.push((name.to_string(), value.iter().cloned().collect()));
            }
            _ => positional.push(part.iter().cloned().collect()),
        }
    }
    let used = holes.iter().filter(|(n, _)| n.parse::<usize>().is_ok()).count();
    assert!(used == positional.len(), "{} values for {used} places in the text", positional.len());
    let mut pieces: Vec<TokenTree> = Vec::new();
    for (name, spec) in holes {
        let value = match name.parse::<usize>() {
            Ok(i) => Some(positional[i].clone()),
            Err(_) => named.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone()),
        };
        let mut inner: Vec<TokenTree> = Vec::new();
        let pattern = if value.is_some() { format!("{{{spec}}}") } else { format!("{{{name}{spec}}}") };
        let mut lit = Literal::string(&pattern);
        lit.set_span(span);
        inner.push(lit.into());
        if let Some(value) = value {
            inner.extend(",".parse::<TokenStream>().unwrap());
            inner.push(Group::new(Delimiter::None, value).into());
        }
        let mut tuple: Vec<TokenTree> = vec![Literal::string(name).into()];
        tuple.extend(", ::std::format!".parse::<TokenStream>().unwrap());
        tuple.push(Group::new(Delimiter::Parenthesis, inner.into_iter().collect()).into());
        pieces.push(Group::new(Delimiter::Parenthesis, tuple.into_iter().collect()).into());
        pieces.extend(",".parse::<TokenStream>().unwrap());
    }
    let mut result: TokenStream = "&".parse().unwrap();
    result.extend([TokenTree::from(Group::new(Delimiter::Bracket, pieces.into_iter().collect()))]);
    result
}

fn call(function: &str, parts: Vec<TokenStream>) -> TokenStream {
    let mut inner = TokenStream::new();
    for part in parts {
        inner.extend(part);
        inner.extend(",".parse::<TokenStream>().unwrap());
    }
    let mut out: TokenStream = format!("crate::i18n::{function}").parse().unwrap();
    out.extend([TokenTree::from(Group::new(Delimiter::Parenthesis, inner))]);
    out
}

fn string(text: &str) -> TokenStream {
    TokenTree::from(Literal::string(text)).into()
}

/// `tf!("Exportiert nach {path} ({} Bytes)", bytes)`
#[proc_macro]
pub fn tf(input: TokenStream) -> TokenStream {
    let parts = split(input);
    let (text, span) = literal(&parts[0]);
    let mut holes = Vec::new();
    let key = key_of(&text, &mut 0, &mut holes);
    call("fill", vec![string(&key), arguments(&holes, &parts[1..], span)])
}

/// `ta!`: a message for a program that talks to TreeCraft (an AI over MCP) or for the command
/// line; without places it is a `&'static str`. These are only in German and English.
#[proc_macro]
pub fn ta(input: TokenStream) -> TokenStream {
    let parts = split(input.clone());
    let mut holes = Vec::new();
    let key = key_of(&literal(&parts[0]).0, &mut 0, &mut holes);
    if holes.is_empty() { call("tr", vec![string(&key)]) } else { tf(input) }
}

/// `tn!(n, "1 Ort", "{n} Orte")`: the count, the text for one and the text for more.
/// Nameless places count through both texts, so use names.
#[proc_macro]
pub fn tn(input: TokenStream) -> TokenStream {
    let parts = split(input);
    let (one, _) = literal(&parts[1]);
    let (many, span) = literal(&parts[2]);
    let mut holes = Vec::new();
    let mut next = 0;
    let one = key_of(&one, &mut next, &mut holes);
    let many = key_of(&many, &mut next, &mut holes);
    let mut count = TokenStream::new();
    count.extend([TokenTree::from(Group::new(Delimiter::Parenthesis, parts[0].iter().cloned().collect()))]);
    count.extend("as usize".parse::<TokenStream>().unwrap());
    call("plural", vec![count, string(&one), string(&many), arguments(&holes, &parts[3..], span)])
}
