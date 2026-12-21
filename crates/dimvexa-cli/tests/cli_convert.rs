// SPDX-License-Identifier: MIT OR Apache-2.0
//! Integration tests of the `dimvexa` binary: `dimvexa convert` and the JSON output.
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
use support::{config_file, dimvexa, dimvexa_at_root, guide, readme_section, snapshot, stable};

#[test]
fn text_output_and_shorthand() {
    let r = dimvexa(&["convert", "10", "m/s", "km/h"]);
    assert_eq!(
        (r.code, r.stdout.as_str(), r.stderr.as_str()),
        (0, "36 km/h\n", "")
    );
    assert_eq!(dimvexa(&["10", "m/s", "km/h"]).stdout, "36 km/h\n");
    assert_eq!(
        dimvexa(&["convert", "10", "m/s", "km/h", "--exact"]).stdout,
        "36 km/h\n"
    );
    assert_eq!(
        dimvexa(&["--exact", "convert", "1", "psi", "Pa"]).stdout,
        "8896443230521/1290320000 = 6894.757293168362 Pa\n"
    );
    assert_eq!(
        dimvexa(&["convert", "1", "psi", "Pa"]).stdout,
        "6894.757293168362 Pa\n"
    );
    assert_eq!(dimvexa(&["convert", "0", "degC", "K"]).stdout, "273.15 K\n");
    assert_eq!(
        dimvexa(&["convert", "-40", "degF", "degC"]).stdout,
        "-40 degC\n"
    );
    assert_eq!(
        dimvexa(&["convert", "1", "kWh", "MJ", "--exact"]).stdout,
        "18/5 = 3.6 MJ\n"
    );
    assert_eq!(dimvexa(&["convert", "1.5e3", "m", "km"]).stdout, "1.5 km\n");
    assert_eq!(
        dimvexa(&["convert", "1", "atm", "mmHg"]).stdout,
        "759.9998917256113 mmHg\n"
    );
}

#[test]
fn snapshots_of_successful_json() {
    for (name, args) in [
        (
            "json_m_s_km_h.json",
            vec!["convert", "10", "m/s", "km/h", "--json"],
        ),
        (
            "json_degc_degf.json",
            vec!["convert", "100", "degC", "degF", "--json"],
        ),
        (
            "json_psi_pa.json",
            vec!["convert", "1", "psi", "Pa", "--json"],
        ),
        (
            "json_third.json",
            vec!["convert", "1", "min", "h", "--json"],
        ),
    ] {
        let r = dimvexa(&args);
        assert_eq!((r.code, r.stderr.as_str()), (0, ""), "{name}");
        snapshot(name, &stable(&r.stdout));
        let v = json::parse(&r.stdout).unwrap();
        json::check_convert_schema(&v);
    }
}

#[test]
fn json_fields_have_the_documented_values() {
    let r = dimvexa(&["convert", "10", "m/s", "km/h", "--json"]);
    let v = json::parse(&r.stdout).unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.convert/3");
    assert!(v.get("ok").unwrap().as_bool());
    assert_eq!(v.get("input").unwrap().get("value").unwrap().as_str(), "10");
    assert_eq!(v.get("input").unwrap().get("unit").unwrap().as_str(), "m/s");
    assert_eq!(
        v.get("output").unwrap().get("value").unwrap().as_str(),
        "36"
    );
    assert_eq!(
        v.get("output").unwrap().get("unit").unwrap().as_str(),
        "km/h"
    );
    assert!((v.get("output").unwrap().get("f64").unwrap().as_f64() - 36.0).abs() < 1e-12);
    assert_eq!(
        v.get("exact").unwrap().get("value").unwrap().as_str(),
        "36/1"
    );
    assert_eq!(
        v.get("exact").unwrap().get("factor").unwrap().as_str(),
        "18/5"
    );
    assert_eq!(v.get("exactness").unwrap().as_str(), "defined");
    assert_eq!(v.get("kind").unwrap().as_str(), "linear");
    assert_eq!(v.get("dimension").unwrap().as_array().len(), 7);
    assert!(
        v.get("data_version")
            .unwrap()
            .as_str()
            .contains("+fnv1a64:")
    );
    // Third: a non-terminating decimal is flagged, the exact fraction stays exact.
    let v = json::parse(&dimvexa(&["convert", "1", "min", "h", "--json"]).stdout).unwrap();
    assert_eq!(
        v.get("exact").unwrap().get("value").unwrap().as_str(),
        "1/60"
    );
    assert!(v.get("output").unwrap().get("truncated").unwrap().as_bool());
}

