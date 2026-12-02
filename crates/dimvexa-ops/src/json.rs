// SPDX-License-Identifier: MIT OR Apache-2.0
//! JSON text for the documents of the commands: escaping, the schema ids and the error object.
//!
//! One place, so the CLI and the MCP server print the same schemas the same way.

use std::fmt::Write as _;

/// Escapes a string as a JSON string literal, quotes included.
///
/// # Examples
///
/// ```
/// assert_eq!(dimvexa_ops::json::json_string("a\"b\n"), "\"a\\\"b\\n\"");
/// ```
#[must_use]
pub fn json_string(s: &str) -> String {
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

/// A JSON array of string literals (`[]` for none): the warnings, the sources, the candidates.
///
/// # Examples
///
/// ```
/// assert_eq!(dimvexa_ops::json::json_list(&["a", "b"]), "[\"a\",\"b\"]");
/// assert_eq!(dimvexa_ops::json::json_list::<&str>(&[]), "[]");
/// ```
#[must_use]
pub fn json_list<S: AsRef<str>>(items: &[S]) -> String {
    let parts: Vec<String> = items.iter().map(|s| json_string(s.as_ref())).collect();
    format!("[{}]", parts.join(","))
}

/// An `f64` as text (`dimvexa_calc::format_f64`, shared with the bindings): the shortest text
/// that reads back, exponent form for very large and very small magnitudes; valid JSON.
#[must_use]
pub fn f64_text(x: f64) -> String {
    dimvexa_calc::format_f64(x)
}

/// The commands whose documents carry a schema id, and the version of each.
///
/// The ids: `dimvexa.convert/3`, `dimvexa.calc/1`, `dimvexa.units/5`, `dimvexa.configs/3`,
/// `dimvexa.constants/1`, `dimvexa.version/1`, and the documents of the MCP server
/// `dimvexa.mcp-convert/1`, `dimvexa.mcp-batch/1`, `dimvexa.mcp-find/1` and
/// `dimvexa.mcp-validate/1`.
///
/// The one table behind [`schema_id`], the `version` document and `cargo xtask check-docs`. A new
/// schema is one line here (and a file in `docs/schemas/`).
pub const SCHEMAS: [(&str, u32); 10] = [
    ("convert", 3),
    ("calc", 1),
    ("units", 5),
    ("configs", 3),
    ("constants", 1),
    ("version", 1),
    ("mcp-convert", 1),
    ("mcp-batch", 1),
    ("mcp-find", 1),
    ("mcp-validate", 1),
];

/// The JSON schema id of a command, for example `dimvexa.convert/3`, from [`SCHEMAS`]. A command
/// that is not in the table gets version 0, which no schema file has: the mistake shows.
///
/// # Examples
///
/// ```
/// assert_eq!(dimvexa_ops::json::schema_id("units"), "dimvexa.units/5");
/// assert_eq!(dimvexa_ops::json::schema_id("nonsense"), "dimvexa.nonsense/0");
/// ```
#[must_use]
pub fn schema_id(command: &str) -> String {
    let version = SCHEMAS
        .iter()
        .find(|(name, _)| *name == command)
        .map_or(0, |(_, v)| *v);
    format!("{}.{command}/{version}", dimvexa::PROJECT_NAME)
}

/// The error object of a command: `{"schema":..,"ok":false,"error":{"code","message",..}}`.
/// `candidates` and `suggestions` are left out when empty.
#[must_use]
pub fn json_error(
    schema: &str,
    code: &str,
    message: &str,
    candidates: &[String],
    suggestions: &[String],
) -> String {
    json_error_with_hint(schema, code, message, candidates, suggestions, None)
}

/// Like [`json_error`], with a `hint`: free text for a model that says what to do next. A hint is
/// not part of the schema's contract and may change between releases.
#[must_use]
pub fn json_error_with_hint(
    schema: &str,
    code: &str,
    message: &str,
    candidates: &[String],
    suggestions: &[String],
    hint: Option<&str>,
) -> String {
    format!(
        "{{\"schema\":{},\"ok\":false,\"error\":{}}}",
        json_string(&schema_id(schema)),
        json_error_object(code, message, candidates, suggestions, hint)
    )
}

/// The `error` object alone: `{"code","message"}` and, when not empty, `candidates`,
/// `suggestions` and `hint`. A list of results (a batch) holds these.
#[must_use]
pub fn json_error_object(
    code: &str,
    message: &str,
    candidates: &[String],
    suggestions: &[String],
    hint: Option<&str>,
) -> String {
    let mut s = format!(
        "{{\"code\":{},\"message\":{}",
        json_string(code),
        json_string(message)
    );
    if !candidates.is_empty() {
        let _ = write!(s, ",\"candidates\":{}", json_list(candidates));
    }
    if !suggestions.is_empty() {
        let _ = write!(s, ",\"suggestions\":{}", json_list(suggestions));
    }
    if let Some(h) = hint {
        let _ = write!(s, ",\"hint\":{}", json_string(h));
    }
    s.push('}');
    s
}

/// JSON array of the configs used: `[{"file":..,"hash":..}]`.
#[must_use]
pub fn configs_json(configs: &[(String, String)]) -> String {
    let items: Vec<String> = configs
        .iter()
        .map(|(f, h)| {
            format!(
                "{{\"file\":{},\"hash\":{}}}",
                json_string(f),
                json_string(h)
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_schema_has_a_version_and_a_unique_name() {
        for (i, (name, version)) in SCHEMAS.iter().enumerate() {
            assert!(*version >= 1, "{name}");
            assert!(
                SCHEMAS.iter().skip(i + 1).all(|(n, _)| n != name),
                "{name} twice"
            );
            assert!(schema_id(name).ends_with(&format!("/{version}")));
        }
        assert!(schema_id("nonsense").ends_with("/0"));
    }

    #[test]
    fn schema_ids_are_versioned_per_command() {
        assert_eq!(schema_id("convert"), "dimvexa.convert/3");
        assert_eq!(schema_id("units"), "dimvexa.units/5");
        assert_eq!(schema_id("mcp-convert"), "dimvexa.mcp-convert/1");
    }

    #[test]
    fn an_error_names_candidates_only_when_there_are_some() {
        let e = json_error("convert", "usage", "m", &[], &[]);
        assert!(!e.contains("candidates") && !e.contains("suggestions"));
        let e = json_error("convert", "x", "m", &["a".into()], &["b".into()]);
        assert!(e.contains("\"candidates\":[\"a\"]") && e.contains("\"suggestions\":[\"b\"]"));
    }
}
