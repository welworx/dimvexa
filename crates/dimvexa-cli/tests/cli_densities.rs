// SPDX-License-Identifier: MIT OR Apache-2.0
//! Integration tests of the `dimvexa` binary: densities: from a config or the caller, and what the result says about them.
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
use support::{WATER_CFG, config_file, dimvexa, dimvexa_at_root, guide, readme_section, repo_root};

#[test]
fn a_density_gives_the_mass_of_a_litre_of_water() {
    let w = ["--config", WATER_CFG, "--const", "water_20C"];
    let args = |base: &[&'static str]| -> Vec<&'static str> {
        let mut a = base.to_vec();
        a.extend(w);
        a
    };
    // Without the density it is refused, and the error says how to proceed.
    let r = dimvexa_at_root(&["convert", "1", "L", "kg"]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.starts_with("error[dimension_mismatch]"));
    assert!(r.stderr.contains("hint: mass and volume need a density"));
    // A config alone does not turn a density on.
    let r = dimvexa_at_root(&["convert", "1", "L", "kg", "--config", WATER_CFG]);
    assert_eq!(r.code, 1);
    // With it: exact, and the assumption is printed next to the result.
    let r = dimvexa_at_root(&args(&["convert", "1", "L", "kg"]));
    assert_eq!((r.code, r.stdout.as_str()), (0, "0.9982067 kg\n"));
    assert!(
        r.stderr.contains("used density water_20C (998.2067 kg/m3;"),
        "{}",
        r.stderr
    );
    assert!(
        r.stderr
            .contains("air-free water of SMOW isotopic composition, 20 degC")
    );
    assert!(r.stderr.contains("Tanaka") && r.stderr.contains("water.toml:9"));
    let r = dimvexa_at_root(&args(&["convert", "1", "L", "kg", "--exact"]));
    assert_eq!(r.stdout, "9982067/10000000 = 0.9982067 kg\n");
    // Both directions, other units, and per time.
    assert_eq!(
        dimvexa_at_root(&args(&["convert", "1000", "kg", "m3"])).stdout,
        "1.0017965217023688 m^3\n"
    );
    assert_eq!(
        dimvexa_at_root(&args(&["convert", "2", "L/h", "kg/h", "--exact"])).stdout,
        "9982067/5000000 = 1.9964134 kg/h\n"
    );
    // Same-dimension conversions ignore the density; other mismatches stay errors.
    let r = dimvexa_at_root(&args(&["convert", "1", "m", "km"]));
    assert_eq!(r.stdout, "0.001 km\n");
    assert!(
        r.stderr.contains("density water_20C was not needed"),
        "{}",
        r.stderr
    );
    assert_eq!(dimvexa_at_root(&args(&["convert", "1", "L", "m"])).code, 1);
    assert_eq!(
        dimvexa_at_root(&args(&["convert", "1", "degC", "kg"])).code,
        1
    );
}

#[test]
fn density_json_records_the_assumption_and_marks_the_result_measured() {
    let r = dimvexa_at_root(&[
        "convert",
        "1",
        "L",
        "kg",
        "--json",
        "--config",
        WATER_CFG,
        "--const",
        "water_20C",
    ]);
    assert_eq!(r.code, 0);
    assert_eq!(r.stderr, "", "JSON mode keeps stderr clean");
    let v = json::parse(&r.stdout).unwrap();
    json::check_convert_schema(&v);
    let b = v.get("density").unwrap();
    assert_eq!(b.get("name").unwrap().as_str(), "water_20C");
    assert_eq!(b.get("value").unwrap().as_str(), "9982067/10000");
    assert_eq!(b.get("unit").unwrap().as_str(), "kg/m3");
    assert!(b.get("conditions").unwrap().as_str().contains("20 degC"));
    assert_eq!(b.get("file").unwrap().as_str(), WATER_CFG);
    assert_eq!(v.get("exactness").unwrap().as_str(), "measured");
    assert_eq!(
        v.get("output").unwrap().get("value").unwrap().as_str(),
        "0.9982067"
    );
    assert_eq!(
        v.get("exact").unwrap().get("value").unwrap().as_str(),
        "9982067/10000000"
    );
    assert!(
        v.get("sources")
            .unwrap()
            .as_array()
            .iter()
            .any(|s| s.as_str().contains("Tanaka") && s.as_str().contains("water_20C"))
    );
    // Without a density the field is present and null, and exactness is not downgraded.
    let v = json::parse(&dimvexa(&["convert", "1", "m", "km", "--json"]).stdout).unwrap();
    assert!(matches!(v.get("density").unwrap(), json::V::Null));
    assert_eq!(v.get("exactness").unwrap().as_str(), "defined");
}

#[test]
fn density_misuse_is_loud() {
    // Unknown name, with and without any density loaded; also when the conversion would not need it.
    let r = dimvexa_at_root(&["convert", "1", "m", "km", "--const", "water_20C"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("no loaded config has a [[constant]]"),
        "{}",
        r.stderr
    );
    let r = dimvexa_at_root(&[
        "convert", "1", "L", "kg", "--config", WATER_CFG, "--const", "nope",
    ]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("loaded densities: water_20C"),
        "{}",
        r.stderr
    );
    let r = dimvexa_at_root(&[
        "convert", "1", "L", "kg", "--config", WATER_CFG, "--const", "nope", "--json",
    ]);
    let v = json::parse(&r.stdout).unwrap();
    assert_eq!(
        v.get("error").unwrap().get("code").unwrap().as_str(),
        "usage"
    );
    // --const needs a value and belongs to convert, not to units.
    assert_eq!(dimvexa(&["convert", "1", "L", "kg", "--const"]).code, 2);
    assert_eq!(dimvexa(&["units", "--const", "x"]).code, 2);
    // A density missing its conditions or source is refused when the config is loaded.
    for (name, text, needle) in [
        (
            "nocond.toml",
            "[[constant]]\nid = \"dens\"\nname = \"dens\"\nvalue = \"1000\"\nunit = \"kg/m3\"\nexactness = \"measured\"\nsource = \"s\"\n",
            "'conditions'",
        ),
        (
            "nosrc.toml",
            "[[constant]]\nid = \"dens\"\nname = \"dens\"\nvalue = \"1000\"\nunit = \"kg/m3\"\nexactness = \"measured\"\nconditions = \"c\"\n",
            "'source'",
        ),
        (
            "zero.toml",
            "[[constant]]\nid = \"dens\"\nname = \"dens\"\nvalue = \"0\"\nunit = \"kg/m3\"\nexactness = \"measured\"\nconditions = \"c\"\nsource = \"s\"\n",
            "must be positive",
        ),
    ] {
        let path = config_file(name, text);
        let r = dimvexa(&["convert", "1", "m", "km", "--config", &path]);
        assert_eq!(r.code, 1, "{name}");
        assert!(r.stderr.contains(needle), "{name}: {}", r.stderr);
    }
}

/// The guide's water example: the TOML is the example file, and every command is real.
#[test]
fn guide_water_example_is_real() {
    let readme = guide();
    let section = readme_section(
        &readme,
        "### Example: how much does a litre of water weigh?",
    );
    let shown = section
        .split("```toml\n")
        .nth(1)
        .and_then(|b| b.split("```").next())
        .unwrap();
    let file = std::fs::read_to_string(repo_root().join(WATER_CFG)).unwrap();
    for line in file
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
    {
        assert!(shown.contains(line), "guide TOML lacks: {line}");
    }
    for args in [
        &["convert", "1", "L", "kg", "--const", "998.2067kg/m3"][..],
        &[
            "convert",
            "1",
            "L",
            "kg",
            "--config",
            "water",
            "--const",
            "water_25C",
        ],
        &["convert", "1", "L", "kg"][..],
        &[
            "convert",
            "1",
            "L",
            "kg",
            "--config",
            WATER_CFG,
            "--const",
            "water_20C",
        ],
        &[
            "convert",
            "1",
            "gal_us",
            "tonne",
            "--config",
            WATER_CFG,
            "--const",
            "water_20C",
            "--exact",
        ],
    ] {
        let r = dimvexa_at_root(args);
        let output = if r.code == 0 {
            format!("{}{}", r.stdout, r.stderr)
        } else {
            r.stderr
        };
        let expected = format!("$ dimvexa {}\n{output}", args.join(" "));
        assert!(
            section.contains(&expected),
            "guide does not show:\n{expected}"
        );
    }
}

#[test]
fn an_unneeded_density_is_mentioned_not_silent() {
    let r = dimvexa_at_root(&[
        "convert",
        "1",
        "kg",
        "g",
        "--config",
        WATER_CFG,
        "--const",
        "water_20C",
    ]);
    assert_eq!((r.code, r.stdout.as_str()), (0, "1000 g\n"));
    assert!(
        r.stderr.contains("density water_20C was not needed"),
        "{}",
        r.stderr
    );
    // JSON says it with a null density and stays quiet on stderr.
    let r = dimvexa_at_root(&[
        "convert",
        "1",
        "kg",
        "g",
        "--json",
        "--config",
        WATER_CFG,
        "--const",
        "water_20C",
    ]);
    assert_eq!(r.stderr, "");
    let v = json::parse(&r.stdout).unwrap();
    assert!(matches!(v.get("density").unwrap(), json::V::Null));
}

#[test]
fn a_density_does_not_apply_to_other_dimensions_that_differ_by_a_density() {
    for (from, to) in [("kg/L", "m"), ("kg/m2", "mm"), ("kg", "m3/s")] {
        let r = dimvexa_at_root(&[
            "convert",
            "1",
            from,
            to,
            "--config",
            WATER_CFG,
            "--const",
            "water_20C",
        ]);
        assert_eq!(r.code, 1, "{from} -> {to}");
        assert!(
            r.stderr.starts_with("error[dimension_mismatch]"),
            "{}",
            r.stderr
        );
        assert!(
            !r.stderr.contains("hint:"),
            "no density hint for {from} -> {to}"
        );
    }
}

/// KL-12: the density hint is in the text error only; the JSON error has none.
#[test]
fn known_limitation_kl_12_density_hint_is_text_only() {
    let text = dimvexa(&["convert", "1", "L", "kg"]);
    assert!(text.stderr.contains("hint: mass and volume need a density"));
    let json_err = dimvexa(&["convert", "1", "L", "kg", "--json"]);
    assert!(
        !json_err.stdout.contains("hint"),
        "KL-12 fixed? then the JSON carries the hint"
    );
}

#[test]
fn a_density_note_never_misstates_the_density() {
    let tiny = config_file(
        "tiny.toml",
        "[[constant]]\nid = \"tiny\"\nname = \"tiny\"\nvalue = \"1/1000000000000000000000\"\nunit = \"kg/m3\"\nexactness = \"measured\"\nconditions = \"c\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&[
        "convert", "1", "kg", "m3", "--config", &tiny, "--const", "tiny",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stderr
            .contains("1/1000000000000000000000 (about 0.000000000000000)"),
        "{}",
        r.stderr
    );
    let third = config_file(
        "third.toml",
        "[[constant]]\nid = \"third\"\nname = \"third\"\nvalue = \"1000/3\"\nunit = \"kg/m3\"\nexactness = \"measured\"\nconditions = \"c\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&[
        "convert", "3", "L", "kg", "--config", &third, "--const", "third", "--exact",
    ]);
    assert!(
        r.stderr.contains("1000/3 (about 333.333333333333333)"),
        "{}",
        r.stderr
    );
    // A short exact decimal is shown plainly, and control characters in the config text are cleaned.
    let cfg = config_file(
        "ctl.toml",
        "[[constant]]\nid = \"dens\"\nname = \"dens\"\nvalue = \"998.2067\"\nunit = \"kg/m3\"\nexactness = \"measured\"\nconditions = \"a\tb\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&[
        "convert", "1", "L", "kg", "--config", &cfg, "--const", "dens",
    ]);
    assert!(r.stderr.contains("(998.2067 kg/m3; a b;"), "{}", r.stderr);
}