#[test]
fn ambiguous_candidates_are_listed_in_json() {
    let v = json::parse(&dimvexa(&["convert", "1", "oz", "g", "--json"]).stdout).unwrap();
    let cands: Vec<String> = v
        .get("error")
        .unwrap()
        .get("candidates")
        .unwrap()
        .as_array()
        .iter()
        .map(|c| c.as_str().to_string())
        .collect();
    assert_eq!(cands, ["oz_av", "oz_troy", "fl_oz_us", "fl_oz_imp"]);
}

/// `mt` is milli-tonne in SI but "metric ton" in trade usage: a silent factor of 1000 either
/// way, so it is refused like `ton`, and the explicit spellings work.
#[test]
fn mt_is_ambiguous_and_the_explicit_spellings_work() {
    let r = dimvexa(&["convert", "1", "mt", "kg"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr
            .starts_with("error[ambiguous_symbol]: 'mt' is ambiguous")
    );
    assert!(r.stderr.contains("tonne"));
    assert_eq!(dimvexa(&["convert", "1", "t", "kg"]).stdout, "1000 kg\n");
    assert_eq!(
        dimvexa(&["convert", "1", "tonne", "kg"]).stdout,
        "1000 kg\n"
    );
    assert_eq!(dimvexa(&["convert", "1", "mtonne", "kg"]).stdout, "1 kg\n");
    assert_eq!(dimvexa(&["convert", "1", "Mt", "t"]).stdout, "1000000 t\n");
    // A prefixed spelling is caught as well, and names the explicit form.
    let r = dimvexa(&["convert", "1", "kmt", "kg"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("ktonne"));
    let v = json::parse(&dimvexa(&["units", "mt", "--json"]).stdout).unwrap();
    let c = v
        .get("error")
        .unwrap()
        .get("suggestions")
        .unwrap()
        .as_array();
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].as_str(), "tonne");
}

/// KL-18: `--` ends the options (fixed with `calc`, so an expression may be `-h`), but an
/// unknown short option is still read as a value.
#[test]
fn known_limitation_kl_18_end_of_options_and_short_options() {
    assert_eq!(
        dimvexa(&["convert", "1", "m", "km", "--"]).stdout,
        "0.001 km\n"
    );
    assert_eq!(
        dimvexa(&["convert", "--", "-40", "degC", "degF"]).stdout,
        "-40 degF\n"
    );
    let r = dimvexa(&["-x", "m", "km"]);
    assert_eq!(
        (r.code, r.stderr.starts_with("error[invalid_number]")),
        (1, true)
    );
}

