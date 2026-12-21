// SPDX-License-Identifier: MIT OR Apache-2.0
//! Integration tests of the `dimvexa` binary: configs, densities and user units.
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
use std::process::Command;
use support::json;
use support::{
    OIL_CFG, TRADE, WATER_CFG, config_file, dimvexa, dimvexa_at_root, guide, readme_section,
    repo_root, snapshot, stable,
};

#[test]
fn config_resolves_names_the_table_refuses() {
    let cfg = config_file("trade.toml", TRADE);
    // Without a config the names stay refused.
    assert_eq!(dimvexa(&["convert", "1", "mt", "kg"]).code, 1);
    // With it they resolve; both spellings of the flag work, before or after the arguments.
    assert_eq!(
        dimvexa(&["convert", "1", "mt", "kg", "--config", &cfg]).stdout,
        "1000 kg\n"
    );
    assert_eq!(
        dimvexa(&[&format!("--config={cfg}"), "1", "ton", "kg"]).stdout,
        "907.18474 kg\n"
    );
    // Only the mapped names change: every other ambiguous symbol is still an error.
    let r = dimvexa(&["convert", "1", "gal", "L", "--config", &cfg]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.starts_with("error[ambiguous_symbol]"));
    // Explicit spellings are unaffected.
    assert_eq!(
        dimvexa(&["convert", "1", "ton_long", "tonne", "--config", &cfg]).stdout,
        "1.0160469088 tonne\n"
    );
}

#[test]
fn json_records_the_config_used() {
    let cfg = config_file("trade_json.toml", TRADE);
    let hash = dimvexa_config::Config::parse(TRADE, &cfg)
        .unwrap()
        .hash()
        .to_string();
    let r = dimvexa(&["convert", "1", "mt", "kg", "--json", "--config", &cfg]);
    let v = json::parse(&r.stdout).unwrap();
    json::check_convert_schema(&v);
    let used = v.get("config").unwrap().as_array();
    assert_eq!(used.len(), 1);
    assert_eq!(used[0].get("file").unwrap().as_str(), cfg);
    assert_eq!(used[0].get("hash").unwrap().as_str(), hash);
    // No config: the field is there and empty.
    let v = json::parse(&dimvexa(&["convert", "1", "t", "kg", "--json"]).stdout).unwrap();
    assert_eq!(v.get("config").unwrap().as_array(), []);
}

#[test]
fn a_later_config_overrides_an_earlier_one() {
    let a = config_file("first.toml", "[map]\nton = \"ton_short\"\n");
    let b = config_file("second.toml", "[map]\nton = \"ton_long\"\n");
    let r = dimvexa(&["convert", "1", "ton", "kg", "--config", &a, "--config", &b]);
    assert_eq!(r.stdout, "1016.0469088 kg\n");
    let r = dimvexa(&["convert", "1", "ton", "kg", "--config", &b, "--config", &a]);
    assert_eq!(r.stdout, "907.18474 kg\n");
}

#[test]
fn a_config_can_never_redefine_an_existing_symbol() {
    let cfg = config_file("redefine.toml", "[map]\nmt = \"tonne\"\nt = \"kg\"\n");
    for args in [
        &["convert", "1", "t", "kg"][..],
        &["units"],
        &["units", "--groups"],
    ] {
        let mut a = args.to_vec();
        a.extend(["--config", cfg.as_str()]);
        let r = dimvexa(&a);
        assert_eq!(r.code, 1, "{args:?}");
        assert!(
            r.stderr.starts_with("error[invalid_definition]"),
            "{}",
            r.stderr
        );
        assert!(r.stderr.contains("redefine.toml:3"), "{}", r.stderr);
        assert!(r.stderr.contains("already means a unit"), "{}", r.stderr);
    }
    // In JSON the failure uses the schema of the command.
    let v = json::parse(&dimvexa(&["convert", "1", "t", "kg", "--json", "--config", &cfg]).stdout)
        .unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.convert/3");
    assert_eq!(
        v.get("error").unwrap().get("code").unwrap().as_str(),
        "invalid_definition"
    );
    let v = json::parse(&dimvexa(&["units", "--json", "--config", &cfg]).stdout).unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.units/5");
    // Unknown targets, unknown sections and bad syntax are errors too.
    for (name, text, needle) in [
        (
            "target.toml",
            "[map]\nfoo = \"nope\"\n",
            "not a unit symbol or alias",
        ),
        (
            "section.toml",
            "[unit]\n",
            "reads [map], [[unit]] and [[constant]]",
        ),
        ("syntax.toml", "[map]\nfoo = tonne\n", "quoted string"),
    ] {
        let path = config_file(name, text);
        let r = dimvexa(&["convert", "1", "m", "km", "--config", &path]);
        assert_eq!(r.code, 1, "{name}");
        assert!(r.stderr.contains(needle), "{name}: {}", r.stderr);
    }
}

