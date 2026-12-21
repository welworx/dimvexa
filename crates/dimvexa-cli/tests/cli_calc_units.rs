// SPDX-License-Identifier: MIT OR Apache-2.0
//! Integration tests of the `dimvexa` binary: `dimvexa calc`: units, temperatures, angles and number formats.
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
use support::{calc, dimvexa};

/// An exact result that the printed number does not equal is marked with `…`; one that it
/// equals is not; an exact value beyond `f64` is printed from the exact value.
#[test]
fn calc_marks_rounded_exact_results_and_prints_values_beyond_f64() {
    for (expr, text) in [
        ("1 m / 3", "0.3333333333333333… m"),
        ("1 ft + 1 m", "4.2808398950131235… ft"),
        ("0.1 + 0.2", "0.3"),
        ("1 m / 8", "0.125 m"),
        ("3 m / 3", "1 m"),
        ("1e300 * 1e300 m", "1e600 m"),
        ("1e-400 m", "1e-400 m"),
        ("1e300 m * 1e300", "1e600 m"),
        ("sqrt(2 m2)", "≈ 1.4142135623730951 m"),
    ] {
        let r = calc(&[expr]);
        assert_eq!(
            (r.code, r.stdout.as_str()),
            (0, format!("{text}\n").as_str()),
            "{expr}: {}",
            r.stderr
        );
    }
    let v = json::parse(&calc(&["1 m / 3", "--json"]).stdout).unwrap();
    assert!(v.get("result").unwrap().get("rounded").unwrap().as_bool());
    let v = json::parse(&calc(&["1e300 * 1e300 m", "--json"]).stdout).unwrap();
    let result = v.get("result").unwrap();
    assert_eq!(result.get("value").unwrap(), &json::V::Null);
    assert_eq!(result.get("fraction").unwrap().as_str(), "10^600");
    // the stated range of an approximate result is still an error, with a clear message
    let r = calc(&["exp(1000)"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.contains("outside the range of an f64"),
        "{}",
        r.stderr
    );
}

/// `sin` and `cos` take one angle unit: not `deg*deg`, not `1/rad`.
#[test]
fn calc_trig_needs_one_angle_unit() {
    for expr in ["sin(30 deg * 30 deg)", "sin(1 / (1 rad))", "cos(30)"] {
        let r = calc(&[expr]);
        assert!(
            r.stderr.starts_with("error[refused]"),
            "{expr}: {}",
            r.stderr
        );
    }
    assert_eq!(calc(&["sin(pi/6 * 1 rad)"]).stdout, "0.5\n");
    // plain numbers over `6 rad` give the angle of the whole term
    assert_eq!(calc(&["sin(pi/6 rad)"]).stdout, "0.5\n");
    assert_eq!(calc(&["sin(30 deg)"]).stdout, "0.5\n");
    assert_eq!(calc(&["cos(2 * 30 deg)"]).stdout, "0.5\n");
}

/// `tan` and the inverse functions: exact at the special values, approximate otherwise.
#[test]
fn calc_inverse_trigonometry_returns_an_angle() {
    assert_eq!(calc(&["tan(45 deg)"]).stdout, "1\n");
    assert_eq!(
        calc(&["atan2(1 m, 100 cm)", "--to", "deg"]).stdout,
        "45 deg\n"
    );
    assert_eq!(calc(&["acos(0.5)", "--to", "deg"]).stdout, "60 deg\n");
    assert_eq!(
        calc(&["asin(0.5)", "--exact"]).stdout,
        "1/6 pi = 0.5235987755982989… rad\n"
    );
    // the platform's libm decides the last digit (Linux 63.434948822922, macOS
    // 63.43494882292202): compare the number, not the text
    let out = calc(&["atan(2)", "--to", "deg"]).stdout;
    let number: f64 = out
        .strip_prefix("≈ ")
        .and_then(|rest| rest.strip_suffix(" deg\n"))
        .and_then(|digits| digits.parse().ok())
        .unwrap_or(f64::NAN);
    assert!((number - 63.434_948_822_922_01).abs() < 1e-12, "{out}");
    for expr in [
        "tan(90 deg)",
        "asin(2)",
        "atan2(1 m, 1 s)",
        "atan2(0 m, 0 m)",
        "tan(1)",
    ] {
        let r = calc(&[expr]);
        assert!(
            r.stderr.starts_with("error[refused]"),
            "{expr}: {}",
            r.stderr
        );
    }
}

/// Units are merged and cancelled, never renamed.
#[test]
fn calc_merges_and_cancels_the_unit_but_never_renames_it() {
    for (expr, text) in [
        ("1 m * 1 m", "1 m^2"),
        ("10 kWh/100km * 250 km", "25 kWh"),
        ("8.314 J/(mol*K) * 300 K * 1 mol / 1 m3", "2494.2 J/m^3"),
        ("1 J / 1 N", "1 J/N"),
        ("2 km * 3 m", "6 km*m"),
    ] {
        assert_eq!(calc(&[expr]).stdout, format!("{text}\n"), "{expr}");
    }
}

/// Review round 3: a name after `^`, negative temperature points, exact quarter-turn reduction,
/// roots beyond f64, large plain powers, `--pretty` with `--`.
#[test]
fn calc_review_round_three_regressions() {
    // `x^2 n` must not silently read `2 n` as the exponent
    let r = calc(&["x^2 n", "--var", "x=10 m", "--var", "n=2"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("after '^' is ambiguous"), "{}", r.stderr);
    assert_eq!(
        calc(&["x^2 * n", "--var", "x=10 m", "--var", "n=2"]).stdout,
        "200 m^2\n"
    );
    assert_eq!(
        calc(&["x^(2 n)", "--var", "x=10 m", "--var", "n=2"]).stdout,
        "10000 m^4\n"
    );
    // a negative temperature point
    assert_eq!(calc(&["-40 degC"]).stdout, "-40 degC\n");
    assert_eq!(calc(&["-40 degF", "--to", "degC"]).stdout, "-40 degC\n");
    assert_eq!(calc(&["-40 degC + 10 delta_degC"]).stdout, "-30 degC\n");
    assert_eq!(calc(&["-3 m"]).stdout, "-3 m\n");
    // degree trigonometry keeps its digits near the quarter turns (exact angle reduction)
    for (expr, want) in [
        ("sin(179.9999999 deg)", 1.745_329_251_994_329_6e-9),
        ("sin(359.99999999 deg)", -1.745_329_251_994_329_6e-10),
        ("cos(90.0000001 deg)", -1.745_329_251_994_329_6e-9),
        ("tan(89.9999999 deg)", 572_957_795.130_823_2),
    ] {
        let out = calc(&[expr]).stdout;
        let got: f64 = out.trim().trim_start_matches("≈ ").parse().unwrap();
        assert!(((got - want) / want).abs() < 1e-15, "{expr}: {out}");
    }
    // roots of values beyond f64, and plain numbers to large powers
    let out = calc(&["hypot(1e200, 1e200)"]).stdout;
    let got: f64 = out.trim().trim_start_matches("≈ ").parse().unwrap();
    assert!(
        ((got / 1.414_213_562_373_095e200) - 1.0).abs() < 1e-15,
        "{out}"
    );
    assert_eq!(calc(&["1^128"]).stdout, "1\n");
    assert_eq!(calc(&["10^-400"]).stdout, "1e-400\n");
    assert_eq!(calc(&["-2.5e-400"]).stdout, "-25e-401\n");
    // --pretty with --, and options only before it
    let r = calc(&["--pretty", "--", "1 m / 3"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.lines().count() > 5, "{}", r.stdout);
    // a defined variable swallowed by a unit says so
    let r = calc(&["2 m/r", "--var", "r=3 s"]);
    assert!(
        r.stderr.contains("'r' is a variable, not part of the unit"),
        "{}",
        r.stderr
    );
    assert!(r.stderr.contains("as in '2 m / r'"), "{}", r.stderr);
    // an unknown name with a close unit still says it may be a variable
    let r = calc(&["2 v"]);
    assert!(
        r.stderr
            .contains("not a unit and not a variable (did you mean the unit V?)"),
        "{}",
        r.stderr
    );
}

/// A kelvin value scales by a plain number (both orders); a Celsius point does not; a spaced
/// superscript belongs to the unit before it.
#[test]
fn calc_a_converted_temperature_scales_and_a_spaced_superscript_is_part_of_the_unit() {
    assert_eq!(calc(&["2 * 20 degC.to(K)"]).stdout, "586.3 K\n");
    assert_eq!(calc(&["20 degC.to(K) * 2"]).stdout, "586.3 K\n");
    assert_eq!(calc(&["20 degC.to(K) / 2"]).stdout, "146.575 K\n");
    assert_eq!(
        calc(&["molar_gas_constant * 20 degC.to(K) * 2"]).stdout,
        "4874.769433023244… J/mol\n"
    );
    assert_eq!(calc(&["2 * 300 K"]).stdout, "600 K\n");
    assert_eq!(calc(&["2 * 20 degC"]).code, 1);
    // 2 m ², 2 m² and 2m2 are one quantity
    for expr in ["2 m ²", "2 m²", "2m2", "2 m^2"] {
        assert_eq!(calc(&[expr]).stdout, "2 m^2\n", "{expr}");
    }
}

/// `x.to(UNIT)` converts inside an equation; the dimension must match, and a computed
/// temperature converts to K and degC, also with `--to`.
#[test]
fn calc_dot_to_converts_inside_an_equation_and_checks_the_dimension() {
    for (expr, text) in [
        ("20 degC.to(K)", "293.15 K\n"),
        ("(20 degC).to(K)", "293.15 K\n"),
        ("(5 m + 3 ft).to(cm)", "591.44 cm\n"),
        ("-40 degC.to(K)", "233.15 K\n"),
        ("20 degC.to(K).to(degF)", "68 degF\n"),
        ("5 N.m.to(J)", "5 J\n"),
        ("20 °C.to(K)", "293.15 K\n"),
        ("68 degF.to(degC)", "20 degC\n"),
        ("3 m.to(ft)", "9.84251968503937… ft\n"),
        ("(10 kW * 2 h).to(kW*h)", "20 kW*h\n"),
        ("1000 kg/m3.to(g/cm3)", "1 g/cm^3\n"),
        ("(2 pi * 1 rad).to(deg)", "360 deg\n"),
    ] {
        assert_eq!(calc(&[expr]).stdout, text, "{expr}");
    }
    // a computed temperature converts directly, with --to and with to()
    let gas = "1 atm * 22.414 L / (1 mol * molar_gas_constant)";
    assert_eq!(calc(&[gas, "--to", "K"]).stdout, "273.1503711426203… K\n");
    assert_eq!(
        calc(&[&format!("({gas}).to(degC)")]).stdout,
        calc(&[gas, "--to", "degC"]).stdout
    );
    // the units are checked against what the user wrote
    for (expr, code) in [
        ("5 m.to(K)", "dimension_mismatch"),
        ("5 delta_K.to(K)", "kind_mismatch"),
        ("3 m.to(foo)", "unknown_unit"),
    ] {
        let r = calc(&[expr]);
        assert!(
            r.stderr.starts_with(&format!("error[{code}]")),
            "{expr}: {}",
            r.stderr
        );
    }
    for expr in ["3 m.to()", "3 m.to( )"] {
        let r = calc(&[expr]);
        assert!(
            r.stderr.starts_with("error[parse_error]"),
            "{expr}: {}",
            r.stderr
        );
    }
    // there is no function `to`: a conversion is written `x.to(UNIT)`
    let r = calc(&["to(3 m, ft)"]);
    assert!(
        r.stderr
            .starts_with("error[refused]: refused: unknown function 'to'"),
        "{}",
        r.stderr
    );
}

/// `2^3 m` is `(2^3) m`: the exponent is the number, the unit multiplies the power.
#[test]
fn calc_a_unit_after_an_exponent_multiplies_the_power() {
    for (expr, text) in [
        ("2^3 m", "8 m\n"),
        ("2^3 m^2", "8 m^2\n"),
        ("2^-1 m", "0.5 m\n"),
        ("2^3^2 m", "512 m\n"),
        ("-2^3 m", "-8 m\n"),
        ("10 m / 2^3 m", "1.25\n"),
        ("2^3 * 4 m", "32 m\n"),
    ] {
        assert_eq!(calc(&[expr]).stdout, text, "{expr}");
    }
    assert_eq!(calc(&["x^2 m", "--var", "x=3"]).stdout, "9 m\n");
    // a name could be the exponent (`x^(2 n)`), so it stays refused
    let r = calc(&["x^2 n", "--var", "x=3", "--var", "n=2 m"]);
    assert!(r.stderr.contains("after '^' is ambiguous"), "{}", r.stderr);
}

/// Small leftovers: trailing zeros of a value beyond f64 belong to the power of ten, one over
/// kelvin works, a temperature scale in a compound unit is the interval.
#[test]
fn calc_small_leftovers() {
    assert_eq!(calc(&["1e308 * 10"]).stdout, "1e309\n");
    assert_eq!(calc(&["2 / (300 K)"]).stdout, "0.006666666666666667… 1/K\n");
    assert_eq!(
        calc(&["alpha * 100 K", "--var", "alpha=1.2e-5 1/K"]).stdout,
        "0.0012\n"
    );
    assert_eq!(calc(&["2 / 0 K"]).code, 1);
    // a specific heat per degree Celsius
    let r = calc(&[
        "cp * m * dT",
        "--var",
        "cp=4.186 kJ/(kg*degC)",
        "--var",
        "m=2 kg",
        "--var",
        "dT=10 delta_degC",
        "--to",
        "kJ",
    ]);
    assert_eq!(
        (r.code, r.stdout.as_str()),
        (0, "83.72 kJ\n"),
        "{}",
        r.stderr
    );
    assert_eq!(
        dimvexa(&["convert", "4.186", "kJ/(kg*degC)", "J/(kg*K)"]).stdout,
        "4186 J/(kg*K)\n"
    );
}

/// `--sci` writes the number as `1.5e3`; `--sci=N` gives N significant digits; the unit, the
/// `≈` and the exact fraction stay; only calc takes it.
#[test]
fn calc_sci_writes_the_number_in_scientific_notation() {
    for (args, text) in [
        (vec!["1500 m", "--sci"], "1.5e3 m\n"),
        (vec!["1500 m", "--sci=3"], "1.50e3 m\n"),
        (vec!["1 m / 3", "--sci"], "3.333333333333333e-1… m\n"),
        (vec!["1 m / 3", "--sci=4"], "3.333e-1 m\n"),
        (vec!["1 m / 3", "--sci=4", "--exact"], "1/3 = 3.333e-1 m\n"),
        (vec!["sqrt(2 m2)", "--sci=5"], "≈ 1.4142e0 m\n"),
        (vec!["3 m / 2 m", "--sci"], "1.5e0\n"),
        (vec!["1e300 m * 1e300", "--sci"], "1e600 m\n"),
        (vec!["2.5e-400", "--sci"], "2.5e-400\n"),
        (vec!["-0.00025 m", "--sci"], "-2.5e-4 m\n"),
    ] {
        let r = calc(&args);
        assert_eq!(
            (r.code, r.stdout.as_str()),
            (0, text),
            "{args:?}: {}",
            r.stderr
        );
    }
    // JSON keeps the number as a number
    let v = json::parse(&calc(&["1500 m", "--sci", "--json"]).stdout).unwrap();
    assert_eq!(
        v.get("result").unwrap().get("value").unwrap(),
        &json::V::Num(1500.0)
    );
    for bad in ["--sci=0", "--sci=18", "--sci=x", "--sci="] {
        let r = calc(&["1 m", bad]);
        assert_eq!(r.code, 2, "{bad}");
        assert!(
            r.stderr.contains("'--sci=N' takes 1 to 17"),
            "{bad}: {}",
            r.stderr
        );
    }
    let r = dimvexa(&["convert", "1", "m", "cm", "--sci"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("only apply to 'calc'"), "{}", r.stderr);
}

/// `--autoprefix` picks the SI prefix (a power of 1000) that puts the number between 1 and 1000.
#[test]
fn calc_autoprefix_chooses_the_si_prefix() {
    for (expr, text) in [
        ("1500 m", "1.5 km\n"),
        ("0.0025 m", "2.5 mm\n"),
        ("-1500 m", "-1.5 km\n"),
        ("2500000 m2", "2.5 km^2\n"),
        ("2500 m2", "2500 m^2\n"),
        ("1e-9 s", "1 ns\n"),
        ("1e9 Pa", "1 GPa\n"),
        ("2000 kPa", "2 MPa\n"),
        ("1500 W", "1.5 kW\n"),
        ("2e9 Hz", "2 GHz\n"),
        ("0.001 rad", "1 mrad\n"),
        ("0.5 L", "500 mL\n"),
        ("1500 mg", "1.5 g\n"),
        ("0.0015 kg", "1.5 g\n"),
        ("1 m / 3", "333.3333333333333… mm\n"),
        ("0 m", "0 m\n"),
        // unchanged: compound units, units without prefixes, temperatures, the kilogram
        ("3 m/s", "3 m/s\n"),
        ("5000 ft", "5000 ft\n"),
        ("5 min", "5 min\n"),
        ("20 degC", "20 degC\n"),
        ("300 K", "300 K\n"),
        ("1500 kg", "1500 kg\n"),
        ("1500 g", "1.5 kg\n"),
        ("0.5 t", "500 kg\n"),
        ("0.0005 t", "500 g\n"),
        ("1500 t", "1.5 kt\n"),
    ] {
        let r = calc(&[expr, "--autoprefix"]);
        assert_eq!(
            (r.code, r.stdout.as_str()),
            (0, text),
            "{expr}: {}",
            r.stderr
        );
    }
    // with --sci, and the JSON carries the prefixed unit and value
    assert_eq!(
        calc(&["1500 m", "--autoprefix", "--sci"]).stdout,
        "1.5 km\n"
    );
    let v = json::parse(&calc(&["1500 m", "--autoprefix", "--json"]).stdout).unwrap();
    let result = v.get("result").unwrap();
    assert_eq!(result.get("unit").unwrap().as_str(), "km");
    assert_eq!(result.get("value").unwrap(), &json::V::Num(1.5));
    // --autoprefix chooses the unit, so --to is refused (the code Python and WebAssembly give
    // too); only calc takes the option
    let r = calc(&["1500 m", "--autoprefix", "--to", "cm"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.starts_with("error[refused]: --autoprefix: "),
        "{}",
        r.stderr
    );
    assert_eq!(
        dimvexa(&["convert", "1", "m", "cm", "--autoprefix"]).code,
        2
    );
}

/// Found while testing `--autoprefix`: an approximate number scaled a Celsius point silently
/// (`sqrt(2) * 20 degC`), and an approximate kelvin value could not be converted.
#[test]
fn calc_approximate_temperatures_follow_the_exact_rules() {
    for expr in [
        "sqrt(2) * 20 degC",
        "20 degC / sqrt(2)",
        "sqrt(2) * 68 degF",
    ] {
        let r = calc(&[expr]);
        assert!(
            r.stderr.starts_with("error[refused]"),
            "{expr}: {}",
            r.stderr
        );
        assert!(
            r.stderr.contains("cannot be scaled by a plain number"),
            "{}",
            r.stderr
        );
    }
    // a kelvin value scales and converts, approximate or not
    assert_eq!(
        calc(&["sqrt(2) * 300 K", "--to", "K"]).stdout,
        "≈ 424.26406871192853 K\n"
    );
    assert_eq!(
        calc(&["(sqrt(2) * 300 K).to(mK)"]).stdout,
        "≈ 424264.06871192856 mK\n"
    );
    assert!(
        calc(&["sqrt(2) * 20 degC.to(K)", "--to", "degC"])
            .stdout
            .starts_with("≈ 141.4267")
    );
    assert_eq!(calc(&["sqrt(2) * 20 delta_degC"]).code, 0);
}

/// Review round 4: `^(n)` after a unit, autoprefix on the tonne, `--sci=N` from the exact value,
/// loud underflow, a temperature rate, clearer messages, more superscripts.
#[test]
fn calc_review_round_four_regressions() {
    // a power in parentheses belongs to the unit (it used to raise the whole quantity)
    for (expr, text) in [
        ("2 m^(2)", "2 m^2\n"),
        ("2 m^(-1)", "2 m^-1\n"),
        ("2 kg/m^(3)", "2 kg/m^3\n"),
        ("2 m^(2).to(cm2)", "20000 cm^2\n"),
    ] {
        assert_eq!(calc(&[expr]).stdout, text, "{expr}");
    }
    assert_eq!(calc(&["2 r^(2)", "--var", "r=3 m"]).stdout, "18 m^2\n");
    // autoprefix never turns a valid result into an error: the unit stays when the prefix
    // would read as another unit (`mt`, `ft`, `pt`); a tonne below 1 t reads in kg and g
    for (expr, text) in [
        ("0.5 t", "500 kg\n"),
        ("1e-12 t", "1 \u{b5}g\n"),
        ("1e-15 t", "1 ng\n"),
        ("1500 t", "1.5 kt\n"),
    ] {
        let r = calc(&[expr, "--autoprefix"]);
        assert_eq!(
            (r.code, r.stdout.as_str()),
            (0, text),
            "{expr}: {}",
            r.stderr
        );
    }
    // --sci=N rounds the exact value, halves away from zero, as round() does
    for (args, text) in [
        (vec!["9.995", "--sci=3"], "1.00e1\n"),
        (vec!["0.15", "--sci=1"], "2e-1\n"),
        (vec!["2.5", "--sci=1"], "3e0\n"),
        (vec!["-2.5", "--sci=1"], "-3e0\n"),
        (vec!["0.1 + 0.2", "--sci=17"], "3.0000000000000000e-1\n"),
        (vec!["999.5", "--sci=3"], "1.00e3\n"),
        (vec!["1e600 m", "--sci=3"], "1.00e600 m\n"),
        (vec!["0", "--sci=3"], "0.00e0\n"),
        (vec!["-0.0001235", "--sci=3"], "-1.24e-4\n"),
    ] {
        assert_eq!(calc(&args).stdout, text, "{args:?}");
    }
    assert_eq!(calc(&["round(2.5)"]).stdout, "3\n");
    // an approximate result that would become 0 or a subnormal is an overflow, as loud as a huge one
    for expr in [
        "exp(-746)",
        "exp(710)",
        "sqrt(2) * 1e-200 * 1e-200",
        "sqrt(2) / 1e300 / 1e300",
        "(sqrt(2) * 1e-200)^2",
    ] {
        let r = calc(&[expr]);
        assert!(
            r.stderr.starts_with("error[overflow]"),
            "{expr}: {}",
            r.stderr
        );
    }
    assert_eq!(calc(&["sqrt(2) - sqrt(2)"]).stdout, "≈ 0\n");
    assert_eq!(calc(&["exp(-700)"]).code, 0);
    // a point divided by something that is not a number is a rate; in a product or a
    // denominator it is ambiguous and refused
    assert_eq!(calc(&["20 degC / 2 s"]).stdout, "10 delta_degC/s\n");
    assert_eq!(calc(&["20 degC / 2 s", "--to", "K/s"]).stdout, "10 K/s\n");
    assert_eq!(calc(&["20 degC / 5 m", "--to", "K/m"]).stdout, "4 K/m\n");
    for expr in [
        "R * 27 degC",
        "2 kg * 20 degF",
        "1 J / 20 degC",
        "20 degC * 3 m",
    ] {
        let r = calc(&[expr, "--var", "R=8.314 J/(mol*K)"]);
        assert!(r.stderr.contains("is ambiguous"), "{expr}: {}", r.stderr);
    }
    let r = calc(&["(20 degC)^2"]);
    assert!(
        r.stderr.contains("cannot be raised to a power"),
        "{}",
        r.stderr
    );
    // clearer messages
    let r = calc(&["2 sin(30 deg)"]);
    assert!(
        r.stderr.contains("needs an operator: write 2 * sin(...)"),
        "{}",
        r.stderr
    );
    let r = calc(&["1 m.TO(ft)"]);
    assert!(r.stderr.contains("in lower case"), "{}", r.stderr);
    // superscripts of any size
    assert_eq!(calc(&["1 m⁴"]).stdout, "1 m^4\n");
    assert_eq!(calc(&["5 s⁻²"]).stdout, "5 s^-2\n");
    assert_eq!(calc(&["3 m¹⁰"]).stdout, "3 m^10\n");
    // the usage line lists the options; warnings are not lost in a JSON error
    let r = calc(&["--json"]);
    assert!(r.stdout.contains("\"ok\":false"), "{}", r.stdout);
    let r = calc(&[
        "molar_gas_constant + 1",
        "--var",
        "molar_gas_constant=1 m",
        "--json",
    ]);
    assert!(
        r.stderr
            .contains("warning: the name 'molar_gas_constant' replaces the constant"),
        "{}",
        r.stderr
    );
}

/// `--autoprefix` reads a repeated unit as its power: `0.5 m * 1 m` is `0.5 m2`.
#[test]
fn calc_autoprefix_prefixes_a_power_that_comes_from_a_product() {
    for (expr, text) in [
        ("0.5 m * 1 m", "500000 mm^2\n"),
        ("0.5 t * 1 t", "500000 kg^2\n"),
        ("1 m * 1 m * 1 m * 0.001", "1000000 mm^3\n"),
        ("3 m * 2 s", "6 m*s\n"),
    ] {
        assert_eq!(calc(&[expr, "--autoprefix"]).stdout, text, "{expr}");
    }
}

/// `--sci` with `--autoprefix` needs no exponent, and the prefix comes from the rounded number.
#[test]
fn calc_sci_with_autoprefix_writes_no_exponent() {
    for (expr, option, text) in [
        ("1500 m", "--sci", "1.5 km\n"),
        ("1500 m", "--sci=3", "1.50 km\n"),
        ("999.9996 m", "--sci=3", "1.00 km\n"),
        ("0.9999996 mm", "--sci=3", "1.00 mm\n"),
        ("15 m", "--sci=3", "15.0 m\n"),
        ("-1500 m", "--sci=2", "-1.5 km\n"),
        ("2500000 m2", "--sci=3", "2.50 km^2\n"),
    ] {
        assert_eq!(calc(&[expr, "--autoprefix", option]).stdout, text, "{expr}");
    }
    // without --autoprefix the exponent stays
    assert_eq!(calc(&["1500 m", "--sci"]).stdout, "1.5e3 m\n");
}

/// A term of plain numbers over `N unit` has the unit as a whole; a unit after any other
/// value belongs to its own number and divides.
#[test]
fn calc_the_unit_after_a_division_follows_one_rule() {
    // plain numbers (and pi) before the `/`: the unit is the unit of the term
    for (expr, text) in [
        ("10/2 s", "5 s\n"),
        ("1/2 kg", "0.5 kg\n"),
        ("-1 / 2 s", "-0.5 s\n"),
        ("5 * 1 / 2 s", "2.5 s\n"),
        ("3 * 10/2 s", "15 s\n"),
        ("1 / -2 s", "-0.5 s\n"),
        ("2 / 3 / 4 s", "0.16666666666666666… s\n"),
        ("(2 / 3) / 4 s", "0.16666666666666666… s\n"),
        ("2^3 / 4 s", "2 s\n"),
        ("1/2 m^2", "0.5 m^2\n"),
        ("(1/2 s)", "0.5 s\n"),
    ] {
        assert_eq!(calc(&[expr]).stdout, text, "{expr}");
    }
    // anything else divides by the quantity
    for (expr, text) in [
        ("10 m / 2 s", "5 m/s\n"),
        ("6 m / 3 / 2 s", "1 m/s\n"),
        ("10/(2 s)", "5 1/s\n"),
        ("10/2 1/s", "5 1/s\n"),
        ("10/2 s^-1", "5 s^-1\n"),
        ("20/100 1/s", "0.2 1/s\n"),
        ("5 1/s", "5 1/s\n"),
        ("60 1/min", "60 1/min\n"),
    ] {
        assert_eq!(calc(&[expr]).stdout, text, "{expr}");
    }
    // a name or a function is not a plain number
    assert_eq!(calc(&["x / 2 s", "--var", "x=4 m"]).stdout, "2 m/s\n");
    assert_eq!(calc(&["a / 2 s", "--var", "a=1"]).stdout, "0.5 1/s\n");
}

/// A temperature point over a temperature is refused (the temperature or a difference?).
#[test]
fn calc_a_point_over_a_temperature_is_refused() {
    let r = calc(&["1 - 20 degC / 300 K"]);
    assert_eq!((r.code, r.stdout.as_str()), (1, ""));
    assert!(r.stderr.starts_with("error[refused]"), "{}", r.stderr);
    assert!(r.stderr.contains("20 degC.to(K)"), "{}", r.stderr);
    assert_eq!(calc(&["1 - 20 degC.to(K) / 300 K"]).code, 0);
    // over something that is not a temperature it is the rate of the interval
    assert_eq!(calc(&["20 degC / 2 s"]).stdout, "10 delta_degC/s\n");
}

/// Cases of the last review: `.to` after a fraction, `^` after `2 x`, min/max with pi, the
/// digits of `--sci` when no prefix is chosen, the tonne with digits, and wording.
#[test]
fn calc_final_review_regressions() {
    // a point never moves to the result: it divides, and that is refused
    for expr in ["1/2 degC", "10/2 degF", "1 / 20 degC"] {
        let r = calc(&[expr]);
        assert_eq!(r.code, 1, "{expr}");
        assert!(r.stderr.contains("ambiguous"), "{expr}: {}", r.stderr);
    }
    assert_eq!(calc(&["1/2 km.to(m)"]).stdout, "500 m\n");
    let r = calc(&["2 * 20 degC"]);
    assert!(r.stderr.starts_with("error[refused]"), "{}", r.stderr);
    // `2 x ^ 2` is ambiguous, `2 x^2` and `2 * x ^ 2` are not
    let with_x = |e: &str| calc(&[e, "--var", "x=3"]);
    assert_eq!(with_x("2 x ^ 2").code, 1);
    assert!(with_x("2 x ^ 2").stderr.contains("ambiguous"));
    assert_eq!(with_x("2 x^2").stdout, "18\n");
    assert_eq!(with_x("2 * x ^ 2").stdout, "18\n");
    // min and max with different powers of pi compare the numbers and keep the winner
    assert_eq!(calc(&["max(1, pi)"]).stdout, "3.141592653589793…\n");
    assert_eq!(
        calc(&["min(10 m, pi * 1 m)"]).stdout,
        "3.141592653589793… m\n"
    );
    assert_eq!(calc(&["max(1, pi)", "--exact"]).code, 1);
    // --sci keeps its exponent when the prefix did not take it
    for (expr, text) in [
        ("1234567 kg", "1.23e6 kg\n"),
        ("123456789 ft", "1.23e8 ft\n"),
        ("1e30 g", "1.00e27 kg\n"),
        ("1500 kg", "1.50e3 kg\n"),
        ("0.99996 t", "1.00 t\n"),
        ("0.5 t", "500. kg\n"),
    ] {
        let r = calc(&[expr, "--autoprefix", "--sci=3"]);
        assert_eq!(
            r.stdout,
            if expr == "0.5 t" { "500 kg\n" } else { text },
            "{expr}"
        );
    }
    // a name that is an ambiguous unit symbol says so
    let r = calc(&["2 * cal"]);
    assert!(r.stderr.contains("ambiguous unit symbol"), "{}", r.stderr);
    // plain numbers in a term after `,` or in a sum
    assert_eq!(calc(&["(10+20)/1 s"]).stdout, "30 s\n");
    assert_eq!(calc(&["max(1/2 kg, 400 g)"]).stdout, "0.5 kg\n");
    assert_eq!(calc(&["pi/2 rad"]).stdout, "1.5707963267948966… rad\n");
    assert_eq!(calc(&["1 + 1/2 kg"]).code, 1);
}

/// Compound units take the prefix on their one numerator unit; the others stay.
#[test]
fn calc_autoprefix_prefixes_the_numerator_of_a_compound_unit() {
    for (expr, text) in [
        ("1500 m/s", "1.5 km/s\n"),
        ("0.0025 m/s", "2.5 mm/s\n"),
        ("3 m/s", "3 m/s\n"),
        ("2500 J/(kg*K)", "2.5 kJ/(kg*K)\n"),
        ("2500000 m2/s", "2.5 km^2/s\n"),
        ("0.5 t/h", "500 kg/h\n"),
        ("0.5 mol/L", "500 mmol/L\n"),
        ("1500 kg*m", "1500 kg*m\n"),
        ("1500 1/s", "1500 1/s\n"),
        ("1500 degC/s", "1500 delta_degC/s\n"),
    ] {
        assert_eq!(calc(&[expr, "--autoprefix"]).stdout, text, "{expr}");
    }
    assert_eq!(
        calc(&["1500 m/s", "--autoprefix", "--sci=3"]).stdout,
        "1.50 km/s\n"
    );
}

/// The options behave the same in every front end: a repeated `--sci` is an error like `--to`.
#[test]
fn calc_a_repeated_sci_is_a_usage_error() {
    let r = calc(&["1 m", "--sci=3", "--sci=4"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("'--sci' is given twice"), "{}", r.stderr);
}

/// Temperature points: the sign and the magnitude keep the scale; a sum of points in two scales
/// needs `.to(UNIT)` around it, which converts both first.
#[test]
fn calc_temperature_points_negate_abs_and_sum_with_a_target_scale() {
    for (expr, text) in [
        ("-(40 degC)", "-40 degC\n"),
        ("abs(-40 degC)", "40 degC\n"),
        ("abs(-(40 degC))", "40 degC\n"),
        ("(20 degC + 41 degF).to(degC)", "25 degC\n"),
        ("(20 degC + 41 degF).to(degF)", "109 degF\n"),
        ("(20 degC + 30 degC)", "50 degC\n"),
    ] {
        assert_eq!(calc(&[expr]).stdout, text, "{expr}");
    }
    let r = calc(&["20 degC + 41 degF"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.starts_with("error[refused]"), "{}", r.stderr);
    assert!(r.stderr.contains(".to(degC)"), "{}", r.stderr);
}

#[test]
fn calc_accepts_percent_and_per_mille_as_units() {
    assert_eq!(dimvexa(&["calc", "50 %"]).stdout.trim(), "50 %");
    assert_eq!(
        dimvexa(&["calc", "10 \u{2030}"]).stdout.trim(),
        "10 \u{2030}"
    );
    assert_eq!(dimvexa(&["calc", "5 % * 2"]).stdout.trim(), "10 %");
    assert_eq!(dimvexa(&["calc", "5 %.to(ppm)"]).stdout.trim(), "50000 ppm");
    assert_eq!(dimvexa(&["calc", "5 ppm.to(%)"]).stdout.trim(), "0.0005 %");
    assert_eq!(dimvexa(&["calc", "10 \u{2030}.to(%)"]).stdout.trim(), "1 %");
    // there is no modulo: a number glued to % is an error, never a power
    for expr in ["10%3", "2 %3 + 1"] {
        assert_eq!(dimvexa(&["calc", expr]).code, 1, "{expr}");
    }
}
