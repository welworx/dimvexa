// SPDX-License-Identifier: MIT OR Apache-2.0
//! `dimvexa-calc` mathematics (ADR-029): trigonometry.
#![allow(clippy::unwrap_used, clippy::float_cmp)]

mod support;

use dimvexa::registry;
use dimvexa_calc::Math;
use support::{close, code, n, num, reg};

// ----- sine and cosine -------------------------------------------------------------------------

#[test]
fn sine_and_cosine_are_exact_where_the_value_is_zero_half_or_one() {
    let reg = reg();
    let m = Math::new(&reg);
    let sin = |s: &str| m.sin(&n(&reg, s)).unwrap().to_string();
    let cos = |s: &str| m.cos(&n(&reg, s)).unwrap().to_string();
    assert_eq!(sin("0 deg"), "0 1");
    assert_eq!(sin("30 deg"), "0.5 1");
    assert_eq!(sin("90 deg"), "1 1");
    assert_eq!(sin("150 deg"), "0.5 1");
    assert_eq!(sin("180 deg"), "0 1");
    assert_eq!(sin("210 deg"), "-0.5 1");
    assert_eq!(sin("270 deg"), "-1 1");
    assert_eq!(sin("330 deg"), "-0.5 1");
    assert_eq!(sin("390 deg"), "0.5 1"); // a full turn more
    assert_eq!(sin("-30 deg"), "-0.5 1");
    assert_eq!(cos("0 deg"), "1 1");
    assert_eq!(cos("60 deg"), "0.5 1");
    assert_eq!(cos("90 deg"), "0 1");
    assert_eq!(cos("120 deg"), "-0.5 1");
    assert_eq!(cos("180 deg"), "-1 1");
    assert_eq!(cos("300 deg"), "0.5 1");
    // 200 grad is 180 degrees: the unit does not matter
    assert_eq!(cos("200 grad"), "-1 1");
}

#[test]
fn the_other_angles_are_approximate_and_labelled() {
    let reg = reg();
    let m = Math::new(&reg);
    let s45 = m.sin(&n(&reg, "45 deg")).unwrap();
    assert!(!s45.is_exact());
    close(
        m.to_f64_in(&s45, "1").unwrap(),
        core::f64::consts::FRAC_1_SQRT_2,
        1e-15,
    );
    let s1 = m.sin(&n(&reg, "1 rad")).unwrap();
    close(m.to_f64_in(&s1, "1").unwrap(), 1.0_f64.sin(), 1e-15);
    let c1 = m.cos(&n(&reg, "1 rad")).unwrap();
    close(m.to_f64_in(&c1, "1").unwrap(), 1.0_f64.cos(), 1e-15);
    // 60 degrees: the sine is sqrt(3)/2, not a fraction
    let s60 = m.sin(&n(&reg, "60 deg")).unwrap();
    close(m.to_f64_in(&s60, "1").unwrap(), 3.0_f64.sqrt() / 2.0, 1e-15);
    // an arc minute is an exact fraction of pi too, but not one of the special angles
    assert!(!m.sin(&n(&reg, "1 arcmin")).unwrap().is_exact());
}

#[test]
fn an_angle_needs_its_unit() {
    let reg = reg();
    let m = Math::new(&reg);
    assert_eq!(code(m.sin(&n(&reg, "0.5"))), "refused");
    assert_eq!(code(m.sin(&n(&reg, "1 m"))), "refused");
    assert_eq!(code(m.cos(&n(&reg, "1 Hz"))), "refused");
}

// ----- review fixes: huge angles, the power zero -------------------------------------------------

/// Review F3: the exact tier never falls through to an `f64` when the exact test cannot be made
/// by folding. `1.8e38 deg` is 10^36 half turns: the sine is exactly 0.
#[test]
fn the_sine_of_a_huge_angle_in_degrees_is_decided_exactly() {
    let reg = reg();
    let m = Math::new(&reg);
    let sin = |s: &str| m.sin(&n(&reg, s)).unwrap();
    let cos = |s: &str| m.cos(&n(&reg, s)).unwrap();
    assert_eq!(sin("1.8e38 deg").to_string(), "0 1");
    assert_eq!(sin("1.8e40 deg").to_string(), "0 1");
    assert_eq!(sin("1.8e400 deg").to_string(), "0 1");
    assert_eq!(cos("1.8e38 deg").to_string(), "1 1");
    assert_eq!(cos("-1.8e400 deg").to_string(), "1 1");
    // 10^38 degrees is 280 degrees after whole turns (10^38 mod 360): not a special angle, and
    // the approximate value has the right phase
    let r = sin("1e38 deg");
    assert!(!r.is_exact());
    close(
        m.to_f64_in(&r, "1").unwrap(),
        -0.984_807_753_012_208_1,
        1e-12,
    );
    let r = cos("1e38 deg");
    close(
        m.to_f64_in(&r, "1").unwrap(),
        0.173_648_177_666_926_92,
        1e-12,
    );
    // a step count that is not a whole number is not decided by the exponent either
    assert!(!sin("1e30 deg").is_exact());
    close(
        m.to_f64_in(&sin("1e30 deg"), "1").unwrap(),
        -0.984_807_753_012_208_1,
        1e-12,
    );
}

