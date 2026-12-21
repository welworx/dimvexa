// SPDX-License-Identifier: MIT OR Apache-2.0
//! `dimvexa-calc` mathematics (ADR-029): arithmetic on exact and approximate values, temperatures and hostile arguments.
#![allow(clippy::unwrap_used, clippy::float_cmp)]

mod support;

use dimvexa::registry;
use dimvexa_calc::Math;
use support::{close, code, n, num, reg};

// ----- the approximate tier spreads, the exact tier never turns into it ------------------------

#[test]
fn an_approximate_value_spreads_through_arithmetic() {
    let reg = reg();
    let m = Math::new(&reg);
    let root = m.sqrt(&n(&reg, "2 m^2")).unwrap();
    let sum = m.add(&root, &n(&reg, "1 km")).unwrap();
    assert!(!sum.is_exact());
    close(
        m.to_f64_in(&sum, "km").unwrap(),
        1.001_414_213_562_373_1,
        1e-15,
    );
    let twice = m.mul(&n(&reg, "2"), &root).unwrap();
    assert!(!twice.is_exact());
    assert_eq!(m.to_f64_in(&twice, "m").unwrap(), 2.0 * 2.0_f64.sqrt());
    // squaring it again gives 2 within a rounding error, and is still labelled approximate
    let squared = m.pow(&root, 2).unwrap();
    assert!(!squared.is_exact());
    close(m.to_f64_in(&squared, "m^2").unwrap(), 2.0, 1e-15);
    // exact with exact stays exact
    let exact = m.add(&n(&reg, "1 km"), &n(&reg, "250 m")).unwrap();
    assert!(exact.is_exact());
    assert_eq!(exact.to_string(), "1.25 km");
}

#[test]
fn the_units_of_approximate_values_are_checked() {
    let reg = reg();
    let m = Math::new(&reg);
    let root = m.sqrt(&n(&reg, "2 m^2")).unwrap();
    assert_eq!(code(m.add(&root, &n(&reg, "1 s"))), "dimension_mismatch");
    // a temperature point is exact-tier only
    let t = m
        .mul(&n(&reg, "2"), &m.sqrt(&n(&reg, "2")).unwrap())
        .unwrap();
    assert_eq!(code(m.add(&t, &n(&reg, "20 degC"))), "refused");
    // dividing by an approximate zero
    let zero = m.mul(&root, &n(&reg, "0 m")).unwrap();
    assert_eq!(code(m.div(&n(&reg, "1 m"), &zero)), "division_by_zero");
    let v = m
        .div(&m.mul(&root, &n(&reg, "3 kg")).unwrap(), &n(&reg, "2 s"))
        .unwrap();
    close(
        m.to_f64_in(&v, "g.m/s").unwrap(),
        1500.0 * 2.0_f64.sqrt(),
        1e-15,
    );
}

#[test]
fn an_exact_failure_is_never_answered_with_an_approximate_number() {
    // `ly^3` overflows the exact tier (KL-31). The functions must not hide that in an f64.
    let reg = reg();
    let m = Math::new(&reg);
    assert_eq!(code(m.pow(&n(&reg, "1 ly"), 3)), "overflow");
    assert_eq!(
        code(m.mul(&n(&reg, "1 ly^2"), &n(&reg, "1 ly"))),
        "overflow"
    );
}

#[test]
fn an_orifice_flow_end_to_end() {
    // Q = Cd A sqrt(2 dp / rho), Cd 0.61, A 10 cm2, dp 50 kPa, rho 998 kg/m3
    let reg = reg();
    let m = Math::new(&reg);
    let head = m
        .div(
            &m.mul(&n(&reg, "2"), &n(&reg, "50 kPa")).unwrap(),
            &n(&reg, "998 kg/m^3"),
        )
        .unwrap();
    let q = m
        .mul(
            &m.mul(&n(&reg, "0.61"), &n(&reg, "10 cm^2")).unwrap(),
            &m.sqrt(&head).unwrap(),
        )
        .unwrap();
    close(
        m.to_f64_in(&q, "L/s").unwrap(),
        0.61 * 1e-3 * (2.0 * 50e3 / 998.0_f64).sqrt() * 1000.0,
        1e-14,
    );
}

// ----- hostile arguments -----------------------------------------------------------------------

