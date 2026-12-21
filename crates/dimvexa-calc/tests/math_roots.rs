// SPDX-License-Identifier: MIT OR Apache-2.0
//! `dimvexa-calc` mathematics (ADR-029): roots and powers.
#![allow(clippy::unwrap_used, clippy::float_cmp)]

mod support;

use dimvexa_calc::{Math, Number};
use support::{close, code, n, reg};

// ----- square roots ---------------------------------------------------------------------------

#[test]
fn a_perfect_square_has_an_exact_root_in_si_base_units() {
    let reg = reg();
    let m = Math::new(&reg);
    assert_eq!(m.sqrt(&n(&reg, "9 m^2")).unwrap().to_string(), "3 m");
    // the unit is converted to SI first: 16 km^2 is 16 000 000 m^2
    assert_eq!(m.sqrt(&n(&reg, "16 km^2")).unwrap().to_string(), "4000 m");
    assert_eq!(m.sqrt(&n(&reg, "2.25")).unwrap().to_string(), "1.5 1");
    assert_eq!(m.sqrt(&n(&reg, "0.0001")).unwrap().to_string(), "0.01 1");
    // m^2/s^2 -> m/s
    let v = m.sqrt(&n(&reg, "100 m^2/s^2")).unwrap();
    assert_eq!(v.to_string(), "10 m*s^-1");
    assert!(v.is_exact());
}

#[test]
fn a_root_that_is_not_a_perfect_square_is_approximate_and_labelled() {
    let reg = reg();
    let m = Math::new(&reg);
    let r = m.sqrt(&n(&reg, "2 m^2")).unwrap();
    assert!(!r.is_exact());
    assert_eq!(r.to_string(), "≈ 1.4142135623730951 m");
    assert_eq!(m.to_f64_in(&r, "m").unwrap(), 2.0_f64.sqrt());
    close(m.to_f64_in(&r, "mm").unwrap(), 1_414.213_562_373_095, 1e-15);
}

#[test]
fn a_power_of_ten_in_the_exponent_takes_part_in_an_exact_root() {
    // ADR-028: 1e-100 is kept as 1 * 10^-100, so its square root is exactly 1e-50
    let reg = reg();
    let m = Math::new(&reg);
    let r = m.sqrt(&n(&reg, "1e-100 m^2")).unwrap();
    assert!(r.is_exact(), "{r}");
    assert_eq!(m.to_f64_in(&r, "m").unwrap(), 1e-50);
    // an odd power of ten has no rational root
    assert!(!m.sqrt(&n(&reg, "1e-99 m^2")).unwrap().is_exact());
}

#[test]
fn the_dimension_must_stay_an_integer_power() {
    let reg = reg();
    let m = Math::new(&reg);
    let err = m.sqrt(&n(&reg, "4 m")).unwrap_err();
    assert_eq!(err.code(), "refused");
    assert!(err.to_string().contains("KL-32"), "{err}");
    // a dimensionless ratio has no such limit: (R / 1 m)^(2/3) of Manning's equation
    let ratio = m.div(&n(&reg, "4 m"), &n(&reg, "1 m")).unwrap();
    let r = m.root(&ratio, 2, 3).unwrap();
    close(
        m.to_f64_in(&r, "1").unwrap(),
        4.0_f64.powf(2.0 / 3.0),
        1e-15,
    );
}

#[test]
fn only_plain_values_have_a_root() {
    let reg = reg();
    let m = Math::new(&reg);
    assert_eq!(code(m.sqrt(&n(&reg, "4 degC"))), "refused");
    assert_eq!(code(m.sqrt(&n(&reg, "4 rad"))), "refused");
    // a bare temperature would be a state or a difference: not guessed
    assert_eq!(code(m.sqrt(&n(&reg, "4 K^2"))), "refused");
    assert_eq!(code(m.sqrt(&n(&reg, "-4 m^2"))), "refused");
}

// ----- fractional powers -----------------------------------------------------------------------

