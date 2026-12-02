# ADR-032: Typed unit enums live in a separate crate, `dimvexa-units`

Status: Accepted (owner decision in conversation, 2026-12-01)

Relates to [ADR-014](014-one-config-mechanism.md) (the core stays conversion-only), [ADR-017](017-id-and-symbol.md)
(unit id and symbol) and [ADR-027](027-calc-crate.md) (the pattern of an opt-in crate on top of the core).
None of them is changed.

## Context

* A Rust application that uses Dimvexa (the first user is OpenCheers) wants to say "this field
  is a power" or "this is an energy" in its types, and to pick a unit from a closed list, instead
  of passing a symbol string such as `"kWh"` that is only checked at run time.
* Everything needed is public already: `UnitDef` tables in `dimvexa-data` (`UNITS`),
  `Registry::conversion` and `Conversion::apply`. The tables give each unit its dimension, kind
  and prefix mode. The group of a unit ("power", "energy", ...) is derived from the dimension in
  `group_name` in `crates/dimvexa-ops/src/units.rs` (moved there from the CLI by ADR-035); it is presentation only and the core has no
  group.
* The shipped tables have 165 units in 30 dimensions (groups). 39 units take SI prefixes, 126 do
  not. No two units of one group collide after CamelCase conversion of their ids.
* A hand-written enum per group would duplicate the tables and drift from them. The core must
  not learn about groups or enums: it is string and registry driven, and the bindings are thin
  wrappers with no conversion logic.

## Decision

1. **A new workspace crate `dimvexa-units`**, std-only like the rest of the workspace. It
   depends on `dimvexa-core` and `dimvexa-data`, inherits the workspace lints and MSRV 1.85, and
   is not re-exported by the `dimvexa` facade (opt-in, as `dimvexa-calc`). It contains no
   conversion logic and no factor of its own: it names units and calls the registry.
2. **One enum per group, named without "Unit"** (owner): `Power`, `Energy`, `Length`, `Mass`,
   and so on. `Power` is the unit type, so `Power::W` is the watt, not a quantity of watts. The
   30 groups of the table are all covered (`Length`, `Mass`, `Time`, `ElectricCurrent`,
   `Temperature`, `AmountOfSubstance`, `LuminousIntensity`, `Frequency`, `Force`, `Pressure`,
   `Energy`, `Power`, `ElectricCharge`, `Voltage`, `Resistance`, `Capacitance`, `Conductance`,
   `MagneticFlux`, `MagneticFluxDensity`, `Inductance`, `Volume`, `Area`, `AbsorbedDose`,
   `Illuminance`, `CatalyticActivity`, `Dimensionless` (was `Angle`; ADR-033), `Acceleration`, `Speed`, `DynamicViscosity`,
   `KinematicViscosity`), plus `TemperatureDifference` (decision 5).
3. **Variants are generated from the tables, not written by hand.** A `build.rs` uses
   `dimvexa-data` as a build-dependency and reads `UNITS`; the variant name is the CamelCase of
   the unit id (`cal_th` is `CalTh`, `degC` is `DegC`). The tables stay the only source of
   truth: a unit added there appears in its enum without a code change, and the build fails if
   two ids of one group give the same variant name. The dimension-to-group mapping is a table in
   `build.rs`; a test compares it with `group_name` of the CLI so the two cannot drift.
4. **One variant per unit; a prefix is not a variant, and every SI prefix is supported**
   (owner). `Power::W` is the only watt variant. `kW` is `Power::W` with the SI prefix kilo,
   `Power::W.prefixed(prefix)`, which returns `Result<Prefixed<Power>>` and fails for a unit
   whose table entry has no prefixes (`Power::HpMech`). The `Prefix` values are the core's
   (`SI_PREFIXES`); the crate adds a lookup by symbol, so any prefix works the same way. A
   plain `T` converts into `Prefixed<T>` with no prefix, and conversion methods take
   `Prefixed<T>`. `FromStr` on `Prefixed<T>` reads the registry symbol, so `"kg".parse()` gives
   kilo and `Mass::G`. There are no per-prefix methods and no hand-picked constants such as
   `KG` or `KW` (owner, OPEN 3): a Rust constant must be upper case (`non_upper_case_globals` is
   denied by the workspace lints), so `kg` cannot be a constant, and a short list of them would
   be an arbitrary subset of the prefixes.