#[test]
fn hostile_exponents_and_values_are_errors_or_numbers_never_panics() {
    let reg = reg();
    let m = Math::new(&reg);
    let values = [
        "0",
        "1",
        "-1",
        "2",
        "-8",
        "1e-100",
        "1e100",
        "1e-9999",
        "1e9999",
        "170141183460469231731687303715884105727",
        "4 m^2",
        "1 ly",
        "1 psi",
        "3 deg",
        "-3 deg",
    ];
    let exps = [
        i32::MIN,
        i32::MIN + 1,
        -1_000_000,
        -3,
        -1,
        0,
        1,
        2,
        3,
        1_000_000,
        i32::MAX - 1,
        i32::MAX,
    ];
    for v in values {
        let x = n(&reg, v);
        for p in exps {
            for q in exps {
                let _ = m.root(&x, p, q);
            }
            let _ = m.pow(&x, p);
        }
        let _ = m.sqrt(&x);
        let _ = m.ln(&x);
        let _ = m.exp(&x);
        let _ = m.sin(&x);
        let _ = m.cos(&x);
        let _ = m.neg(&x);
    }
}

// ----- cbrt, abs, hypot ------------------------------------------------------------------------

#[test]
fn the_absolute_value_keeps_the_unit_and_the_exactness() {
    let reg = reg();
    let m = Math::new(&reg);
    assert_eq!(m.abs(&n(&reg, "-3 m")).unwrap().to_string(), "3 m");
    assert_eq!(
        m.abs(&n(&reg, "-0.5 km/h")).unwrap().to_string(),
        "0.5 km/h"
    );
    let root = m.neg(&m.sqrt(&n(&reg, "2 m^2")).unwrap()).unwrap();
    let r = m.abs(&root).unwrap();
    assert!(!r.is_exact());
    assert_eq!(m.to_f64_in(&r, "m").unwrap(), 2.0_f64.sqrt());
    // a temperature point keeps its scale: the number changes, as in `-40 degC`
    assert_eq!(m.abs(&n(&reg, "-5 degC")).unwrap().to_string(), "5 degC");
    assert_eq!(m.neg(&n(&reg, "40 degC")).unwrap().to_string(), "-40 degC");
    assert_eq!(
        m.abs(&n(&reg, "-5 delta_K")).unwrap().to_string(),
        "5 delta_K"
    );
}

// ----- logarithms of other bases ---------------------------------------------------------------

#[test]
fn hostile_arguments_to_the_new_functions_never_panic() {
    let reg = reg();
    let m = Math::new(&reg);
    let values = [
        "0",
        "1",
        "-1",
        "2",
        "0.5",
        "1e-100",
        "1e100",
        "1e-9999",
        "1e9999",
        "170141183460469231731687303715884105727",
        "4 m^2",
        "1 ly",
        "3 deg",
        "20 degC",
        "5 delta_K",
    ];
    for a in values {
        let x = n(&reg, a);
        let _ = (m.cbrt(&x), m.abs(&x), m.sinh(&x), m.cosh(&x), m.tanh(&x));
        let _ = (
            m.asinh(&x),
            m.acosh(&x),
            m.atanh(&x),
            m.log10(&x),
            m.log2(&x),
        );
        for b in values {
            let y = n(&reg, b);
            let _ = (m.hypot(&x, &y), m.min(&x, &y), m.max(&x, &y), m.log(&x, &y));
        }
    }
}

// ----- review fixes: huge angles, the power zero -------------------------------------------------

/// Review F4: sums and orderings of far exponents work whenever the aligned digits fit.
#[test]
fn sums_and_comparisons_of_numbers_with_different_stored_exponents() {
    let reg = reg();
    let m = Math::new(&reg);
    let sum = m
        .add(&n(&reg, "6.62607015e-34 m"), &n(&reg, "1e-34 m"))
        .unwrap();
    assert!(sum.is_exact());
    assert_eq!(m.to_f64_in(&sum, "m").unwrap(), 7.626_070_15e-34);
    let diff = m
        .sub(&n(&reg, "1e-34 m"), &n(&reg, "6.62607015e-34 m"))
        .unwrap();
    assert_eq!(m.to_f64_in(&diff, "m").unwrap(), -5.626_070_15e-34);
    // the same value written two ways is one number
    assert_eq!(
        m.add(&n(&reg, "1.0e-38 m"), &n(&reg, "1e-38 m"))
            .unwrap()
            .to_string(),
        m.add(&n(&reg, "1e-38 m"), &n(&reg, "1e-38 m"))
            .unwrap()
            .to_string()
    );
    // min and max compare them
    let (big, small) = (n(&reg, "6.62607015e-34 m"), n(&reg, "1e-34 m"));
    let low = m.min(&big, &small).unwrap();
    assert!(low.is_exact());
    assert_eq!(m.to_f64_in(&low, "m").unwrap(), 1e-34);
    let high = m.max(&small, &big).unwrap();
    assert!(high.is_exact());
    assert_eq!(m.to_f64_in(&high, "m").unwrap(), 6.626_070_15e-34);
}

// ----- autoprefix, whole numbers, kelvin scaling, approximate paths ---------------------------

