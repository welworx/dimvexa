// SPDX-License-Identifier: MIT OR Apache-2.0
//! What the tools have in common: the failure they report, reading arguments, and the arguments
//! that give a call its own vocabulary (`profiles`, `config`). Nothing here reads a file.
// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

use crate::json::Value;
use crate::spec::{Kind, Param};
use dimvexa::Error;
use dimvexa_config::Config;
use dimvexa_ops::convert::Refusal;
use dimvexa_ops::json::{json_error_object, json_error_with_hint};
use dimvexa_ops::load::{Loaded, ProfileError, bundled_config, load, parse_config};

/// The longest inline config, in bytes.
pub const MAX_CONFIG_BYTES: usize = 64 * 1024;

pub const PROFILES: Param = Param {
    name: "profiles",
    kind: Kind::TextList,
    required: false,
    one_of: &[],
    max_chars: 64,
    max_items: 8,
    doc: "Names of shipped configs that fix ambiguous symbols for this call, for example us-customary or imperial (list_profiles shows them).",
};

pub const CONFIG: Param = Param {
    name: "config",
    kind: Kind::Text,
    required: false,
    one_of: &[],
    max_chars: MAX_CONFIG_BYTES,
    max_items: 0,
    doc: "A config in TOML (at most 64 KiB) for this call only, nothing is stored. [map] mt = \"tonne\" names an existing unit. [[unit]] defines your own: id, base (an existing unit), factor (exact), exactness (\"defined\" or \"measured\") and source. [[constant]] adds a named number (a density), with unit, conditions and source. validate_config checks it.",
};

/// Why a call failed: what the model needs to correct it.
#[derive(Debug)]
pub struct Fail {
    pub code: String,
    pub message: String,
    pub candidates: Vec<String>,
    pub suggestions: Vec<String>,
    /// Free text: what to do next. May change between releases.
    pub hint: Option<String>,
}

impl Fail {
    /// The library's error, with its stable code.
    pub fn lib(e: &Error) -> Self {
        Self {
            code: e.code().to_string(),
            message: e.to_string(),
            candidates: e.candidates().to_vec(),
            suggestions: e.suggestions().to_vec(),
            hint: None,
        }
    }

    /// A problem with the call itself (a name that does not exist, a number out of range).
    pub fn usage(message: String, suggestions: Vec<String>) -> Self {
        Self {
            code: "usage".to_string(),
            message,
            candidates: Vec::new(),
            suggestions,
            hint: None,
        }
    }

    /// A density that could not be had (`dimvexa_ops::convert::Refusal`).
    pub fn refusal(r: Refusal) -> Self {
        Self {
            code: r.code,
            message: r.message,
            candidates: r.candidates,
            suggestions: r.suggestions,
            hint: None,
        }
    }

    /// A shipped config that could not be had: a name that is not shipped, never a path.
    pub fn profile(e: ProfileError) -> Self {
        match e {
            ProfileError::Lib(e) => Self::lib(&e),
            ProfileError::Unknown { name, known } => Self::usage(
                format!("no shipped profile named '{}'", clean(&name)),
                known,
            ),
            _ => Self::usage("unusable profile".to_string(), Vec::new()),
        }
    }

    /// Adds a hint.
    pub fn with_hint(mut self, hint: Option<String>) -> Self {
        self.hint = hint;
        self
    }

    /// The document of a failed call: `{"schema":..,"ok":false,"error":{..}}` with the schema of
    /// `command` (`mcp-convert`, `calc`, ...).
    pub fn render(&self, command: &str) -> String {
        json_error_with_hint(
            command,
            &self.code,
            &self.message,
            &self.candidates,
            &self.suggestions,
            self.hint.as_deref(),
        )
    }

    /// The `error` object alone, for a list of results.
    pub fn object(&self) -> String {
        json_error_object(
            &self.code,
            &self.message,
            &self.candidates,
            &self.suggestions,
            self.hint.as_deref(),
        )
    }
}

/// A string or a number, as text.
pub fn text(v: &Value) -> Option<&str> {
    match v {
        Value::String(s) | Value::Number(s) => Some(s),
        _ => None,
    }
}

/// The text of an argument, if given.
pub fn arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(text)
}

/// A flag argument; `false` when not given.
pub fn flag(args: &Value, key: &str) -> bool {
    matches!(args.get(key), Some(Value::Bool(true)))
}

/// The strings of a list argument.
pub fn list<'a>(args: &'a Value, key: &str) -> Vec<&'a str> {
    args.get(key)
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

/// The configs a call brings: the shipped ones it names, then its own text. A name that is not a
/// shipped name is an error, never a path.
pub fn configs_of(args: &Value) -> Result<Vec<Config>, Fail> {
    let mut parsed = Vec::new();
    for name in list(args, "profiles") {
        parsed.push(bundled_config(name).map_err(Fail::profile)?);
    }
    if let Some(text) = arg(args, "config") {
        if text.len() > MAX_CONFIG_BYTES {
            return Err(Fail::usage(
                format!("config is larger than {MAX_CONFIG_BYTES} bytes"),
                Vec::new(),
            ));
        }
        parsed.push(parse_config(text, "inline").map_err(|e| Fail::lib(&e))?);
    }
    Ok(parsed)
}

/// A fresh registry with this call's configs applied: its own, dropped when the call ends.
pub fn load_args(args: &Value) -> Result<Loaded, Fail> {
    load(&configs_of(args)?).map_err(|e| Fail::lib(&e))
}

/// Replaces control characters, so text from the client cannot break a line.
pub fn clean(s: &str) -> String {
    dimvexa_ops::convert::plain_text(s)
}
