// SPDX-License-Identifier: MIT OR Apache-2.0
//! The keys `kind = "interval"` and `difference = "<id>"` of a `[[unit]]` (ADR-036): an interval
//! unit such as `delta_bar`, and the link from a unit with an offset (`barg_site`) to it.

// Private module: `pub` here is crate-visible, and the two visibility lints disagree about it.
#![allow(unreachable_pub)]

use dimvexa_core::{Dim, Kind, PrefixMode, Ratio, Registry, UnitExpr};

use crate::{ConfigUnit, Pending};

/// The kind a `[[unit]]` asks for: ordinary (no key) or `interval`.
pub fn kind_of(p: &Pending) -> core::result::Result<Kind, String> {
    match p.get("kind").filter(|v| !v.is_empty()) {
        None => Ok(Kind::Plain),
        Some("interval") => Ok(Kind::Interval),
        Some(other) => Err(format!(
            "kind '{other}' must be 'interval' (leave `kind` out for an ordinary unit)"
        )),
    }
}

/// The two keys only make sense on their own kind of unit.
pub fn check_keys(
    kind: Kind,
    offset: &Ratio,
    difference: &str,
) -> core::result::Result<(), String> {
    if kind == Kind::Interval && !offset.is_zero() {
        return Err("an interval unit has no offset: it is the size of a step, not a point".into());
    }
    if kind == Kind::Interval && !difference.is_empty() {
        return Err("`difference` belongs on the unit with an offset, not on the interval".into());
    }
    if !difference.is_empty() && offset.is_zero() {
        return Err("`difference` needs an offset: only a point on an offset scale has one".into());
    }
    Ok(())
}

/// The declared interval unit must exist already, be of kind `interval` and be the same size
/// and dimension as the unit that names it, so `a point - a point` can be written in it.
pub fn check_difference(
    reg: &Registry,
    u: &ConfigUnit,
    dim: Dim,
    factor: Ratio,
) -> core::result::Result<(), String> {
    if u.difference.is_empty() {
        return Ok(());
    }
    let Some(d) = reg.get(&u.difference) else {
        return Err(format!(
            "difference '{}' is not a unit: define it with `kind = \"interval\"` before '{}'",
            u.difference, u.id
        ));
    };
    if d.kind() != Kind::Interval || d.dim() != dim {
        return Err(format!(
            "difference '{}' must be a unit of kind interval and of the same dimension",
            u.difference
        ));
    }
    if d.factor().checked_eq(factor) != Ok(true) {
        return Err(format!(
            "difference '{}' must be the same size as '{}' (same factor), or a point and a difference could not be added",
            u.difference, u.id
        ));
    }
    Ok(())
}

/// The rules for a unit with an offset: a plain base, no prefixes, a plain fraction or decimal.
pub fn check_offset(u: &ConfigUnit, base: &UnitExpr) -> core::result::Result<(), String> {
    if u.offset.is_zero() {
        return Ok(());
    }
    if base.kind() != Kind::Plain {
        return Err(format!(
            "base '{}' is of kind {}; only a plain unit can take an offset (an angle, cycle or \
             temperature-difference unit cannot be shifted: use the plain unit it is measured in)",
            u.base,
            base.kind()
        ));
    }
    if u.prefixes != PrefixMode::None {
        return Err("a unit with an offset cannot take prefixes; use prefixes = \"none\"".into());
    }
    if u.offset.has_exponents() {
        return Err("an offset must be a plain fraction or decimal (no power of ten or pi)".into());
    }
    Ok(())
}

/// The kind of the new unit: an interval unit needs a plain base, any other keeps its base's kind.
pub fn kind_for(u: &ConfigUnit, base: &UnitExpr) -> core::result::Result<Kind, String> {
    if u.kind != Kind::Interval {
        return Ok(base.kind());
    }
    if base.kind() != Kind::Plain {
        return Err(format!(
            "base '{}' is of kind {}; an interval unit needs a plain base",
            u.base,
            base.kind()
        ));
    }
    Ok(Kind::Interval)
}
