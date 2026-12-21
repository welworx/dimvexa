// SPDX-License-Identifier: MIT OR Apache-2.0
//! `dimvexa-calc` mathematics (ADR-029): logarithms, exponential and hyperbolic functions.
#![allow(clippy::unwrap_used, clippy::float_cmp)]

mod support;

use dimvexa::Error;
use dimvexa_calc::{Math, Number};
use support::{close, code, n, reg};

// ----- ln and exp ------------------------------------------------------------------------------

#[test]
fn the_logarithm_of_one_is_exactly_zero_and_other_logarithms_are_approximate() {
    let reg = reg();
    let m = Math::new(&reg);
    assert_eq!(m.ln(&n(&reg, "1")).unwrap().to_string(), "0 1");
    // 1000 mm per m is exactly 1
    assert_eq!(m.ln(&n(&reg, "1000 mm/m")).unwrap().to_string(), "0 1");
    let r = m.ln(&n(&reg, "3")).unwrap();
    assert!(!r.is_exact());
    assert_eq!(r.to_string(), "≈ 1.0986122886681098 1");
    close(m.to_f64_in(&r, "1").unwrap(), 3.0_f64.ln(), 1e-15);
}

#[test]
fn the_logarithm_needs_a_positive_ratio() {
    let reg = reg();
    let m = Math::new(&reg);
    assert_eq!(code(m.ln(&n(&reg, "0"))), "refused");
    assert_eq!(code(m.ln(&n(&reg, "-1"))), "refused");
    assert_eq!(code(m.ln(&n(&reg, "2 m"))), "refused");
    assert_eq!(code(m.ln(&n(&reg, "30 deg"))), "refused");
}

#[test]
fn the_log_mean_temperature_difference() {
    let reg = reg();
    let m = Math::new(&reg);
    let (d1, d2) = (n(&reg, "60 delta_K"), n(&reg, "20 delta_K"));
    let ratio = m.div(&d1, &d2).unwrap();
    assert!(ratio.is_exact());
    let lmtd = m
        .div(&m.sub(&d1, &d2).unwrap(), &m.ln(&ratio).unwrap())
        .unwrap();
    assert!(!lmtd.is_exact());
    close(
        m.to_f64_in(&lmtd, "delta_K").unwrap(),
        40.0 / 3.0_f64.ln(),
        1e-15,
    );
}

#[test]
fn the_exponential() {
    let reg = reg();
    let m = Math::new(&reg);
    assert_eq!(m.exp(&n(&reg, "0")).unwrap().to_string(), "1 1");
    let r = m.exp(&n(&reg, "1")).unwrap();
    assert_eq!(m.to_f64_in(&r, "1").unwrap(), core::f64::consts::E);
    assert_eq!(code(m.exp(&n(&reg, "1000"))), "overflow");
    assert_eq!(code(m.exp(&n(&reg, "1 s"))), "refused");
}

// ----- hyperbolic functions --------------------------------------------------------------------

type Call<'a> = Box<dyn Fn(&Number) -> Result<Number, Error> + 'a>;

/// One hyperbolic function, its exact point and a point that is not exact.
struct Hyperbolic<'a> {
    name: &'static str,
    call: Call<'a>,
    exact_input: &'static str,
    exact_output: &'static str,
    other_input: f64,
    std: fn(f64) -> f64,
}

#[test]
fn hyperbolic_functions_are_exact_at_their_exact_points_and_approximate_elsewhere() {
    let reg = reg();
    let m = Math::new(&reg);
    let row = |name, call, exact_input, exact_output, other_input, std| Hyperbolic {
        name,
        call,
        exact_input,
        exact_output,
        other_input,
        std,
    };
    let table = [
        row(
            "sinh",
            Box::new(|x: &Number| m.sinh(x)) as _,
            "0",
            "0 1",
            1.0,
            f64::sinh as fn(f64) -> f64,
        ),
        row(
            "cosh",
            Box::new(|x: &Number| m.cosh(x)) as _,
            "0",
            "1 1",
            1.0,
            f64::cosh,
        ),
        row(
            "tanh",
            Box::new(|x: &Number| m.tanh(x)) as _,
            "0",
            "0 1",
            0.5,
            f64::tanh,
        ),
        row(
            "asinh",
            Box::new(|x: &Number| m.asinh(x)) as _,
            "0",
            "0 1",
            2.0,
            f64::asinh,
        ),
        row(
            "acosh",
            Box::new(|x: &Number| m.acosh(x)) as _,
            "1",
            "0 1",
            2.0,
            f64::acosh,
        ),
        row(
            "atanh",
            Box::new(|x: &Number| m.atanh(x)) as _,
            "0",
            "0 1",
            0.5,
            f64::atanh,
        ),
    ];
    for h in table {
        let exact = (h.call)(&n(&reg, h.exact_input)).unwrap();
        assert_eq!(exact.to_string(), h.exact_output, "{}", h.name);
        let approx = (h.call)(&n(&reg, &h.other_input.to_string())).unwrap();
        assert!(!approx.is_exact(), "{}", h.name);
        assert_eq!(
            m.to_f64_in(&approx, "1").unwrap(),
            (h.std)(h.other_input),
            "{}",
            h.name
        );
    }
}

