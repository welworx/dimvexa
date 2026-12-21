// SPDX-License-Identifier: MIT OR Apache-2.0
//! Integration tests of the `dimvexa` binary: `dimvexa units`.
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
use support::{OIL_CFG, TRADE, WATER_CFG, config_file, dimvexa, dimvexa_at_root, snapshot, stable};

#[test]
fn units_lists_every_table_entry_by_group() {
    let n = dimvexa_data::registry().unwrap().len();
    let r = dimvexa(&["units"]);
    assert_eq!(r.code, 0);
    // Unit rows have nine tab-separated columns; the ambiguous rows have four.
    let rows = r.stdout.lines().filter(|l| l.split('\t').count() == 9);
    assert_eq!(rows.count(), n);
    assert!(r.stdout.lines().any(|l| l == "## volume"));
    assert!(r.stdout.lines().any(|l| l.starts_with("psi\t")));
    assert!(r.stdout.lines().any(|l| l.starts_with("ton\tton_short, ")));
    snapshot("units.txt", &r.stdout);

    let j = dimvexa(&["units", "--json"]);
    assert_eq!(j.code, 0);
    let v = json::parse(&j.stdout).unwrap();
    json::check_units_schema(&v);
    assert_eq!(v.get("units").unwrap().as_array().len(), n);
    snapshot("units.json", &stable(&j.stdout));
}

#[test]
fn units_can_be_narrowed_to_a_group() {
    let r = dimvexa(&["units", "Volume"]);
    assert_eq!(r.code, 0);
    snapshot("units_volume.txt", &r.stdout);
    for sym in ["L\t", "gal_us\t", "pt_imp\t", "gal\t", "pt\t"] {
        assert!(r.stdout.lines().any(|l| l.starts_with(sym)), "{sym}");
    }
    assert!(!r.stdout.contains("psi\t") && !r.stdout.contains("ton\t"));
    let v = json::parse(&dimvexa(&["units", "mass", "--json"]).stdout).unwrap();
    json::check_units_schema(&v);
    assert_eq!(v.get("group").unwrap().as_str(), "mass");
    // A narrowed listing still names every group in JSON.
    assert!(v.get("groups").unwrap().as_array().len() > 5);
    for u in v.get("units").unwrap().as_array() {
        assert_eq!(u.get("group").unwrap().as_str(), "mass");
    }
}

#[test]
fn units_groups_lists_only_the_groups() {
    let r = dimvexa(&["units", "--groups"]);
    assert_eq!(r.code, 0);
    snapshot("units_groups.txt", &r.stdout);
    assert!(r.stdout.lines().any(|l| l == "volume\t32"));
    assert!(!r.stdout.contains("psi\t"));
    let v = json::parse(&dimvexa(&["units", "--groups", "--json"]).stdout).unwrap();
    json::check_units_schema(&v);
    assert_eq!(v.get("units").unwrap().as_array(), []);
    assert!(v.get("group").is_some());
}

/// ADR-032: the groups of `dimvexa-units` are the groups of `dimvexa units --groups`, with the
/// same number of units. The CLI has one `temperature` group; the crate splits points and
/// differences.
#[test]
fn units_groups_match_the_dimvexa_units_crate() {
    let r = dimvexa(&["units", "--groups"]);
    assert_eq!(r.code, 0);
    let mut cli: Vec<(String, usize)> = r
        .stdout
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let (name, n) = l.split_once('\t').unwrap();
            (name.to_string(), n.parse().unwrap())
        })
        .collect();
    cli.sort();
    let mut crate_groups: Vec<(String, usize)> = Vec::new();
    for g in dimvexa_units::GROUPS {
        let name = if g.group == "temperature_difference" {
            "temperature"
        } else {
            g.group
        };
        match crate_groups.iter_mut().find(|(n, _)| n == name) {
            Some((_, n)) => *n += g.ids.len(),
            None => crate_groups.push((name.to_string(), g.ids.len())),
        }
    }
    crate_groups.sort();
    assert_eq!(cli, crate_groups);
}

