// SPDX-License-Identifier: MIT OR Apache-2.0
//! Interval units for scales of your own (ADR-036): `delta_bar` next to `barg_site`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use dimvexa::{Kind, Registry, registry};
use dimvexa_calc::Calc;
use dimvexa_config::{Config, apply};

const GAUGE: &str = r#"
[[unit]]
id = "delta_bar"
base = "bar"
kind = "interval"
factor = "1"
exactness = "defined"
source = "test"

[[unit]]
id = "barg_site"
difference = "delta_bar"
base = "bar"
factor = "1"
offset = "1.01325"
exactness = "defined"
source = "test"
"#;

/// The same gauge unit without an interval unit: how it worked in 0.13.1.
const GAUGE_ONLY: &str = r#"
[[unit]]
id = "barg_site"
base = "bar"
factor = "1"
offset = "1.01325"
exactness = "defined"
source = "test"
"#;

fn with(text: &str) -> Registry {
    let mut reg = registry().unwrap();
    apply(&mut reg, &[Config::parse(text, "test.toml").unwrap()]).unwrap();
    reg
}

/// A config that is refused, at parse time or when applied; returns the error text.
fn refused(text: &str) -> String {
    let err = match Config::parse(text, "test.toml") {
        Err(e) => e,
        Ok(cfg) => apply(&mut registry().unwrap(), &[cfg]).unwrap_err(),
    };
    assert_eq!(err.code(), "invalid_definition", "{text}");
    err.to_string()
}

fn sum(reg: &Registry, op: &str, a: &str, b: &str) -> Result<String, String> {
    let calc = Calc::new(reg);
    let (a, b) = (reg.quantity(a).unwrap(), reg.quantity(b).unwrap());
    let r = match op {
        "+" => calc.add(&a, &b),
        _ => calc.sub(&a, &b),
    };
    r.map(|q| q.to_string()).map_err(|e| e.code().to_string())
}

#[test]
fn an_interval_unit_has_its_own_kind_and_converts_only_to_intervals() {
    let reg = with(&format!(
        "{GAUGE}\n[[unit]]\nid = \"delta_mbar\"\nbase = \"mbar\"\nkind = \"interval\"\nfactor = \"1\"\nexactness = \"defined\"\nsource = \"test\"\n"
    ));
    assert_eq!(reg.parse("delta_bar").unwrap().kind(), Kind::Interval);
    assert_eq!(reg.parse("barg_site").unwrap().kind(), Kind::Plain);
    // an interval converts to an interval of another size ...
    let c = reg.conversion("delta_bar", "delta_mbar").unwrap();
    assert_eq!(c.factor().to_string(), "1000");
    // ... and to nothing else, not even to the absolute bar it is the size of
    for to in ["bar", "kPa", "barg_site"] {
        let e = reg.conversion("delta_bar", to).unwrap_err();
        assert_eq!(e.code(), "kind_mismatch", "{to}");
    }
    assert_eq!(
        reg.conversion("bar", "delta_bar").unwrap_err().code(),
        "kind_mismatch"
    );
}

#[test]
fn points_and_intervals_follow_the_rules_of_temperatures() {
    let reg = with(GAUGE);
    let ok = |op, a, b| sum(&reg, op, a, b).unwrap();
    assert_eq!(ok("-", "2 barg_site", "2 barg_site"), "0 delta_bar");
    assert_eq!(ok("-", "3 barg_site", "1 barg_site"), "2 delta_bar");
    assert_eq!(ok("+", "2 barg_site", "1 delta_bar"), "3 barg_site");
    assert_eq!(ok("+", "1 delta_bar", "2 barg_site"), "3 barg_site");
    assert_eq!(ok("-", "2 barg_site", "1 delta_bar"), "1 barg_site");
    assert_eq!(ok("-", "2 delta_bar", "1 delta_bar"), "1 delta_bar");
    // a plain bar is a step in a sum, as `20 degC + 5 K` is
    assert_eq!(ok("+", "2 barg_site", "1 bar"), "3 barg_site");
    // ... and ambiguous in a difference, as `20 degC - 5 K` is
    assert_eq!(
        sum(&reg, "-", "2 barg_site", "1 bar").unwrap_err(),
        "refused"
    );
    // never: two points, a step minus a point, a step plus an absolute value
    assert_eq!(
        sum(&reg, "+", "2 barg_site", "2 barg_site").unwrap_err(),
        "refused"
    );
    assert_eq!(
        sum(&reg, "-", "1 delta_bar", "2 barg_site").unwrap_err(),
        "refused"
    );
    assert_eq!(
        sum(&reg, "+", "1 delta_bar", "1 bar").unwrap_err(),
        "kind_mismatch"
    );
}

#[test]
fn without_an_interval_unit_a_plain_bar_stays_a_step() {
    // the gauge unit of 0.13.1: no way to write the step, so `bar` is the step
    let reg = with(GAUGE_ONLY);
    assert_eq!(
        sum(&reg, "-", "3 barg_site", "1 barg_site").unwrap(),
        "2 bar"
    );
    assert_eq!(
        sum(&reg, "-", "2 barg_site", "1 bar").unwrap(),
        "1 barg_site"
    );
}

#[test]
fn an_interval_scaled_by_a_number_is_still_an_interval() {
    let reg = with(GAUGE);
    let e = Calc::new(&reg)
        .to_unit(&reg.quantity("2 delta_bar").unwrap(), "bar")
        .unwrap_err();
    assert_eq!(e.code(), "kind_mismatch");
    let scaled = reg.parse("%*delta_bar").unwrap();
    assert_eq!(scaled.kind(), Kind::Interval);
    assert_eq!(reg.parse("1/delta_bar").unwrap().kind(), Kind::Plain);
}

#[test]
fn the_keys_are_checked() {
    let unit = |extra: &str| {
        format!(
            "{GAUGE}\n[[unit]]\nid = \"x_site\"\nbase = \"bar\"\nfactor = \"1\"\nexactness = \"defined\"\nsource = \"test\"\n{extra}"
        )
    };
    assert!(refused(&unit("offset = \"1\"\ndifference = \"nope\"\n")).contains("not a unit"));
    assert!(refused(&unit("offset = \"1\"\ndifference = \"bar\"\n")).contains("kind interval"));
    assert!(refused(&unit("difference = \"delta_bar\"\n")).contains("needs an offset"));
    assert!(refused(&unit("kind = \"interval\"\noffset = \"1\"\n")).contains("no offset"));
    assert!(refused(
        "[[unit]]\nid = \"d\"\nbase = \"bar\"\nfactor = \"1\"\nkind = \"nope\"\nexactness = \"defined\"\nsource = \"t\"\n"
    )
    .contains("must be 'interval'"));
    // the interval must be the same size as the unit that names it
    let text = format!(
        "{}\n[[unit]]\nid = \"big\"\nbase = \"bar\"\nfactor = \"2\"\noffset = \"1\"\ndifference = \"delta_bar\"\nexactness = \"defined\"\nsource = \"test\"\n",
        GAUGE.split("[[unit]]\nid = \"barg_site\"").next().unwrap()
    );
    assert!(refused(&text).contains("same size"));
}