/// Review F3: exactness on both sides of the exponent, with fractions of a degree.
#[test]
fn the_steps_of_thirty_degrees_work_for_every_sign_of_the_exponent() {
    let reg = reg();
    let m = Math::new(&reg);
    let sin = |s: &str| m.sin(&n(&reg, s)).unwrap();
    // 1800 arcmin and 108000 arcsec are 30 degrees
    assert_eq!(sin("1800 arcmin").to_string(), "0.5 1");
    assert_eq!(sin("108000 arcsec").to_string(), "0.5 1");
    assert_eq!(sin("3e1 deg").to_string(), "0.5 1");
    assert_eq!(sin("0.3e2 deg").to_string(), "0.5 1");
    assert_eq!(sin("300e-1 deg").to_string(), "0.5 1");
    // 50 degrees is not a multiple of 30
    let r = sin("0.5e2 deg");
    assert!(!r.is_exact());
    close(
        m.to_f64_in(&r, "1").unwrap(),
        50.0_f64.to_radians().sin(),
        1e-15,
    );
    // a tiny angle is approximate and right
    let r = sin("1e-30 deg");
    assert!(!r.is_exact());
    close(m.to_f64_in(&r, "1").unwrap(), 1e-30_f64.to_radians(), 1e-12);
}

/// An approximate sine of a huge angle in radians is refused: the `f64` of the angle no longer
/// decides the phase. An angle in degrees is reduced exactly first and is fine.
#[test]
fn a_huge_angle_in_radians_is_refused_for_the_approximate_sine() {
    let reg = reg();
    let m = Math::new(&reg);
    assert_eq!(code(m.sin(&n(&reg, "1e30 rad"))), "refused");
    assert_eq!(code(m.cos(&n(&reg, "-1e30 rad"))), "refused");
    let r = m.sin(&n(&reg, "1e6 rad")).unwrap();
    close(m.to_f64_in(&r, "1").unwrap(), 1e6_f64.sin(), 1e-12);
    // an approximate angle beyond the limit is refused too
    let big = m
        .mul(&m.sqrt(&n(&reg, "2")).unwrap(), &n(&reg, "1e30 rad"))
        .unwrap();
    assert_eq!(code(m.sin(&big)), "refused");
}

// ----- tan, asin, acos, atan, atan2 ----------------------------------------------------------

#[test]
fn tan_is_exact_at_quarter_turns_where_it_exists() {
    let reg = registry().unwrap();
    let math = Math::new(&reg);
    for (angle, want) in [
        ("0 deg", "0 1"),
        ("45 deg", "1 1"),
        ("135 deg", "-1 1"),
        ("180 deg", "0 1"),
        ("225 deg", "1 1"),
        ("-45 deg", "-1 1"),
    ] {
        let r = math.tan(&num(&reg, angle)).unwrap();
        assert!(r.is_exact(), "{angle}");
        assert_eq!(r.to_string(), want, "{angle}");
    }
    for angle in ["90 deg", "270 deg", "-90 deg"] {
        assert_eq!(
            math.tan(&num(&reg, angle)).unwrap_err().code(),
            "refused",
            "{angle}"
        );
    }
    let t = math.tan(&num(&reg, "30 deg")).unwrap();
    assert!(!t.is_exact());
    close(
        math.to_f64_in(&t, "1").unwrap(),
        1.0 / 3.0_f64.sqrt(),
        1e-14,
    );
    close(
        math.to_f64_in(&math.tan(&num(&reg, "1 rad")).unwrap(), "1")
            .unwrap(),
        1.0_f64.tan(),
        1e-14,
    );
    // 1e30 quarter turns are exact; a bare number or a product of angles is refused
    assert!(math.tan(&num(&reg, "180e30 deg")).unwrap().is_exact());
    assert_eq!(math.tan(&num(&reg, "1")).unwrap_err().code(), "refused");
}