#[test]
fn a_density_is_a_name_or_the_callers_own_number() {
    // The caller's own number: any unit of mass per volume, converted exactly.
    for (density, want) in [
        ("998.2067kg/m3", "0.9982067 kg\n"),
        ("998.2067 kg/m3", "0.9982067 kg\n"),
        ("0.9982067 g/cm3", "0.9982067 kg\n"),
        ("0.9982067 kg/L", "0.9982067 kg\n"),
    ] {
        let r = dimvexa(&["convert", "1", "L", "kg", "--const", density]);
        assert_eq!(
            (r.code, r.stdout.as_str()),
            (0, want),
            "{density}: {}",
            r.stderr
        );
        assert!(r.stderr.contains("supplied by the caller"), "{}", r.stderr);
        assert!(r.stderr.contains("source: none"), "{}", r.stderr);
    }
    // JSON: a `density` object with the caller's number and no source.
    let r = dimvexa(&[
        "convert",
        "1",
        "L",
        "kg",
        "--const",
        "998.2067kg/m3",
        "--json",
    ]);
    let v = json::parse(&r.stdout).unwrap();
    json::check_convert_schema(&v);
    assert_eq!(v.get("exactness").unwrap().as_str(), "measured");
    let d = v.get("density").unwrap();
    assert_eq!(d.get("value").unwrap().as_str(), "9982067/10000");
    assert_eq!(d.get("file").unwrap().as_str(), "--const");
    // A named density from a shipped config carries its conditions and source.
    let r = dimvexa(&[
        "convert",
        "1",
        "L",
        "kg",
        "--config",
        "water",
        "--const",
        "water_25C",
    ]);
    assert_eq!((r.code, r.stdout.as_str()), (0, "0.99704702 kg\n"));
    assert!(r.stderr.contains("VSMOW water, 25 degC"), "{}", r.stderr);
    assert!(r.stderr.contains("Tanaka"), "{}", r.stderr);
    // Exponent form and a sign are part of the number; an `e` that starts a unit is not.
    for (density, want) in [
        ("1e3 kg/m3", "1000 kg\n"),
        ("1E3kg/m3", "1000 kg\n"),
        ("1e-3 kg/L", "1 kg\n"),
        ("+5 kg/m3", "5 kg\n"),
        ("1/2 kg/m3", "0.5 kg\n"),
    ] {
        let r = dimvexa(&["convert", "1", "m3", "kg", "--const", density]);
        assert_eq!(
            (r.code, r.stdout.as_str()),
            (0, want),
            "{density}: {}",
            r.stderr
        );
    }
    // A name that no config defines is a usage error (exit 2) with the known names.
    for (density, needle) in [
        ("kg/m3", "no density named"),
        ("nope", "no density named 'nope'"),
    ] {
        let r = dimvexa(&["convert", "1", "L", "kg", "--const", density]);
        assert_eq!(r.code, 2, "{density}: {}", r.stderr);
        assert!(r.stderr.contains(needle), "{density}: {}", r.stderr);
    }
    // The caller's own number that the library refuses keeps the library's error code, exits 1
    // and says it came from --const.
    for (density, code, needle) in [
        ("998", "invalid_definition", "not a density"),
        ("0 kg/m3", "invalid_definition", "must be positive"),
        ("-5 kg/m3", "invalid_definition", "must be positive"),
        ("5 m", "invalid_definition", "not a unit of density"),
        ("5 degC", "invalid_definition", "not a unit of density"),
        ("8.34lb/gal", "ambiguous_symbol", "'gal' is ambiguous"),
        ("2e kg/m3", "parse_error", "--const:"),
    ] {
        let r = dimvexa(&["convert", "1", "L", "kg", "--const", density]);
        assert_eq!(r.code, 1, "{density}: {}", r.stderr);
        assert!(
            r.stderr.starts_with(&format!("error[{code}]: --const: ")),
            "{density}: {}",
            r.stderr
        );
        assert!(r.stderr.contains(needle), "{density}: {}", r.stderr);
    }
    let r = dimvexa(&["convert", "1", "L", "kg", "--const", "8.34lb/gal", "--json"]);
    let v = json::parse(&r.stdout).unwrap();
    let e = v.get("error").unwrap();
    assert_eq!(e.get("code").unwrap().as_str(), "ambiguous_symbol");
    assert!(e.get("message").unwrap().as_str().starts_with("--const: "));
    assert_eq!(e.get("candidates").unwrap().as_array().len(), 2);
    // The density only takes part when the plain conversion is refused.
    let r = dimvexa(&["convert", "1", "L", "mL", "--const", "998kg/m3"]);
    assert_eq!(r.stdout, "1000 mL\n");
    assert!(r.stderr.contains("was not needed"), "{}", r.stderr);
}