#[test]
fn units_shows_the_details_of_one_unit() {
    let r = dimvexa(&["units", "psi"]);
    assert_eq!(r.code, 0);
    snapshot("units_psi.txt", &r.stdout);
    let v = json::parse(&dimvexa(&["units", "psi", "--json"]).stdout).unwrap();
    let u = v.get("unit").unwrap();
    assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.units/5");
    assert_eq!(u.get("id").unwrap().as_str(), "psi");
    assert_eq!(u.get("group").unwrap().as_str(), "pressure");
    assert_eq!(
        u.get("factor").unwrap().as_str(),
        "8896443230521/1290320000"
    );
    assert_eq!(u.get("offset").unwrap().as_str(), "0/1");
    assert_eq!(u.get("dimension").unwrap().as_array().len(), 7);
    assert_ne!(u.get("sources").unwrap().as_array(), []);
    // An alias finds the table unit; a prefixed unit and a compound expression resolve too.
    let c = json::parse(&dimvexa(&["units", "\u{b0}C", "--json"]).stdout).unwrap();
    assert_eq!(c.get("unit").unwrap().get("id").unwrap().as_str(), "degC");
    let km = json::parse(&dimvexa(&["units", "km", "--json"]).stdout).unwrap();
    assert_eq!(
        km.get("unit").unwrap().get("factor").unwrap().as_str(),
        "1000/1"
    );
    assert!(
        dimvexa(&["units", "m/s"])
            .stdout
            .contains("group         speed")
    );
}

#[test]
fn units_unknown_and_ambiguous_names_are_loud_errors() {
    for (name, code) in [("zork", "unknown_unit"), ("ton", "ambiguous_symbol")] {
        let r = dimvexa(&["units", name, "--json"]);
        assert_eq!(r.code, 1, "{name}");
        let v = json::parse(&r.stdout).unwrap();
        assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.units/5");
        assert!(!v.get("ok").unwrap().as_bool());
        assert_eq!(v.get("error").unwrap().get("code").unwrap().as_str(), code);
        assert!(
            dimvexa(&["units", name])
                .stderr
                .starts_with(&format!("error[{code}]"))
        );
    }
    let v = json::parse(&dimvexa(&["units", "ton", "--json"]).stdout).unwrap();
    let s = v
        .get("error")
        .unwrap()
        .get("suggestions")
        .unwrap()
        .as_array();
    assert!(s.iter().any(|x| x.as_str() == "tonne"));
}

