// SPDX-License-Identifier: MIT OR Apache-2.0
//! The tool `calc` (ADR-034): an equation with units, exact where the mathematics is exact. The
//! calculation and its document are `dimvexa_ops::calc`.
// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

use crate::json::Value;
use crate::shared::{CONFIG, Fail, PROFILES, arg, flag, load_args};
use crate::spec::{Kind, Param, ToolSpec};
use dimvexa_calc::Notation;
use dimvexa_ops::calc::{CalcRequest, FailureAt, evaluate, merged_warnings, render_json};

pub const SPEC: ToolSpec = ToolSpec {
    name: "calc",
    title: "Calculate with units",
    params: &[
        Param {
            name: "expression",
            kind: Kind::Text,
            required: true,
            one_of: &[],
            max_chars: 1024,
            max_items: 0,
            doc: "The equation: \"2 kip/ft * (20 ft)^2 / 8\", \"sqrt(2 * dp / rho)\", \"20 degC.to(K)\". Write a unit right after its number and put a space around each operator between quantities.",
        },
        Param {
            name: "vars",
            kind: Kind::TextMap,
            required: false,
            one_of: &[],
            max_chars: 256,
            max_items: 32,
            doc: "Values for names in the expression, each a quantity: {\"dp\": \"50 kPa\", \"rho\": \"998 kg/m3\"}.",
        },
        Param {
            name: "to",
            kind: Kind::Text,
            required: false,
            one_of: &[],
            max_chars: 256,
            max_items: 0,
            doc: "Show the result in this unit. Without it the unit the arithmetic gave.",
        },
        Param {
            name: "exact",
            kind: Kind::Flag,
            required: false,
            one_of: &[],
            max_chars: 0,
            max_items: 0,
            doc: "Also keep the exact fraction of an exact result, and refuse a sum with no exact value.",
        },
        Param {
            name: "notation",
            kind: Kind::Text,
            required: false,
            one_of: &["plain", "scientific"],
            max_chars: 16,
            max_items: 0,
            doc: "How the number is written: 1500 (plain, default) or 1.5e3.",
        },
        Param {
            name: "autoprefix",
            kind: Kind::Flag,
            required: false,
            one_of: &[],
            max_chars: 0,
            max_items: 0,
            doc: "Choose the SI prefix that puts the number between 1 and 1000: 1500 m is 1.5 km (not with `to`).",
        },
        PROFILES,
        CONFIG,
    ],
};

/// The description of `calc`.
pub fn description() -> String {
    "Calculate an equation with units, exact where the mathematics is exact (sqrt(9 m2) is 3 m); \
an approximate result is marked as such. Quantities are written with their unit \
('10 cm2', '998 kg/m3', '20 degC'); names come from `vars`; the constants (pi, \
speed_of_light, ...) and functions (sqrt, sin, ln, min, ...) are built in, and x.to(UNIT) \
converts inside an equation. A temperature point (20 degC) cannot be multiplied. Use it for \
anything beyond one conversion instead of computing by hand. Returns a dimvexa.calc/1 object."
        .to_string()
}

fn calc_text(args: &Value) -> Result<String, Fail> {
    let loaded = load_args(args)?;
    let vars: Vec<(String, String)> = args
        .get("vars")
        .and_then(Value::as_object)
        .map(|members| {
            members
                .iter()
                .filter_map(|(k, v)| crate::shared::text(v).map(|t| (k.clone(), t.to_string())))
                .collect()
        })
        .unwrap_or_default();
    let request = CalcRequest {
        expression: arg(args, "expression").unwrap_or_default().to_string(),
        vars,
        to: arg(args, "to").map(str::to_string),
        exact: flag(args, "exact"),
        notation: if arg(args, "notation") == Some("scientific") {
            Notation::Scientific(None)
        } else {
            Notation::Plain
        },
        autoprefix: flag(args, "autoprefix"),
    };
    let (result, formula_warnings) = evaluate(&request, &loaded);
    match result {
        Ok(report) => {
            let warnings = merged_warnings(&loaded, &formula_warnings);
            Ok(render_json(&request, &report, &loaded, &warnings))
        }
        Err(failure) => {
            // what to say before the message, with this tool's argument names
            let at = match &failure.at {
                FailureAt::Var(name) => format!("vars.{name}: "),
                FailureAt::To(unit) => format!("to {unit}: "),
                FailureAt::Autoprefix => "autoprefix: ".to_string(),
                _ => String::new(),
            };
            let mut f = Fail::lib(&failure.error);
            f.message = format!("{at}{}", f.message);
            Err(f)
        }
    }
}

/// Runs `calc` on checked arguments.
pub fn run(args: &Value) -> (String, bool) {
    match calc_text(args) {
        Ok(text) => (text, false),
        Err(f) => (f.render("calc"), true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;

    fn call(args: &str) -> (String, bool) {
        let v = parse(args).unwrap();
        SPEC.check(&v).unwrap();
        run(&v)
    }

    #[test]
    fn an_equation_with_units_is_calculated_exactly() {
        let (text, is_error) = call(r#"{"expression":"sqrt(9 m2)","to":"m"}"#);
        assert!(!is_error, "{text}");
        assert!(text.contains("\"schema\":\"dimvexa.calc/1\""), "{text}");
        assert!(text.contains("\"exact\":true"), "{text}");
    }

    #[test]
    fn names_come_from_vars() {
        let (text, is_error) = call(
            r#"{"expression":"sqrt(2 * dp / rho)","vars":{"dp":"50 kPa","rho":"998 kg/m3"},"to":"m/s"}"#,
        );
        assert!(!is_error, "{text}");
        assert!(text.contains("\"name\":\"dp\""), "{text}");
    }

    #[test]
    fn a_failure_names_the_argument() {
        let (text, is_error) = call(r#"{"expression":"x","vars":{"x":"5 nosuch"}}"#);
        assert!(is_error && text.contains("vars.x: "), "{text}");
        let (text, is_error) = call(r#"{"expression":"1 +"}"#);
        assert!(
            is_error && text.contains("\"code\":\"parse_error\""),
            "{text}"
        );
    }

    #[test]
    fn a_config_gives_the_call_its_own_names() {
        let (text, is_error) =
            call(r#"{"expression":"3 mt","to":"kg","config":"[map]\nmt = \"tonne\"\n"}"#);
        assert!(!is_error, "{text}");
        assert!(text.contains("3000"), "{text}");
    }
}
