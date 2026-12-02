// SPDX-License-Identifier: MIT OR Apache-2.0
//! ADR-032: the generated enums agree with the unit table, convert like the core and fail
//! loudly. Helpers outside `#[test]` functions use `unwrap`, as the tests do.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::fmt::Debug;
use std::str::FromStr;

use dimvexa_units::{
    EXCLUDED, Energy, Error, GROUPS, Length, Mass, Power, Prefixed, Ratio, Temperature,
    TemperatureDifference, UnitType, find_prefix,
};

/// Calls `$f::<T>()` for every unit enum of the crate. A new group in `build.rs` makes the
/// count test below fail until it is listed here.
macro_rules! for_every_group {
    ($f:ident) => {
        $f::<dimvexa_units::Length>();
        $f::<dimvexa_units::Mass>();
        $f::<dimvexa_units::Time>();
        $f::<dimvexa_units::ElectricCurrent>();
        $f::<dimvexa_units::Temperature>();
        $f::<dimvexa_units::TemperatureDifference>();
        $f::<dimvexa_units::AmountOfSubstance>();
        $f::<dimvexa_units::LuminousIntensity>();
        $f::<dimvexa_units::Dimensionless>();
        $f::<dimvexa_units::Illuminance>();
        $f::<dimvexa_units::CatalyticActivity>();
        $f::<dimvexa_units::AbsorbedDose>();
        $f::<dimvexa_units::Area>();
        $f::<dimvexa_units::Volume>();
        $f::<dimvexa_units::Speed>();
        $f::<dimvexa_units::Acceleration>();
        $f::<dimvexa_units::Frequency>();
        $f::<dimvexa_units::Force>();
        $f::<dimvexa_units::Pressure>();
        $f::<dimvexa_units::DynamicViscosity>();
        $f::<dimvexa_units::KinematicViscosity>();
        $f::<dimvexa_units::Energy>();
        $f::<dimvexa_units::Power>();
        $f::<dimvexa_units::ElectricCharge>();
        $f::<dimvexa_units::Voltage>();
        $f::<dimvexa_units::Resistance>();
        $f::<dimvexa_units::Capacitance>();
        $f::<dimvexa_units::Conductance>();
        $f::<dimvexa_units::MagneticFlux>();
        $f::<dimvexa_units::MagneticFluxDensity>();
        $f::<dimvexa_units::Inductance>();
    };
}

#[test]
fn every_table_unit_has_exactly_one_variant_or_is_excluded() {
    let mut seen = BTreeSet::new();
    for group in GROUPS {
        for id in group.ids {
            assert!(seen.insert(*id), "{id} is in two groups");
        }
    }
    for id in EXCLUDED {
        assert!(seen.insert(*id), "{id} is excluded and also a variant");
    }
    let table: BTreeSet<&str> = dimvexa_data::UNITS.iter().map(|u| u.id).collect();
    assert_eq!(
        seen, table,
        "the enums and the exclusion list must cover the table exactly"
    );
}

#[test]
fn every_table_unit_has_a_variant() {
    // A unit added to `EXCLUDED` in build.rs must be recorded in `docs/known-limitations.md`.
    assert_eq!(EXCLUDED, &[] as &[&str]);
}

