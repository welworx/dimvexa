// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a tool accepts: one table drives both the `inputSchema` the client sees and the check
//! the server runs before the call, so the two cannot differ (ADR-034).
// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

use crate::json::Value;
use dimvexa_ops::json::{json_list, json_string};
use std::fmt::Write as _;

/// The kind of an argument.
#[derive(Debug, Clone, Copy)]
pub enum Kind {
    /// A string.
    Text,
    /// A string or a JSON number (kept as its text, so no value passes through `f64`).
    TextOrNumber,
    /// An array of strings.
    TextList,
    /// `true` or `false`.
    Flag,
    /// An object whose values are strings or numbers (names to values).
    TextMap,
    /// An array of objects with these arguments.
    Objects(&'static [Param]),
    /// A whole number from `min` to `max`, as a JSON number or a string of digits.
    Integer { min: u32, max: u32 },
}

/// One argument of a tool.
#[derive(Debug)]
pub struct Param {
    pub name: &'static str,
    pub kind: Kind,
    pub required: bool,
    /// If not empty, the only values accepted.
    pub one_of: &'static [&'static str],
    /// The longest text, in characters (each item or value for a list or a map).
    pub max_chars: usize,
    /// The most items of a list, members of a map or objects of a list of objects.
    pub max_items: usize,
    pub doc: &'static str,
}

/// A tool: its name, title and arguments (the description is built at run time from the data).
#[derive(Debug)]
pub struct ToolSpec {
    pub name: &'static str,
    pub title: &'static str,
    pub params: &'static [Param],
}

/// The longest name in a map of names to values.
const MAX_KEY_CHARS: usize = 64;

impl ToolSpec {
    /// The JSON Schema (2020-12) of the arguments.
    pub fn input_schema(&self) -> String {
        object_schema(self.params)
    }

    /// Checks the arguments against the table.
    ///
    /// # Errors
    ///
    /// A sentence that names the argument and what is wrong with it.
    pub fn check(&self, args: &Value) -> Result<(), String> {
        check_object(self.params, args)
    }
}

fn object_schema(params: &[Param]) -> String {
    let props: Vec<String> = params
        .iter()
        .map(|p| format!("{}:{}", json_string(p.name), p.schema()))
        .collect();
    let required: Vec<&str> = params
        .iter()
        .filter(|p| p.required)
        .map(|p| p.name)
        .collect();
    format!(
        "{{\"type\":\"object\",\"properties\":{{{}}},\"required\":{},\"additionalProperties\":false}}",
        props.join(","),
        json_list(&required)
    )
}

fn check_object(params: &[Param], args: &Value) -> Result<(), String> {
    let members = args
        .as_object()
        .ok_or_else(|| "the arguments must be an object".to_string())?;
    for (key, value) in members {
        let Some(param) = params.iter().find(|p| p.name == key) else {
            let names: Vec<&str> = params.iter().map(|p| p.name).collect();
            return Err(format!(
                "unknown argument `{}`; the arguments are: {}",
                shorten(key),
                names.join(", ")
            ));
        };
        param.check(value)?;
    }
    for param in params.iter().filter(|p| p.required) {
        if args.get(param.name).is_none() {
            return Err(format!("missing required argument `{}`", param.name));
        }
    }
    Ok(())
}

impl Param {
    fn schema(&self) -> String {
        let mut s = match self.kind {
            Kind::Text => format!("{{\"type\":\"string\",\"maxLength\":{}", self.max_chars),
            Kind::TextOrNumber => format!(
                "{{\"type\":[\"string\",\"number\"],\"maxLength\":{}",
                self.max_chars
            ),
            Kind::Flag => "{\"type\":\"boolean\"".to_string(),
            Kind::Integer { min, max } => {
                format!("{{\"type\":\"integer\",\"minimum\":{min},\"maximum\":{max}")
            }
            Kind::TextList => format!(
                "{{\"type\":\"array\",\"maxItems\":{},\"items\":{{\"type\":\"string\",\"maxLength\":{}}}",
                self.max_items, self.max_chars
            ),
            Kind::TextMap => format!(
                "{{\"type\":\"object\",\"maxProperties\":{},\"propertyNames\":{{\"maxLength\":{MAX_KEY_CHARS}}},\"additionalProperties\":{{\"type\":[\"string\",\"number\"],\"maxLength\":{}}}",
                self.max_items, self.max_chars
            ),
            Kind::Objects(items) => format!(
                "{{\"type\":\"array\",\"maxItems\":{},\"items\":{}",
                self.max_items,
                object_schema(items)
            ),
        };
        if !self.one_of.is_empty() {
            let _ = write!(s, ",\"enum\":{}", json_list(self.one_of));
        }
        let _ = write!(s, ",\"description\":{}}}", json_string(self.doc));
        s
    }