#[test]
fn config_usage_errors_exit_2() {
    let r = dimvexa(&["convert", "1", "m", "km", "--config"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("'--config' needs a value"));
    let r = dimvexa(&[
        "convert",
        "1",
        "m",
        "km",
        "--config",
        "/nonexistent/dimvexa.toml",
    ]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.starts_with("error[usage]: cannot read config"),
        "{}",
        r.stderr
    );
    let v =
        json::parse(&dimvexa(&["units", "--json", "--config", "/nonexistent/dimvexa.toml"]).stdout)
            .unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.units/5");
    assert_eq!(
        v.get("error").unwrap().get("code").unwrap().as_str(),
        "usage"
    );
}

/// The `--config` section of the guide: its TOML block and every command it shows are real.
#[test]
fn guide_config_example_is_real() {
    let readme = guide();
    let section = readme_section(&readme, "## Names and densities: `--config`");
    let toml = section
        .split("```toml\n")
        .nth(1)
        .and_then(|b| b.split("```").next())
        .unwrap();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("readme_config");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("trade.toml"), toml).unwrap();
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_dimvexa"))
            .args(args)
            .current_dir(&dir)
            .output()
            .unwrap();
        (
            out.status.code().unwrap(),
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    };
    for args in [
        &["convert", "1", "mt", "kg", "--config", "trade.toml"][..],
        &["convert", "1", "ton", "kg", "--config", "trade.toml"],
        &["convert", "1", "gal", "L", "--config", "trade.toml"],
    ] {
        let (code, stdout, stderr) = run(args);
        let output = if code == 0 { stdout } else { stderr };
        let shown = format!("$ dimvexa {}\n{output}", args.join(" "));
        assert!(section.contains(&shown), "guide does not show:\n{shown}");
    }
    let (code, stdout, _) = run(&["units", "mass", "--config", "trade.toml"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("## config mappings"));
    assert!(section.contains("$ dimvexa units mass --config trade.toml"));
    // The rules the guide states.
    assert_eq!(
        run(&["convert", "1", "kmt", "t", "--config", "trade.toml"]).1,
        "1000 t\n"
    );
    std::fs::write(dir.join("bad.toml"), "[map]\nt = \"kg\"\n").unwrap();
    let (code, _, stderr) = run(&["convert", "1", "t", "kg", "--config", "bad.toml"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("bad.toml:2") && stderr.contains("already means a unit"));
}

/// The guide's shipped-config examples: every command and its output is real.
#[test]
fn guide_shipped_configs_are_real() {
    let readme = guide();
    let section = readme_section(&readme, "## Names and densities: `--config`");
    for args in [
        &["convert", "1", "ton", "kg", "--config", "us-customary"][..],
        &["convert", "1", "ton", "kg", "--config", "imperial"],
        &["convert", "1", "mt", "kg", "--config", "metric-trade"],
        &["convert", "1", "yr", "d", "--config", "year-julian"],
        &["convert", "1", "oz", "g", "--config", "us-customary"],
    ] {
        let r = dimvexa_at_root(args);
        let output = if r.code == 0 { r.stdout } else { r.stderr };
        let expected = format!("$ dimvexa {}\n{output}", args.join(" "));
        assert!(
            section.contains(&expected),
            "guide does not show:\n{expected}"
        );
    }
}

/// The guide's ambient-pressure example (ADR-022): the TOML is the example file, and the commands
/// are real.
#[test]
fn guide_ambient_example_is_real() {
    let readme = guide();
    let section = readme_section(
        &readme,
        "### Example: gauge pressure with your own ambient pressure",
    );
    let shown = section
        .split("```toml\n")
        .nth(1)
        .and_then(|b| b.split("```").next())
        .unwrap();
    let file = std::fs::read_to_string(repo_root().join("examples/configs/ambient.toml")).unwrap();
    assert_eq!(shown, file);
    for args in [
        &[
            "convert",
            "2",
            "barg_site",
            "bar",
            "--config",
            "examples/configs/ambient.toml",
        ][..],
        &[
            "convert",
            "3.01325",
            "bar",
            "barg_site",
            "--config",
            "examples/configs/ambient.toml",
        ],
    ] {
        let r = dimvexa_at_root(args);
        assert_eq!(r.code, 0, "{}", r.stderr);
        let expected = format!("$ dimvexa {}\n{}", args.join(" "), r.stdout);
        assert!(
            section.contains(&expected),
            "guide does not show:\n{expected}"
        );
    }
}

#[test]
fn a_config_can_define_a_unit() {
    let r = dimvexa_at_root(&["convert", "1", "bbl_oil", "L"]);
    assert_eq!(r.code, 1, "not defined without the config");
    assert!(r.stderr.starts_with("error[unknown_unit]"));
    let r = dimvexa_at_root(&["convert", "1", "bbl_oil", "L", "--config", OIL_CFG]);
    assert_eq!((r.code, r.stdout.as_str()), (0, "158.987294928 L\n"));
    let r = dimvexa_at_root(&[
        "convert", "1", "Mbbl_oil", "m3", "--exact", "--config", OIL_CFG,
    ]);
    assert_eq!(r.stdout, "9936705933/62500 = 158987.294928 m^3\n");
    // It combines with a density from another config: barrels of water in kilograms.
    let r = dimvexa_at_root(&[
        "convert",
        "1",
        "bbl_oil",
        "kg",
        "--config",
        OIL_CFG,
        "--config",
        WATER_CFG,
        "--const",
        "water_20C",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.starts_with("158.7021"), "{}", r.stdout);
    // The unit is a volume, not a mass.
    assert_eq!(
        dimvexa_at_root(&["convert", "1", "bbl_oil", "kg", "--config", OIL_CFG]).code,
        1
    );
}

#[test]
fn a_config_unit_that_takes_an_existing_name_is_refused() {
    for (name, symbol, base) in [
        ("m.toml", "m", "kg"),
        ("mm.toml", "mm", "kg"),
        ("ton.toml", "ton", "kg"),
    ] {
        let text = format!(
            "[[unit]]\nid = \"{symbol}\"\nbase = \"{base}\"\nfactor = \"2\"\nexactness = \"defined\"\nsource = \"s\"\n"
        );
        let path = config_file(name, &text);
        let r = dimvexa(&["convert", "1", "m", "km", "--config", &path]);
        assert_eq!(r.code, 1, "{symbol}");
        assert!(
            r.stderr.starts_with("error[invalid_definition]"),
            "{}",
            r.stderr
        );
        assert!(r.stderr.contains(&format!("{name}:1")), "{}", r.stderr);
    }
}

/// The guide's unit example: the TOML is the example file and the output is real.
#[test]
fn guide_unit_example_is_real() {
    let readme = guide();
    let section = readme_section(&readme, "### Example: a unit of your own");
    let shown = section
        .split("```toml\n")
        .nth(1)
        .and_then(|b| b.split("```").next())
        .unwrap();
    let file = std::fs::read_to_string(repo_root().join(OIL_CFG)).unwrap();
    for line in file
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
    {
        assert!(shown.contains(line), "guide TOML lacks: {line}");
    }
    for args in [
        &["convert", "1", "bbl_oil", "L", "--config", OIL_CFG][..],
        &[
            "convert", "1", "Mbbl_oil", "m3", "--config", OIL_CFG, "--exact",
        ],
        &["units", "bbl_oil", "--config", OIL_CFG],
    ] {
        let r = dimvexa_at_root(args);
        assert_eq!(r.code, 0);
        let expected = format!("$ dimvexa {}\n{}", args.join(" "), r.stdout);
        assert!(
            section.contains(&expected),
            "guide does not show:\n{expected}"
        );
    }
}

#[test]
fn a_prefix_on_an_ambiguous_name_is_refused_even_with_a_config() {
    let cfg = config_file("kcal.toml", "[map]\nkcal = \"cal_th\"\n");
    let r = dimvexa(&["convert", "1", "kcal", "J", "--config", &cfg]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.starts_with("error[invalid_definition]"),
        "{}",
        r.stderr
    );
    assert!(
        r.stderr.contains("'kcal'") && r.stderr.contains("kcal.toml:2"),
        "{}",
        r.stderr
    );
    // The bare name can be resolved, and then its prefixed forms follow it.
    let cfg = config_file("cal.toml", "[map]\ncal = \"cal_th\"\n");
    assert_eq!(
        dimvexa(&["convert", "1", "kcal", "J", "--config", &cfg]).stdout,
        "4184 J\n"
    );
}

/// KL-14: a mapping target must be a symbol or alias, not a prefixed form such as `kg`.
#[test]
fn known_limitation_kl_14_a_mapping_target_cannot_be_a_prefixed_form() {
    let cfg = config_file("kl14.toml", "[map]\nPallet = \"kg\"\n");
    let r = dimvexa(&["convert", "1", "Pallet", "g", "--config", &cfg]);
    assert_eq!(r.code, 1, "KL-14 fixed? then Pallet = \"kg\" works");
    assert!(
        r.stderr.contains("'kg' is not a unit symbol or alias"),
        "{}",
        r.stderr
    );
}

/// KL-15: a config must be a regular file of at most 1 MiB.
#[test]
fn known_limitation_kl_15_config_files_are_capped() {
    let big = config_file("kl15.toml", &"# padding\n".repeat(120_000));
    let r = dimvexa(&["convert", "1", "m", "km", "--config", &big]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("larger than 1048576 bytes"),
        "{}",
        r.stderr
    );
    let dir = env!("CARGO_TARGET_TMPDIR");
    let r = dimvexa(&["convert", "1", "m", "km", "--config", dir]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("not a regular file"), "{}", r.stderr);
}

/// KL-16: the candidates offered for an ambiguous prefixed name include forms that do not
/// exist (`Mitonne`: tonne takes no binary prefixes). Present before the config layer.
#[test]
fn known_limitation_kl_16_prefixed_ambiguity_candidates_are_not_all_valid() {
    let r = dimvexa(&["convert", "1", "Miton", "kg"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.contains("Mitonne"),
        "KL-16 fixed? then only valid forms are offered: {}",
        r.stderr
    );
}

#[test]
fn config_takes_a_shipped_name_or_a_path() {
    // A bare name is a shipped config; the result records it as bundled:NAME with a hash.
    let r = dimvexa(&[
        "convert",
        "1",
        "ton",
        "kg",
        "--config",
        "us-customary",
        "--json",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let v = json::parse(&r.stdout).unwrap();
    let cfg = &v.get("config").unwrap().as_array()[0];
    assert_eq!(cfg.get("file").unwrap().as_str(), "bundled:us-customary");
    assert!(cfg.get("hash").unwrap().as_str().starts_with("fnv1a64:"));
    // Left to right, later wins: imperial after us gives the long ton.
    let r = dimvexa(&[
        "convert",
        "1",
        "ton",
        "kg",
        "--config",
        "us-customary",
        "--config",
        "imperial",
    ]);
    assert_eq!(r.stdout, "1016.0469088 kg\n");
    // A bare word is never a file, even when a file of that name exists: ./name is the file.
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bare_name");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("us-customary"), "[map]\nton = \"tonne\"\n").unwrap();
    let run = |spec: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_dimvexa"))
            .args(["convert", "1", "ton", "kg", "--config", spec])
            .current_dir(&dir)
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap()
    };
    assert_eq!(
        run("us-customary"),
        "907.18474 kg\n",
        "the shipped one, not the file"
    );
    assert_eq!(run("./us-customary"), "1000 kg\n", "the file");
    // An unknown name lists the shipped ones and exits 2 (a usage error).
    let r = dimvexa(&["convert", "1", "ton", "kg", "--config", "uss"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("no config named 'uss'"), "{}", r.stderr);
    assert!(
        r.stderr
            .contains("us-customary, us-survey, imperial, metric-trade"),
        "{}",
        r.stderr
    );
    // Without any config the strict names stay refused.
    assert_eq!(dimvexa(&["convert", "1", "ton", "kg"]).code, 1);
}

#[test]
fn the_shipped_configs_resolve_their_names() {
    for (cfg, args, want) in [
        ("us-customary", ["1", "gal", "L"], "3.785411784 L\n"),
        ("imperial", ["1", "gal", "L"], "4.54609 L\n"),
        ("us-customary", ["1", "mile", "km"], "1.609344 km\n"),
        ("metric-trade", ["1", "mt", "kg"], "1000 kg\n"),
        ("year-julian", ["1", "yr", "d"], "365.25 d\n"),
        ("year-civil", ["1", "year", "d"], "365 d\n"),
    ] {
        let r = dimvexa(&[&["convert"][..], &args, &["--config", cfg]].concat());
        assert_eq!(
            (r.code, r.stdout.as_str()),
            (0, want),
            "{cfg}: {}",
            r.stderr
        );
    }
    // oz is refused in both: a mass or a volume in each country.
    for cfg in ["us-customary", "imperial"] {
        let r = dimvexa(&["convert", "1", "oz", "g", "--config", cfg]);
        assert_eq!(r.code, 1);
        assert!(
            r.stderr.starts_with("error[ambiguous_symbol]"),
            "{}",
            r.stderr
        );
    }
}

#[test]
fn configs_lists_and_shows_what_is_included() {
    let r = dimvexa(&["configs"]);
    assert_eq!(r.code, 0);
    snapshot("configs.txt", &stable(&r.stdout));
    let r = dimvexa(&["configs", "us-customary"]);
    assert_eq!(r.code, 0);
    snapshot("configs_us.txt", &stable(&r.stdout));
    assert!(r.stdout.contains("ton\tton_short"));
    assert!(
        !r.stdout.contains("## densities"),
        "only water carries densities"
    );
    let r = dimvexa(&["configs", "water"]);
    assert!(
        r.stdout
            .contains("water_25C\tWater density at 25 degC\t997.04702\tkg/m3\tmeasured\t")
    );
    snapshot("configs_water.txt", &stable(&r.stdout));
    let r = dimvexa(&["configs", "year-julian"]);
    assert!(!r.stdout.contains("## densities"));
    // A path shows your own file, validated like any config.
    let r = dimvexa(&["configs", OIL_CFG_PATH_FROM_ROOT]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("## units") && r.stdout.contains("bbl_oil\t-\t-\tgal_us\t42"));
    // Errors: unknown name (usage), several arguments, options that do not apply.
    let r = dimvexa(&["configs", "nope"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("no config named 'nope'"), "{}", r.stderr);
    assert_eq!(dimvexa(&["configs", "a", "b"]).code, 2);
    assert_eq!(dimvexa(&["configs", "--exact"]).code, 2);
    assert_eq!(dimvexa(&["configs", "--config", "us-customary"]).code, 2);
    // JSON validates and carries the sources.
    let r = dimvexa(&["configs", "water", "--json"]);
    let v = json::parse(&r.stdout).unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.configs/3");
    let d = v
        .get("config")
        .unwrap()
        .get("constants")
        .unwrap()
        .as_array();
    assert_eq!(d.len(), 2);
    for x in d {
        assert_ne!(x.get("conditions").unwrap().as_str(), "");
        assert!(x.get("source").unwrap().as_str().contains("Tanaka"));
    }
}

const OIL_CFG_PATH_FROM_ROOT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/configs/oil.toml"
);

/// ADR-022: a config unit with an `offset` is an affine scale of your own, here a gauge reading
/// with the user's own ambient pressure, and it shows in `configs`.
#[test]
fn a_config_offset_converts_a_gauge_reading_with_your_own_ambient_pressure() {
    let cfg = config_file(
        "site_ambient.toml",
        "[[unit]]\nid = \"barg_site\"\nbase = \"bar\"\nfactor = \"1\"\n\
         offset = \"1.01325\"\nexactness = \"defined\"\nsource = \"my site\"\n",
    );
    assert_eq!(
        dimvexa(&["convert", "2", "barg_site", "bar", "--config", &cfg]).stdout,
        "3.01325 bar\n"
    );
    assert_eq!(
        dimvexa(&["convert", "3.01325", "bar", "barg_site", "--config", &cfg]).stdout,
        "2 barg_site\n"
    );
    // The built-in gauge names are not implemented (ADR-023).
    let r = dimvexa(&["convert", "1", "barg", "bar", "--config", &cfg]);
    assert_eq!(r.code, 1, "{}", r.stderr);
    assert!(r.stderr.contains("is not implemented"), "{}", r.stderr);
    let list = dimvexa(&["configs", &cfg]);
    assert_eq!(list.code, 0, "{}", list.stderr);
    assert!(
        list.stdout.contains("factor, offset, exactness"),
        "{}",
        list.stdout
    );
    assert!(list.stdout.contains("4053/4000"), "{}", list.stdout);
    let j = dimvexa(&["configs", &cfg, "--json"]);
    assert!(
        j.stdout.contains("\"offset\":\"4053/4000\""),
        "{}",
        j.stdout
    );
}

/// Replacing an entry of an earlier config is reported in the JSON too, so a script sees it.
#[test]
fn json_output_lists_what_a_later_config_replaced() {
    let cfg = config_file(
        "json_override_water.toml",
        "[[constant]]\nid = \"water_25C\"\nname = \"water_25C\"\nvalue = \"1000\"\nunit = \"kg/m3\"\nexactness = \"measured\"\nconditions = \"mine\"\nsource = \"mine\"\n",
    );
    let twice = ["--config", "water", "--config", &cfg];
    for args in [
        [
            &["convert", "1", "L", "kg", "--json", "--const", "water_25C"][..],
            &twice,
        ]
        .concat(),
        [&["units", "--json"][..], &twice].concat(),
        [&["units", "m", "--json"][..], &twice].concat(),
        [&["constants", "--json"][..], &twice].concat(),
    ] {
        let r = dimvexa(&args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        let v = json::parse(&r.stdout).unwrap();
        let w = v.get("warnings").unwrap().as_array();
        assert_eq!(w.len(), 1, "{args:?}: {}", r.stdout);
        assert!(
            w[0].as_str().contains("constant 'water_25C'")
                && w[0]
                    .as_str()
                    .contains("replaces the one from bundled:water:7"),
            "{}",
            w[0].as_str()
        );
    }
    // Nothing replaced: an empty array, never absent.
    let r = dimvexa(&["constants", "--json"]);
    assert_eq!(
        json::parse(&r.stdout)
            .unwrap()
            .get("warnings")
            .unwrap()
            .as_array()
            .len(),
        0
    );
}

// ----- dimvexa calc (ADR-030) ---------------------------------------------------------------