#[test]
fn fractional_powers_are_exact_when_the_root_is_rational() {
    let reg = reg();
    let m = Math::new(&reg);
    let one = |s: &str, p, q| m.root(&n(&reg, s), p, q).unwrap().to_string();
    assert_eq!(one("8", 1, 3), "2 1");
    assert_eq!(one("8", 2, 3), "4 1");
    assert_eq!(one("0.125", 1, 3), "0.5 1");
    assert_eq!(one("8", -1, 3), "0.5 1");
    assert_eq!(one("-8", 1, 3), "-2 1"); // an odd root of a negative value
    assert_eq!(one("-8", 2, 3), "4 1");
    assert_eq!(one("16", 3, 4), "8 1");
    // the exponent is reduced: 2/6 is 1/3
    assert_eq!(one("8", 2, 6), "2 1");
    assert_eq!(m.root(&n(&reg, "27 m^3"), 1, 3).unwrap().to_string(), "3 m");
}

#[test]
fn fractional_powers_that_are_irrational_are_approximate() {
    let reg = reg();
    let m = Math::new(&reg);
    let r = m.root(&n(&reg, "2"), 1, 3).unwrap();
    assert!(!r.is_exact());
    close(m.to_f64_in(&r, "1").unwrap(), 2.0_f64.cbrt(), 1e-15);
    let r = m.root(&n(&reg, "10"), 1, 5).unwrap();
    close(m.to_f64_in(&r, "1").unwrap(), 10.0_f64.powf(0.2), 1e-15);
    let r = m.root(&n(&reg, "0.25"), 2, 3).unwrap();
    close(
        m.to_f64_in(&r, "1").unwrap(),
        0.25_f64.powf(2.0 / 3.0),
        1e-15,
    );
    // an odd root of a negative value keeps its sign
    let r = m.root(&n(&reg, "-2"), 1, 3).unwrap();
    close(m.to_f64_in(&r, "1").unwrap(), -(2.0_f64.cbrt()), 1e-15);
}

#[test]
fn the_edges_of_a_power_are_errors_not_numbers() {
    let reg = reg();
    let m = Math::new(&reg);
    assert_eq!(code(m.root(&n(&reg, "-4"), 1, 2)), "refused");
    assert_eq!(code(m.root(&n(&reg, "4"), 1, 0)), "refused");
    assert_eq!(code(m.root(&n(&reg, "4"), 1, -2)), "refused");
    assert_eq!(code(m.root(&n(&reg, "0"), -1, 2)), "division_by_zero");
    assert_eq!(m.root(&n(&reg, "0"), 1, 2).unwrap().to_string(), "0 1");
    // the power zero is 1 and carries no unit
    assert_eq!(m.root(&n(&reg, "0"), 0, 2).unwrap().to_string(), "1 1");
    assert_eq!(m.root(&n(&reg, "5 m"), 0, 3).unwrap().to_string(), "1 1");
    assert_eq!(m.root(&n(&reg, "5"), 0, 2).unwrap().to_string(), "1 1");
}

// ----- hostile arguments -----------------------------------------------------------------------

#[test]
fn a_perfect_square_hidden_in_the_stored_power_of_ten_is_still_exact() {
    // 1000 * 1e-101 is stored as 1000 * 10^-101 (an odd power of ten), but it is 10^-98
    let reg = reg();
    let m = Math::new(&reg);
    let hidden = m.mul(&n(&reg, "1000 m^2"), &n(&reg, "1e-101")).unwrap();
    let r = m.sqrt(&hidden).unwrap();
    assert!(r.is_exact(), "{r}");
    assert_eq!(m.to_f64_in(&r, "m").unwrap(), 1e-49);
    // (2/5) * 10 is 4: the 2 and the 5 sit on different sides of the fraction
    let four = dimvexa::Quantity::new(
        dimvexa::Ratio::new(2, 5).unwrap().with_exponents(1, 0),
        dimvexa::UnitExpr::unity(),
    );
    let r = m.sqrt(&Number::from(four)).unwrap();
    assert!(r.is_exact(), "{r}");
    assert_eq!(m.to_f64_in(&r, "1").unwrap(), 2.0);
}