    fn check(&self, value: &Value) -> Result<(), String> {
        let name = self.name;
        match (self.kind, value) {
            (Kind::Text, Value::String(s))
            | (Kind::TextOrNumber, Value::String(s) | Value::Number(s)) => self.check_text(s),
            (Kind::Flag, Value::Bool(_)) => Ok(()),
            (Kind::Integer { min, max }, Value::Number(s) | Value::String(s)) => {
                // digits only: no sign, no fraction, no exponent
                let digits = !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
                digits
                    .then(|| s.parse::<u32>().ok())
                    .flatten()
                    .filter(|n| (min..=max).contains(n))
                    .map(|_| ())
                    .ok_or_else(|| format!("`{name}` must be an integer from {min} to {max}"))
            }
            (Kind::TextList, Value::Array(items)) => {
                self.check_count(items.len())?;
                for item in items {
                    let Value::String(s) = item else {
                        return Err(format!("`{name}` must be a list of strings"));
                    };
                    self.check_text(s)?;
                }
                Ok(())
            }
            (Kind::TextMap, Value::Object(members)) => {
                self.check_count(members.len())?;
                for (key, v) in members {
                    if key.chars().count() > MAX_KEY_CHARS {
                        return Err(format!(
                            "a name in `{name}` is longer than {MAX_KEY_CHARS} characters"
                        ));
                    }
                    let (Value::String(s) | Value::Number(s)) = v else {
                        return Err(format!(
                            "`{name}` must map names to strings or numbers; `{}` does not",
                            shorten(key)
                        ));
                    };
                    self.check_text(s)?;
                }
                Ok(())
            }
            (Kind::Objects(params), Value::Array(items)) => {
                self.check_count(items.len())?;
                for (i, item) in items.iter().enumerate() {
                    check_object(params, item).map_err(|e| format!("`{name}[{i}]`: {e}"))?;
                }
                Ok(())
            }
            (Kind::Text, _) => Err(format!("`{name}` must be a string")),
            (Kind::TextOrNumber, _) => Err(format!("`{name}` must be a string or a number")),
            (Kind::Flag, _) => Err(format!("`{name}` must be true or false")),
            (Kind::Integer { min, max }, _) => {
                Err(format!("`{name}` must be an integer from {min} to {max}"))
            }
            (Kind::TextList, _) => Err(format!("`{name}` must be a list of strings")),
            (Kind::TextMap, _) => Err(format!("`{name}` must be an object of names to values")),
            (Kind::Objects(_), _) => Err(format!("`{name}` must be a list of objects")),
        }
    }

    fn check_count(&self, n: usize) -> Result<(), String> {
        if n > self.max_items {
            return Err(format!(
                "`{}` has more than {} entries",
                self.name, self.max_items
            ));
        }
        Ok(())
    }

    fn check_text(&self, text: &str) -> Result<(), String> {
        if text.chars().count() > self.max_chars {
            return Err(format!(
                "`{}` is longer than {} characters",
                self.name, self.max_chars
            ));
        }
        if !self.one_of.is_empty() && !self.one_of.contains(&text) {
            return Err(format!(
                "`{}` must be one of: {}",
                self.name,
                self.one_of.join(", ")
            ));
        }
        Ok(())
    }
}