#[test]
fn inverse_trigonometric_functions_are_exact_at_the_special_values() {
    let reg = registry().unwrap();
    let math = Math::new(&reg);
    for (f, x, deg) in [
        ("asin", "0", 0.0),
        ("asin", "0.5", 30.0),
        ("asin", "-0.5", -30.0),
        ("asin", "1", 90.0),
        ("asin", "-1", -90.0),
        ("acos", "1", 0.0),
        ("acos", "0.5", 60.0),
        ("acos", "0", 90.0),
        ("acos", "-0.5", 120.0),
        ("acos", "-1", 180.0),
        ("atan", "0", 0.0),
        ("atan", "1", 45.0),
        ("atan", "-1", -45.0),
    ] {
        let n = num(&reg, x);
        let r = match f {
            "asin" => math.asin(&n),
            "acos" => math.acos(&n),
            _ => math.atan(&n),
        }
        .unwrap();
        assert!(r.is_exact(), "{f}({x})");
        assert_eq!(math.to_f64_in(&r, "deg").unwrap(), deg, "{f}({x})");
    }
    // otherwise approximate, in rad
    let r = math.asin(&num(&reg, "0.3")).unwrap();
    assert!(!r.is_exact());
    close(math.to_f64_in(&r, "rad").unwrap(), 0.3_f64.asin(), 1e-14);
    close(
        math.to_f64_in(&math.atan(&num(&reg, "2")).unwrap(), "rad")
            .unwrap(),
        2.0_f64.atan(),
        1e-14,
    );
    // a domain error and a dimension are refused, never NaN
    assert_eq!(
        math.asin(&num(&reg, "1.0001")).unwrap_err().code(),
        "refused"
    );
    assert_eq!(math.acos(&num(&reg, "-2")).unwrap_err().code(), "refused");
    assert_eq!(math.atan(&num(&reg, "1 m")).unwrap_err().code(), "refused");
}

#[test]
fn atan2_takes_two_values_of_one_dimension() {
    let reg = registry().unwrap();
    let math = Math::new(&reg);
    for (y, x, deg) in [
        ("0 m", "5 m", 0.0),
        ("0 m", "-5 m", 180.0),
        ("2 m", "0 m", 90.0),
        ("-2 m", "0 m", -90.0),
        ("1 m", "100 cm", 45.0),
        ("1 m", "-1000 mm", 135.0),
        ("-1 m", "1 m", -45.0),
        ("-3 N", "-3000 mN", -135.0),
    ] {
        let r = math.atan2(&num(&reg, y), &num(&reg, x)).unwrap();
        assert!(r.is_exact(), "{y} {x}");
        assert_eq!(math.to_f64_in(&r, "deg").unwrap(), deg, "{y} {x}");
    }
    let r = math.atan2(&num(&reg, "3 m"), &num(&reg, "4 m")).unwrap();
    assert!(!r.is_exact());
    close(
        math.to_f64_in(&r, "rad").unwrap(),
        3.0_f64.atan2(4.0),
        1e-14,
    );
    assert_eq!(
        math.atan2(&num(&reg, "1 m"), &num(&reg, "1 s"))
            .unwrap_err()
            .code(),
        "refused"
    );
    assert_eq!(
        math.atan2(&num(&reg, "0 m"), &num(&reg, "0 m"))
            .unwrap_err()
            .code(),
        "refused"
    );
}

// ----- autoprefix, whole numbers, kelvin scaling, approximate paths ---------------------------

#[test]
fn trigonometry_on_approximate_angles_and_odd_quarter_turns() {
    let reg = registry().unwrap();
    let math = Math::new(&reg);
    // an approximate angle (from sqrt) goes through the f64 path
    let angle = math
        .mul(&math.sqrt(&num(&reg, "2 1")).unwrap(), &num(&reg, "1 rad"))
        .unwrap();
    for f in [Math::sin, Math::cos, Math::tan] {
        let r = f(&math, &angle).unwrap();
        assert!(!r.is_exact());
    }
    close(
        math.to_f64_in(&math.sin(&angle).unwrap(), "1").unwrap(),
        2.0_f64.sqrt().sin(),
        1e-14,
    );
    // tan at odd multiples of a quarter turn is undefined, at even ones exact
    assert!(math.tan(&num(&reg, "270 deg")).is_err());
    assert_eq!(math.tan(&num(&reg, "360 deg")).unwrap().to_string(), "0 1");
    // inverse functions on an approximate argument
    let half = math
        .div(&math.sqrt(&num(&reg, "2 1")).unwrap(), &num(&reg, "4 1"))
        .unwrap();
    let a = math.asin(&half).unwrap();
    assert!(!a.is_exact());
    close(
        math.to_f64_in(&a, "rad").unwrap(),
        (2.0_f64.sqrt() / 4.0).asin(),
        1e-14,
    );
    assert_eq!(
        math.asin(&math.mul(&half, &num(&reg, "10")).unwrap())
            .unwrap_err()
            .code(),
        "refused"
    );
}
