// SPDX-License-Identifier: MIT OR Apache-2.0
//! The tools `find_unit` and `describe_unit` (ADR-034): looking units up. The search and the
//! documents are `dimvexa_ops::units`.
// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

use crate::json::Value;
use crate::shared::{CONFIG, Fail, PROFILES, arg, load_args};
use crate::spec::{Kind, Param, ToolSpec};
use dimvexa_ops::units::{
    detail_json, error_json, find, find_json, group_names, known_group, unit_detail,
};

/// The most hits a search returns.
const MAX_LIMIT: u32 = 50;
/// The hits a search returns when `limit` is not given.
const DEFAULT_LIMIT: usize = 10;

pub const FIND_SPEC: ToolSpec = ToolSpec {
    name: "find_unit",
    title: "Find a unit by name, symbol or quantity",
    params: &[
        Param {
            name: "query",
            kind: Kind::Text,
            required: true,
            one_of: &[],
            max_chars: 256,
            max_items: 0,
            doc: "What to look for: an id, symbol, alias or name (\"psi\", \"barrel\"), or a quantity group (\"pressure\").",
        },
        Param {
            name: "group",
            kind: Kind::Text,
            required: false,
            one_of: &[],
            max_chars: 64,
            max_items: 0,
            doc: "Only units of this quantity group, for example volume or pressure.",
        },
        Param {
            name: "limit",
            kind: Kind::Integer {
                min: 1,
                max: MAX_LIMIT,
            },
            required: false,
            one_of: &[],
            max_chars: 0,
            max_items: 0,
            doc: "The most units to return, 1 to 50 (default 10).",
        },
        PROFILES,
        CONFIG,
    ],
};

pub const DESCRIBE_SPEC: ToolSpec = ToolSpec {
    name: "describe_unit",
    title: "Describe one unit",
    params: &[
        Param {
            name: "unit",
            kind: Kind::Text,
            required: true,
            one_of: &[],
            max_chars: 256,
            max_items: 0,
            doc: "A unit id, symbol or alias, or a prefixed unit such as km.",
        },
        PROFILES,
        CONFIG,
    ],
};

/// The description of `find_unit`.
pub fn find_description() -> String {
    "Search the unit table by id, symbol, alias, name or quantity group, best match first, \
for example 'barrel', 'psi' or 'pressure'. Say when a symbol is ambiguous and which ids to choose \
from. Use it before convert when you are not sure of an id; a unit is typed with its id. \
profiles and config add the names and units of this call."
        .to_string()
}

/// The description of `describe_unit`.
pub fn describe_description() -> String {
    "Everything known about one unit: the factor and offset to SI, the dimension, exactness, \
status (current or legacy), aliases and the primary sources; a prefixed unit such as km is \
described from its parts. Use it to check or to cite a unit. Returns a dimvexa.units/5 object."
        .to_string()
}

fn limit_of(args: &Value) -> usize {
    // the argument table has already checked it is a whole number from 1 to MAX_LIMIT
    arg(args, "limit")
        .and_then(|t| t.parse::<usize>().ok())
        .unwrap_or(DEFAULT_LIMIT)
}

fn find_text(args: &Value) -> Result<String, Fail> {
    let loaded = load_args(args)?;
    let query = arg(args, "query").unwrap_or_default().trim();
    if query.is_empty() {
        return Err(Fail::usage("query is empty".to_string(), Vec::new()));
    }
    let group = arg(args, "group");
    if let Some(g) = group {
        if known_group(&loaded.lib.reg, g).is_none() {
            return Err(Fail::usage(
                format!("no quantity group named '{g}'"),
                group_names(&loaded.lib.reg),
            ));
        }
    }
    let found = find(&loaded, query, group, limit_of(args));
    Ok(find_json(query, &found, &loaded))
}

/// Runs `find_unit` on checked arguments.
pub fn run_find(args: &Value) -> (String, bool) {
    match find_text(args) {
        Ok(text) => (text, false),
        Err(f) => (f.render("mcp-find"), true),
    }
}

fn describe_text(args: &Value) -> Result<String, String> {
    let loaded = load_args(args).map_err(|f| f.render("units"))?;
    let unit = arg(args, "unit").unwrap_or_default();
    unit_detail(
        &loaded.lib.reg,
        &loaded.lib.units,
        &loaded.lib.mappings,
        unit,
    )
    .map(|d| detail_json(&d, &loaded.lib.warnings))
    .map_err(|e| error_json(&e, ""))
}