/// A name from the client, cut so an error message stays short.
fn shorten(s: &str) -> String {
    let mut out: String = s.chars().take(40).collect();
    if s.chars().count() > 40 {
        out.push_str("...");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;

    const ITEM: &[Param] = &[Param {
        name: "x",
        kind: Kind::Text,
        required: true,
        one_of: &[],
        max_chars: 3,
        max_items: 0,
        doc: "x",
    }];

    const SPEC: ToolSpec = ToolSpec {
        name: "t",
        title: "T",
        params: &[
            Param {
                name: "a",
                kind: Kind::TextOrNumber,
                required: true,
                one_of: &[],
                max_chars: 4,
                max_items: 0,
                doc: "a",
            },
            Param {
                name: "m",
                kind: Kind::Text,
                required: false,
                one_of: &["x", "y"],
                max_chars: 4,
                max_items: 0,
                doc: "m",
            },
            Param {
                name: "l",
                kind: Kind::TextList,
                required: false,
                one_of: &[],
                max_chars: 3,
                max_items: 2,
                doc: "l",
            },
            Param {
                name: "f",
                kind: Kind::Flag,
                required: false,
                one_of: &[],
                max_chars: 0,
                max_items: 0,
                doc: "f",
            },
            Param {
                name: "map",
                kind: Kind::TextMap,
                required: false,
                one_of: &[],
                max_chars: 3,
                max_items: 2,
                doc: "map",
            },
            Param {
                name: "n",
                kind: Kind::Integer { min: 1, max: 5 },
                required: false,
                one_of: &[],
                max_chars: 0,
                max_items: 0,
                doc: "n",
            },
            Param {
                name: "items",
                kind: Kind::Objects(ITEM),
                required: false,
                one_of: &[],
                max_chars: 0,
                max_items: 2,
                doc: "items",
            },
        ],
    };

    fn check(s: &str) -> Result<(), String> {
        SPEC.check(&parse(s).unwrap())
    }

    #[test]
    fn accepts_valid_arguments() {
        assert!(check(r#"{"a":"1"}"#).is_ok());
        assert!(check(r#"{"a":12,"m":"x","l":["ab","c"],"f":true}"#).is_ok());
        assert!(check(r#"{"a":"1","map":{"dp":"5","q":1},"items":[{"x":"a"},{"x":"b"}]}"#).is_ok());
        assert!(check(r#"{"a":"1","n":3}"#).is_ok());
        assert!(check(r#"{"a":"1","n":"5"}"#).is_ok());
    }

    #[test]
    fn names_the_problem() {
        let err = |s: &str| check(s).unwrap_err();
        assert!(err("{}").contains("missing required argument `a`"));
        assert!(err(r#"{"a":"1","q":1}"#).contains("unknown argument `q`"));
        assert!(err(r#"{"a":true}"#).contains("`a` must be a string or a number"));
        assert!(err(r#"{"a":"12345"}"#).contains("longer than 4"));
        assert!(err(r#"{"a":"1","m":"z"}"#).contains("one of: x, y"));
        assert!(err(r#"{"a":"1","l":["a","b","c"]}"#).contains("more than 2 entries"));
        assert!(err(r#"{"a":"1","l":[1]}"#).contains("list of strings"));
        assert!(err(r#"{"a":"1","f":"yes"}"#).contains("must be true or false"));
        assert!(
            err(r#"{"a":"1","map":{"a":"1","b":"2","c":"3"}}"#).contains("more than 2 entries")
        );
        assert!(err(r#"{"a":"1","map":{"a":true}}"#).contains("names to strings or numbers"));
        assert!(err(r#"{"a":"1","map":{"a":"abcd"}}"#).contains("longer than 3"));
        assert!(
            err(r#"{"a":"1","items":[{"x":"a"},{}]}"#).contains("`items[1]`: missing required")
        );
        assert!(err(r#"{"a":"1","items":[{"x":"a","y":1}]}"#).contains("unknown argument `y`"));
        assert!(err(r#"{"a":"1","items":[1]}"#).contains("must be an object"));
        assert!(err(r#"{"a":"1","n":0}"#).contains("integer from 1 to 5"));
        assert!(err(r#"{"a":"1","n":"6"}"#).contains("integer from 1 to 5"));
        assert!(err(r#"{"a":"1","n":true}"#).contains("integer from 1 to 5"));
        assert!(err(r#"{"a":"1","n":2.5}"#).contains("integer from 1 to 5"));
        assert!(err(r#"{"a":"1","n":"+3"}"#).contains("integer from 1 to 5"));
        assert!(err(r#"{"a":"1","n":1e0}"#).contains("integer from 1 to 5"));
        assert!(err(r#"{"a":"1","n":""}"#).contains("integer from 1 to 5"));
        assert!(
            err(&format!(
                r#"{{"a":"1","map":{{"{}":"1"}}}}"#,
                "k".repeat(65)
            ))
            .contains("a name in `map`")
        );
        assert!(err("[]").contains("must be an object"));
    }

    #[test]
    fn the_schema_is_valid_json_and_matches_the_table() {
        let schema = parse(&SPEC.input_schema()).unwrap();
        assert_eq!(
            schema.get("additionalProperties"),
            Some(&Value::Bool(false))
        );
        let props = schema.get("properties").unwrap().as_object().unwrap();
        assert_eq!(props.len(), 7);
        assert_eq!(schema.get("required").unwrap().to_json(), "[\"a\"]");
        let items = props
            .iter()
            .find(|(k, _)| k == "items")
            .unwrap()
            .1
            .get("items")
            .unwrap();
        assert_eq!(items.get("required").unwrap().to_json(), "[\"x\"]");
    }
}
