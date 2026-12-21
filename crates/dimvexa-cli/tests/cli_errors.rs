// SPDX-License-Identifier: MIT OR Apache-2.0
//! Integration tests of the `dimvexa` binary: error codes and usage errors.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::panic,
    clippy::doc_markdown,
    clippy::format_push_string,
    clippy::indexing_slicing
)]

mod support;

use support::json;
use support::{dimvexa, snapshot};

#[test]
fn every_error_code_has_a_cli_test() {
    // (args, library error code, exit code)
    let cases: Vec<(&[&str], &str, i32)> = vec![
        (&["convert", "1", "ton", "kg"], "ambiguous_symbol", 1),
        (&["convert", "1", "zork", "m"], "unknown_unit", 1),
        (&["convert", "1", "m", "s"], "dimension_mismatch", 1),
        (&["convert", "20", "degC", "delta_degC"], "kind_mismatch", 1),
        (&["convert", "1", "m/", "m"], "parse_error", 1),
        (&["convert", "abc", "m", "km"], "invalid_number", 1),
        (
            &["convert", "1", "J/mol.K", "J/mol/K"],
            "ambiguous_expression",
            1,
        ),
        (&["convert", "1", "psig", "psi"], "refused", 1),
        (&["convert", "1", "ly3", "m3"], "overflow", 1),
        (&["convert", "1", "m"], "usage", 2),
        // `calc` reaches the codes of a sum and a quotient (ADR-030)
        (&["calc", "1 + pi", "--exact"], "unrepresentable", 1),
        (&["calc", "1 m / 0 s"], "division_by_zero", 1),
        (&["calc", "1 m + 1 s"], "dimension_mismatch", 1),
        (&["calc", "1 +"], "parse_error", 1),
        (&["calc", "(1 ly)^3"], "overflow", 1),
        (&["calc", "log(100)"], "refused", 1),
        (&["calc"], "usage", 2),
    ];
    for (args, code, exit) in cases {
        // text mode: message on stderr, nothing on stdout
        let r = dimvexa(args);
        assert_eq!((r.code, r.stdout.as_str()), (exit, ""), "{args:?}");
        assert!(
            r.stderr.starts_with(&format!("error[{code}]: ")),
            "{args:?}: {}",
            r.stderr
        );
        // json mode: JSON error on stdout, same exit code, nothing on stderr
        let mut with_json = args.to_vec();
        with_json.push("--json");
        let r = dimvexa(&with_json);
        assert_eq!((r.code, r.stderr.as_str()), (exit, ""), "{with_json:?}");
        let v =
            json::parse(&r.stdout).unwrap_or_else(|e| panic!("{with_json:?}: {e}: {}", r.stdout));
        assert!(!v.get("ok").unwrap().as_bool());
        assert_eq!(
            v.get("error").unwrap().get("code").unwrap().as_str(),
            code,
            "{with_json:?}"
        );
        assert_ne!(v.get("error").unwrap().get("message").unwrap().as_str(), "");
    }
    // every documented library code is covered by the table above
    for code in dimvexa::Error::ALL_CODES {
        let covered = [
            "ambiguous_symbol",
            "unknown_unit",
            "dimension_mismatch",
            "kind_mismatch",
            "parse_error",
            "invalid_number",
            "ambiguous_expression",
            "refused",
            "overflow",
            "division_by_zero",
            "unrepresentable",
        ];
        // Codes that need a malformed registry or internal state cannot be triggered from the CLI.
        let not_reachable = ["length_mismatch", "invalid_definition", "duplicate_symbol"];
        // Raised only by a library call (`Registry::parse_as`); no CLI command has a field with
        // a required dimension. Tested in `crates/dimvexa-units/tests/units.rs`.
        let library_only = ["unexpected_dimension"];
        assert!(
            covered.contains(code) || not_reachable.contains(code) || library_only.contains(code),
            "uncovered error code {code}"
        );
    }
}

#[test]
fn error_snapshots() {
    let mut text = String::new();
    for args in [
        vec!["convert", "1", "ton", "kg", "--json"],
        vec!["convert", "1", "gal", "L"],
        vec!["convert", "1", "kcal", "J", "--json"],
        vec!["convert", "1", "H", "s", "--json"],
        vec!["convert", "1", "m", "s", "--json"],
        vec!["convert", "1", "J/mol.K", "J/mol/K"],
        vec!["convert", "20", "degC", "delta_degC"],
        vec!["convert", "5", "K", "delta_degF", "--json"],
        vec!["convert", "1", "degC/s", "K/s", "--json"],
        vec!["convert", "1", "cwt", "1"],
        vec!["convert", "1", "m"],
    ] {
        let r = dimvexa(&args);
        text.push_str(&format!(
            "$ dimvexa {}\n[exit {}]\n--- stdout\n{}--- stderr\n{}\n",
            args.join(" "),
            r.code,
            r.stdout,
            r.stderr
        ));
    }
    snapshot("errors.txt", &text);
}

#[test]
fn option_values_are_checked() {
    // An option is not a value: `--config --json` is a missing file name, reported as JSON.
    let r = dimvexa(&["convert", "1", "m", "km", "--config", "--exact"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("'--config' needs a value"),
        "{}",
        r.stderr
    );
    let r = dimvexa(&["convert", "1", "m", "km", "--json", "--config", "--exact"]);
    assert_eq!(r.code, 2);
    let v = json::parse(&r.stdout).unwrap();
    assert_eq!(
        v.get("error").unwrap().get("code").unwrap().as_str(),
        "usage"
    );
    // Two densities are an error, not silently the last one.
    let r = dimvexa(&["convert", "1", "L", "kg", "--const", "a", "--const=b"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("'--const' is given twice"),
        "{}",
        r.stderr
    );
}

/// A usage error carries the schema of the command word, whatever the options are called
/// (this used to be KL-3: any argument equal to `units` flipped the schema).
#[test]
fn a_usage_error_follows_the_command_word_not_an_option_value() {
    let r = dimvexa(&[
        "convert", "1", "m", "km", "--const", "units", "--config", "--json",
    ]);
    assert_eq!(r.code, 2);
    let v = json::parse(&r.stdout).unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.convert/3");
}

#[test]
fn a_removed_option_is_an_unknown_option() {
    for old in ["--profile", "--bridge", "--density"] {
        let r = dimvexa(&["convert", "1", "ton", "kg", old, "us-customary"]);
        assert_eq!(r.code, 2, "{old}");
        assert!(
            r.stderr.contains(&format!("unknown option '{old}'")),
            "{}",
            r.stderr
        );
    }
}
