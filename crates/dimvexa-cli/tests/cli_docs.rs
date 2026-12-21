// SPDX-License-Identifier: MIT OR Apache-2.0
//! Integration tests of the `dimvexa` binary: the guide, README, known limitations and schema files.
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
use support::{
    OIL_CFG, TRADE, WATER_CFG, config_file, dimvexa, dimvexa_at_root, guide, readme_section,
    repo_root, shell_words,
};

fn readme() -> String {
    std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../README.md"))
        .unwrap()
}

/// Every `$ dimvexa ...` line in the README's console blocks that is followed by output shows
/// exactly what the CLI prints (stdout, then stderr), and every command there runs.
#[test]
fn readme_console_examples_are_real() {
    let readme = readme();
    let mut checked = 0;
    for block in readme.split("```console\n").skip(1) {
        let block = block.split("```").next().unwrap();
        let mut lines = block.lines().peekable();
        while let Some(line) = lines.next() {
            let Some(cmd) = line.strip_prefix("$ dimvexa ") else {
                continue;
            };
            let cmd = cmd.split(" #").next().unwrap().trim_end();
            let words = shell_words(cmd);
            let args: Vec<&str> = words.iter().map(String::as_str).collect();
            let r = dimvexa_at_root(&args);
            let mut shown = String::new();
            while let Some(out) = lines.next_if(|l| !l.starts_with('$')) {
                shown.push_str(out);
                shown.push('\n');
            }
            if shown.is_empty() {
                assert_eq!(r.code, 0, "README command fails: {cmd}\n{}", r.stderr);
            } else {
                assert_eq!(
                    shown,
                    format!("{}{}", r.stdout, r.stderr),
                    "README output of {cmd}"
                );
            }
            checked += 1;
        }
    }
    assert!(checked >= 8, "only {checked} README commands found");
}

/// Asserts that the text shows `dimvexa <args>` with exactly the output the CLI prints
/// (stdout, or stderr when the command fails).
fn assert_readme_shows(readme: &str, args: &[&str]) {
    let r = dimvexa(args);
    let output = if r.code == 0 { &r.stdout } else { &r.stderr };
    let shown = format!("$ dimvexa {}\n{output}", args.join(" "));
    assert!(
        readme.contains(&shown),
        "the docs do not show this exact output:\n{shown}"
    );
}

/// The guide's "Supported units" table is exactly `dimvexa units`: every group in order,
/// every symbol in order, no stale or extra row.
#[test]
fn guide_supported_units_table_is_exactly_the_cli_table() {
    let section = readme_section(&guide(), "## Supported units");
    let actual: Vec<&str> = section.lines().filter(|l| l.starts_with("| ")).collect();

    let v = json::parse(&dimvexa(&["units", "--json"]).stdout).unwrap();
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for u in v.get("units").unwrap().as_array() {
        let (g, s) = (
            u.get("group").unwrap().as_str().to_string(),
            u.get("id").unwrap().as_str().to_string(),
        );
        match groups.iter_mut().find(|(name, _)| *name == g) {
            Some((_, syms)) => syms.push(s),
            None => groups.push((g, vec![s])),
        }
    }
    let mut expected = vec!["| Group | Unit ids |".to_string()];
    for (g, syms) in &groups {
        // Squares and cubes of a length that the guide lists first in their group.
        let powers: &[&str] = match g.as_str() {
            "area" => &["m2", "dm2", "cm2", "mm2", "km2", "in2", "ft2", "yd2", "mi2"],
            "volume" => &["m3", "dm3", "cm3", "mm3", "km3", "in3", "ft3", "yd3"],
            _ => &[],
        };
        for p in powers {
            assert_eq!(dimvexa(&["units", p]).code, 0, "{p}");
        }
        let cells: Vec<String> = powers
            .iter()
            .copied()
            .chain(syms.iter().map(String::as_str))
            .map(|s| format!("`{s}`"))
            .collect();
        expected.push(format!("| {g} | {} |", cells.join(", ")));
    }
    assert_eq!(actual, expected);
}

/// The prefix claim in the guide ("`km`, `mg` and `kPa` work") and the group names it uses.
#[test]
fn guide_prefix_examples_and_commands_work() {
    let readme = guide();
    assert!(readme.contains("`km`, `mg` and `kPa` work"));
    for unit in ["km", "mg", "kPa"] {
        assert_eq!(dimvexa(&["units", unit]).code, 0, "{unit}");
        assert_eq!(dimvexa(&["convert", "1", unit, unit]).code, 0, "{unit}");
    }
    // Every command shown in the 'Finding a unit' overview runs.
    for args in [
        &["units", "--groups"][..],
        &["units", "mass"],
        &["units", "tonne"],
        &["units", "--json"],
    ] {
        assert_eq!(dimvexa(args).code, 0, "{args:?}");
    }
}