/// KL-19 is closed (ADR-018): the angle units carry pi as a symbol, so they are exact.
#[test]
fn angle_units_are_exact_with_pi_kept_symbolic() {
    let r = dimvexa(&["convert", "180", "deg", "rad", "--exact"]);
    assert_eq!(
        (r.code, r.stdout.as_str()),
        (0, "pi = 3.141592653589793 rad\n")
    );
    // Half a turn in other units, exactly, and the decimal stays the default output.
    assert_eq!(
        dimvexa(&["convert", "90", "deg", "rad", "--exact"]).stdout,
        "1/2 pi = 1.5707963267948966 rad\n"
    );
    assert_eq!(
        dimvexa(&["convert", "90", "deg", "rad"]).stdout,
        "1.5707963267948966 rad\n"
    );
    assert_eq!(
        dimvexa(&["convert", "1", "rad", "deg", "--exact"]).stdout,
        "180 pi^-1 = 57.29577951308232 deg\n"
    );
    assert_eq!(
        dimvexa(&["convert", "60", "arcmin", "deg", "--exact"]).stdout,
        "1 deg\n"
    );
    assert_eq!(
        dimvexa(&["convert", "1", "grad", "arcsec", "--exact"]).stdout,
        "3240 arcsec\n"
    );
    // The JSON carries the symbolic value and the rounded decimal.
    let r = dimvexa(&["convert", "90", "deg", "rad", "--json"]);
    let v = json::parse(&r.stdout).unwrap();
    json::check_convert_schema(&v);
    let exact = v.get("exact").unwrap();
    assert_eq!(exact.get("value").unwrap().as_str(), "1/2 pi");
    assert_eq!(exact.get("decimal").unwrap().as_str(), "1.5707963267948966");
    assert_eq!(exact.get("factor").unwrap().as_str(), "1/180 pi");
    assert_eq!(v.get("exactness").unwrap().as_str(), "defined");
    let out = v.get("output").unwrap();
    assert_eq!(out.get("value").unwrap().as_str(), "1.5707963267948966");
    assert!(out.get("truncated").unwrap().as_bool());
}

/// The guide's angle examples (`2 pirad`, `turn`) run against the shipped example config.
#[test]
fn guide_angle_examples_are_real() {
    const CFG: &str = "examples/configs/angle.toml";
    let section = readme_section(&guide(), "## Angles and pi");
    for (args, out) in [
        (
            &["convert", "2", "pirad", "deg", "--config", CFG][..],
            "360 deg",
        ),
        (
            &["convert", "1", "turn", "rad", "--config", CFG][..],
            "6.283185307179586 rad",
        ),
    ] {
        let r = dimvexa_at_root(args);
        assert_eq!((r.code, r.stdout.trim_end()), (0, out), "{}", r.stderr);
        assert!(section.contains(&format!("$ dimvexa {}\n   {out}", args.join(" "))));
    }
    for (args, out) in [
        (&["convert", "4pi", "rad", "deg"][..], "720 deg"),
        (&["convert", "pi/2", "rad", "deg"][..], "90 deg"),
        (
            &["convert", "4pi", "m", "m", "--exact"][..],
            "4 pi = 12.566370614359172 m",
        ),
    ] {
        let r = dimvexa_at_root(args);
        assert_eq!((r.code, r.stdout.trim_end()), (0, out), "{}", r.stderr);
        assert!(section.contains(&format!("$ dimvexa {}\n   {out}", args.join(" "))));
    }
    let r = dimvexa_at_root(&["convert", "2", "pirad", "deg", "--config", CFG, "--exact"]);
    assert_eq!(r.stdout.trim_end(), "360 deg");
    // `turn` is exactly 2 pi rad (the config defines it as 360 deg).
    let r = dimvexa_at_root(&["convert", "1", "turn", "rad", "--config", CFG, "--exact"]);
    assert_eq!(r.stdout.trim_end(), "2 pi = 6.283185307179586 rad");
    assert_eq!(
        dimvexa(&["convert", "1", "deg", "1"]).stdout,
        "0.017453292519943295 1\n"
    );
    assert_eq!(
        dimvexa(&["convert", "6.283185307179586", "rad", "deg"]).stdout,
        "360 deg\n"
    );
}