#[test]
fn units_misuse_is_a_usage_error_in_the_units_schema() {
    for args in [
        &["units", "length", "mass"][..],
        &["units", "--groups", "psi"],
        &["units", "--exact"],
    ] {
        let mut a = args.to_vec();
        a.push("--json");
        let r = dimvexa(&a);
        assert_eq!(r.code, 2, "{args:?}");
        let v = json::parse(&r.stdout).unwrap();
        assert_eq!(v.get("schema").unwrap().as_str(), "dimvexa.units/5");
        assert!(!v.get("ok").unwrap().as_bool());
        assert_eq!(
            v.get("error").unwrap().get("code").unwrap().as_str(),
            "usage"
        );
        assert!(dimvexa(args).stderr.starts_with("error[usage]"));
    }
    // 'units' is a command only on its own; after 'convert' it is a missing-argument error.
    let r = dimvexa(&["convert", "units"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("expected VALUE FROM TO"));
    // --groups belongs to 'units' only.
    assert_eq!(dimvexa(&["1", "m", "km", "--groups"]).code, 2);
}

#[test]
fn units_shows_where_a_mapped_name_comes_from() {
    let cfg = config_file("trade_units.toml", TRADE);
    let r = dimvexa(&["units", "mass", "--config", &cfg]);
    assert_eq!(r.code, 0);
    assert!(r.stdout.contains("## config mappings"));
    assert!(r.stdout.lines().any(|l| l == format!("mt\ttonne\t{cfg}:3")));
    // The refused row says it is resolved now.
    assert!(
        r.stdout
            .lines()
            .any(|l| l.starts_with("mt\t") && l.contains("resolved by config as tonne"))
    );
    // Without a config there is no such section.
    assert!(
        !dimvexa(&["units", "mass"])
            .stdout
            .contains("config mappings")
    );

    let v = json::parse(&dimvexa(&["units", "--json", "--config", &cfg]).stdout).unwrap();
    json::check_units_schema(&v);
    let m = v.get("mappings").unwrap().as_array();
    assert_eq!(m.len(), 2);
    assert_eq!(m[0].get("name").unwrap().as_str(), "mt");
    assert_eq!(m[0].get("unit").unwrap().as_str(), "tonne");
    assert_eq!(m[0].get("file").unwrap().as_str(), cfg);
    assert_eq!(v.get("config").unwrap().as_array().len(), 1);
    // The details of a mapped name are those of its unit.
    let d = json::parse(&dimvexa(&["units", "mt", "--json", "--config", &cfg]).stdout).unwrap();
    assert_eq!(d.get("unit").unwrap().get("id").unwrap().as_str(), "tonne");
}

#[test]
fn units_lists_the_densities_of_a_config() {
    let r = dimvexa_at_root(&["units", "mass", "--config", WATER_CFG]);
    assert_eq!(r.code, 0);
    assert!(r.stdout.contains("## config densities"));
    assert!(
        r.stdout
            .lines()
            .any(|l| l.starts_with("water_20C\tdensity\t9982067/10000\tkg/m3\t"))
    );
    assert!(
        !dimvexa(&["units", "mass"])
            .stdout
            .contains("config densities")
    );
    let v =
        json::parse(&dimvexa_at_root(&["units", "--json", "--config", WATER_CFG]).stdout).unwrap();
    json::check_units_schema(&v);
    assert_eq!(v.get("densities").unwrap().as_array().len(), 1);
}

#[test]
fn units_shows_which_units_are_yours() {
    let r = dimvexa_at_root(&["units", "volume", "--config", OIL_CFG]);
    assert_eq!(r.code, 0);
    assert!(
        r.stdout
            .lines()
            .any(|l| l.starts_with("bbl_oil\t")
                && l.contains("[yours: examples/configs/oil.toml:10]"))
    );
    assert!(
        !r.stdout
            .lines()
            .any(|l| l.starts_with("L\t") && l.contains("[yours"))
    );
    assert!(!dimvexa(&["units", "volume"]).stdout.contains("bbl_oil"));
    // The group table counts it too.
    let g = dimvexa_at_root(&["units", "--groups", "--config", OIL_CFG]);
    let base = dimvexa(&["units", "--groups"]);
    assert!(g.stdout.lines().any(|l| l == "volume\t33"));
    assert!(base.stdout.lines().any(|l| l == "volume\t32"));

    let v =
        json::parse(&dimvexa_at_root(&["units", "--json", "--config", OIL_CFG]).stdout).unwrap();
    json::check_units_schema(&v);
    let units = v.get("units").unwrap().as_array();
    let mine: Vec<_> = units
        .iter()
        .filter(|u| !matches!(u.get("origin").unwrap(), json::V::Null))
        .collect();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].get("symbol").unwrap().as_str(), "bbl_oil");
    assert_eq!(
        mine[0].get("origin").unwrap().get("file").unwrap().as_str(),
        OIL_CFG
    );
    assert_eq!(mine[0].get("namespace").unwrap().as_str(), "user");
    let d =
        json::parse(&dimvexa_at_root(&["units", "bbl_oil", "--json", "--config", OIL_CFG]).stdout)
            .unwrap();
    json::check_units_schema(&d);
    let line = d
        .get("unit")
        .unwrap()
        .get("origin")
        .unwrap()
        .get("line")
        .unwrap();
    assert!((line.as_f64() - 10.0).abs() < f64::EPSILON);
}