thread_local! { static COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

fn counted<T: UnitType>() {
    assert!(!T::ALL.is_empty(), "{} has no unit", T::GROUP);
    COUNT.with(|c| c.set(c.get().saturating_add(1)));
}

#[test]
fn the_macro_lists_every_group() {
    COUNT.with(|c| c.set(0));
    for_every_group!(counted);
    assert_eq!(COUNT.with(std::cell::Cell::get), GROUPS.len());
}

fn agrees_with_the_table<T: UnitType + Debug + FromStr<Err = Error>>() {
    let reg = dimvexa_data::registry().unwrap();
    let info = GROUPS.iter().find(|g| g.group == T::GROUP).unwrap();
    let ids: Vec<&str> = T::ALL.iter().map(|u| u.id()).collect();
    assert_eq!(ids, info.ids, "{} ALL and GROUPS differ", T::GROUP);
    let first = reg.get(ids.first().unwrap()).unwrap();
    for unit in T::ALL {
        let table = reg.get(unit.id()).unwrap();
        assert_eq!(table.dim(), first.dim(), "{unit:?}: dimension");
        assert_eq!(
            table.kind().name() == "temperature_difference",
            first.kind().name() == "temperature_difference",
            "{unit:?}: temperature point or difference"
        );
        assert_eq!(table.prefixes(), unit.prefix_mode(), "{unit:?}: prefixes");
        assert_eq!(table.symbol(), unit.symbol(), "{unit:?}: symbol");
        assert_eq!(table.name(), unit.name(), "{unit:?}: name");
        assert_eq!(T::from_id(unit.id()), Some(*unit));
        let printed = format!("{}", Prefixed::from(*unit));
        assert_eq!(printed.parse::<T>().unwrap(), *unit, "{printed} reads back");
    }
}

#[test]
fn every_variant_agrees_with_its_table_entry() {
    for_every_group!(agrees_with_the_table);
}

fn converts_inside_the_group<T: UnitType + Debug>() {
    let first = *T::ALL.first().unwrap();
    for unit in T::ALL {
        let there = Prefixed::from(first).conversion(*unit).unwrap();
        let back = Prefixed::from(*unit).conversion(first).unwrap();
        let x = there.apply(1.0);
        assert!(x.is_finite(), "{first:?} to {unit:?}");
        let round = back.apply(x);
        assert!(
            (round - 1.0).abs() < 1e-9,
            "{first:?} to {unit:?} and back: {round}"
        );
    }
}

#[test]
fn every_unit_of_a_group_converts_to_every_other() {
    for_every_group!(converts_inside_the_group);
}

fn every_prefix_is_accepted_or_refused_loudly<T: UnitType + Debug>() {
    let first = Prefixed::from(*T::ALL.first().unwrap());
    for unit in T::ALL {
        for prefix in dimvexa_core::all_prefixes() {
            match Prefixed::new(*unit, prefix) {
                Ok(p) => {
                    assert!(unit.prefix_mode().accepts(prefix.family));
                    // Overflow is the one allowed failure of a conversion; anything else is a bug.
                    match p.conversion(first) {
                        Ok(_) | Err(Error::Overflow { .. } | Error::Unrepresentable { .. }) => {}
                        Err(e) => panic!("{p} to {first}: {e}"),
                    }
                }
                Err(Error::Refused { .. }) => {}
                Err(e) => panic!("{unit:?} with {}: {e}", prefix.symbol),
            }
        }
    }
}

#[test]
fn every_prefix_is_accepted_or_refused_with_the_refused_code() {
    for_every_group!(every_prefix_is_accepted_or_refused_loudly);
}

#[test]
fn a_prefix_on_a_unit_that_takes_none_is_refused() {
    let kilo = find_prefix("k").unwrap();
    let err = Power::HpMech.prefixed(kilo).unwrap_err();
    assert_eq!(err.code(), "refused");
    assert!(err.to_string().contains("hp_mech"), "{err}");
    // A binary prefix on a unit with SI prefixes only.
    let kibi = find_prefix("Ki").unwrap();
    assert_eq!(Power::W.prefixed(kibi).unwrap_err().code(), "refused");
}

#[test]
fn a_spelling_that_is_another_unit_is_refused() {
    // "min" is the minute, not milli-inch.
    let milli = find_prefix("m").unwrap();
    assert!(Length::In.prefixed(milli).is_err());
}

#[test]
fn energy_power_and_mass_convert_like_the_core() {
    let kilo = find_prefix("k").unwrap();
    let kwh = Energy::Wh.prefixed(kilo).unwrap();
    assert_eq!(kwh.convert(Energy::J, 1.0).unwrap(), 3_600_000.0);
    assert_eq!(kwh.to_string(), "kWh");
    let exact = kwh.convert_exact(Energy::J, Ratio::ONE).unwrap();
    assert_eq!(exact, Ratio::from_int(3_600_000));
    let kw = Power::W.prefixed(kilo).unwrap();
    assert_eq!(kw.convert(Power::W, 1.1).unwrap(), 1100.0);
    let kg = Mass::G.prefixed(kilo).unwrap();
    assert_eq!(kg.to_string(), "kg");
    let pounds = kg.convert(Mass::Lb, 1.0).unwrap();
    assert!((pounds - 2.204_622_621_848_776).abs() < 1e-12, "{pounds}");
}

#[test]
fn a_temperature_point_applies_the_offset_and_a_difference_does_not() {
    let k = Temperature::DegC.convert(Temperature::K, 25.0).unwrap();
    assert!((k - 298.15).abs() < 1e-9, "{k}");
    let f = Temperature::DegC.convert(Temperature::DegF, 100.0).unwrap();
    assert!((f - 212.0).abs() < 1e-9, "{f}");
    let rise = TemperatureDifference::DeltaDegC
        .convert(TemperatureDifference::DeltaK, 5.0)
        .unwrap();
    assert!((rise - 5.0).abs() < 1e-12, "{rise}");
    assert!(
        !Temperature::ALL
            .iter()
            .any(|t| t.id().starts_with("delta_"))
    );
    assert!(
        TemperatureDifference::ALL
            .iter()
            .all(|t| t.id().starts_with("delta_"))
    );
}

#[test]
fn parsing_follows_the_registry_and_fails_loudly() {
    let kilo = find_prefix("k").unwrap();
    assert_eq!("degC".parse::<Temperature>().unwrap(), Temperature::DegC);
    assert_eq!(
        "kW".parse::<Prefixed<Power>>().unwrap(),
        Power::W.prefixed(kilo).unwrap()
    );
    assert_eq!(
        "W".parse::<Prefixed<Power>>().unwrap(),
        Prefixed::from(Power::W)
    );
    assert_eq!(
        "kg".parse::<Prefixed<Mass>>().unwrap(),
        Mass::G.prefixed(kilo).unwrap()
    );
    // A bare "ton" is ambiguous in the core and stays so.
    assert_eq!(
        "ton".parse::<Mass>().unwrap_err().code(),
        "ambiguous_symbol"
    );
    assert_eq!("tonne".parse::<Mass>().unwrap(), Mass::Tonne);
    assert_eq!("nope".parse::<Mass>().unwrap_err().code(), "unknown_unit");
    // A unit of another group, and a prefixed name where a plain unit is wanted.
    assert_eq!("W".parse::<Energy>().unwrap_err().code(), "refused");
    assert_eq!("kW".parse::<Power>().unwrap_err().code(), "refused");
    assert_eq!(
        "kW".parse::<Prefixed<Energy>>().unwrap_err().code(),
        "refused"
    );
}

#[test]
fn ton_refrigeration_is_a_power_unit() {
    // 12 000 Btu(IT)/h = 3516.8528420667 W (NIST SP 1038), ADR-032 decision 6 (amended).
    let tr = "ton_refrigeration".parse::<Power>().unwrap();
    assert_eq!(tr, Power::TonRefrigeration);
    assert_eq!(tr.id(), "ton_refrigeration");
    assert!((tr.convert(Power::W, 1.0).unwrap() - 3_516.852_842_066_7).abs() < 1e-9);
    // it takes no prefix, like `hp_mech`
    assert!(tr.prefixed(find_prefix("k").unwrap()).is_err());
}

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
