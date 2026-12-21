# ADR-036: An interval kind for scales of your own, and a `difference` link from a unit with an offset

Status: Accepted (asked for by the owner in conversation, 2026-12-21: "add delta_bar"; confirmed by the
owner, 2026-12-22)

Relates to [ADR-022](022-config-unit-offset.md) (a config unit may have an offset),
[ADR-023](023-drop-gauge-pressure.md) and [ADR-027](027-calc-crate.md) (temperature points and
differences in `dimvexa-calc`).

## Context

A scale with an offset has points and steps: `20 degC` is a state, `20 delta_degC` is an amount.
Temperature has the two kinds `AbsoluteTemperature` and `TemperatureDifference`, so the library
knows `30 degC - 20 degC` is `10 delta_degC` and refuses `20 degC - 5 K` (a step or a state?).

A scale of your own (ADR-022), such as a gauge pressure `barg_site`, had no such step unit. A
step between two readings had to be written in `bar`, which is also an absolute pressure, so the
library could not tell `2 barg_site - 1 bar` (lower the reading by a step) from "2 bar above
ambient minus an absolute 1 bar". Version 0.13.0 also computed `2 barg_site - 2 barg_site` as
`1.01325 bar` (fixed in 0.13.1 by treating the unit with an offset as a point and `bar` as the
step).

## Decision

1. A new `Kind::Interval`: an interval between two points of an offset scale that is not a
   temperature. It converts to another interval and to nothing else (`delta_bar` to `bar` is
   `kind_mismatch`), the same rule as `delta_K` to `K`. A product with a plain number stays an
   interval (`50 % * 2 delta_bar`); a reciprocal does not.
2. Two new keys of a config `[[unit]]`:
   * `kind = "interval"` makes the unit an interval unit. It needs a plain base and no offset.
   * `difference = "<id>"` on a unit with an offset names its interval unit. The interval unit
     must be defined earlier, be of kind `interval`, and have the same dimension and factor.
3. In `dimvexa-calc`, for a point with a declared interval unit (`barg_site`):
   point - point is an interval in that unit; point +- interval is a point; point + plain unit
   (`bar`) is a point, as `20 degC + 5 K` is; point - plain unit is `refused` with the interval
   unit as suggestion, as `20 degC - 5 K` is; interval - point, point + point and interval +
   plain are refused. Without a declared interval unit there is no way to write a step, so a plain
   unit stays the step and the 0.13.1 behaviour is unchanged.
4. Nothing is added to the shipped unit table: `delta_bar` is defined in
   `examples/configs/ambient.toml` next to `barg_site`, because a gauge unit needs an ambient
   pressure that only the caller knows (ADR-023).

## Consequences

* A scale of your own gets the safety temperatures have, and the caller gets a clear message:
  a step is written `delta_bar`.
* `Kind` gains a variant (it is `non_exhaustive`); `ConfigUnit` gains the public fields `kind`
  and `difference`; `Unit` gains `with_difference_unit` and `difference_unit`. The JSON
  `quantity_kind` can now be `interval`. A config without the keys behaves as before.
* A step in another unit (`kPa`, `psi`) needs its own interval unit (`delta_kpa`), as every
  temperature scale has its own `delta_*`. Open (not decided here): a prefix on an interval unit
  (`kdelta_bar`) is not given a meaning; the example uses `prefixes = "none"`.
* Interval units are not implemented for the shipped table; a shipped one needs a source and a
  golden vector like any other unit (`add-unit` skill).
