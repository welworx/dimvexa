// SPDX-License-Identifier: MIT OR Apache-2.0
//! The tools `list_profiles` and `validate_config` (ADR-034): the shipped configs, and a check
//! of one the model wrote. The documents are `dimvexa_ops::configs`.
// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

use crate::json::Value;
use crate::shared::{Fail, MAX_CONFIG_BYTES, PROFILES, arg, configs_of};
use crate::spec::{Kind, Param, ToolSpec};
use dimvexa_ops::configs::{config_detail_json, configs_list_json, validate_json};
use dimvexa_ops::load::{bundled_config, load};

pub const LIST_SPEC: ToolSpec = ToolSpec {
    name: "list_profiles",
    title: "List the shipped configs",
    params: &[Param {
        name: "name",
        kind: Kind::Text,
        required: false,
        one_of: &[],
        max_chars: 64,
        max_items: 0,
        doc: "A profile name: show what it maps and defines. Without it, list them all.",
    }],
};

pub const VALIDATE_SPEC: ToolSpec = ToolSpec {
    name: "validate_config",
    title: "Check a config without using it",
    params: &[
        Param {
            name: "config",
            kind: Kind::Text,
            required: true,
            one_of: &[],
            max_chars: MAX_CONFIG_BYTES,
            max_items: 0,
            doc: "The config in TOML: [map] name = \"unit\"; [[unit]] and [[constant]] with a source each.",
        },
        PROFILES,
    ],
};

/// The description of `list_profiles`.
pub fn list_description() -> String {
    "List the shipped configs (profiles) you can pass as `profiles`, with how many names, units \
and constants each defines, or with `name` what one maps and defines, for example which unit \
'ton' means in us-customary. Returns a dimvexa.configs/3 object."
        .to_string()
}

/// The description of `validate_config`.
pub fn validate_description() -> String {
    "Check a config in TOML without converting anything. An error names the line and says what is \
wrong; on success it reports how many names, units and constants the config defines, its hash and \
what it replaces from the profiles. Use it before passing a config to convert. Nothing is stored \
or read from disk."
        .to_string()
}

fn list_text(args: &Value) -> Result<String, Fail> {
    arg(args, "name").map_or_else(
        || Ok(configs_list_json()),
        |name| {
            bundled_config(name)
                .map(|c| config_detail_json(&c))
                .map_err(Fail::profile)
        },
    )
}

/// Runs `list_profiles` on checked arguments.
pub fn run_list(args: &Value) -> (String, bool) {
    match list_text(args) {
        Ok(text) => (text, false),
        Err(f) => (f.render("configs"), true),
    }
}

fn validate_text(args: &Value) -> Result<String, Fail> {
    // the profiles first, then the config being checked: it is the last one
    let configs = configs_of(args)?;
    let Some(inline) = configs.last().cloned() else {
        return Err(Fail::usage("config is empty".to_string(), Vec::new()));
    };
    let loaded = load(&configs).map_err(|e| Fail::lib(&e))?;
    Ok(validate_json(&inline, &loaded.lib.warnings))
}

/// Runs `validate_config` on checked arguments.
pub fn run_validate(args: &Value) -> (String, bool) {
    match validate_text(args) {
        Ok(text) => (text, false),
        Err(f) => (f.render("mcp-validate"), true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;

    fn list(args: &str) -> (String, bool) {
        let v = parse(args).unwrap();
        LIST_SPEC.check(&v).unwrap();
        run_list(&v)
    }

    fn validate(args: &str) -> (String, bool) {
        let v = parse(args).unwrap();
        VALIDATE_SPEC.check(&v).unwrap();
        run_validate(&v)
    }

    #[test]
    fn the_shipped_profiles_are_listed_and_can_be_opened() {
        let (text, is_error) = list("{}");
        assert!(!is_error && text.contains("us-customary") && text.contains("dimvexa.configs/3"));
        let (text, is_error) = list(r#"{"name":"us-customary"}"#);
        assert!(!is_error && text.contains("ton_short"), "{text}");
        let (text, is_error) = list(r#"{"name":"./x.toml"}"#);
        assert!(
            is_error && text.contains("no shipped profile named"),
            "{text}"
        );
    }

    #[test]
    fn a_good_config_reports_what_it_defines() {
        let (text, is_error) =
            validate(r#"{"config":"[map]\nmt = \"tonne\"\nton = \"ton_short\"\n"}"#);
        assert!(!is_error, "{text}");
        let v = parse(&text).unwrap();
        assert_eq!(
            v.get("schema").and_then(Value::as_str),
            Some("dimvexa.mcp-validate/1")
        );
        assert_eq!(v.get("mappings").map(Value::to_json).as_deref(), Some("2"));
        assert_eq!(v.get("valid"), Some(&Value::Bool(true)));
    }

    #[test]
    fn a_bad_config_names_the_problem() {
        let (text, is_error) = validate(r#"{"config":"[map]\nt = \"tonne\"\n"}"#);
        assert!(is_error, "{text}");
        assert!(text.contains("\"code\""), "{text}");
        let (text, is_error) = validate(r#"{"config":"[[unit]]\nid = \"x\"\n"}"#);
        assert!(is_error, "{text}");
    }

    #[test]
    fn what_a_config_replaces_from_a_profile_is_reported() {
        let (text, is_error) =
            validate(r#"{"config":"[map]\nton = \"tonne\"\n","profiles":["us-customary"]}"#);
        assert!(!is_error, "{text}");
        assert!(text.contains("\"warnings\":[\""), "{text}");
    }
}
