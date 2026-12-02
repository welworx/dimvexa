// SPDX-License-Identifier: MIT OR Apache-2.0
//! A small, strict JSON reader and the string escaper (ADR-034).
//!
//! The input is untrusted: a line from an LLM client. The reader refuses what it does not
//! understand (trailing commas, duplicate keys, lone surrogates, control characters in strings,
//! leading zeros) and caps the nesting, the members of an object, the items of an array and the
//! length of a number, so no input makes it allocate or loop in proportion to something the
//! input only names. A number is kept as its source text: nothing passes through `f64`.
// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

use std::fmt::Write as _;

/// The deepest nesting accepted.
pub const MAX_DEPTH: usize = 32;
/// The most members of one object.
const MAX_MEMBERS: usize = 256;
/// The most items of one array.
const MAX_ITEMS: usize = 10_000;
/// The longest number, in characters.
const MAX_NUMBER_CHARS: usize = 64;

/// A parsed JSON value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Null,
    Bool(bool),
    /// A number, as written.
    Number(String),
    String(String),
    Array(Vec<Self>),
    Object(Vec<(String, Self)>),
}

impl Value {
    /// The member `key` of an object.
    pub fn get(&self, key: &str) -> Option<&Self> {
        match self {
            Self::Object(members) => members.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The text of a string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }

    /// The members of an object.
    pub fn as_object(&self) -> Option<&[(String, Self)]> {
        match self {
            Self::Object(members) => Some(members),
            _ => None,
        }
    }

    /// The items of an array.
    pub fn as_array(&self) -> Option<&[Self]> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }

    /// Compact JSON text (used to echo a request id).
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.write_into(&mut out);
        out
    }

    fn write_into(&self, out: &mut String) {
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Self::Number(n) => out.push_str(n),
            Self::String(s) => out.push_str(&quote(s)),
            Self::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write_into(out);
                }
                out.push(']');
            }
            Self::Object(members) => {
                out.push('{');
                for (i, (k, v)) in members.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&quote(k));
                    out.push(':');
                    v.write_into(out);
                }
                out.push('}');
            }
        }
    }
}

/// Escapes a string as a JSON string literal, quotes included.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len().saturating_add(2));
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A JSON array of string literals.
pub fn quote_list<S: AsRef<str>>(items: &[S]) -> String {
    let parts: Vec<String> = items.iter().map(|s| quote(s.as_ref())).collect();
    format!("[{}]", parts.join(","))
}