#[test]
fn a_kelvin_value_scales_and_one_over_kelvin_works() {
    let reg = registry().unwrap();
    let math = Math::new(&reg);
    let k = num(&reg, "300 K");
    let two = num(&reg, "2");
    assert_eq!(math.mul(&two, &k).unwrap().to_string(), "600 K");
    assert_eq!(math.mul(&k, &two).unwrap().to_string(), "600 K");
    assert_eq!(math.div(&k, &two).unwrap().to_string(), "150 K");
    assert!(math.div(&two, &k).unwrap().to_string().ends_with("1/K"));
    assert_eq!(
        math.div(&two, &num(&reg, "0 K")).unwrap_err().code(),
        "division_by_zero"
    );
    assert_eq!(
        math.div(&k, &num(&reg, "0")).unwrap_err().code(),
        "division_by_zero"
    );
    // a Celsius point does not scale
    assert_eq!(
        math.mul(&two, &num(&reg, "20 degC")).unwrap_err().code(),
        "refused"
    );
    // approximate kelvin values scale too, and stay approximate
    let root_two = math.sqrt(&num(&reg, "2 1")).unwrap();
    let hot = math.mul(&root_two, &k).unwrap();
    assert!(!hot.is_exact() && hot.to_string().ends_with(" K"), "{hot}");
    close(
        math.to_f64_in(&hot, "K").unwrap(),
        300.0 * 2.0_f64.sqrt(),
        1e-14,
    );
    let half = math.div(&hot, &two).unwrap();
    close(
        math.to_f64_in(&half, "K").unwrap(),
        150.0 * 2.0_f64.sqrt(),
        1e-14,
    );
    let per_kelvin = math.div(&two, &hot).unwrap();
    assert!(!per_kelvin.is_exact());
    close(
        math.to_f64_in(&per_kelvin, "1/K").unwrap(),
        2.0 / (300.0 * 2.0_f64.sqrt()),
        1e-14,
    );
}

#[test]
fn an_approximate_temperature_converts_and_is_never_scaled_as_a_point() {
    let reg = registry().unwrap();
    let math = Math::new(&reg);
    let root_two = math.sqrt(&num(&reg, "2 1")).unwrap();
    // a Celsius point is not scaled by an approximate number either (as with an exact one)
    for (a, b) in [
        (&root_two, &num(&reg, "20 degC")),
        (&num(&reg, "20 degC"), &root_two),
    ] {
        assert_eq!(math.mul(a, b).unwrap_err().code(), "refused");
    }
    assert_eq!(
        math.div(&num(&reg, "20 degC"), &root_two)
            .unwrap_err()
            .code(),
        "refused"
    );
    // a conversion of an approximate kelvin value is fine, to K, mK and degC
    let hot = math.mul(&root_two, &num(&reg, "300 K")).unwrap();
    close(
        math.to_f64_in(&hot, "mK").unwrap(),
        300_000.0 * 2.0_f64.sqrt(),
        1e-14,
    );
    close(
        math.to_f64_in(&hot, "degC").unwrap(),
        300.0_f64.mul_add(2.0_f64.sqrt(), -273.15),
        1e-13,
    );
}

#[test]
fn a_point_over_a_non_number_is_an_interval_rate_and_otherwise_ambiguous() {
    let reg = registry().unwrap();
    let math = Math::new(&reg);
    let rate = math.div(&num(&reg, "20 degC"), &num(&reg, "2 s")).unwrap();
    assert_eq!(rate.to_string(), "10 delta_degC/s");
    close(math.to_f64_in(&rate, "K/s").unwrap(), 10.0, 1e-15);
    for (a, b, divide) in [
        ("27 degC", "8.314 J/(mol*K)", false),
        ("8.314 J/(mol*K)", "27 degC", false),
        ("1 J", "20 degC", true),
    ] {
        let (a, b) = (num(&reg, a), num(&reg, b));
        let r = if divide {
            math.div(&a, &b)
        } else {
            math.mul(&a, &b)
        };
        let err = r.unwrap_err();
        assert_eq!(err.code(), "refused");
        assert!(err.to_string().contains("ambiguous"), "{err}");
    }
}

#[test]
fn approximate_results_that_underflow_are_overflow_errors() {
    let reg = registry().unwrap();
    let math = Math::new(&reg);
    let root_two = math.sqrt(&num(&reg, "2 1")).unwrap();
    let tiny = num(&reg, "1e-200");
    let once = math.mul(&root_two, &tiny).unwrap();
    assert_eq!(math.mul(&once, &tiny).unwrap_err().code(), "overflow");
    assert_eq!(math.exp(&num(&reg, "-746")).unwrap_err().code(), "overflow");
    assert_eq!(math.exp(&num(&reg, "710")).unwrap_err().code(), "overflow");
    // a difference that is exactly zero is fine (the mathematics is zero too)
    let zero = math.sub(&root_two, &root_two).unwrap();
    assert!(!zero.is_exact());
    assert_eq!(math.to_f64_in(&zero, "1").unwrap(), 0.0);
}
