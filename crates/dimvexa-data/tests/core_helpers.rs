// SPDX-License-Identifier: MIT OR Apache-2.0
//! The core helpers `UnitExpr::to_si`, `Registry::units_of` and `Registry::parse_as` against the
//! real unit table (the core's own tests use a tiny registry).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[test]
fn units_of_a_dimension_lists_prefixed_spellings_and_to_si_inverts() {
    use dimvexa_core::{Dim, Kind};
    let reg = dimvexa_data::registry().unwrap();
    let power = Dim::new([1, 2, -3, 0, 0, 0, 0]);
    let names: Vec<String> = reg
        .units_of(power, Kind::Plain)
        .map(|s| s.spelling)
        .collect();
    for want in ["W", "kW", "MW", "hp_mech"] {
        assert!(names.iter().any(|n| n == want), "{want} missing");
    }
    // `hp_mech` takes no prefix: its spelling is never offered with one.
    assert!(!names.iter().any(|n| n == "khp_mech"));
    // Every offered spelling reads back as a unit of that dimension.
    for n in &names {
        assert_eq!(reg.parse(n).unwrap().dim(), power, "{n}");
    }
    let kw = reg.parse("kW").unwrap().to_si().unwrap();
    assert_eq!(kw.apply(2.0), 2000.0);
    assert_eq!(kw.inverse().unwrap().apply(2000.0), 2.0);
}

#[test]
fn parse_as_accepts_the_dimension_and_names_units_that_fit() {
    use dimvexa_core::{Dim, Kind};
    let reg = dimvexa_data::registry().unwrap();
    let power = Dim::new([1, 2, -3, 0, 0, 0, 0]);
    for ok in ["W", "kW", "GJ/h", "kg*m^2/s^3"] {
        assert!(reg.parse_as(ok, power, Kind::Plain).is_ok(), "{ok}");
    }
    let e = reg.parse_as("kg", power, Kind::Plain).unwrap_err();
    assert_eq!(e.code(), "unexpected_dimension");
    assert_eq!(
        e.to_string().split(" (").next().unwrap(),
        "expected a unit of dimension [kg m^2 s^-3], got 'kg' of dimension [kg]"
    );
    assert!(e.suggestions().iter().any(|s| s == "W"), "{e}");
    assert!(
        e.suggestions().iter().any(|s| s == "ton_refrigeration"),
        "{e}"
    );
    assert!(e.suggestions().len() <= 8);
    // right dimension, wrong kind: an interval where a point is required, and the reverse
    let point = Kind::AbsoluteTemperature;
    assert!(reg.parse_as("degC", Dim::K, point).is_ok());
    let e = reg.parse_as("delta_degC", Dim::K, point).unwrap_err();
    assert_eq!(e.code(), "kind_mismatch");
    let e = reg
        .parse_as("K", Dim::K, Kind::TemperatureDifference)
        .unwrap_err();
    assert_eq!(e.code(), "kind_mismatch");
    assert_eq!(e.suggestions(), ["delta_K"]);
    // a point is not a plain unit either, and no `delta_` hint is given for it
    let e = reg.parse_as("degC", Dim::K, Kind::Plain).unwrap_err();
    assert_eq!((e.code(), e.suggestions().len()), ("kind_mismatch", 0));
    // an angle or cycle unit fits a plain place, but an angle is not a cycle (ADR-020)
    let per_s = Dim::new([0, 0, -1, 0, 0, 0, 0]);
    for ok in ["Hz", "rad/s", "1/s"] {
        assert!(reg.parse_as(ok, per_s, Kind::Plain).is_ok(), "{ok}");
    }
    assert!(reg.parse_as("deg", Dim::NONE, Kind::Plain).is_ok());
    assert!(reg.parse_as("1/s", per_s, Kind::Cycle).is_ok());
    assert_eq!(
        reg.parse_as("rad/s", per_s, Kind::Cycle)
            .unwrap_err()
            .code(),
        "kind_mismatch"
    );
    // suggestions are current units only
    let e = reg.parse_as("kg", Dim::M, Kind::Plain).unwrap_err();
    assert!(e.suggestions().iter().any(|s| s == "m"), "{e}");
    // a wrong dimension for a temperature suggests temperature units, not every unit
    let e = reg.parse_as("m", Dim::K, point).unwrap_err();
    assert!(e.suggestions().iter().any(|s| s == "degC"), "{e}");
    // an unknown unit stays an unknown unit
    assert_eq!(
        reg.parse_as("zork", power, Kind::Plain).unwrap_err().code(),
        "unknown_unit"
    );
}
