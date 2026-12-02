<p align="center"><img src="https://raw.githubusercontent.com/welworx/dimvexa/main/docs/brand/icon-256.png" alt="Dimvexa" width="96" height="96"></p>

# dimvexa-units

**Beta.** Typed unit enums for [dimvexa](../../README.md) (ADR-032): `Power`, `Energy`, `Mass`,
`Temperature` and one enum for every other unit group. This crate holds the *typed unit lists*;
the tables with the factors and their sources stay in `dimvexa-data`, which the enums are
generated from at build time.

`Power` is a **unit type**, not a quantity: `Power::W` is the watt, not an amount of watts.

```rust
use dimvexa_units::{Energy, Mass, Power, Prefixed, find_prefix};

let kilo = find_prefix("k").expect("a known prefix");

let kwh = Energy::Wh.prefixed(kilo)?;                  // a prefix is not a variant
assert_eq!(kwh.convert(Energy::J, 1.0)?, 3_600_000.0); // same type: the dimension cannot differ
assert_eq!(Mass::G.prefixed(kilo)?.to_string(), "kg"); // the table's mass unit is the gram

assert_eq!("kW".parse::<Prefixed<Power>>()?, Power::W.prefixed(kilo)?);
assert!(Power::HpMech.prefixed(kilo).is_err());        // loud: this unit takes no prefix
# Ok::<(), dimvexa_units::Error>(())
```

* One enum per group of `dimvexa units --groups` (31 types: temperature points and differences
  are two types). A new unit in the tables becomes a new variant, so the enums are
  `#[non_exhaustive]`.
* Conversions are the core's, with its documented accuracy. The crate adds no factor.
* `ton_refrigeration` has no variant (KL-37 in `docs/known-limitations.md`); the core and the CLI
  still know it.
* Not re-exported by the `dimvexa` facade: opt in with `cargo add dimvexa-units`.
