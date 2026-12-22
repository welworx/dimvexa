// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tests of the registry.

use super::*;
use crate::dim::Dim;
use crate::kind::Kind;
use crate::prefix::PrefixMode;
use crate::ratio::Ratio;

fn reg() -> Registry {
    let mut r = Registry::new();
    let si = PrefixMode::Si;
    let add = |r: &mut Registry, u: Unit| r.register(u).unwrap();
    add(
        &mut r,
        Unit::linear("m", Dim::M, Ratio::ONE)
            .unwrap()
            .with_prefixes(si),
    );
    add(
        &mut r,
        Unit::linear("s", Dim::S, Ratio::ONE)
            .unwrap()
            .with_prefixes(si),
    );
    add(
        &mut r,
        Unit::linear("g", Dim::KG, Ratio::new(1, 1000).unwrap())
            .unwrap()
            .with_prefixes(si),
    );
    add(
        &mut r,
        Unit::linear("h", Dim::S, Ratio::from_int(3600)).unwrap(),
    );
    add(
        &mut r,
        Unit::linear("min", Dim::S, Ratio::from_int(60)).unwrap(),
    );
    add(
        &mut r,
        Unit::linear("mi", Dim::M, Ratio::new(1_609_344, 1000).unwrap()).unwrap(),
    );
    add(
        &mut r,
        Unit::linear("t", Dim::KG, Ratio::from_int(1000))
            .unwrap()
            .with_prefixes(si),
    );
    add(
        &mut r,
        Unit::linear("ft", Dim::M, Ratio::new(381, 1250).unwrap()).unwrap(),
    );
    add(
        &mut r,
        Unit::linear(
            "cal_th",
            Dim::new([1, 2, -2, 0, 0, 0, 0]),
            Ratio::new(523, 125).unwrap(),
        )
        .unwrap()
        .with_prefixes(si),
    );
    add(
        &mut r,
        Unit::linear("byte", Dim::NONE, Ratio::from_int(8))
            .unwrap()
            .with_prefixes(PrefixMode::SiAndBinary),
    );
    add(
        &mut r,
        Unit::new(
            "K",
            Dim::K,
            Kind::AbsoluteTemperature,
            Ratio::ONE,
            Ratio::ZERO,
        )
        .unwrap()
        .with_prefixes(si),
    );
    add(
        &mut r,
        Unit::new(
            "degC",
            Dim::K,
            Kind::AbsoluteTemperature,
            Ratio::ONE,
            Ratio::new(5463, 20).unwrap(),
        )
        .unwrap(),
    );
    r.declare_ambiguous(&AmbiguousDef {
        symbol: "cal",
        candidates: &["cal_th", "cal_IT"],
        planned: &[],
        note: "",
    })
    .unwrap();
    r.declare_ambiguous(&AmbiguousDef {
        symbol: "pt",
        candidates: &["pt_us"],
        planned: &["pt_imp"],
        note: "",
    })
    .unwrap();
    r
}

#[test]
fn exact_symbols_beat_prefix_splits() {
    let r = reg();
    // "min" is minute, not milli-inch; "mi" is mile; "ft" is foot, not femto-tonne.
    assert_eq!(r.parse("min").unwrap().factor(), Ratio::from_int(60));
    assert_eq!(r.parse("mi").unwrap().dim(), Dim::M);
    assert_eq!(
        r.parse("ft").unwrap().factor(),
        Ratio::new(381, 1250).unwrap()
    );
    assert_eq!(r.parse("kg").unwrap().factor(), Ratio::ONE);
    assert_eq!(
        r.parse("mg").unwrap().factor(),
        Ratio::new(1, 1_000_000).unwrap()
    );
}

#[test]
fn all_si_prefixes_resolve_on_metre() {
    let r = reg();
    for p in crate::prefix::SI_PREFIXES {
        let e = r.parse(&format!("{}m", p.symbol)).unwrap();
        assert_eq!(e.factor(), p.factor().unwrap(), "{}", p.name);
    }
    assert_eq!(
        r.parse("Qm").unwrap().factor(),
        Ratio::from_int(10_i128.pow(30))
    );
    assert_eq!(
        r.parse("qm").unwrap().factor(),
        Ratio::new(1, 10_i128.pow(30)).unwrap()
    );
    assert_eq!(
        r.parse("um").unwrap().factor(),
        r.parse("\u{b5}m").unwrap().factor()
    );
}

#[test]
fn binary_prefixes() {
    let r = reg();
    assert!(r.parse("KiB").is_err()); // the unit symbol is "byte" here
    assert_eq!(
        r.parse("Kibyte").unwrap().factor(),
        Ratio::from_int(8 * 1024)
    );
    assert_eq!(r.parse("kbyte").unwrap().factor(), Ratio::from_int(8000));
    assert!(
        r.parse("Kim").is_err(),
        "metre does not accept binary prefixes"
    );
}