/// The ton example in the guide is real output, and its factor table matches the data.
#[test]
fn guide_ton_example_is_real_output() {
    let readme = guide();
    let section = readme_section(&readme, "### Example: which \"ton\"?");
    assert_readme_shows(&section, &["convert", "1", "ton", "kg"]);
    assert_readme_shows(&section, &["units", "ton_short"]);
    // US ton to SI tonne, rounded and exact, and the long ton for contrast.
    assert_readme_shows(&section, &["convert", "1", "ton_short", "tonne"]);
    assert_readme_shows(&section, &["convert", "1", "ton_short", "tonne", "--exact"]);
    assert_readme_shows(&section, &["convert", "1", "ton_short", "kg"]);
    assert_readme_shows(&section, &["convert", "1", "ton_long", "tonne"]);
    for to in ["mt", "t", "mtonne"] {
        assert_readme_shows(&section, &["convert", "1", to, "kg"]);
    }
    // The factor table agrees with the unit data.
    for (sym, factor) in [
        ("tonne", "1000/1"),
        ("ton_short", "45359237/50000"),
        ("ton_long", "317514659/312500"),
    ] {
        let v = json::parse(&dimvexa(&["units", sym, "--json"]).stdout).unwrap();
        assert_eq!(
            v.get("unit").unwrap().get("factor").unwrap().as_str(),
            factor,
            "{sym}"
        );
        assert!(section.contains(&format!("`{factor}`")), "{sym}: {factor}");
    }
    // The example claims 'ton' is ambiguous between exactly these three.
    let r = dimvexa(&["units", "ton", "--json"]);
    let v = json::parse(&r.stdout).unwrap();
    let c: Vec<&str> = v
        .get("error")
        .unwrap()
        .get("suggestions")
        .unwrap()
        .as_array()
        .iter()
        .map(json::V::as_str)
        .collect();
    assert_eq!(c, ["ton_short", "ton_long", "tonne"]);
}

/// `docs/known-limitations.md` lists every limitation these tests pin, and each pinned entry
/// has a test named after it somewhere in the workspace.
#[test]
fn known_limitations_document_lists_the_pinned_entries() {
    let doc = std::fs::read_to_string(repo_root().join("docs/known-limitations.md")).unwrap();
    let mut sources = String::new();
    for dir in ["crates/dimvexa-cli/tests", "crates/dimvexa-testkit/tests"] {
        for entry in std::fs::read_dir(repo_root().join(dir)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "rs") {
                sources.push_str(&std::fs::read_to_string(path).unwrap());
            }
        }
    }
    for id in PINNED_LIMITATIONS {
        assert!(
            doc.contains(&format!("| KL-{id} |")),
            "docs/known-limitations.md lacks KL-{id}"
        );
        assert!(
            sources.contains(&format!("fn known_limitation_kl_{id}_")),
            "no test is named known_limitation_kl_{id}_..."
        );
    }
}

/// The entries of `docs/known-limitations.md` that a test pins.
const PINNED_LIMITATIONS: [u32; 18] = [
    1, 4, 6, 7, 8, 9, 10, 12, 14, 15, 16, 17, 18, 24, 25, 28, 29, 30,
];