/// Parses one JSON value that fills the whole text.
///
/// # Errors
///
/// A message that names the problem and the character position.
pub fn parse(text: &str) -> Result<Value, String> {
    let mut p = Parser {
        chars: text.chars().collect(),
        pos: 0,
    };
    p.skip_ws();
    let value = p.value(0)?;
    p.skip_ws();
    if p.peek().is_some() {
        return p.fail("trailing characters after the value");
    }
    Ok(value)
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    const fn advance(&mut self) {
        self.pos = self.pos.saturating_add(1);
    }

    fn fail<T>(&self, what: &str) -> Result<T, String> {
        Err(format!("{what} at character {}", self.pos))
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.advance();
        }
    }

    fn expect(&mut self, want: char) -> Result<(), String> {
        if self.peek() == Some(want) {
            self.advance();
            Ok(())
        } else {
            self.fail(&format!("expected '{want}'"))
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value, String> {
        if depth > MAX_DEPTH {
            return self.fail(&format!("nesting deeper than {MAX_DEPTH}"));
        }
        match self.peek() {
            Some('{') => self.object(depth),
            Some('[') => self.array(depth),
            Some('"') => {
                self.advance();
                self.string().map(Value::String)
            }
            Some('t') => self.literal("true", Value::Bool(true)),
            Some('f') => self.literal("false", Value::Bool(false)),
            Some('n') => self.literal("null", Value::Null),
            Some('-' | '0'..='9') => self.number(),
            Some(_) => self.fail("unexpected character"),
            None => self.fail("unexpected end of input"),
        }
    }

    fn literal(&mut self, word: &str, value: Value) -> Result<Value, String> {
        for want in word.chars() {
            self.expect(want)?;
        }
        Ok(value)
    }

    fn object(&mut self, depth: usize) -> Result<Value, String> {
        self.expect('{')?;
        let mut members: Vec<(String, Value)> = Vec::new();
        self.skip_ws();
        if self.peek() == Some('}') {
            self.advance();
            return Ok(Value::Object(members));
        }
        loop {
            self.skip_ws();
            self.expect('"')?;
            let key = self.string()?;
            if members.iter().any(|(k, _)| *k == key) {
                return self.fail("duplicate key");
            }
            if members.len() >= MAX_MEMBERS {
                return self.fail(&format!("more than {MAX_MEMBERS} members in an object"));
            }
            self.skip_ws();
            self.expect(':')?;
            self.skip_ws();
            let value = self.value(depth.saturating_add(1))?;
            members.push((key, value));
            self.skip_ws();
            match self.peek() {
                Some(',') => self.advance(),
                Some('}') => {
                    self.advance();
                    return Ok(Value::Object(members));
                }
                _ => return self.fail("expected ',' or '}'"),
            }
        }
    }

    fn array(&mut self, depth: usize) -> Result<Value, String> {
        self.expect('[')?;
        let mut items: Vec<Value> = Vec::new();
        self.skip_ws();
        if self.peek() == Some(']') {
            self.advance();
            return Ok(Value::Array(items));
        }
        loop {
            self.skip_ws();
            if items.len() >= MAX_ITEMS {
                return self.fail(&format!("more than {MAX_ITEMS} items in an array"));
            }
            items.push(self.value(depth.saturating_add(1))?);
            self.skip_ws();
            match self.peek() {
                Some(',') => self.advance(),
                Some(']') => {
                    self.advance();
                    return Ok(Value::Array(items));
                }
                _ => return self.fail("expected ',' or ']'"),
            }
        }
    }

    /// Reads a string whose opening quote is already consumed.
    fn string(&mut self) -> Result<String, String> {
        let mut out = String::new();
        loop {
            let Some(c) = self.peek() else {
                return self.fail("unterminated string");
            };
            self.advance();
            match c {
                '"' => return Ok(out),
                '\\' => {
                    let escape = self.peek();
                    self.advance();
                    match escape {
                        Some('"') => out.push('"'),
                        Some('\\') => out.push('\\'),
                        Some('/') => out.push('/'),
                        Some('b') => out.push('\u{8}'),
                        Some('f') => out.push('\u{c}'),
                        Some('n') => out.push('\n'),
                        Some('r') => out.push('\r'),
                        Some('t') => out.push('\t'),
                        Some('u') => out.push(self.unicode_escape()?),
                        _ => return self.fail("invalid escape"),
                    }
                }
                c if u32::from(c) < 0x20 => return self.fail("control character in a string"),
                c => out.push(c),
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let mut acc: u32 = 0;
        for _ in 0..4 {
            let Some(d) = self.peek().and_then(|c| c.to_digit(16)) else {
                return self.fail("invalid \\u escape");
            };
            self.advance();
            acc = acc.saturating_mul(16).saturating_add(d);
        }
        Ok(acc)
    }

    /// After `\u`: one code unit, or a high and a low surrogate that make one character.
    fn unicode_escape(&mut self) -> Result<char, String> {
        let first = self.hex4()?;
        let code = match first {
            0xD800..=0xDBFF => {
                self.expect('\\')?;
                self.expect('u')?;
                let second = self.hex4()?;
                if !(0xDC00..=0xDFFF).contains(&second) {
                    return self.fail("a high surrogate needs a low surrogate");
                }
                0x1_0000_u32
                    .saturating_add(first.saturating_sub(0xD800).saturating_mul(0x400))
                    .saturating_add(second.saturating_sub(0xDC00))
            }
            0xDC00..=0xDFFF => return self.fail("lone low surrogate"),
            _ => first,
        };
        char::from_u32(code).map_or_else(|| self.fail("invalid character"), Ok)
    }

    fn digits(&mut self) -> usize {
        let mut count = 0usize;
        while matches!(self.peek(), Some('0'..='9')) {
            self.advance();
            count = count.saturating_add(1);
        }
        count
    }

    fn number(&mut self) -> Result<Value, String> {
        let start = self.pos;
        if self.peek() == Some('-') {
            self.advance();
        }
        match self.peek() {
            Some('0') => self.advance(),
            Some('1'..='9') => {
                self.digits();
            }
            _ => return self.fail("invalid number"),
        }
        if self.peek() == Some('.') {
            self.advance();
            if self.digits() == 0 {
                return self.fail("digits expected after '.'");
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            self.advance();
            if matches!(self.peek(), Some('+' | '-')) {
                self.advance();
            }
            if self.digits() == 0 {
                return self.fail("digits expected in the exponent");
            }
        }
        let text: String = self
            .chars
            .get(start..self.pos)
            .map(|s| s.iter().collect())
            .unwrap_or_default();
        if text.chars().count() > MAX_NUMBER_CHARS {
            return self.fail(&format!("number longer than {MAX_NUMBER_CHARS} characters"));
        }
        Ok(Value::Number(text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_json_types() {
        let v =
            parse(r#"{"a":[1,-2.5e3,"x\n\u00e9\ud83d\ude00",true,false,null],"b":{}}"#).unwrap();
        let a = v.get("a").unwrap().as_array().unwrap();
        assert_eq!(a.len(), 6);
        assert_eq!(a[1], Value::Number("-2.5e3".into()));
        assert_eq!(a[2].as_str(), Some("x\né😀"));
        assert_eq!(v.get("b"), Some(&Value::Object(Vec::new())));
    }

    #[test]
    fn a_number_stays_its_text() {
        let v = parse("0.1000000000000000055511151231257827").unwrap();
        assert_eq!(
            v,
            Value::Number("0.1000000000000000055511151231257827".into())
        );
    }

    #[test]
    fn refuses_what_it_does_not_understand() {
        for bad in [
            "",
            " ",
            "{",
            "[1,]",
            "{\"a\":1,}",
            "{\"a\":1,\"a\":2}",
            "01",
            "1.",
            "-",
            "1e",
            "+1",
            "\"a",
            "\"\\x\"",
            "\"\\ud800\"",
            "\"\\udc00\"",
            "\"\\ud800\\u0041\"",
            "\"a\u{1}b\"",
            "True",
            "nul",
            "[1] 2",
            "{'a':1}",
            "NaN",
            "Infinity",
            "\"\\u12\"",
        ] {
            assert!(parse(bad).is_err(), "should refuse {bad:?}");
        }
    }

    #[test]
    fn caps_nesting_members_items_and_numbers() {
        let deep = format!("{}{}", "[".repeat(MAX_DEPTH + 2), "]".repeat(MAX_DEPTH + 2));
        assert!(parse(&deep).is_err());
        let ok = format!("{}{}", "[".repeat(MAX_DEPTH), "]".repeat(MAX_DEPTH));
        assert!(parse(&ok).is_ok());
        let members: Vec<String> = (0..=MAX_MEMBERS).map(|i| format!("\"k{i}\":0")).collect();
        assert!(parse(&format!("{{{}}}", members.join(","))).is_err());
        let items = vec!["0"; MAX_ITEMS + 1].join(",");
        assert!(parse(&format!("[{items}]")).is_err());
        assert!(parse(&"9".repeat(MAX_NUMBER_CHARS + 1)).is_err());
    }

    #[test]
    fn quote_round_trips_and_escapes_controls() {
        let s = "a\"b\\c\n\t\u{1}é";
        let q = quote(s);
        assert!(!q.contains('\n'));
        assert_eq!(parse(&q).unwrap().as_str(), Some(s));
    }

    #[test]
    fn to_json_echoes_an_id() {
        assert_eq!(parse("\"abc\"").unwrap().to_json(), "\"abc\"");
        assert_eq!(parse("17").unwrap().to_json(), "17");
        assert_eq!(
            parse("[1,{\"a\":null}]").unwrap().to_json(),
            "[1,{\"a\":null}]"
        );
    }
}
