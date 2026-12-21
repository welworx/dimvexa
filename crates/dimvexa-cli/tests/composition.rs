// SPDX-License-Identifier: MIT OR Apache-2.0
//! Regression tests for operations that are right alone and were wrong composed (review of
//! 0.13.0): an offset unit in a sum, an approximate zero, a temperature interval scaled by a
//! plain number, and a tiny decimal.
#![allow(clippy::unwrap_used)]

use std::process::Command;

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn dimvexa(args: &[&str]) -> Run {
    let out = Command::new(env!("CARGO_BIN_EXE_dimvexa"))
        .args(args)
        .output()
        .unwrap();
    Run {
        code: out.status.code().unwrap(),
        stdout: String::from_utf8(out.stdout).unwrap(),
        stderr: String::from_utf8(out.stderr).unwrap(),
    }
}

fn ambient() -> String {
    format!(
        "{}/../../examples/configs/ambient.toml",
        env!("CARGO_MANIFEST_DIR")
    )
}

#[test]
fn gauge_pressures_follow_point_and_interval_rules() {
    // it printed 1.01325 bar, marked exact: the offset was applied twice
    let cfg = ambient();
    let calc = |expr: &str| dimvexa(&["calc", expr, "--config", &cfg]);
    let ok = |expr: &str, want: &str| {
        let r = calc(expr);
        assert_eq!(r.code, 0, "{expr}: {}", r.stderr);
        assert_eq!(r.stdout.trim(), want, "{expr}");
    };
    ok("2 barg_site - 2 barg_site", "0 delta_bar");
    ok("3 barg_site - 1 barg_site", "2 delta_bar");
    ok("2 barg_site + 1 delta_bar", "3 barg_site");
    ok("1 delta_bar + 2 barg_site", "3 barg_site");
    ok("2 barg_site - 1 delta_bar", "1 barg_site");
    ok("2 barg_site + 1 bar", "3 barg_site");
    // two points, a step minus a point, and a point minus an absolute value are refused
    for (expr, code) in [
        ("2 barg_site + 2 barg_site", "refused"),
        ("1 delta_bar - 2 barg_site", "refused"),
        ("2 barg_site - 1 bar", "refused"),
        ("1 bar + 1 delta_bar", "kind_mismatch"),
    ] {
        let r = calc(expr);
        assert_eq!(r.code, 1, "{expr}: {}", r.stdout);
        assert!(r.stderr.contains(code), "{expr}: {}", r.stderr);
    }
    // the original report: the difference converts to nothing absolute
    let r = dimvexa(&[
        "calc",
        "2 barg_site - 2 barg_site",
        "--config",
        &cfg,
        "--to",
        "bar",
    ]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stderr.contains("kind_mismatch"), "{}", r.stderr);
    // a plain conversion of the point is unaffected
    let r = dimvexa(&["convert", "2", "barg_site", "bar", "--config", &cfg]);
    assert_eq!(r.stdout.trim(), "3.01325 bar", "{}", r.stderr);
}

#[test]
fn an_approximate_zero_is_not_an_exact_root() {
    // (1e20 + sqrt(2)) - 1e20 cancels to 0 in f64; its root is not an exact 0
    let r = dimvexa(&["calc", "sqrt((1e20 + sqrt(2)) - 1e20)", "--json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("\"exact\":false"), "{}", r.stdout);
    assert!(r.stdout.contains("\"fraction\":null"), "{}", r.stdout);
}

#[test]
fn an_approximate_operand_makes_min_and_max_approximate() {
    for f in ["max", "min"] {
        let expr = format!("{f}(1, (1e20 + sqrt(2)) - 1e20)");
        let r = dimvexa(&["calc", &expr, "--json"]);
        assert_eq!(r.code, 0, "{}", r.stderr);
        assert!(r.stdout.contains("\"exact\":false"), "{expr}: {}", r.stdout);
    }
    // two exact numbers stay exact
    let r = dimvexa(&["calc", "max(1, 2)", "--json"]);
    assert!(r.stdout.contains("\"exact\":true"), "{}", r.stdout);
}

#[test]
fn a_temperature_difference_scaled_by_a_plain_number_stays_a_difference() {
    // it printed -263.15 degC
    for expr in ["50 % * 20 delta_degC", "20 delta_degC * 50 %"] {
        let r = dimvexa(&["calc", expr, "--to", "degC"]);
        assert_eq!(r.code, 1, "{expr}: {}", r.stdout);
        assert!(r.stderr.contains("kind_mismatch"), "{}", r.stderr);
    }
    let r = dimvexa(&["calc", "50 % * 20 delta_degC", "--to", "delta_K", "--json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("\"value\":10"), "{}", r.stdout);
    // the scalar form always worked
    let r = dimvexa(&["calc", "0.5 * 20 delta_degC", "--to", "degC"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
}

#[test]
fn an_angle_does_not_turn_a_temperature_difference_into_a_point() {
    // it printed -272.15 degC
    for to in ["degC", "K", "delta_K"] {
        let r = dimvexa(&["convert", "1", "rad*delta_K", to]);
        assert_eq!(r.code, 1, "{to}: {}", r.stdout);
        assert!(r.stderr.contains("kind_mismatch"), "{}", r.stderr);
    }
    // an angle still converts to a plain number
    assert_eq!(dimvexa(&["convert", "180", "deg", "1"]).code, 0);
    assert_eq!(dimvexa(&["convert", "1", "rad/s", "1/s"]).code, 0);
}

#[test]
fn a_tiny_value_is_never_a_row_of_zeros() {
    let r = dimvexa(&["convert", "1", "eV", "J", "--json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .contains("\"output\":{\"value\":\"1.602176634e-19\""),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains("0.000000000000000"), "{}", r.stdout);
}

/// The guide's gauge example shows `calc` commands: each is run and its output must be the one
/// printed (the `convert` ones and the TOML are checked in the `cli_*.rs` files).
#[test]
fn the_guide_shows_the_real_output_of_the_gauge_calculations() {
    let root = format!("{}/../..", env!("CARGO_MANIFEST_DIR"));
    let guide = std::fs::read_to_string(format!("{root}/docs/guide.md")).unwrap();
    for expr in [
        "3 barg_site - 1 barg_site",
        "2 barg_site + 1 delta_bar",
        "2 barg_site - 2 barg_site",
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_dimvexa"))
            .current_dir(&root)
            .args(["calc", expr, "--config", "examples/configs/ambient.toml"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{expr}");
        let shown = format!(
            "$ dimvexa calc \"{expr}\" --config examples/configs/ambient.toml\n{}",
            String::from_utf8(out.stdout).unwrap()
        );
        assert!(guide.contains(&shown), "the guide does not show:\n{shown}");
    }
}
