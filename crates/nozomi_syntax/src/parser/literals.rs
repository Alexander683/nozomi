//! Numbers and texts, with the `#{…}` holes in them.

use super::tokens::{layout, Tok, K};
use super::{PResult, Parser};
use crate::ast::*;

impl Parser<'_> {
    pub(super) fn literal(&mut self, t: Tok) -> PResult<ExprKind> {
        let text = &self.src[t.span.clone()];
        let first = text.as_bytes()[0];
        let quotes = text.bytes().filter(|b| matches!(b, b'"' | b'\'')).count();
        if quotes == 1 {
            return Err(()); // the lexer has said that it isn't closed
        }
        if first == b'"' {
            return Ok(ExprKind::Str(self.string_parts(t.span.start + 1, t.span.end - 1, true)?));
        }
        if text.starts_with("r\"") {
            return Ok(ExprKind::Str(vec![StrPart::Text(text[2..text.len() - 1].to_string())]));
        }
        if text.starts_with("b\"") {
            let parts = self.string_parts(t.span.start + 2, t.span.end - 1, true)?;
            let mut bytes = Vec::new();
            for p in parts {
                if let StrPart::Text(s) = p {
                    bytes.extend(s.bytes());
                }
            }
            return Ok(ExprKind::Bytes(bytes));
        }
        if first == b'\'' {
            let inner = &text[1..text.len() - 1];
            let s = unescape(inner).map_err(|m| self.error(t.span.clone(), m))?;
            let mut chars = s.chars();
            let c = chars.next().unwrap_or('\0');
            return Ok(ExprKind::Char(c));
        }
        // A number. Strip `_` separators and a type suffix (`0_u32`, D44).
        let mut digits = String::new();
        let bytes: Vec<char> = text.chars().collect();
        let mut i = 0;
        let (radix, skip) = if text.starts_with("0x") || text.starts_with("0X") {
            (16, 2)
        } else if text.starts_with("0b")
            && text.len() > 2
            && text[2..].chars().all(|c| c == '0' || c == '1' || c == '_' || c.is_ascii_alphabetic())
        {
            (2, 2)
        } else if text.starts_with("0o") {
            (8, 2)
        } else {
            (10, 0)
        };
        i += skip;
        let mut float = false;
        while i < bytes.len() {
            let c = bytes[i];
            if c == '_' {
                if i + 1 < bytes.len()
                    && bytes[i + 1].is_ascii_alphabetic()
                    && (radix != 16
                        || !bytes[i + 1].is_ascii_hexdigit()
                        || bytes[i + 1] == 'u'
                        || bytes[i + 1] == 'i'
                        || bytes[i + 1] == 'f')
                {
                    // suffix
                    if bytes[i + 1] == 'f' {
                        float = true;
                    }
                    break;
                }
                i += 1;
                continue;
            }
            if radix == 10
                && (c == '.'
                    || c == 'e'
                    || c == 'E'
                    || ((c == '-' || c == '+') && i > 0 && matches!(bytes[i - 1], 'e' | 'E')))
            {
                float = true;
                digits.push(c);
                i += 1;
                continue;
            }
            if c.is_digit(radix) {
                digits.push(c);
                i += 1;
                continue;
            }
            break;
        }
        if float {
            match digits.parse::<f64>() {
                Ok(f) => Ok(ExprKind::Float(f)),
                Err(_) => {
                    self.error(t.span.clone(), format!("`{text}` is not a number"));
                    Err(())
                }
            }
        } else {
            match i128::from_str_radix(&digits, radix) {
                Ok(n) => Ok(ExprKind::Int(n)),
                Err(_) => {
                    self.error(t.span.clone(), format!("`{text}` is not a number"));
                    Err(())
                }
            }
        }
    }

    /// The text between a string's quotes, with `#{expr:spec}` holes.
    pub(super) fn string_parts(&mut self, start: usize, end: usize, escapes: bool) -> PResult<Vec<StrPart>> {
        if end < start {
            return Err(()); // a lone quote
        }
        let s = &self.src[start..end];
        let bytes = s.as_bytes();
        let mut parts = Vec::new();
        let mut text = String::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'\\' && escapes {
                let len = s[i + 1..].chars().next().map(|c| c.len_utf8()).unwrap_or(0);
                let mut esc_end = i + 1 + len;
                if s[i + 1..].starts_with("u{") {
                    esc_end = s[i..].find('}').map(|p| i + p + 1).unwrap_or(bytes.len());
                }
                match unescape(&s[i..esc_end]) {
                    Ok(u) => text.push_str(&u),
                    Err(m) => self.error(start + i..start + esc_end, m),
                }
                i = esc_end;
                continue;
            }
            if bytes[i] == b'#' && i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                // Find the matching `}`.
                let hole_start = i + 2;
                let mut depth = 1;
                let mut j = hole_start;
                let mut in_str = false;
                while j < bytes.len() {
                    match bytes[j] {
                        b'"' => in_str = !in_str,
                        b'{' if !in_str => depth += 1,
                        b'}' if !in_str => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    j += 1;
                }
                if j >= bytes.len() {
                    self.error(start + i..end, "unclosed `#{` in string");
                    return Err(());
                }
                let inner = &s[hole_start..j];
                let (expr_text, spec) = split_spec(inner);
                if !text.is_empty() {
                    parts.push(StrPart::Text(std::mem::take(&mut text)));
                }
                let expr = self.sub_expr(start + hole_start, start + hole_start + expr_text.len())?;
                parts.push(StrPart::Hole { expr, spec: spec.map(|s| s.to_string()) });
                i = j + 1;
                continue;
            }
            let c = s[i..].chars().next().unwrap();
            text.push(c);
            i += c.len_utf8();
        }
        if !text.is_empty() || parts.is_empty() {
            parts.push(StrPart::Text(text));
        }
        Ok(parts)
    }

    /// Parse the expression in `src[start..end]` (a string hole).
    pub(super) fn sub_expr(&mut self, start: usize, end: usize) -> PResult<Expr> {
        let mut errors = Vec::new();
        let mut toks = layout(&self.src[start..end], start, &mut errors);
        // A hole is one line: drop the layout's line events before EOF.
        toks.retain(|t| !matches!(t.kind, K::Newline | K::Indent | K::Dedent));
        let mut p = Parser::new(self.src, toks, errors);
        let e = p.expr();
        if e.is_ok() && p.kind() != K::Eof {
            let _ = p.error_here("expected the end of the hole");
        }
        self.errors.append(&mut p.errors);
        e
    }
}

