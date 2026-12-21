// SPDX-License-Identifier: MIT OR Apache-2.0
//! Integration tests of the `dimvexa` binary: `dimvexa calc`: equations, names, constants, output and errors.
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

use std::path::PathBuf;
use support::json;
use support::{calc, dimvexa, dimvexa_at_root, guide, readme_section};

/// The result of an equation, exact when the mathematics is exact, with the unit asked for.
#[test]
fn calc_prints_an_exact_result_like_convert_and_an_approximate_one_with_a_sign() {
    let r = calc(&["2 kip/ft * (20 ft)^2 / 8", "--to", "kN*m"]);
    assert_eq!(
        (r.code, r.stdout.as_str(), r.stderr.as_str()),
        (0, "135.58179483314004 kN*m\n", "")
    );
    assert_eq!(calc(&["sqrt(9 m2)"]).stdout, "3 m\n");
    assert_eq!(
        calc(&["100 kg * 1 g_n * sin(30 deg)", "--to", "N"]).stdout,
        "490.3325 N\n"
    );
    // not a fraction: approximate, and labelled
    let r = calc(&["sqrt(2 m2)"]);
    assert_eq!(r.stdout, "≈ 1.4142135623730951 m\n");
    // a plain number has no unit to print
    assert_eq!(calc(&["3 m / 2 m"]).stdout, "1.5\n");
    assert_eq!(calc(&["20 degC + 5 K"]).stdout, "25 degC\n");
    assert_eq!(calc(&["2 * pi * 1 rad", "--to", "deg"]).stdout, "360 deg\n");
}

/// Quantities written in the equation and the same equation over `--var` names agree, and
/// several words are one expression.
#[test]
fn calc_inline_quantities_and_named_values_give_the_same_result() {
    let inline = calc(&[
        "0.61 * 10 cm2 * sqrt(2 * 50 kPa / 998 kg/m3)",
        "--to",
        "L/s",
    ]);
    let named = calc(&[
        "Cd * A * sqrt(2 * dp / rho)",
        "--var",
        "Cd=0.61",
        "--var",
        "A=10 cm2",
        "--var",
        "dp=50 kPa",
        "--var",
        "rho=998 kg/m3",
        "--to",
        "L/s",
    ]);
    assert_eq!(inline.code, 0, "{}", inline.stderr);
    assert_eq!(inline.stdout, "≈ 6.106109165276735 L/s\n");
    assert_eq!(named.stdout, inline.stdout);
    // `--var=NAME=VALUE`, a name used twice (the later wins) and a mix of both styles
    let mixed = calc(&[
        "Cd * 10 cm2 * sqrt(2 * dp / 998 kg/m3)",
        "--var=Cd=0.61",
        "--var",
        "dp=1 kPa",
        "--var",
        "dp=50 kPa",
        "--to",
        "L/s",
    ]);
    assert_eq!(mixed.stdout, inline.stdout);
    // words that the shell split are joined with spaces
    assert_eq!(
        dimvexa(&["calc", "2", "m", "*", "3", "m", "--to", "cm2"]).stdout,
        "60000 cm^2\n"
    );
}

#[test]
fn calc_x_to_the_one_half_is_the_square_root() {
    for expr in ["x^0.5", "x^(1/2)", "sqrt(x)"] {
        let r = calc(&[expr, "--var", "x=9 m2"]);
        assert_eq!(r.stdout, "3 m\n", "{expr}");
    }
    assert_eq!(calc(&["y^(1/3)", "--var", "y=8"]).stdout, "2\n");
    assert_eq!(calc(&["y^(2/3)", "--var", "y=8"]).stdout, "4\n");
}

#[test]
fn calc_exact_adds_the_fraction_of_an_exact_result() {
    assert_eq!(
        calc(&["1 m / 3", "--exact"]).stdout,
        "1/3 = 0.3333333333333333… m\n"
    );
    assert_eq!(calc(&["3 m / 3", "--exact"]).stdout, "1 m\n");
    // an approximate result has no fraction
    assert_eq!(
        calc(&["sqrt(2 m2)", "--exact"]).stdout,
        "≈ 1.4142135623730951 m\n"
    );
}