#[test]
fn hyperbolic_functions_refuse_their_domain_edges_and_units() {
    let reg = reg();
    let m = Math::new(&reg);
    assert_eq!(code(m.acosh(&n(&reg, "0.5"))), "refused");
    assert_eq!(code(m.atanh(&n(&reg, "1"))), "refused");
    assert_eq!(code(m.atanh(&n(&reg, "-1"))), "refused");
    assert_eq!(code(m.atanh(&n(&reg, "2"))), "refused");
    assert_eq!(code(m.sinh(&n(&reg, "1 m"))), "refused");
    assert_eq!(code(m.cosh(&n(&reg, "1000"))), "overflow");
    // the same on an approximate argument
    let x = m.sqrt(&n(&reg, "0.5")).unwrap(); // 0.707
    assert_eq!(code(m.acosh(&x)), "refused");
    assert!(m.atanh(&x).is_ok());
}

// ----- logarithms of other bases ---------------------------------------------------------------

#[test]
fn the_logarithm_to_base_10_and_2_is_exact_for_powers_of_the_base() {
    let reg = reg();
    let m = Math::new(&reg);
    let l10 = |s: &str| m.log10(&n(&reg, s)).unwrap().to_string();
    let l2 = |s: &str| m.log2(&n(&reg, s)).unwrap().to_string();
    assert_eq!(l10("1000"), "3 1");
    assert_eq!(l10("0.001"), "-3 1");
    assert_eq!(l10("1"), "0 1");
    assert_eq!(l10("1e-100"), "-100 1"); // ADR-028: a stored power of ten
    assert_eq!(l10("1e100"), "100 1");
    assert_eq!(l2("8"), "3 1");
    assert_eq!(l2("0.25"), "-2 1");
    assert_eq!(l2("1"), "0 1");
    // 1000 mm per m is exactly 1000 / 1000 = 1
    assert_eq!(m.log10(&n(&reg, "1000 mm/m")).unwrap().to_string(), "0 1");
}

#[test]
fn the_other_logarithms_are_approximate() {
    let reg = reg();
    let m = Math::new(&reg);
    let r = m.log10(&n(&reg, "2")).unwrap();
    assert!(!r.is_exact());
    assert_eq!(m.to_f64_in(&r, "1").unwrap(), 2.0_f64.log10());
    let r = m.log2(&n(&reg, "3")).unwrap();
    assert_eq!(m.to_f64_in(&r, "1").unwrap(), 3.0_f64.log2());
    // 20 log10(2): the voltage gain of a factor of 2 is about 6.02 dB
    let gain = m
        .mul(&n(&reg, "20"), &m.log10(&n(&reg, "2")).unwrap())
        .unwrap();
    close(
        m.to_f64_in(&gain, "1").unwrap(),
        6.020_599_913_279_624,
        1e-15,
    );
}

#[test]
fn the_logarithm_to_any_base() {
    let reg = reg();
    let m = Math::new(&reg);
    let log = |x: &str, base: &str| m.log(&n(&reg, x), &n(&reg, base)).unwrap();
    assert_eq!(log("81", "3").to_string(), "4 1");
    assert_eq!(log("1", "7").to_string(), "0 1");
    assert_eq!(log("0.125", "2").to_string(), "-3 1");
    assert_eq!(log("0.01", "0.1").to_string(), "2 1"); // a base below 1
    // log_4(2) is 1/2 but only whole numbers are exact: approximate, and right
    let half = log("2", "4");
    assert!(!half.is_exact());
    assert_eq!(m.to_f64_in(&half, "1").unwrap(), 0.5);
    let r = log("10", "3");
    close(m.to_f64_in(&r, "1").unwrap(), 10.0_f64.log(3.0_f64), 1e-15);
}

#[test]
fn the_domain_of_a_logarithm() {
    let reg = reg();
    let m = Math::new(&reg);
    assert_eq!(code(m.log10(&n(&reg, "0"))), "refused");
    assert_eq!(code(m.log10(&n(&reg, "-1"))), "refused");
    assert_eq!(code(m.log2(&n(&reg, "2 m"))), "refused");
    assert_eq!(code(m.log(&n(&reg, "8"), &n(&reg, "1"))), "refused");
    assert_eq!(code(m.log(&n(&reg, "8"), &n(&reg, "0"))), "refused");
    assert_eq!(code(m.log(&n(&reg, "8"), &n(&reg, "-2"))), "refused");
    assert_eq!(code(m.log(&n(&reg, "8"), &n(&reg, "2 m"))), "refused");
}
