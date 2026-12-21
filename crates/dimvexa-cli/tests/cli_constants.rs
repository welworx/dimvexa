// SPDX-License-Identifier: MIT OR Apache-2.0
//! Integration tests of the `dimvexa` binary: the constants table.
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
use support::{config_file, dimvexa, snapshot};

/// The built-in constants, with their exact values written the way the source prints them.
#[test]
fn constants_lists_the_built_in_table_with_exact_values_units_and_sources() {
    let r = dimvexa(&["constants"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let rows: Vec<Vec<&str>> = r
        .stdout
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split('\t').collect())
        .collect();
    let names: Vec<&str> = rows.iter().map(|c| c[0]).collect();
    assert_eq!(
        names,
        [
            "pi",
            "planck_constant",
            "elementary_charge",
            "boltzmann_constant",
            "avogadro_constant",
            "speed_of_light",
            "molar_gas_constant"
        ]
    );
    snapshot("constants.txt", &r.stdout);
    snapshot("constants.json", &dimvexa(&["constants", "--json"]).stdout);
    let get = |n: &str| rows.iter().find(|c| c[0] == n).unwrap().clone();
    // id, name, value, unit, exactness, conditions, source, origin
    assert_eq!(get("pi")[1..5], ["Pi", "pi", "1", "defined"]);
    assert_eq!(
        get("planck_constant")[1..5],
        ["Planck constant", "6.62607015e-34", "J*s", "defined"]
    );
    assert_eq!(get("elementary_charge")[2..4], ["1.602176634e-19", "C"]);
    assert_eq!(
        get("boltzmann_constant")[1..4],
        ["Boltzmann constant", "1.380649e-23", "J/K"]
    );
    assert_eq!(get("avogadro_constant")[2..4], ["6.02214076e23", "1/mol"]);
    for c in &rows {
        assert_eq!(c.len(), 8, "{c:?}");
        assert_eq!(c[5], "none (defined)", "{}", c[0]);
        assert!(
            c[6].contains("BIPM") || c[6].contains("ISO"),
            "{}: {}",
            c[0],
            c[6]
        );
        assert_eq!(c[7], "built-in");
    }
}

#[test]
fn constants_shows_one_constant_with_its_note_and_refuses_an_unknown_name() {
    let r = dimvexa(&["constants", "planck_constant"]);
    assert_eq!(r.code, 0);
    assert!(
        r.stdout
            .contains("planck_constant\tPlanck constant\t6.62607015e-34\tJ*s"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("# exact by the 2019 SI redefinition"),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains("boltzmann_constant"), "{}", r.stdout);
    let r = dimvexa(&["constants", "nope"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr
            .contains("no constant named 'nope'; known: pi, planck_constant, elementary_charge, boltzmann_constant, avogadro_constant, speed_of_light, molar_gas_constant"),
        "{}",
        r.stderr
    );
    assert_eq!(dimvexa(&["constants", "a", "b"]).code, 2);
    assert_eq!(dimvexa(&["constants", "--exact"]).code, 2);
    assert_eq!(dimvexa(&["constants", "--const", "x"]).code, 2);
}

#[test]
fn constants_json_carries_the_exact_value_as_a_string() {
    let r = dimvexa(&["constants", "planck_constant", "--json"]);
    let v = json::parse(&r.stdout).unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.constants/1");
    let c = &v.get("constants").unwrap().as_array()[0];
    assert_eq!(c.get("value").unwrap().as_str(), "662607015 10^-42");
    assert_eq!(c.get("unit").unwrap().as_str(), "J*s");
    assert_eq!(c.get("exactness").unwrap().as_str(), "defined");
    assert_eq!(c.get("file").unwrap().as_str(), "built-in");
}

#[test]
fn constants_lists_those_of_a_config_after_the_built_in_ones() {
    let r = dimvexa(&["constants", "--config", "water"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let names: Vec<&str> = r
        .stdout
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split('\t').next().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "pi",
            "planck_constant",
            "elementary_charge",
            "boltzmann_constant",
            "avogadro_constant",
            "speed_of_light",
            "molar_gas_constant",
            "water_25C",
            "water_max_density"
        ]
    );
    assert!(
        r.stdout
            .contains("water_25C\tWater density at 25 degC\t997.04702\tkg/m3\tmeasured"),
        "{}",
        r.stdout
    );
}

/// `pi` cannot be redefined by a config: a user-defined pi would silently change every angle.
#[test]
fn a_config_cannot_redefine_a_built_in_constant() {
    for name in [
        "pi",
        "planck_constant",
        "elementary_charge",
        "boltzmann_constant",
        "avogadro_constant",
        "speed_of_light",
        "molar_gas_constant",
    ] {
        let cfg = config_file(
            &format!("redefine_{name}.toml"),
            &format!(
                "[[constant]]\nid = \"{name}\"\nname = \"{name}\"\nvalue = \"3\"\nunit = \"1\"\nexactness = \"defined\"\nconditions = \"none (defined)\"\nsource = \"mine\"\n"
            ),
        );
        for args in [
            vec!["convert", "1", "m", "m", "--config", &cfg],
            vec!["constants", "--config", &cfg],
        ] {
            let r = dimvexa(&args);
            assert_eq!(r.code, 1, "{name}: {args:?}");
            assert!(
                r.stderr.contains("cannot be redefined"),
                "{name}: {}",
                r.stderr
            );
        }
    }
    let cfg = config_file(
        "redefine_pi_message.toml",
        "[[constant]]\nid = \"pi\"\nname = \"pi\"\nvalue = \"3\"\nunit = \"1\"\nexactness = \"defined\"\nconditions = \"c\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&["constants", "--config", &cfg]);
    assert!(
        r.stderr.contains("silently change every angle"),
        "{}",
        r.stderr
    );
}

#[test]
fn a_config_constant_of_any_unit_is_listed_but_only_a_density_feeds_const() {
    let cfg = config_file(
        "gas_constant.toml",
        "[[constant]]\nid = \"gas_R\"\nname = \"gas_R\"\nvalue = \"8.314462618\"\nunit = \"J/(mol*K)\"\nexactness = \"measured\"\ncodata = \"CODATA 2022\"\nconditions = \"none\"\nsource = \"CODATA 2022\"\n",
    );
    let r = dimvexa(&["constants", "gas_R", "--config", &cfg]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .contains("gas_R\tgas_R\t8.314462618\tJ/(mol*K)\tmeasured"),
        "{}",
        r.stdout
    );
    let r = dimvexa(&["constants", "gas_R", "--config", &cfg, "--json"]);
    assert!(
        r.stdout.contains("\"codata\":\"CODATA 2022\""),
        "{}",
        r.stdout
    );
    // --const supplies a density; a constant of another dimension is refused, not guessed.
    for name in ["gas_R", "planck_constant"] {
        let r = dimvexa(&["convert", "1", "L", "kg", "--config", &cfg, "--const", name]);
        assert_eq!(r.code, 2, "{name}");
        assert!(r.stderr.contains("not a density"), "{name}: {}", r.stderr);
    }
    // A constant whose unit is unknown is a loud error when the config is loaded.
    let bad = config_file(
        "unknown_unit_constant.toml",
        "[[constant]]\nid = \"x\"\nname = \"x\"\nvalue = \"1\"\nunit = \"Zorp\"\nexactness = \"defined\"\nconditions = \"c\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&["constants", "--config", &bad]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("unit 'Zorp'"), "{}", r.stderr);
}

/// A constant of a non-SI density unit is converted to kg/m3 exactly.
#[test]
fn a_density_constant_in_g_per_cm3_gives_the_same_result_as_kg_per_m3() {
    let mk = |name: &str, value: &str, unit: &str| {
        config_file(
            name,
            &format!(
                "[[constant]]\nid = \"dens\"\nname = \"dens\"\nvalue = \"{value}\"\nunit = \"{unit}\"\nexactness = \"measured\"\nconditions = \"c\"\nsource = \"s\"\n"
            ),
        )
    };
    let (a, b) = (
        mk("w_kgm3.toml", "998.2067", "kg/m3"),
        mk("w_gcm3.toml", "0.9982067", "g/cm3"),
    );
    let ra = dimvexa(&[
        "convert", "1", "L", "kg", "--exact", "--config", &a, "--const", "dens",
    ]);
    let rb = dimvexa(&[
        "convert", "1", "L", "kg", "--exact", "--config", &b, "--const", "dens",
    ]);
    assert_eq!(ra.code, 0, "{}", ra.stderr);
    assert_eq!(ra.stdout, rb.stdout);
}

/// `configs PATH` applies the same checks as loading the config for a conversion.
#[test]
fn configs_path_refuses_a_redefined_built_in_constant() {
    let cfg = config_file(
        "configs_redefine_pi.toml",
        "[[constant]]\nid = \"pi\"\nname = \"pi\"\nvalue = \"3\"\nunit = \"1\"\nexactness = \"defined\"\nconditions = \"c\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&["configs", &cfg]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stderr.contains("cannot be redefined"), "{}", r.stderr);
}