#[test]
fn calc_json_has_the_documented_fields() {
    let v = json::parse(&calc(&["sqrt(8 m2)", "--to", "cm", "--json"]).stdout).unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.calc/1");
    assert!(v.get("ok").unwrap().as_bool());
    let result = v.get("result").unwrap();
    assert!(!result.get("exact").unwrap().as_bool());
    assert_eq!(result.get("fraction").unwrap(), &json::V::Null);
    assert_eq!(result.get("unit").unwrap().as_str(), "cm");
    assert_eq!(result.get("kind").unwrap().as_str(), "plain");
    assert_eq!(result.get("dimension").unwrap().as_array().len(), 7);
    // an exact result carries its fraction
    let v = json::parse(&calc(&["1 m / 3", "--json"]).stdout).unwrap();
    let result = v.get("result").unwrap();
    assert!(result.get("exact").unwrap().as_bool());
    assert_eq!(result.get("fraction").unwrap().as_str(), "1/3");
    // the names are listed in the order given
    let v = json::parse(&calc(&["a + b", "--var", "a=1 m", "--var", "b=2 m", "--json"]).stdout)
        .unwrap();
    let vars = v.get("variables").unwrap().as_array();
    assert_eq!(vars.len(), 2);
    assert_eq!(vars[0].get("name").unwrap().as_str(), "a");
    assert_eq!(vars[1].get("value").unwrap().as_str(), "2 m");
    assert_eq!(
        v.get("result").unwrap().get("value").unwrap(),
        &json::V::Num(3.0)
    );
    // --pretty is the same document, indented
    let pretty = calc(&["1 m + 1 m", "--pretty"]);
    assert_eq!(pretty.code, 0);
    assert!(pretty.stdout.lines().count() > 5, "{}", pretty.stdout);
}