/// Real outputs validate against the schema files in `docs/schemas/`, not only against the
/// hand-written checks in `support/json.rs`.
#[test]
fn outputs_validate_against_the_schema_files() {
    let schema = |name: &str| {
        json::parse(&std::fs::read_to_string(repo_root().join("docs/schemas").join(name)).unwrap())
            .unwrap()
    };
    let (convert, units, configs, constants, calc) = (
        schema("dimvexa.convert-3.schema.json"),
        schema("dimvexa.units-5.schema.json"),
        schema("dimvexa.configs-3.schema.json"),
        schema("dimvexa.constants-1.schema.json"),
        schema("dimvexa.calc-1.schema.json"),
    );
    let cfg = config_file("schema_check.toml", TRADE);
    let w = ["--config", WATER_CFG, "--const", "water_20C"];
    let o = ["--config", OIL_CFG];
    let cases: Vec<(&json::V, Vec<&str>)> = vec![
        (&convert, vec!["convert", "10", "m/s", "km/h", "--json"]),
        (&convert, vec!["convert", "100", "degC", "degF", "--json"]),
        // ADR-018: pi and powers of ten in exact numbers
        (&convert, vec!["convert", "90", "deg", "rad", "--json"]),
        (&convert, vec!["convert", "1", "rad", "deg", "--json"]),
        (&convert, vec!["convert", "1", "TeV^2", "J^2", "--json"]),
        (&units, vec!["units", "deg", "--json"]),
        (&units, vec!["units", "eV", "--json"]),
        (
            &convert,
            [&["convert", "1", "L", "kg", "--json"][..], &w].concat(),
        ),
        (
            &convert,
            [&[
                "convert",
                "1",
                "bbl_oil",
                "kg",
                "--json",
                "--config",
                OIL_CFG,
                "--config",
                WATER_CFG,
                "--const",
                "water_20C",
            ][..]]
            .concat(),
        ),
        (&convert, vec!["convert", "1", "ton", "kg", "--json"]),
        (&convert, vec!["convert", "1", "m", "--json"]),
        (
            &convert,
            vec!["convert", "1", "mt", "kg", "--json", "--config", &cfg],
        ),
        (
            &convert,
            vec!["convert", "1", "L", "kg", "--json", "--const", "nope"],
        ),
        (&units, vec!["units", "--json"]),
        (&units, vec!["units", "--groups", "--json"]),
        (&units, vec!["units", "mass", "--json", "--config", &cfg]),
        (&units, [&["units", "--json"][..], &w[..2], &o].concat()),
        (&units, vec!["units", "psi", "--json"]),
        (&units, vec!["units", "mt", "--json", "--config", &cfg]),
        (
            &units,
            vec!["units", "bbl_oil", "--json", "--config", OIL_CFG],
        ),
        (&units, vec!["units", "zork", "--json"]),
        (&units, vec!["units", "a", "b", "--json"]),
        (
            &convert,
            vec![
                "convert",
                "1",
                "L",
                "kg",
                "--json",
                "--const",
                "998.2067kg/m3",
            ],
        ),
        (
            &convert,
            vec![
                "convert",
                "1",
                "L",
                "kg",
                "--json",
                "--config",
                "water",
                "--const",
                "water_25C",
            ],
        ),
        (
            &convert,
            vec![
                "convert",
                "1",
                "ton",
                "kg",
                "--json",
                "--config",
                "us-customary",
            ],
        ),
        (&units, vec!["units", "--json", "--config", "imperial"]),
        (&configs, vec!["configs", "--json"]),
        (&configs, vec!["configs", "us-customary", "--json"]),
        (&configs, vec!["configs", "water", "--json"]),
        (&configs, vec!["configs", OIL_CFG, "--json"]),
        (&configs, vec!["configs", "nope", "--json"]),
        (&configs, vec!["configs", "a", "b", "--json"]),
        (&constants, vec!["constants", "--json"]),
        (&constants, vec!["constants", "planck_constant", "--json"]),
        (&constants, vec!["constants", "--json", "--config", "water"]),
        (&constants, vec!["constants", "nope", "--json"]),
        (&constants, vec!["constants", "a", "b", "--json"]),
        // `calc`: exact, approximate, with names, with a config, and every kind of failure
        (&calc, vec!["calc", "2 m * 3 m", "--json"]),
        (&calc, vec!["calc", "sqrt(2 m2)", "--to", "cm", "--json"]),
        (
            &calc,
            vec![
                "calc",
                "a * sqrt(2 * dp / rho)",
                "--var",
                "a=10 cm2",
                "--var",
                "dp=50 kPa",
                "--var",
                "rho=998 kg/m3",
                "--to",
                "L/s",
                "--json",
            ],
        ),
        (
            &calc,
            vec![
                "calc",
                "1 ton * 1 g_n",
                "--json",
                "--config",
                "us-customary",
            ],
        ),
        (&calc, vec!["calc", "1 m + 1 s", "--json"]),
        (&calc, vec!["calc", "1 +", "--json"]),
        (&calc, vec!["calc", "--json"]),
        (&calc, vec!["calc", "1 m", "--var", "bad", "--json"]),
    ];
    for (schema, args) in cases {
        let r = dimvexa_at_root(&args);
        let v = json::parse(&r.stdout).unwrap_or_else(|e| panic!("{args:?}: {e}\n{}", r.stdout));
        if let Some(m) = json::schema_mismatch(schema, &v, "$") {
            panic!("{args:?} does not match its schema: {m}\n{}", r.stdout);
        }
    }
}