/// ADR-020 (KL-21 fixed): an angle per time and a cycle rate are different kinds, so
/// `rad/s` and `Hz` do not convert; each still converts to a plain `1/s`.
#[test]
fn an_angle_rate_and_a_cycle_rate_do_not_convert() {
    for (from, to) in [("rad/s", "Hz"), ("Hz", "rad/s"), ("deg/s", "kHz")] {
        let r = dimvexa(&["convert", "1", from, to]);
        assert_eq!(r.code, 1, "{from} -> {to}: {}", r.stderr);
        assert!(r.stderr.contains("kind_mismatch"), "{}", r.stderr);
        assert!(r.stderr.contains("2 pi"), "{}", r.stderr);
    }
    // Same kind, and angular or cycle to a plain unit, still convert.
    for (from, to, want) in [
        ("rad/s", "1/s", "1 1/s\n"),
        ("Hz", "1/s", "1 1/s\n"),
        ("Hz", "Bq", "1 Bq\n"),
        ("kHz", "Hz", "1000 Hz\n"),
    ] {
        assert_eq!(
            dimvexa(&["convert", "1", from, to]).stdout,
            want,
            "{from} -> {to}"
        );
    }
}

/// ADR-018 step 3 (KL-20 fixed): pi and operators in a value, exact.
#[test]
fn a_value_may_contain_pi_and_operators() {
    for (value, want) in [
        ("4pi", "720 deg"),
        ("4π", "720 deg"),
        ("4 pi", "720 deg"),
        ("4*pi", "720 deg"),
        ("pi/2", "90 deg"),
        ("1/2*pi", "90 deg"),
        ("pi ^ 2 / pi", "180 deg"),
        ("1/(2*pi)", "9.118906527810399 deg"),
        ("-pi", "-180 deg"),
        ("(pi)^2/pi", "180 deg"),
    ] {
        let r = dimvexa(&["convert", value, "rad", "deg"]);
        assert_eq!(r.code, 0, "{value}: {}", r.stderr);
        assert_eq!(r.stdout.trim_end(), want, "{value}");
    }
    // the value written with spaces is several words on the command line
    for words in [
        &["4", "pi", "rad", "deg"][..],
        &["4", "pi", "rad", "to", "deg"],
        &["4", "*", "pi", "rad", "deg"],
        &["2", "*", "pi", "rad", "deg"][..],
        &["pi", "^", "2", "/", "pi", "rad", "deg"],
        &["4", "pi/2", "rad", "deg"],
        &["4", "*pi", "rad", "deg"],
        &["pi", "^2", "rad", "deg"],
    ] {
        let mut args = vec!["convert"];
        args.extend_from_slice(words);
        let r = dimvexa(&args);
        assert_eq!(r.code, 0, "{words:?}: {}", r.stderr);
        assert!(r.stdout.ends_with(" deg\n"), "{words:?}");
    }
    assert_eq!(dimvexa(&["4", "pi", "rad", "deg"]).stdout, "720 deg\n");
    // a unit written with an operator is not folded into the value
    assert_eq!(
        dimvexa(&["convert", "5", "1/s", "to", "Hz"]).stdout,
        "5 Hz\n"
    );
    // pi into a temperature scale with an offset is refused with its own message
    let r = dimvexa(&["convert", "pi", "degC", "degF"]);
    assert!(r.stderr.starts_with("error[refused]"), "{}", r.stderr);
    // pi is not rounded in the input: 2 pi rad is exactly a turn
    let r = dimvexa_at_root(&[
        "convert",
        "2pi",
        "rad",
        "turn",
        "--config",
        "examples/configs/angle.toml",
        "--exact",
    ]);
    assert_eq!(r.stdout.trim_end(), "1 turn");
    // the exact result keeps pi, the decimal is rounded once
    let r = dimvexa(&["convert", "720", "deg", "rad", "--exact"]);
    assert_eq!(r.stdout.trim_end(), "4 pi = 12.566370614359172 rad");
    let r = dimvexa(&["convert", "4pi", "m", "m", "--exact"]);
    assert_eq!(r.stdout.trim_end(), "4 pi = 12.566370614359172 m");
}

