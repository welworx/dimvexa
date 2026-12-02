// SPDX-License-Identifier: MIT OR Apache-2.0
//! What a tool accepts: one table drives both the `inputSchema` the client sees and the check
//! the server runs before the call, so the two cannot differ (ADR-034).
// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

use crate::json::{Value, quote, quote_list};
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
}

/// One argument of a tool.
#[derive(Debug)]
pub struct Param {
    pub name: &'static str,
    pub kind: Kind,
    pub required: bool,
    /// If not empty, the only values accepted.
    pub one_of: &'static [&'static str],
    /// The longest text, in characters (each item for a list).
    pub max_chars: usize,
    /// The most items of a list.
    pub max_items: usize,
    pub doc: &'static str,
}

/// A tool: its name and arguments (the description is built at run time from the data).
#[derive(Debug)]
pub struct ToolSpec {
    pub name: &'static str,
    pub title: &'static str,
    pub params: &'static [Param],
}

impl ToolSpec {
    /// The JSON Schema (2020-12) of the arguments.
    pub fn input_schema(&self) -> String {
        let props: Vec<String> = self
            .params
            .iter()
            .map(|p| format!("{}:{}", quote(p.name), p.schema()))
            .collect();
        let required: Vec<&str> = self
            .params
            .iter()
            .filter(|p| p.required)
            .map(|p| p.name)
            .collect();
        format!(
            "{{\"type\":\"object\",\"properties\":{{{}}},\"required\":{},\"additionalProperties\":false}}",
            props.join(","),
            quote_list(&required)
        )
    }

    /// Checks the arguments against the table.
    ///
    /// # Errors
    ///
    /// A sentence that names the argument and what is wrong with it.
    pub fn check(&self, args: &Value) -> Result<(), String> {
        let members = args
            .as_object()
            .ok_or_else(|| "the arguments must be an object".to_string())?;
        for (key, value) in members {
            let Some(param) = self.params.iter().find(|p| p.name == key) else {
                let names: Vec<&str> = self.params.iter().map(|p| p.name).collect();
                return Err(format!(
                    "unknown argument `{}`; the arguments are: {}",
                    shorten(key),
                    names.join(", ")
                ));
            };
            param.check(value)?;
        }
        for param in self.params.iter().filter(|p| p.required) {
            if args.get(param.name).is_none() {
                return Err(format!("missing required argument `{}`", param.name));
            }
        }
        Ok(())
    }
}

impl Param {
    fn schema(&self) -> String {
        let ty = match self.kind {
            Kind::Text => "\"type\":\"string\"".to_string(),
            Kind::TextOrNumber => "\"type\":[\"string\",\"number\"]".to_string(),
            Kind::TextList => format!(
                "\"type\":\"array\",\"maxItems\":{},\"items\":{{\"type\":\"string\",\"maxLength\":{}}}",
                self.max_items, self.max_chars
            ),
        };
        let mut s = format!("{{{ty}");
        if !matches!(self.kind, Kind::TextList) {
            let _ = write!(s, ",\"maxLength\":{}", self.max_chars);
        }
        if !self.one_of.is_empty() {
            let _ = write!(s, ",\"enum\":{}", quote_list(self.one_of));
        }
        let _ = write!(s, ",\"description\":{}}}", quote(self.doc));
        s
    }

    fn check(&self, value: &Value) -> Result<(), String> {
        match (self.kind, value) {
            (Kind::Text, Value::String(s))
            | (Kind::TextOrNumber, Value::String(s) | Value::Number(s)) => self.check_text(s),
            (Kind::TextList, Value::Array(items)) => {
                if items.len() > self.max_items {
                    return Err(format!(
                        "`{}` has more than {} items",
                        self.name, self.max_items
                    ));
                }
                for item in items {
                    let Value::String(s) = item else {
                        return Err(format!("`{}` must be a list of strings", self.name));
                    };
                    self.check_text(s)?;
                }
                Ok(())
            }
            (Kind::Text, _) => Err(format!("`{}` must be a string", self.name)),
            (Kind::TextOrNumber, _) => Err(format!("`{}` must be a string or a number", self.name)),
            (Kind::TextList, _) => Err(format!("`{}` must be a list of strings", self.name)),
        }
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
        ],
    };

    fn check(s: &str) -> Result<(), String> {
        SPEC.check(&parse(s).unwrap())
    }

    #[test]
    fn accepts_valid_arguments() {
        assert!(check(r#"{"a":"1"}"#).is_ok());
        assert!(check(r#"{"a":12,"m":"x","l":["ab","c"]}"#).is_ok());
    }

    #[test]
    fn names_the_problem() {
        assert!(
            check("{}")
                .unwrap_err()
                .contains("missing required argument `a`")
        );
        assert!(
            check(r#"{"a":"1","q":1}"#)
                .unwrap_err()
                .contains("unknown argument `q`")
        );
        assert!(
            check(r#"{"a":true}"#)
                .unwrap_err()
                .contains("`a` must be a string or a number")
        );
        assert!(
            check(r#"{"a":"12345"}"#)
                .unwrap_err()
                .contains("longer than 4")
        );
        assert!(
            check(r#"{"a":"1","m":"z"}"#)
                .unwrap_err()
                .contains("one of: x, y")
        );
        assert!(
            check(r#"{"a":"1","l":["a","b","c"]}"#)
                .unwrap_err()
                .contains("more than 2 items")
        );
        assert!(
            check(r#"{"a":"1","l":[1]}"#)
                .unwrap_err()
                .contains("list of strings")
        );
        assert!(check("[]").unwrap_err().contains("must be an object"));
    }

    #[test]
    fn the_schema_is_valid_json_and_matches_the_table() {
        let schema = parse(&SPEC.input_schema()).unwrap();
        assert_eq!(
            schema.get("additionalProperties"),
            Some(&Value::Bool(false))
        );
        let props = schema.get("properties").unwrap().as_object().unwrap();
        assert_eq!(props.len(), 3);
        assert_eq!(schema.get("required").unwrap().to_json(), "[\"a\"]");
    }
}