5. **Temperature points and differences are two types** (owner): `Temperature` (`K`, `degC`,
   `degF`, `degR`) and `TemperatureDifference` (`delta_K`, `delta_degC`, ...). A point never
   converts into a difference, as in the core (the README promise).
6. **Exclusion list, empty** (owner). `ton_refrigeration` was first left out because it is
   easily read as a mass ton; the owner reversed that on 2026-12-02 and `Power::TonRefrigeration`
   exists (12 000 Btu(IT)/h, no prefixes). `build.rs` keeps an explicit, commented exclusion
   list, now empty. The list is the only way a table unit stays out of its enum, an entry must
   be recorded in [known-limitations.md](../known-limitations.md), and a test fails if an
   excluded id is not in the tables.
7. **Methods on every enum** from one generated impl: `ALL`, `GROUP`, `id`, `symbol`, `name`,
   `prefix_mode`, `prefixed`, `Display`, `FromStr` (the registry's loud errors: unknown and
   ambiguous symbols are errors, and bare `ton` stays refused), `convert(to, value)`,
   `convert_exact(to, Ratio)` and `conversion(to)`. `convert` is the fast path and keeps the
   documented bounds (linear at most 1 ulp, affine at most 2 ulp); overflow to infinity is
   documented, not an error. **Amended at implementation:** `convert` returns
   `Result<f64>`, not `f64`. The dimension cannot differ (both sides are one group), but the
   exact factor between two prefixed units can overflow `i128` in principle, and a conversion
   that cannot be built must be an error, never a guessed number (rule 4). The exact path never
   panics (rule 1).
8. **Groups that mix quantities of one dimension stay one enum**, as the tables do:
   `Frequency` holds `Hz` and `Bq`, `AbsorbedDose` holds `Gy` and `Sv`, `LuminousIntensity`
   holds `cd` and `lm`. They convert into each other here exactly as they do in the core. This
   is documented on the crate, not changed.
9. **The crate says what `Power` is.** The crate-level documentation states that `Power` is a
   unit type and not a quantity, and that a type with a value would get another name (for
   example `Quantity<Power>`), so `Power` never changes meaning. Variant names follow the
   registry ids (`Power::W`, `Energy::KWh` is not a variant: it is `Energy::Wh` with kilo).
10. **Not in this ADR:** a quantity type with a value (`Power::KW.of(5.0)`), operators, bindings
   (Python, WebAssembly and Excel see no change) and a facade re-export. They need their own ADR.

### Open sub-decisions (recommended default first; not implemented before the owner confirms)

* **OPEN 1: publish `dimvexa-units` on crates.io.** Decided yes (owner, 2026-12-01): it is in
  `.github/workflows/release.yml` (before `dimvexa-cli`), the package job of
  `.github/workflows/ci.yml` and `scripts/check-versions.sh`. Version 0.11.1 was published by
  hand on 2026-12-01, marked beta like `dimvexa-calc`.
* **OPEN 2: re-export from the `dimvexa` facade.** Decided no (owner, 2026-12-01): opt-in, so
  conversion-only users compile nothing extra and the facade (a hot-path file for
  `cargo xtask bench-impact`) does not change.
* **OPEN 3: prefix constants.** Decided: none (owner, 2026-12-01). Prefixes are supported
  through `prefixed` and `FromStr` (decision 4).

## Consequences

* OpenCheers gets closed, typed unit lists with no string parsing at the call site, and the
  tables remain the only place a factor or a source is written.
* The core, the CLI, the JSON schemas, the bindings and the conversion fast path do not change.
  The workspace manifest and lock file change, so `cargo xtask bench-impact` runs once for the
  change and is expected to skip.
* Public API surface grows by 31 enums, generated: a new unit in the tables becomes a new public
  variant. While the crate is 0.x that is allowed, but a renamed or removed unit id is a
  breaking change of this crate too (`api-change` skill).
* The build script adds compile time (one pass over 165 units, small) and a build-dependency
  on `dimvexa-data` that the other crates already have.
* `Power::TonRefrigeration` sits next to the mass tons of `Mass`; the variant name and the id
  `ton_refrigeration` say which ton it is.
