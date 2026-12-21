// SPDX-License-Identifier: MIT OR Apache-2.0
//! Helpers shared by the `math_*` test files.
// A test file that uses only some of them must not fail on the others. `unreachable_pub` and
// `clippy::redundant_pub_crate` contradict each other for a helper module, so the first is off.
#![allow(dead_code, unreachable_pub, clippy::unwrap_used)]

use dimvexa::{Error, Registry, registry};
use dimvexa_calc::Number;

pub fn reg() -> Registry {
    registry().unwrap()
}

pub fn n(reg: &Registry, s: &str) -> Number {
    Number::from(reg.quantity(s).unwrap())
}

pub fn code<T: core::fmt::Debug>(r: Result<T, Error>) -> &'static str {
    r.unwrap_err().code()
}

pub fn close(got: f64, want: f64, rel: f64) {
    assert!(
        ((got - want) / want).abs() <= rel,
        "got {got:e}, want {want:e}"
    );
}

pub fn num(reg: &dimvexa::Registry, text: &str) -> Number {
    Number::from(reg.quantity(text).unwrap())
}