#[test]
fn a_user_file_overrides_a_shipped_density_and_a_shipped_name() {
    let cfg = config_file(
        "override_water.toml",
        "[map]\nton = \"tonne\"\n\n[[constant]]\nid = \"water_25C\"\nname = \"water_25C\"\nvalue = \"1000\"\nunit = \"kg/m3\"\nexactness = \"measured\"\nconditions = \"mine\"\nsource = \"mine\"\n",
    );
    let r = dimvexa(&[
        "convert",
        "1",
        "L",
        "kg",
        "--config",
        "water",
        "--config",
        &cfg,
        "--const",
        "water_25C",
    ]);
    assert_eq!((r.code, r.stdout.as_str()), (0, "1 kg\n"), "{}", r.stderr);
    assert!(r.stderr.contains("mine"), "{}", r.stderr);
    // Replacing is allowed but never silent, and says what it replaced.
    assert!(
        r.stderr.contains("warning: constant 'water_25C' (")
            && r.stderr.contains("replaces the one from bundled:water:7"),
        "{}",
        r.stderr
    );
    // The same file twice replaces itself without a warning.
    let r = dimvexa(&[
        "convert",
        "1",
        "ton",
        "kg",
        "--config",
        "us-customary",
        "--config",
        "us-customary",
    ]);
    assert!(!r.stderr.contains("warning"), "{}", r.stderr);
    let r = dimvexa(&[
        "convert",
        "1",
        "ton",
        "kg",
        "--config",
        "us-customary",
        "--config",
        &cfg,
    ]);
    assert_eq!(r.stdout, "1000 kg\n");
    // the other way round the shipped one wins
    let r = dimvexa(&[
        "convert",
        "1",
        "ton",
        "kg",
        "--config",
        &cfg,
        "--config",
        "us-customary",
    ]);
    assert_eq!(r.stdout, "907.18474 kg\n");
    let r = dimvexa(&["configs", ".toml"]);
    assert_eq!(r.code, 2, "a bare .toml is a path, not a name");
    assert!(
        r.stderr.contains("cannot read config '.toml'"),
        "{}",
        r.stderr
    );
}

/// A density is a stated plain number: never `defined`, never with pi or a power of ten.
#[test]
fn a_config_density_is_measured_and_a_plain_number() {
    let mk = |name: &str, value: &str, exactness: &str| {
        config_file(
            name,
            &format!(
                "[[constant]]\nid = \"rho\"\nname = \"rho\"\nvalue = \"{value}\"\nunit = \"kg/m3\"\nexactness = \"{exactness}\"\nconditions = \"c\"\nsource = \"s\"\n"
            ),
        )
    };
    let a = mk("rho_defined.toml", "1000", "defined");
    let r = dimvexa(&[
        "convert", "1", "L", "kg", "--config", &a, "--const", "rho", "--json",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("\"exactness\":\"measured\""),
        "{}",
        r.stdout
    );
    for value in ["1/1 pi", "1 10^40"] {
        let b = mk("rho_symbolic.toml", value, "measured");
        let r = dimvexa(&["convert", "1", "L", "kg", "--config", &b, "--const", "rho"]);
        assert_eq!(r.code, 1, "{value}: {}", r.stdout);
        assert!(
            r.stderr.contains("a density is a plain number"),
            "{}",
            r.stderr
        );
    }
}