/// Runs `describe_unit` on checked arguments.
pub fn run_describe(args: &Value) -> (String, bool) {
    match describe_text(args) {
        Ok(text) => (text, false),
        Err(doc) => (doc, true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;

    fn find_call(args: &str) -> (String, bool) {
        let v = parse(args).unwrap();
        FIND_SPEC.check(&v).unwrap();
        run_find(&v)
    }

    fn describe_call(args: &str) -> (String, bool) {
        let v = parse(args).unwrap();
        DESCRIBE_SPEC.check(&v).unwrap();
        run_describe(&v)
    }

    #[test]
    fn find_ranks_an_exact_id_first() {
        let (text, is_error) = find_call(r#"{"query":"psi"}"#);
        assert!(!is_error, "{text}");
        let v = parse(&text).unwrap();
        assert_eq!(
            v.get("schema").and_then(Value::as_str),
            Some("dimvexa.mcp-find/1")
        );
        let first = &v.get("units").and_then(Value::as_array).unwrap()[0];
        assert_eq!(first.get("id").and_then(Value::as_str), Some("psi"));
        assert_eq!(first.get("group").and_then(Value::as_str), Some("pressure"));
    }

    #[test]
    fn find_names_the_candidates_of_an_ambiguous_symbol() {
        let (text, _) = find_call(r#"{"query":"gal"}"#);
        let v = parse(&text).unwrap();
        let a = v.get("ambiguous").unwrap();
        assert!(
            a.get("candidates").unwrap().to_json().contains("gal_us"),
            "{text}"
        );
    }

    #[test]
    fn find_takes_a_group_and_a_limit() {
        let (text, _) = find_call(r#"{"query":"pressure","limit":3}"#);
        let v = parse(&text).unwrap();
        assert_eq!(
            v.get("units").and_then(Value::as_array).unwrap().len(),
            3,
            "{text}"
        );
        let (text, is_error) = find_call(r#"{"query":"m","group":"nonsense"}"#);
        assert!(is_error && text.contains("no quantity group"), "{text}");
        let (text, is_error) = find_call(r#"{"query":"  "}"#);
        assert!(is_error && text.contains("query is empty"), "{text}");
    }

    #[test]
    fn find_sees_a_prefixed_spelling_and_the_units_of_a_config() {
        let (text, _) = find_call(r#"{"query":"km"}"#);
        assert!(text.contains("\"id\":\"km\""), "{text}");
        let (text, _) = find_call(
            r#"{"query":"barrel","config":"[[unit]]\nid = \"barrel_oil\"\nbase = \"gal_us\"\nfactor = \"42\"\nexactness = \"defined\"\nsource = \"API\"\n"}"#,
        );
        assert!(text.contains("barrel_oil"), "{text}");
    }

    fn first_id(text: &str) -> String {
        let v = parse(text).unwrap();
        let first = &v.get("units").and_then(Value::as_array).unwrap()[0];
        first.get("id").and_then(Value::as_str).unwrap().to_string()
    }

    #[test]
    fn find_respects_the_case_of_a_symbol() {
        // kN is the kilonewton, not the knot kn; T the tesla, t the tonne; A the ampere
        assert_eq!(first_id(&find_call(r#"{"query":"kN"}"#).0), "kN");
        assert_eq!(first_id(&find_call(r#"{"query":"kn"}"#).0), "kn");
        assert_eq!(first_id(&find_call(r#"{"query":"T"}"#).0), "T");
        assert_eq!(first_id(&find_call(r#"{"query":"t"}"#).0), "tonne");
        let (text, _) = find_call(r#"{"query":"A"}"#);
        assert_eq!(first_id(&text), "A");
        assert!(text.contains("\"ambiguous\":null"), "{text}");
    }

    #[test]
    fn find_knows_what_a_name_means_in_this_call() {
        let (text, _) = find_call(r#"{"query":"ton"}"#);
        assert!(text.contains("\"ambiguous\":{\"symbol\":\"ton\""), "{text}");
        let (text, _) = find_call(r#"{"query":"ton","profiles":["us-customary"]}"#);
        assert!(text.contains("\"ambiguous\":null"), "{text}");
        assert!(
            text.contains("\"unit\":\"ton_short\"") && text.contains("us-customary"),
            "{text}"
        );
        assert_eq!(first_id(&text), "ton_short");
        let (text, _) = find_call(r#"{"query":"mt","config":"[map]\nmt = \"tonne\"\n"}"#);
        assert!(
            text.contains("\"resolved\":{\"name\":\"mt\",\"unit\":\"tonne\""),
            "{text}"
        );
    }

    #[test]
    fn find_does_not_report_a_unit_the_group_filter_excludes() {
        let (text, _) =
            find_call(r#"{"query":"ton","profiles":["us-customary"],"group":"volume"}"#);
        assert!(text.contains("\"resolved\":null"), "{text}");
        assert!(
            text.contains("\"ambiguous\":null"),
            "still not ambiguous in this call: {text}"
        );
        assert!(!text.contains("ton_short"), "{text}");
    }

    #[test]
    fn describe_gives_the_units_document() {
        let (text, is_error) = describe_call(r#"{"unit":"psi"}"#);
        assert!(!is_error, "{text}");
        assert!(text.contains("\"schema\":\"dimvexa.units/5\""), "{text}");
        assert!(text.contains("\"group\":\"pressure\""), "{text}");
    }

    #[test]
    fn describe_explains_an_unknown_or_ambiguous_unit() {
        let (text, is_error) = describe_call(r#"{"unit":"gal"}"#);
        assert!(
            is_error && text.contains("ambiguous_symbol") && text.contains("gal_us"),
            "{text}"
        );
        let (text, is_error) = describe_call(r#"{"unit":"nosuchunit"}"#);
        assert!(is_error && text.contains("unknown_unit"), "{text}");
    }
}