/// `n:>5` → (`n`, `>5`). A spec is the text after the last `:` when it
/// looks like one: alignment, width, precision, `?`.
fn split_spec(inner: &str) -> (&str, Option<&str>) {
    if let Some(pos) = inner.rfind(':') {
        let spec = &inner[pos + 1..];
        let looks = !spec.is_empty()
            && spec.chars().all(|c| {
                c.is_ascii_digit()
                    || matches!(c, '<' | '>' | '^' | '.' | '?' | 'x' | 'X' | 'b' | 'o' | 'e' | '+' | '#' | '0')
            });
        if looks && !inner[..pos].ends_with(':') {
            return (&inner[..pos], Some(spec));
        }
    }
    (inner, None)
}

fn unescape(s: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('\'') => out.push('\''),
            Some('#') => out.push('#'),
            Some('u') => {
                let rest: String = chars.by_ref().take_while(|&c| c != '}').collect();
                let hex = rest.trim_start_matches('{');
                let n = u32::from_str_radix(hex, 16).map_err(|_| format!("bad escape `\\u{rest}}}`"))?;
                out.push(char::from_u32(n).ok_or("bad unicode escape")?);
            }
            Some(other) => return Err(format!("unknown escape `\\{other}`")),
            None => return Err("a string ends in `\\`".into()),
        }
    }
    Ok(out)
}
