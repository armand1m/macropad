//! Tokens of the .p4 language.
//!
//! `#rrggbb` is a colour; any other `#` starts a comment to the end of the line.
//! Numbers may carry a unit glued on: `200ms`, `3s`, `63%`; `0x00cd` is hex.

use crate::{Diag, Span};

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Ident(String),
    Num(i64, Unit),
    Color([u8; 3]),
    Str(Vec<u8>),
    /// One of `{ } ( ) , | +`
    Sym(char),
    /// `->`
    Arrow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    None,
    Ms,
    S,
    Pct,
}

impl Tok {
    /// How the token reads in an error message.
    pub fn describe(&self) -> String {
        match self {
            Tok::Ident(s) => format!("`{s}`"),
            Tok::Num(n, u) => format!(
                "`{n}{}`",
                match u {
                    Unit::None => "",
                    Unit::Ms => "ms",
                    Unit::S => "s",
                    Unit::Pct => "%",
                }
            ),
            Tok::Color(c) => format!("`#{:02x}{:02x}{:02x}`", c[0], c[1], c[2]),
            Tok::Str(_) => "a string".into(),
            Tok::Sym(c) => format!("`{c}`"),
            Tok::Arrow => "`->`".into(),
        }
    }
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

pub fn lex(src: &str) -> Result<Vec<(Tok, Span)>, Diag> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let start = i;
        match c {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'#' => {
                let hex = b.get(i + 1..i + 7).filter(|h| h.iter().all(u8::is_ascii_hexdigit));
                if let (Some(h), false) = (hex, b.get(i + 7).is_some_and(|&c| is_ident(c))) {
                    let v = |k: usize| u8::from_str_radix(std::str::from_utf8(&h[k..k + 2]).unwrap(), 16).unwrap();
                    out.push((Tok::Color([v(0), v(2), v(4)]), i..i + 7));
                    i += 7;
                } else {
                    while i < b.len() && b[i] != b'\n' {
                        i += 1;
                    }
                }
            }
            b'{' | b'}' | b'(' | b')' | b',' | b'|' | b'+' => {
                out.push((Tok::Sym(c as char), i..i + 1));
                i += 1;
            }
            b'-' if b.get(i + 1) == Some(&b'>') => {
                out.push((Tok::Arrow, i..i + 2));
                i += 2;
            }
            b'-' | b'0'..=b'9' => {
                let neg = c == b'-';
                if neg {
                    i += 1;
                    if !b.get(i).is_some_and(u8::is_ascii_digit) {
                        return Err(Diag::new(start..i, "unexpected `-`", "expected a number after it"));
                    }
                }
                let (val, end) = if b[i..].starts_with(b"0x") {
                    let s = i + 2;
                    let mut e = s;
                    while e < b.len() && b[e].is_ascii_hexdigit() {
                        e += 1;
                    }
                    let v = i64::from_str_radix(&src[s..e], 16)
                        .map_err(|_| Diag::new(start..e, "bad hex number", "expected digits after `0x`"))?;
                    (v, e)
                } else {
                    let mut e = i;
                    while e < b.len() && b[e].is_ascii_digit() {
                        e += 1;
                    }
                    let v = src[i..e]
                        .parse::<i64>()
                        .map_err(|_| Diag::new(start..e, "number too large", "this doesn't fit"))?;
                    (v, e)
                };
                i = end;
                let mut ue = i;
                while ue < b.len() && (is_ident(b[ue]) || b[ue] == b'%') {
                    ue += 1;
                }
                let unit = match &src[i..ue] {
                    "" => Unit::None,
                    "ms" => Unit::Ms,
                    "s" => Unit::S,
                    "%" => Unit::Pct,
                    u => {
                        return Err(Diag::new(start..ue, format!("unknown unit `{u}`"), "not a unit")
                            .help("durations are written like `200ms` or `3s`, percentages like `63%`"))
                    }
                };
                out.push((Tok::Num(if neg { -val } else { val }, unit), start..ue));
                i = ue;
            }
            b'"' => {
                i += 1;
                let mut s = Vec::new();
                loop {
                    match b.get(i) {
                        None | Some(b'\n') => {
                            return Err(Diag::new(start..i, "unterminated string", "this string never ends")
                                .help("close it with `\"` on the same line"))
                        }
                        Some(b'"') => {
                            i += 1;
                            break;
                        }
                        Some(b'\\') => {
                            let e = match b.get(i + 1) {
                                Some(b'n') => b'\n',
                                Some(b't') => b'\t',
                                Some(b'"') => b'"',
                                Some(b'\\') => b'\\',
                                _ => {
                                    return Err(Diag::new(i..i + 2, "unknown escape", "not an escape")
                                        .help("use \\n, \\t, \\\" or \\\\"))
                                }
                            };
                            s.push(e);
                            i += 2;
                        }
                        Some(&ch) if ch.is_ascii() => {
                            s.push(ch);
                            i += 1;
                        }
                        Some(_) => {
                            let len = src[i..].chars().next().map_or(1, char::len_utf8);
                            return Err(Diag::new(i..i + len, "only ASCII can be typed", "not ASCII")
                                .help("the macropad types with a US keyboard layout"));
                        }
                    }
                }
                out.push((Tok::Str(s), start..i));
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                while i < b.len() && is_ident(b[i]) {
                    i += 1;
                }
                out.push((Tok::Ident(src[start..i].to_string()), start..i));
            }
            _ => {
                let len = src[i..].chars().next().map_or(1, char::len_utf8);
                return Err(Diag::new(
                    i..i + len,
                    format!("unexpected `{}`", &src[i..i + len]),
                    "not part of the language",
                ));
            }
        }
    }
    Ok(out)
}