/// Completeness of the exact roots: the square or cube of a random fraction with a random power
/// of ten (stored however the arithmetic left it) has an exact root, and it is the base.
#[test]
fn the_root_of_a_perfect_power_is_always_exact() {
    use dimvexa::{Quantity, Ratio, UnitExpr};
    let reg = reg();
    let m = Math::new(&reg);
    let mut x: u64 = 0x2028_0a11_cafe_f00d;
    let mut next = move |bound: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x % bound
    };
    let mut checked = 0_u32;
    for _ in 0..20_000 {
        let top = i128::from(next(2_000_000) + 1);
        let bottom = i128::from(next(2_000_000) + 1);
        let ten = i32::try_from(next(81)).unwrap() - 40;
        let index = if next(2) == 0 { 2 } else { 3 };
        let sign = if index == 3 && next(2) == 0 { -1 } else { 1 };
        let base = Ratio::new(sign * top, bottom)
            .unwrap()
            .with_exponents(ten, 0);
        let Ok(power) = base.checked_pow(index) else {
            continue;
        };
        let value = Number::from(Quantity::new(power, UnitExpr::unity()));
        let root = m.root(&value, 1, index).unwrap();
        let exact = root
            .exact()
            .unwrap_or_else(|| panic!("{base:?}^{index} -> {root}"));
        assert!(
            exact.value().checked_eq(base).unwrap(),
            "{base:?}^{index} -> {root}"
        );
        checked += 1;
    }
    assert!(checked > 15_000, "{checked}");
}

// ----- cbrt, abs, hypot ------------------------------------------------------------------------

#[test]
fn the_cube_root_is_exact_for_a_perfect_cube() {
    let reg = reg();
    let m = Math::new(&reg);
    assert_eq!(m.cbrt(&n(&reg, "27 m^3")).unwrap().to_string(), "3 m");
    // 27 litres are 0.027 m^3
    assert_eq!(m.cbrt(&n(&reg, "27 L")).unwrap().to_string(), "0.3 m");
    assert_eq!(m.cbrt(&n(&reg, "-8")).unwrap().to_string(), "-2 1");
    let r = m.cbrt(&n(&reg, "2 m^3")).unwrap();
    assert!(!r.is_exact());
    assert_eq!(m.to_f64_in(&r, "m").unwrap(), 2.0_f64.cbrt());
    assert_eq!(code(m.cbrt(&n(&reg, "2 m^2"))), "refused");
}

#[test]
fn the_resultant_of_two_perpendicular_quantities() {
    let reg = reg();
    let m = Math::new(&reg);
    // 3-4-5, across units: exact
    let r = m.hypot(&n(&reg, "30 kN"), &n(&reg, "40000 N")).unwrap();
    assert!(r.is_exact(), "{r}");
    assert_eq!(m.to_f64_in(&r, "kN").unwrap(), 50.0);
    // 1 m and 1 km: 1 000 001 m^2, not a perfect square
    let r = m.hypot(&n(&reg, "1 m"), &n(&reg, "1 km")).unwrap();
    assert!(!r.is_exact());
    close(m.to_f64_in(&r, "m").unwrap(), 1_000_001.0_f64.sqrt(), 1e-15);
    assert_eq!(
        code(m.hypot(&n(&reg, "1 m"), &n(&reg, "1 s"))),
        "dimension_mismatch"
    );
}

// ----- review fixes: huge angles, the power zero -------------------------------------------------

/// Review F6: the power zero is 1 for every plain value (also zero), and the argument must still
/// be plain, as for every other power.
#[test]
fn the_power_zero_of_a_root_checks_the_argument() {
    let reg = reg();
    let m = Math::new(&reg);
    assert_eq!(code(m.root(&n(&reg, "20 degC"), 0, 3)), "refused");
    assert_eq!(code(m.root(&n(&reg, "30 deg"), 0, 3)), "refused");
    assert_eq!(m.root(&n(&reg, "0"), 0, 2).unwrap().to_string(), "1 1");
    assert_eq!(m.root(&n(&reg, "5 m"), 0, 3).unwrap().to_string(), "1 1");
}