#[test]
fn calc_failures_use_the_library_codes_and_exit_1() {
    for (expr, code, needle) in [
        ("1 m + 1 s", "dimension_mismatch", "cannot be converted"),
        ("5 PSI", "parse_error", "did you mean the unit psi?"),
        ("5 foo", "parse_error", "not a unit and not a variable"),
        ("nothing * 2", "parse_error", "'nothing' is not a variable"),
        ("1 +", "parse_error", "a value is expected"),
        ("(1 ly)^3", "overflow", "overflow"),
        ("1 m / 0 s", "division_by_zero", "division by zero"),
        ("log(100)", "refused", "ambiguous"),
        ("sqrt(4 m)", "refused", "KL-32"),
        ("frobnicate(1)", "refused", "unknown function"),
    ] {
        let r = calc(&[expr]);
        assert_eq!((r.code, r.stdout.as_str()), (1, ""), "{expr}");
        assert!(
            r.stderr.starts_with(&format!("error[{code}]: ")),
            "{expr}: {}",
            r.stderr
        );
        assert!(r.stderr.contains(needle), "{expr}: {}", r.stderr);
    }
    // a wrong unit for --to, and a wrong value for --var, say which option
    let r = calc(&["1 m", "--to", "s"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("--to s: "), "{}", r.stderr);
    let r = calc(&["1 m", "--var", "a=5 foo"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("--var a: "), "{}", r.stderr);
}

#[test]
fn calc_usage_errors_exit_2() {
    for (args, needle) in [
        (vec!["calc"], "needs an EXPRESSION"),
        (vec!["calc", "1 m", "--var"], "'--var' needs a value"),
        (vec!["calc", "1 m", "--var", "novalue"], "takes NAME=VALUE"),
        (vec!["calc", "1 m", "--var", "=5 m"], "takes NAME=VALUE"),
        (vec!["calc", "1 m", "--var", "a="], "takes NAME=VALUE"),
        (
            vec!["calc", "1 m", "--to", "m", "--to", "cm"],
            "given twice",
        ),
        (vec!["calc", "1 m", "--const", "x"], "takes only EXPRESSION"),
        (vec!["calc", "1 m", "--groups"], "takes only EXPRESSION"),
        (
            vec!["convert", "1", "m", "km", "--var", "a=1 m"],
            "only apply to 'calc'",
        ),
        (vec!["units", "--to", "m"], "only apply to 'calc'"),
    ] {
        let r = dimvexa(&args);
        assert_eq!((r.code, r.stdout.as_str()), (2, ""), "{args:?}");
        assert!(
            r.stderr.starts_with("error[usage]: "),
            "{args:?}: {}",
            r.stderr
        );
        assert!(r.stderr.contains(needle), "{args:?}: {}", r.stderr);
    }
    // in JSON a usage error has the schema of the command
    let v = json::parse(&dimvexa(&["calc", "--json"]).stdout).unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.calc/1");
    assert_eq!(
        v.get("error").unwrap().get("code").unwrap().as_str(),
        "usage"
    );
}

/// A config adds the user's names and units to an equation, as for `convert`.
#[test]
fn calc_uses_the_configs_of_convert() {
    // `ton` is ambiguous without a config
    let r = calc(&["1 ton * 1 g_n", "--to", "N"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.starts_with("error[ambiguous_symbol]"),
        "{}",
        r.stderr
    );
    let r = calc(&["1 ton * 1 g_n", "--to", "N", "--config", "us-customary"]);
    assert_eq!(
        (r.code, r.stdout.as_str()),
        (0, "8896.443230521 N\n"),
        "{}",
        r.stderr
    );
    // a config file: the names of a design office
    let r = dimvexa_at_root(&[
        "calc",
        "60 mph + 10 kph",
        "--to",
        "km/h",
        "--config",
        "examples/configs/engineering.toml",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(r.stdout, "106.56064 km/h\n", "{}", r.stdout);
}

/// Hostile text is an error, never a panic or a hang.
#[test]
fn calc_hostile_expressions_are_errors() {
    let deep = format!("{}1{}", "(".repeat(5000), ")".repeat(5000));
    let long = "1 + ".repeat(2000);
    for expr in [
        deep.as_str(),
        long.as_str(),
        "1e999999999 m",
        "1 @ 2",
        "sqrt(",
        "((",
        "))",
    ] {
        let r = calc(&[expr]);
        assert_eq!(r.code, 1, "{}", &expr[..expr.len().min(20)]);
        assert!(r.stderr.starts_with("error["), "{}", r.stderr);
        assert!(!r.stderr.contains("panicked"), "{}", r.stderr);
    }
}

/// The examples of the guide's `dimvexa calc` section print exactly what it says.
#[test]
fn guide_calc_examples_are_what_the_cli_prints() {
    let section = readme_section(&guide(), "### Equations: `dimvexa calc`");
    for (expr, args, out) in [
        (
            "2 kip/ft * (20 ft)^2 / 8",
            vec!["--to", "kN*m"],
            "135.58179483314004 kN*m",
        ),
        ("sqrt(9 m2)", vec![], "3 m"),
        (
            "100 kg * 1 g_n * sin(30 deg)",
            vec!["--to", "N"],
            "490.3325 N",
        ),
        ("sqrt(2 m2)", vec![], "≈ 1.4142135623730951 m"),
    ] {
        assert!(section.contains(&format!("{out}\n")), "{out}");
        let mut a = vec![expr];
        a.extend(args);
        assert_eq!(calc(&a).stdout, format!("{out}\n"), "{expr}");
    }
}

/// `--` ends the options, so an expression may look like one.
#[test]
fn calc_double_dash_lets_an_expression_start_like_an_option() {
    let r = dimvexa(&["calc", "--var", "h=3 m", "--", "-h"]);
    assert_eq!((r.code, r.stdout.as_str()), (0, "-3 m\n"), "{}", r.stderr);
    assert_eq!(
        dimvexa(&["calc", "--", "-y + 4 m", "--var", "y=3 m"]).code,
        1
    );
    assert_eq!(
        dimvexa(&["calc", "--var", "y=3 m", "--", "-y + 4 m"]).stdout,
        "1 m\n"
    );
    // an empty unit is a usage error, as is a name that is not an identifier
    let r = dimvexa(&["calc", "1 m", "--to", ""]);
    assert_eq!(r.code, 2, "{}", r.stderr);
}

/// The README's `dimvexa calc` examples print what it says.
#[test]
fn readme_calc_examples_are_what_the_cli_prints() {
    let readme =
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../README.md"))
            .unwrap();
    for expr in [
        "2 kip/ft * (20 ft)^2 / 8 --to kN*m",
        "sqrt(9 m2)",
        "sqrt(2 m2)",
    ] {
        let (e, to) = expr
            .split_once(" --to ")
            .map_or((expr, None), |(e, t)| (e, Some(t)));
        let mut args = vec!["calc", e];
        if let Some(t) = to {
            args.extend(["--to", t]);
        }
        let r = dimvexa(&args);
        assert_eq!(r.code, 0, "{expr}: {}", r.stderr);
        assert!(
            readme.contains(&format!("{}\n", r.stdout.trim_end())),
            "{expr}"
        );
        assert!(
            readme.contains(&format!("$ dimvexa calc \"{e}\"")),
            "{expr}"
        );
    }
}

/// A name that is also a unit written in the equation is refused, not guessed.
#[test]
fn calc_refuses_a_name_that_is_also_a_unit_in_the_equation() {
    for (expr, var) in [
        ("0.5 h", "h=3 m"),
        ("2 m", "m=3 kg"),
        ("2 m3", "m=3 kg"),
        ("1 kg/m", "m=3 kg"),
    ] {
        let r = calc(&[expr, "--var", var]);
        assert_eq!(r.code, 1, "{expr}");
        assert!(
            r.stderr.starts_with("error[invalid_definition]: "),
            "{expr}: {}",
            r.stderr
        );
        assert!(r.stderr.contains("is also a unit"), "{}", r.stderr);
    }
    // standing alone, or as a different symbol, the name is the value
    assert_eq!(calc(&["h * 2", "--var", "h=3 m"]).stdout, "6 m\n");
    assert_eq!(calc(&["m * 2 cm", "--var", "m=3"]).stdout, "6 cm\n");
    assert_eq!(calc(&["0.5 h + hh", "--var", "hh=3 h"]).stdout, "3.5 h\n");
}

/// The SI constants are names in every equation; a `--var` that replaces one is warned about.
#[test]
fn calc_knows_the_si_constants_and_warns_when_a_name_replaces_one() {
    assert_eq!(
        calc(&["boltzmann_constant * 300 K"]).stdout,
        "4.141947e-21 J\n"
    );
    assert_eq!(
        calc(&["planck_constant * speed_of_light / 500 nm", "--to", "J"]).stdout,
        "3.972891714297857e-19… J\n",
    );
    assert_eq!(
        calc(&["molar_gas_constant", "--to", "J/(mol*K)"]).stdout,
        "8.31446261815324 J/(mol*K)\n"
    );
    let r = calc(&["elementary_charge * 2", "--var", "elementary_charge=3 C"]);
    assert_eq!((r.code, r.stdout.as_str()), (0, "6 C\n"));
    assert_eq!(
        r.stderr,
        "warning: the name 'elementary_charge' replaces the constant elementary_charge; the value you gave is used\n"
    );
    let r = calc(&["x", "--var", "x=1 m", "--var", "x=2 m"]);
    assert_eq!(r.stdout, "2 m\n");
    assert!(r.stderr.contains("'x' is given twice"), "{}", r.stderr);
    let v = json::parse(
        &calc(&[
            "elementary_charge",
            "--var",
            "elementary_charge=3 C",
            "--json",
        ])
        .stdout,
    )
    .unwrap();
    assert_eq!(v.get("warnings").unwrap().as_array().len(), 1);
    // pi cannot be replaced
    assert_eq!(calc(&["pi", "--var", "pi=3"]).code, 1);
}

/// `molar_gas_constant` is exactly `avogadro_constant * boltzmann_constant`, and the ideal gas law reads as written.
#[test]
fn calc_ideal_gas_constant_is_n_a_times_k_b_and_runs_the_gas_law() {
    assert_eq!(
        calc(&[
            "avogadro_constant * boltzmann_constant - molar_gas_constant",
            "--to",
            "J/(mol*K)"
        ])
        .stdout,
        "0 J/(mol*K)\n"
    );
    // p = n R T / V: 1 mol at 273.15 K in 22.414 L
    let r = calc(&[
        "1 mol * molar_gas_constant * 273.15 K / 22.414 L",
        "--to",
        "kPa",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.starts_with("101.32"), "{}", r.stdout);
    // a radius called R replaces the constant, with a warning
    let r = calc(&["2 * molar_gas_constant", "--var", "molar_gas_constant=3 m"]);
    assert_eq!(r.stdout, "6 m\n");
    assert!(
        r.stderr
            .contains("replaces the constant molar_gas_constant"),
        "{}",
        r.stderr
    );
}

#[test]
fn calc_c_is_the_speed_of_light() {
    assert_eq!(
        calc(&["speed_of_light", "--to", "km/s"]).stdout,
        "299792.458 km/s\n"
    );
    // E = m c^2 is exact (89875517873681764 J); the f64 shown is marked as rounded
    let r = calc(&["1 kg * speed_of_light^2", "--to", "J", "--exact"]);
    assert_eq!(r.stdout, "89875517873681764 J\n");
    assert_eq!(
        calc(&["1 kg * speed_of_light^2", "--to", "J"]).stdout,
        "8.987551787368176e16… J\n"
    );
}

/// Config constants are names in equations; `x.to(UNIT)` converts inside an equation; `2 pi r`, `x^n`
/// and the engineer's notation are read.
#[test]
fn calc_reads_config_constants_to_pi_names_exponents_and_notation() {
    let r = calc(&["1 L * water_25C", "--config", "water", "--to", "kg"]);
    assert_eq!(
        (r.code, r.stdout.as_str()),
        (0, "0.99704702 kg\n"),
        "{}",
        r.stderr
    );
    // without the config the name does not exist
    assert_eq!(calc(&["water_25C"]).code, 1);
    // pV = nRT with T in degrees Celsius
    let r = calc(&[
        "n * molar_gas_constant * T.to(K) / V",
        "--var",
        "n=2 mol",
        "--var",
        "T=20 degC",
        "--var",
        "V=50 L",
        "--to",
        "kPa",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.starts_with("97.4953886604649"), "{}", r.stdout);
    assert_eq!(calc(&["68 degF.to(K)"]).stdout, "293.15 K\n");
    assert_eq!(calc(&["5 m.to(K)"]).code, 1);
    // pi after a number and before a name
    assert_eq!(
        calc(&["2 pi r", "--var", "r=3 m"]).stdout,
        "18.84955592153876… m\n"
    );
    assert_eq!(calc(&["2 pi"]).stdout, "6.283185307179586…\n");
    // exponents are exact expressions
    assert_eq!(calc(&["2^3^2"]).stdout, "512\n");
    assert_eq!(
        calc(&["x^n", "--var", "x=9 m2", "--var", "n=0.5"]).stdout,
        "3 m\n"
    );
    assert_eq!(calc(&["2^sqrt(2)"]).code, 1);
    // superscripts, dots, crosses, any whitespace
    assert_eq!(calc(&["10 m² · 3 m"]).stdout, "30 m^3\n");
    assert_eq!(calc(&["1 kg·m/s²"]).stdout, "1 kg*m/s^2\n");
    assert_eq!(calc(&["3 × 4 m"]).stdout, "12 m\n");
    assert_eq!(calc(&["2 m\t*\n3 m"]).stdout, "6 m^2\n");
}

/// A number before a variable that is not a unit multiplies (`2 r`); before a name that is also
/// a unit (`0.5 h`) it is refused, and the error only says "unit" when the name is one.
#[test]
fn calc_a_number_before_a_variable_multiplies_unless_the_name_is_a_unit() {
    assert_eq!(calc(&["2 r", "--var", "r=3 m"]).stdout, "6 m\n");
    // `r2` is a name, not `r^2`: the square is written with ^
    assert_eq!(calc(&["2 r^2", "--var", "r=3 m"]).stdout, "18 m^2\n");
    let r = calc(&["2 r2", "--var", "r=3 m"]);
    assert!(
        r.stderr
            .contains("'r2' in '2 r2' is not a unit and not a variable"),
        "{}",
        r.stderr
    );
    // after a division `2 r` has two readings: the user writes the operator or parentheses
    let r = calc(&["10 m / 2 r", "--var", "r=3 s"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.contains("can be read (a / 2) * r or a / (2 * r)"),
        "{}",
        r.stderr
    );
    assert_eq!(
        calc(&["10 m / (2 r)", "--var", "r=3 s"]).stdout,
        "1.6666666666666667… m/s\n"
    );
    assert_eq!(calc(&["10 m / 2 * r", "--var", "r=3 s"]).stdout, "15 m*s\n");
    assert_eq!(calc(&["10 m * 2 r", "--var", "r=3 s"]).stdout, "60 m*s\n");

    // no variable: an unknown unit, never a claim about a variable
    let r = calc(&["2 r"]);
    assert!(r.stderr.starts_with("error[parse_error]"), "{}", r.stderr);
    assert!(
        r.stderr.contains("not a unit and not a variable"),
        "{}",
        r.stderr
    );
    // a name that is also a unit is refused, and says so
    let r = calc(&["0.5 h", "--var", "h=3 m"]);
    assert!(
        r.stderr.contains("the name 'h' is also a unit"),
        "{}",
        r.stderr
    );
    assert!(
        !calc(&["2 r", "--var", "r=3 m"])
            .stderr
            .contains("not a unit")
    );
}

/// `r` and `r2` are two names: `2 r2` is the number times the variable `r2`, and the square of
/// `r` is written `r^2`.
#[test]
fn calc_r_and_r2_are_different_names() {
    for order in [["r=3 m", "r2=5 m"], ["r2=5 m", "r=3 m"]] {
        let r = calc(&["2 r2 + r", "--var", order[0], "--var", order[1]]);
        assert_eq!(
            (r.code, r.stdout.as_str()),
            (0, "13 m\n"),
            "{order:?}: {}",
            r.stderr
        );
        // the square of r is written with ^: 2 * 9 m2 / 5 m
        assert_eq!(
            calc(&["2 r^2 / r2", "--var", order[0], "--var", order[1]]).stdout,
            "3.6 m\n"
        );
    }
    // a variable that the equation does not read is an error, not ignored
    let r = calc(&["2 r2", "--var", "r=3 m", "--var", "r2=5 m"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr
            .contains("the variable 'r' is not used in the equation '2 r2'"),
        "{}",
        r.stderr
    );
    assert_eq!(calc(&["2 r2", "--var", "r2=5 m"]).stdout, "10 m\n");
    assert_eq!(
        calc(&["v1 + v10", "--var", "v1=1 m", "--var", "v10=2 m"]).stdout,
        "3 m\n"
    );
    // a name is letters, digits and underscores
    for bad in ["r-2=1 m", "r.2=1 m", "r 2=1 m", "2x=1 m"] {
        let r = calc(&["1 m", "--var", bad]);
        assert!(
            r.stderr.starts_with("error[invalid_definition]"),
            "{bad}: {}",
            r.stderr
        );
    }
}

/// `a / 2 pi` and `a / pi r^2` are refused (two readings); with parentheses or an operator they
/// are fine, and so is a product that is not after a division.
#[test]
fn calc_a_division_before_an_implicit_pi_product_is_refused() {
    for expr in ["10 m / 2 pi", "10 m / pi r^2"] {
        let r = calc(&[expr, "--var", "r=2 m"]);
        assert_eq!(r.code, 1, "{expr}");
        assert!(
            r.stderr
                .contains("can be read (a / 2) * pi or a / (2 * pi)"),
            "{}",
            r.stderr
        );
    }
    assert_eq!(calc(&["10 m / (2 pi)"]).stdout, "1.5915494309189533… m\n");
    assert_eq!(calc(&["10 m / 2 * pi"]).stdout, "15.707963267948966… m\n");
    assert_eq!(calc(&["10 m * 2 pi"]).stdout, "62.83185307179586… m\n");
    assert_eq!(
        calc(&["2 pi r", "--var", "r=3 m"]).stdout,
        "18.84955592153876… m\n"
    );
}

/// The short constant symbols of `examples/configs/engineering.toml` equal the built-in constants
/// exactly, and the equation reads as an engineer writes it.
#[test]
fn engineering_config_short_symbols_equal_the_built_in_constants() {
    let config = ["--config", "examples/configs/engineering.toml"];
    for (short, long) in [
        ("R", "molar_gas_constant"),
        ("c", "speed_of_light"),
        ("k_B", "boltzmann_constant"),
        ("N_A", "avogadro_constant"),
        ("h_P", "planck_constant"),
        ("q_e", "elementary_charge"),
    ] {
        let mut a = vec!["--exact", short];
        let mut b = vec!["--exact", long];
        a.splice(0..0, ["calc"]);
        b.splice(0..0, ["calc"]);
        a.extend(config);
        b.extend(config);
        // the same exact value and unit, character for character
        let (x, y) = (dimvexa_at_root(&a), dimvexa_at_root(&b));
        assert_eq!((x.code, y.code), (0, 0), "{short}: {}", x.stderr);
        assert_eq!(x.stdout, y.stdout, "{short} vs {long}");
    }
    let r = dimvexa_at_root(&[
        "calc",
        "n * R * T.to(K) / V",
        "--var",
        "n=2 mol",
        "--var",
        "T=20 degC",
        "--var",
        "V=50 L",
        "--to",
        "kPa",
        "--config",
        "examples/configs/engineering.toml",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.starts_with("97.4953886604649"), "{}", r.stdout);
}

/// `2 r r` is two names in a row: the error says to write the product with `*`.
#[test]
fn calc_two_names_in_a_row_need_an_operator() {
    let r = calc(&["2 r r", "--var", "r=3 m"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr
            .contains("two names or values in a row need an operator"),
        "{}",
        r.stderr
    );
    assert_eq!(calc(&["2 r * r", "--var", "r=3 m"]).stdout, "18 m^2\n");
}

/// A variable may not take the name of an ambiguous unit symbol either (`ton`).
#[test]
fn calc_a_variable_named_like_an_ambiguous_unit_is_refused() {
    let r = calc(&["2 ton", "--var", "ton=3"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.starts_with("error[invalid_definition]: "),
        "{}",
        r.stderr
    );
    assert!(r.stderr.contains("'ton' is also a unit"), "{}", r.stderr);
}

/// A warning is shown when the calculation fails too, in text as in JSON.
#[test]
fn calc_warnings_are_not_lost_when_the_calculation_fails() {
    for json in [false, true] {
        let mut args = vec!["speed_of_light * 1 s", "--to", "m"];
        args.extend(["--var", "speed_of_light=3"]);
        if json {
            args.push("--json");
        }
        let r = calc(&args);
        assert_eq!(r.code, 1);
        assert!(
            r.stderr
                .contains("warning: the name 'speed_of_light' replaces"),
            "json={json}: {}",
            r.stderr
        );
    }
}

/// Errors about a number or a name quote the equation and say what is wrong.
#[test]
fn calc_syntax_errors_quote_the_equation_and_name_the_problem() {
    for (expr, needle) in [
        ("1..5", "cannot parse '1..5' at position 0"),
        ("1.2.3 m", "cannot parse '1.2.3 m' at position 0"),
        ("5. m", "cannot parse '5. m' at position 0"),
        ("x", "'x' is not a variable of this equation"),
        ("1 m/s / s", "'s' is a unit, and a unit needs a number"),
        ("2 x y", "unexpected 'y'"),
    ] {
        let r = if expr == "2 x y" {
            calc(&[expr, "--var", "x=3", "--var", "y=4"])
        } else {
            calc(&[expr])
        };
        assert_eq!(r.code, 1, "{expr}");
        assert!(r.stderr.contains(needle), "{expr}: {}", r.stderr);
    }
}

/// A sum with different powers of pi is approximate (`≈`), and refused when `--exact` is given.
#[test]
fn calc_a_sum_with_pi_is_approximate_unless_exact_is_asked() {
    assert_eq!(calc(&["1 + pi"]).stdout, "≈ 4.141592653589793\n");
    assert_eq!(
        calc(&["2 * pi * 1 m + 3 m"]).stdout,
        "≈ 9.283185307179586 m\n"
    );
    let r = calc(&["1 + pi", "--exact"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.starts_with("error[unrepresentable]"),
        "{}",
        r.stderr
    );
}