#[test]
fn units_name_says_when_the_name_is_yours() {
    let cfg = config_file("mine_detail.toml", TRADE);
    let r = dimvexa(&["units", "mt", "--config", &cfg]);
    assert_eq!(r.code, 0);
    assert!(r.stdout.starts_with("tonne\n"), "{}", r.stdout);
    assert!(
        r.stdout
            .contains("your name     'mt' means this unit in your config"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains(&format!("{cfg}:3")));
    let v = json::parse(&dimvexa(&["units", "mt", "--json", "--config", &cfg]).stdout).unwrap();
    json::check_units_schema(&v);
    let m = v.get("unit").unwrap().get("mapping").unwrap();
    assert_eq!(m.get("name").unwrap().as_str(), "mt");
    assert_eq!(m.get("file").unwrap().as_str(), cfg);
    // The shipped name is not marked, and without the config there is no mapping.
    let v = json::parse(&dimvexa(&["units", "tonne", "--json", "--config", &cfg]).stdout).unwrap();
    assert!(matches!(
        v.get("unit").unwrap().get("mapping").unwrap(),
        json::V::Null
    ));
    assert!(!dimvexa(&["units", "tonne"]).stdout.contains("your name"));
}

/// KL-10: `units tonne` does not list the names your config gives the unit.
#[test]
fn known_limitation_kl_10_shipped_name_lookup_does_not_list_your_names() {
    let cfg = config_file("kl10.toml", TRADE);
    let v = json::parse(&dimvexa(&["units", "tonne", "--json", "--config", &cfg]).stdout).unwrap();
    let aliases = v.get("unit").unwrap().get("aliases").unwrap().as_array();
    let aliases: Vec<&str> = aliases.iter().map(json::V::as_str).collect();
    assert_eq!(aliases, ["t"], "KL-10 fixed? then `mt` is listed for tonne");
}

/// KL-28: US customary units that need a primary source are not shipped.
#[test]
fn known_limitation_kl_28_us_customary_units_without_a_source_are_unknown() {
    for unit in ["hogshead", "bbl_us_liquid", "ton_force_short", "pottle"] {
        let r = dimvexa(&["convert", "1", unit, "L"]);
        assert_eq!(
            r.code, 1,
            "KL-28 fixed? then {unit} ships: update the entry"
        );
    }
}

/// KL-29: no printer's point or pica (two different points exist).
#[test]
fn known_limitation_kl_29_points_and_picas_are_unknown() {
    for unit in ["pica", "point_dtp"] {
        let r = dimvexa(&["convert", "1", unit, "mm"]);
        assert_eq!(
            r.code, 1,
            "KL-29 fixed? then {unit} ships: update the entry"
        );
    }
}

/// KL-30: no US survey league.
#[test]
fn known_limitation_kl_30_us_survey_league_is_unknown() {
    let r = dimvexa(&["convert", "1", "league_us_survey", "m"]);
    assert_eq!(
        r.code, 1,
        "KL-30 fixed? then the survey league ships: update the entry"
    );
}

/// ADR-026: a unit has a status; the units built on the US survey foot are legacy.
#[test]
fn units_show_their_status() {
    let status = |id: &str| {
        let r = dimvexa(&["units", id, "--json"]);
        assert_eq!(r.code, 0, "{id}");
        json::parse(&r.stdout)
            .unwrap()
            .get("unit")
            .unwrap()
            .get("status")
            .unwrap()
            .as_str()
            .to_string()
    };
    assert_eq!(status("m"), "current");
    assert_eq!(status("ft"), "current");
    for id in [
        "ft_us_survey",
        "mi_us_survey",
        "acre_us_survey",
        "chain_us_survey",
    ] {
        assert_eq!(status(id), "legacy", "{id}");
    }
    // a prefixed unit is current
    assert_eq!(status("km"), "current");
    let text = dimvexa(&["units", "ft_us_survey"]).stdout;
    assert!(
        text.lines()
            .any(|l| l.trim_end() == "  status        legacy")
    );
    // the list has a status column, and every row has a status
    let list = dimvexa(&["units"]).stdout;
    assert!(list.contains("exactness, status, prefixes"));
    let json = json::parse(&dimvexa(&["units", "--json"]).stdout).unwrap();
    let legacy = json
        .get("units")
        .unwrap()
        .as_array()
        .iter()
        .filter(|u| u.get("status").unwrap().as_str() == "legacy")
        .count();
    assert!(legacy >= 12, "{legacy}");
}

/// ADR-026: a config unit has a status too; it defaults to current and shows in `configs`.
#[test]
fn config_units_show_their_status() {
    let cfg = config_file(
        "status.toml",
        "[[unit]]\nid = \"oldchain\"\nbase = \"m\"\nfactor = \"20\"\nexactness = \"defined\"\nstatus = \"legacy\"\nsource = \"s\"\nnote = \"legacy: kept for old plans\"\n\n[[unit]]\nid = \"newchain\"\nbase = \"m\"\nfactor = \"21\"\nexactness = \"defined\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&["configs", &cfg, "--json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let v = json::parse(&r.stdout).unwrap();
    let units = v.get("config").unwrap().get("units").unwrap().as_array();
    let status = |i: usize| units[i].get("status").unwrap().as_str().to_string();
    assert_eq!(
        (status(0).as_str(), status(1).as_str()),
        ("legacy", "current")
    );
    let text = dimvexa(&["configs", &cfg]).stdout;
    assert!(text.contains("exactness, status, source"));
    let r = dimvexa(&["units", "oldchain", "--config", &cfg]);
    assert!(
        r.stdout
            .lines()
            .any(|l| l.trim_end() == "  status        legacy")
    );
    // a legacy unit still converts
    assert_eq!(
        dimvexa(&["convert", "1", "oldchain", "m", "--config", &cfg]).stdout,
        "20 m\n"
    );
    // without a reason it is refused
    let bad = config_file(
        "status_bad.toml",
        "[[unit]]\nid = \"x\"\nbase = \"m\"\nfactor = \"2\"\nexactness = \"defined\"\nstatus = \"legacy\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&["convert", "1", "x", "m", "--config", &bad]);
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("must say why"), "{}", r.stderr);
}

/// KL-17: a user unit named like a group is listed by `units GROUP`, not looked up.
#[test]
fn known_limitation_kl_17_a_unit_named_like_a_group_is_shadowed_by_the_group() {
    let cfg = config_file(
        "kl17.toml",
        "[[unit]]\nid = \"volume\"\nbase = \"L\"\nfactor = \"2\"\nexactness = \"defined\"\nsource = \"s\"\n",
    );
    let r = dimvexa(&["units", "volume", "--config", &cfg]);
    assert_eq!(r.code, 0);
    assert!(
        r.stdout.contains("## volume") && !r.stdout.starts_with("volume\n"),
        "KL-17 fixed? then the unit's details are shown"
    );
    assert_eq!(
        dimvexa(&["convert", "1", "volume", "L", "--config", &cfg]).stdout,
        "2 L\n"
    );
}

#[test]
fn units_json_marks_the_ambiguous_names_a_config_resolves() {
    let cfg = config_file("resolved.toml", TRADE);
    let v = json::parse(&dimvexa(&["units", "--json", "--config", &cfg]).stdout).unwrap();
    json::check_units_schema(&v);
    let amb = v.get("ambiguous").unwrap().as_array();
    let by = |sym: &str| {
        amb.iter()
            .find(|a| a.get("symbol").unwrap().as_str() == sym)
            .unwrap()
    };
    assert_eq!(
        by("mt")
            .get("resolved_by")
            .unwrap()
            .get("unit")
            .unwrap()
            .as_str(),
        "tonne"
    );
    assert!(matches!(
        by("gal").get("resolved_by").unwrap(),
        json::V::Null
    ));
    let text = dimvexa(&["units", "mass", "--config", &cfg]).stdout;
    assert!(text.contains("refused unless your config resolves them"));
}

#[test]
fn units_lists_the_names_and_densities_of_a_shipped_config() {
    let r = dimvexa(&["units", "--config", "us-customary", "--config", "water"]);
    assert_eq!(r.code, 0);
    assert!(r.stdout.contains("## config mappings"));
    assert!(
        r.stdout.contains("\nton\tton_short\tbundled:us-customary:"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("## config densities"));
    assert!(r.stdout.contains("water_25C\tdensity\t"));
}

/// A single prefixed unit is named from its prefix and its table unit (ADR-017); a compound is not.
#[test]
fn units_names_a_prefixed_unit_from_its_two_parts() {
    let get = |q: &str| {
        let v = json::parse(&dimvexa(&["units", q, "--json"]).stdout).unwrap();
        json::check_unit_detail_schema(&v);
        v.get("unit").unwrap().clone()
    };
    let km = get("km");
    assert_eq!(km.get("name").unwrap().as_str(), "Kilometre");
    assert_eq!(km.get("symbol").unwrap().as_str(), "km");
    let prefix = km.get("prefix").unwrap();
    assert_eq!(prefix.get("name").unwrap().as_str(), "kilo");
    assert_eq!(prefix.get("exp").unwrap().as_f64(), 3.0);
    assert_eq!(prefix.get("family").unwrap().as_str(), "si");
    assert_eq!(km.get("base").unwrap().get("id").unwrap().as_str(), "m");
    assert_eq!(
        km.get("base").unwrap().get("name").unwrap().as_str(),
        "Metre"
    );
    // Every input form of micro prints as the micro sign.
    let upa = get("uPa");
    assert_eq!(upa.get("symbol").unwrap().as_str(), "\u{b5}Pa");
    assert_eq!(upa.get("name").unwrap().as_str(), "Micropascal");
    // A compound and a plain table unit have no prefix or base.
    for q in ["km/h", "psi"] {
        let u = get(q);
        assert!(u.get("prefix").unwrap().is_null(), "{q}");
        assert!(u.get("base").unwrap().is_null(), "{q}");
    }
    assert!(get("km/h").get("name").unwrap().is_null());
}

// ---- ADR-018 step 2: the constants table