#[test]
fn ambiguous_bare_symbols_are_rejected_with_candidates() {
    let r = reg();
    match r.parse("cal") {
        Err(Error::AmbiguousSymbol { symbol, candidates }) => {
            assert_eq!(symbol, "cal");
            assert_eq!(candidates, ["cal_th", "cal_IT"]);
        }
        other => panic!("{other:?}"),
    }
    match r.parse("kcal") {
        Err(Error::AmbiguousSymbol { candidates, .. }) => {
            assert_eq!(candidates, ["kcal_th", "kcal_IT"]);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        r.parse("kcal_th").unwrap().factor(),
        Ratio::new(523, 125)
            .unwrap()
            .checked_mul(Ratio::from_int(1000))
            .unwrap()
    );
    let e = r.parse("pt").unwrap_err();
    assert_eq!(e.candidates(), ["pt_us", "pt_imp (planned)"]);
    assert_eq!(e.code(), "ambiguous_symbol");
    assert!(r.parse("m/cal").is_err());
}

#[test]
fn unknown_units_suggest_case_fixes() {
    let r = reg();
    assert_eq!(r.parse("KG").unwrap_err().code(), "unknown_unit");
    match r.parse("H") {
        Err(Error::UnknownUnit {
            symbol,
            suggestions,
        }) => {
            assert_eq!(symbol, "H");
            assert_eq!(suggestions, ["h"]);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(r.parse("zork").unwrap_err().code(), "unknown_unit");
    // Case sensitivity: Mm is megametre, mM is not a unit here.
    assert_eq!(r.parse("Mm").unwrap().factor(), Ratio::from_int(1_000_000));
}

#[test]
fn compound_units_compose_once() {
    let r = reg();
    let c = r.conversion("km/h", "m/s").unwrap();
    assert_eq!(c.factor(), Ratio::new(5, 18).unwrap());
    let c = r.conversion("m/s", "km/h").unwrap();
    assert_eq!(c.factor(), Ratio::new(18, 5).unwrap());
    assert_eq!(c.apply(10.0), 36.0);
    assert_eq!(
        r.parse("m2").unwrap().dim(),
        Dim::new([0, 2, 0, 0, 0, 0, 0])
    );
    assert_eq!(
        r.conversion("km2", "m^2").unwrap().factor(),
        Ratio::from_int(1_000_000)
    );
    assert_eq!(
        r.conversion("1/min", "s-1").unwrap().factor(),
        Ratio::new(1, 60).unwrap()
    );
    assert_eq!(
        r.conversion("g/(m.s)", "kg/(m.s)").unwrap().factor(),
        Ratio::new(1, 1000).unwrap()
    );
}

#[test]
fn dimension_and_kind_mismatch() {
    let r = reg();
    assert_eq!(
        r.conversion("m", "s").unwrap_err().code(),
        "dimension_mismatch"
    );
    assert_eq!(
        r.conversion("K", "m").unwrap_err().code(),
        "dimension_mismatch"
    );
}

#[test]
fn affine_units_cannot_join_compounds() {
    let r = reg();
    assert_eq!(r.parse("degC/s").unwrap_err().code(), "refused");
    assert_eq!(r.parse("degC2").unwrap_err().code(), "refused");
    assert!(r.parse("degC").is_ok());
    assert!(r.parse("degC^1").is_ok());
    assert!(r.parse("1.degC").is_ok());
}

#[test]
fn temperature_conversion_is_affine_and_exact() {
    let r = reg();
    let c = r.conversion("degC", "K").unwrap();
    assert_eq!(
        c.apply_exact(Ratio::ZERO).unwrap(),
        Ratio::new(5463, 20).unwrap()
    );
    let back = r.conversion("K", "degC").unwrap();
    assert_eq!(
        back.apply_exact(Ratio::new(5463, 20).unwrap()).unwrap(),
        Ratio::ZERO
    );
    assert_eq!(
        c.then(&back)
            .unwrap()
            .apply_exact(Ratio::from_int(37))
            .unwrap(),
        Ratio::from_int(37)
    );
}

#[test]
fn register_rejects_duplicates_and_ambiguous_names() {
    let mut r = reg();
    assert_eq!(
        r.register(Unit::linear("m", Dim::M, Ratio::ONE).unwrap())
            .unwrap_err()
            .code(),
        "duplicate_symbol"
    );
    assert_eq!(
        r.register(Unit::linear("cal", Dim::M, Ratio::ONE).unwrap())
            .unwrap_err()
            .code(),
        "invalid_definition"
    );
    let u = Unit::linear("zz", Dim::M, Ratio::ONE)
        .unwrap()
        .with_aliases(&["zz"])
        .unwrap();
    assert_eq!(r.register(u).unwrap_err().code(), "duplicate_symbol");
    let before = r.len();
    let u = Unit::linear("yy", Dim::M, Ratio::ONE)
        .unwrap()
        .with_aliases(&["ft"])
        .unwrap();
    assert!(r.register(u).is_err());
    assert_eq!(
        r.len(),
        before,
        "failed registration must not leave partial state"
    );
    assert!(r.get("yy").is_none());
}

#[test]
fn quantities_parse() {
    let r = reg();
    let q = r.quantity(" 1.1 km ").unwrap();
    assert_eq!(q.value(), Ratio::new(11, 10).unwrap());
    assert!(r.quantity("5").unwrap().unit().is_unity());
    assert!(r.quantity("km").is_err());
}

#[test]
fn overflow_in_compound_units_is_an_error_not_a_wrap() {
    let r = reg();
    // (10^30 m)^2 = 10^60 does not fit an i128 fraction, but a power of ten is kept in the
    // exponent now (ADR-028), so it is exact. A dimension exponent that does not fit is still the overflow.
    assert!(r.parse("Qm2").is_ok());
    assert!(r.parse("Qm").is_ok());
    assert_eq!(r.parse("m^200").unwrap_err().code(), "overflow");
}