#[test]
fn a_value_with_a_bad_constant_or_operator_is_loud() {
    for (value, code) in [
        ("2*tau", "invalid_number"),
        ("2+3", "invalid_number"),
        ("pi/", "invalid_number"),
        ("(pi", "invalid_number"),
        ("pi/0", "division_by_zero"),
        ("2*planck_constant", "refused"),
        ("1/2pi", "ambiguous_expression"),
        ("1/2 pi", "ambiguous_expression"),
        ("2e", "invalid_number"),
        ("2*boltzmann_constant", "refused"),
    ] {
        let r = dimvexa(&["convert", value, "rad", "deg"]);
        assert_eq!(r.code, 1, "{value}");
        assert!(
            r.stderr.starts_with(&format!("error[{code}]")),
            "{value}: {}",
            r.stderr
        );
    }
}

// ---- one --config for shipped names and paths, --const, `configs` (ADR-014) ----

/// ADR-020: an angle and a cycle cannot be mixed in one expression, and an angle cancels itself.
#[test]
fn an_angle_and_a_cycle_do_not_mix_in_one_expression() {
    let r = dimvexa(&["convert", "1", "rad.Hz", "1/s"]);
    assert_eq!(r.code, 1, "{}", r.stderr);
    assert!(r.stderr.contains("error[refused]"), "{}", r.stderr);
    assert!(r.stderr.contains("different angular kind"), "{}", r.stderr);
    // The same angle cancels to a plain number, so it converts to `1`.
    let r = dimvexa(&["convert", "1", "deg/rad", "1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
}

/// ADR-021: a gas volume at stated reference conditions (`Nm3`, `scf`, ...) is not implemented. The
/// error says why and that the step belongs in an engineering tool; it is not "unknown unit".
#[test]
fn gas_volumes_at_reference_conditions_are_not_implemented() {
    for (from, to) in [
        ("Nm3", "m3"),
        ("Nm^3/h", "m3/h"),
        ("Nm\u{b3}", "m3"),
        ("scf", "ft3"),
        ("MMscf/d", "m3/d"),
        ("m3", "Sm3"),
    ] {
        let r = dimvexa(&["convert", "1", from, to]);
        assert_eq!(r.code, 1, "{from} -> {to}: {}", r.stderr);
        assert!(r.stderr.contains("error[refused]"), "{}", r.stderr);
        assert!(r.stderr.contains("is not implemented"), "{}", r.stderr);
        assert!(r.stderr.contains("equation of state"), "{}", r.stderr);
        assert!(r.stderr.contains("engineering tool"), "{}", r.stderr);
    }
    // A name of your own in a config is still yours.
    let cfg = config_file(
        "own_scf.toml",
        "[[unit]]\nid = \"scf\"\nbase = \"ft3\"\nfactor = \"1\"\n\
         exactness = \"defined\"\nsource = \"test\"\n",
    );
    let r = dimvexa(&["convert", "1", "scf", "ft3", "--config", &cfg]);
    assert_eq!(r.code, 0, "{}", r.stderr);
}

#[test]
fn percent_per_mille_ratio_and_ppm_are_plain_numbers() {
    assert_eq!(dimvexa(&["5", "%", "ppm"]).stdout.trim(), "50000 ppm");
    assert_eq!(dimvexa(&["3", "permille", "%"]).stdout.trim(), "0.3 %");
    assert_eq!(dimvexa(&["0.9", "ratio", "%"]).stdout.trim(), "90 %");
    assert_eq!(dimvexa(&["1", "ppm", "%"]).stdout.trim(), "0.0001 %");
    assert_eq!(dimvexa(&["1", "ppm", "mg/kg"]).stdout.trim(), "1 mg/kg");
    assert_eq!(dimvexa(&["1", "\u{2030}", "ppm"]).stdout.trim(), "1000 ppm");
    // the basis (mass, volume, mole) is not part of a unit symbol (ADR-033)
    for name in ["ppmw", "ppmv", "ppmmol"] {
        assert_eq!(dimvexa(&["1", name, "%"]).code, 1, "{name}");
    }
    // a number glued to % is not a power
    let r = dimvexa(&["1", "%2", "1"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("not a power"), "{}", r.stderr);
    assert_eq!(dimvexa(&["1", "%^2", "1"]).stdout.trim(), "0.0001 1");
}
