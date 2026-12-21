# Changelog

All notable changes are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project adheres to
[Semantic Versioning](https://semver.org/). Release notes are generated from Conventional
Commits. Releases are published by `.github/workflows/release.yml` (see `docs/releasing.md`).

## [Unreleased]

### Added
- Interval units for scales of your own (ADR-036, `Proposed`): a config `[[unit]]` takes `kind = "interval"` (a step between two points, `delta_bar`) and `difference = "delta_bar"` on its unit with an offset (`barg_site`). `Kind::Interval`, `ConfigUnit::kind` and `difference`, `Unit::with_difference_unit` and `difference_unit` are new, and `quantity_kind` can be `interval`. `dimvexa-calc` then treats the gauge unit like a temperature: `3 barg_site - 1 barg_site` is `2 delta_bar`, `2 barg_site + 1 delta_bar` is `3 barg_site`, and `2 barg_site - 1 bar` is `refused` (a step or an absolute pressure? write `delta_bar`), as `20 degC - 5 K` is. A config without the keys behaves as in 0.13.1. `examples/configs/ambient.toml` defines `delta_bar`.

## [0.13.1] - 2026-12-21

A correctness release after a review of 0.13.0: six results were wrong, or marked exact when they were not, when operations were combined. Each has a regression test.

### Fixed
- `dimvexa-calc`: sum and difference with a unit that has an offset but is not a temperature (a gauge pressure from a config file) follow the point and difference rules of temperatures. `2 barg_site - 2 barg_site` was `1.01325 bar` and marked exact; it is `0 bar` now. Point - point is a difference in a unit without an offset of the same scale (`3 barg_site - 1 barg_site` is `2 bar`), point +- difference is a point (`2 barg_site + 1 bar` is `3 barg_site`), and point + point or difference - point is `refused`. A weight with an offset in `weighted_mean` is `refused`.
- `dimvexa-calc`: the root of an approximate zero is an approximate zero. `sqrt((1e20 + sqrt(2)) - 1e20)` was an exact `0`.
- `dimvexa-calc`: `min` and `max` with an approximate operand are approximate (ADR-029 amended, awaiting the owner's confirmation); the exception for a wide gap is gone, because an approximate number has no error bound. `max(1, (1e20 + sqrt(2)) - 1e20)` was an exact `1`. Two exact numbers stay exact.
- `dimvexa-core`: a temperature difference times a plain number stays a temperature difference (`50 % * 20 delta_degC`), so it no longer converts to `degC` (it was `-263.15 degC`). A reciprocal (`1/delta_K`) is not a difference.
- `dimvexa-core`: an angular kind converts to a plain number and to nothing else. `convert 1 'rad*delta_K' degC` was `-272.15 degC`; it is `kind_mismatch`.
- `dimvexa-core`: `Conversion::affine` returns `overflow` when the correction that keeps the 2 ulp bound cannot be formed exactly. It was replaced by `0.0` silently, and a custom conversion could be 11 % off for an input next to its zero point. The shipped conversions are not affected.
- `dimvexa-ops`, `dimvexa-mcp`: a value whose first 15 decimal digits are all zero (`1 eV` is `1.602176634e-19 J`) shows the value rounded to `f64`, marked `rounded`, instead of `0.000000000000000`. This also changes `output.value` of `dimvexa.convert/3`, which was the same row of zeros.
- `docs/schemas/dimvexa.mcp-batch-1.schema.json`: `convert_batch` with `detail: full` returns `dimvexa.convert/3` documents as items; the schema now allows them (it allowed only compact items).

### Added
- CI job `bindings`: builds and tests the Python and WASM bindings on every pull request, and `scripts/validate-schemas.py` validates real CLI and MCP output against `docs/schemas` with an independent validator (`jsonschema`).
- `integrations/claude/skills/unit-conversion`: a Claude skill for end users that converts with the MCP server or the CLI instead of from memory; README sections on the MCP setup and on installing the skill.

## [0.13.0] - 2026-12-02

### Added
- `dimvexa mcp`: the MCP server of `dimvexa-mcp` on standard input and output, for LLM clients (`claude mcp add dimvexa -- dimvexa mcp`). It takes no arguments and no options; a config is passed with each call to a tool. New help page and guide section; `dimvexa-mcp` is now published (before `dimvexa-cli`).
- `dimvexa-mcp` (ADR-034, beta; a 0.12.1 was published by hand to claim the name): an MCP server for LLM clients, read-only, over any reader and writer (`serve`, `handle_line`). Eight tools: `convert`, `convert_batch` (up to 1000 items under one config; a failed item is reported in its place), `find_unit`, `describe_unit`, `list_profiles`, `validate_config`, `calc` and `version`. `convert` answers with `detail` `result` (the shortest text, with a marker when a config, density or measured value was used), `compact` (the default) or `full` (the unchanged `dimvexa.convert/3` object). `profiles` (shipped configs by name), `density` and an inline TOML `config` apply to one call and are dropped: nothing is stored and no path is read. No dependency; a strict JSON reader with caps. New schemas, each with a file in `docs/schemas/`: `dimvexa.mcp-convert/1`, `dimvexa.mcp-batch/1`, `dimvexa.mcp-find/1`, `dimvexa.mcp-validate/1`, `dimvexa.version/1`.
- `dimvexa-ops` (ADR-035, beta; a 0.12.1 was published by hand to claim the name): the operations behind the commands (`convert`, `calc`, `units`, `configs`, `constants`, `version`, loading a config from text or by shipped name) as library functions with their JSON documents, shared by the CLI and the MCP server. It reads no file.

### Changed
- `dimvexa-cli` calls `dimvexa-ops` for the operations and the JSON documents of its commands (ADR-035). No output changes: the CLI tests and snapshots are untouched. `schema_id` moved to `crates/dimvexa-ops/src/json.rs`, and `cargo xtask check-docs` reads it there.

## [0.12.1] - 2026-12-02

### Added
- `Power::TonRefrigeration` in `dimvexa-units`: the exclusion of `ton_refrigeration` (KL-37) is lifted (ADR-032, decision 6 amended), so every table unit has a variant and the exclusion list is empty.
- `UnitExpr::to_si()` returns the exact conversion from a unit expression to the coherent SI unit of its dimension (the way back is `to_si()?.inverse()`), and `Registry::units_of(dim, kind)` lists the units of a dimension and kind with every prefixed spelling that reads back as that unit (`W`, `kW`, `MW`), as `UnitSpelling` values. `Registry::parse_as(text, dim, kind)` parses a unit that must have a given dimension and kind: a wrong dimension is the new error code `unexpected_dimension` ("expected a unit of dimension [kg m^2 s^-3], got 'kg' of dimension [kg]", with up to eight table units that fit as suggestions), a wrong kind is `kind_mismatch`. The new code is raised by the library only; the CLI has no command that reaches it. `dimvexa-core` only, no change to the data, the CLI output or the schemas. The "Building on the Rust core" section of the guide lists what the core offers for checking units.

## [0.12.0] - 2026-12-01

### Changed
- The `dimvexa units` group of the dimensionless units is now `dimensionless` (it was `angle`, and also holds percent, per mille, `ratio` and `ppm`); `dimvexa units angle` is no longer a group, and the `group` value of those units in `dimvexa.units/5` changes with it.
- **Bare `ppm` is no longer an `ambiguous_symbol`: it is the plain number 10^-6, like `%` (ADR-033, amends ADR-006).** The basis of a fraction (mass, volume, amount of substance) belongs to the name of the quantity, not to a unit symbol (SI Brochure, ISO 80000-1), so there are no `ppmw`, `ppmv` or `ppmmol` units. The names `%`, `‰`, `permille`, `ratio` and `ppm` are now taken: a config that maps or defines one of them fails to load (`invalid_definition`).

### Added
- **Percent, per mille, ratio and ppm.** `%` (0.01), `permille` (0.001, also written `‰`), `ratio` (the plain number one as a unit: `0.9 ratio` is `90 %`) and `ppm` (10^-6) are plain dimensionless units and convert into each other and into `1`, `mg/kg` and the like. `%` and `‰` are unit symbol characters, in `convert` and in `dimvexa calc` expressions (`50 %`, `5 ppm.to(%)`); a number glued to them (`10%3`, `%2`) is an error, never a power: write `%^2`. Data version 39.
- `dimvexa-units` (ADR-032, beta): typed unit enums, one per unit group (`Power`, `Energy`, `Mass`, `Temperature`, `TemperatureDifference`, ...), generated from the unit tables, so a new table unit becomes a variant without a code change. `Power` is a unit type, not a quantity. A prefix is not a variant: `Power::W.prefixed(prefix)` gives `kW`, and a unit that takes no prefixes refuses one. Conversions are the core's (`convert`, `convert_exact`, `conversion`). `ton_refrigeration` has no variant (KL-37). Not re-exported by the `dimvexa` facade.


## [0.11.1] - 2026-11-19

### Changed
- **Breaking: a compound unit is printed with `*` as the product separator, never `.` (ADR-031).** `kN*m`, `J/(mol*K)`, `kg*m/s^2`, `km*m` instead of `kN.m`, `J/(mol.K)`, `kg.m/s^2`, `km.m`: a dot reads as a decimal point. It applies everywhere a unit is printed: `dimvexa calc`, `convert` and `units` text and the `--json` `unit` fields, `dimvexa constants` (`planck_constant` is `J*s`, `molar_gas_constant` `J/(mol*K)`), `Display` of `Expr` and `UnitExpr`, the Python, WebAssembly and Excel results, and the ambiguity error message. Input is unchanged: `.`, `*` and `·` all still multiply (`5 N.m.to(J)` works). The JSON schemas keep their versions (the `unit` field is still a string that parses back to the same unit); callers that compare the text of a printed unit must expect `*`. The built-in constants changed their unit text, so the data version is 33.

## [0.11.0] - 2026-11-18
### Changed
- **A power of ten no longer overflows (ADR-028).** A decimal whose power of ten does not fit beside its digits is stored with the power in the exponent instead of in the denominator: `6.62607015e-34 J*s` (Planck's constant) and the electron mass can be entered, `1e-100 m` converts, `(1.380649e-23 J/K)^2` and `Qm` to `qm` are exact, and the order of the factors of a product no longer decides whether it works. Numbers that parsed before are stored exactly as before. The exponent of an entered number is capped at 10 000 (`overflow` beyond it). What still overflows is the width of the digits (`1 ly^3`, `1 psi^3`): an accepted limit of the exact core, KL-31. Sums and orderings of numbers with different powers of ten are aligned in the core (`6.62607015e-34 + 1e-34` is exact; only a different power of pi is `unrepresentable`), `1.0e-38` and `1e-38` are one number, and `Ratio::parse_symbolic` (used by `[[constant]]` in a config) keeps the exponent of a far decimal. Tests that pinned `overflow` for a power of ten (`Qm2` to `qm2`, the overflow census, KL-1) now pin the exact result. Explained in `docs/how-numbers-work.md`.
- Rounding a `Ratio` with a power of ten or of pi to `f64` is 4 to 8 times faster and returns the same bits: a table of bounds of `10^k` instead of repeated squaring, a two-digit Knuth division of the 128-bit mantissas instead of 128 shift-subtract steps, and the bounds are tried before folding (`deg -> rad` in `apply_exact_f64`: 448 ns to 103 ns).
- **`degC` and `degF` inside a compound unit are the interval** (`kJ/(kg*degC)` is `kJ/(kg*delta_degC)`, a specific heat per degree Celsius), in `convert`, `calc` and the libraries; alone they are still points with an offset, and a gauge or other offset unit of a config inside a compound is still refused. Before, `kJ/(kg*degC)` was `refused`. A unit to the power 0, and the plain number 1 to any power, is the plain number 1; a plain number to a power above 127 no longer hits the `i8` limit of the dimension exponents. The overflow message says what overflowed (about 38 digits of exact arithmetic, or the range of an `f64`).
- `--` ends the options (KL-18 partly fixed): `dimvexa calc --var h="3 m" -- -h`.

### Added
- **Equations with units: `dimvexa calc` (ADR-030), `dimvexa_calc::Formula` and `calc` in Python, WebAssembly and Excel.** An equation is text: numbers and quantities with their unit (`0.61 * 10 cm2 * sqrt(2 * 50 kPa / 998 kg/m3)`), names given with `--var` (`vars=`), the constant `pi` and the SI constants, `+ - * /`, `^` with an exact exponent (`x^0.5`, `x^(1/k)`, `2^3^2`; a unit after the exponent multiplies the power: `2^3 m` is `8 m`), implicit `2 pi r`, the notation of engineers (`m²`, `s⁻²`, `·`, `×`, tabs), and the functions `sqrt cbrt abs hypot pow floor ceil round min max ln exp log10 log2 log sin cos tan asin acos atan atan2 sinh cosh tanh asinh acosh atanh`. The result is exact when the mathematics is exact and starts with `≈` when it is not; an exact result whose shown number is rounded ends in `…`; an exact value beyond `f64` is printed from the exact value (`1e600 m`). Input is bounded (4096 characters, 64 levels, 512 names). Guide: "Equations: `dimvexa calc`".
- **Names.** A name is letters, digits and `_` and is never split (`r` and `r2` are two names; `2 r` is 2 times `r`, `2 r2` 2 times `r2`, the square is `2 r^2`). A name that is also a unit must not follow a number; an unknown name after a number says it is neither a unit nor a variable; a `--var` the equation does not use is an error; a division followed by `2 pi` or `2 r` without parentheses is refused (`a / (2 pi)`); `x^2 n` with a variable is refused as ambiguous. The built-in constants have self-explaining ids (`planck_constant`, `elementary_charge`, `boltzmann_constant`, `avogadro_constant`, `speed_of_light`, `molar_gas_constant` = `avogadro_constant * boltzmann_constant`; data version 31) and a `--var` with such a name replaces it with a warning. The constants of the configs in effect are names too (`1 L * water_25C --config water`), and `examples/configs/engineering.toml` defines the short symbols `R`, `c`, `k_B`, `N_A`, `h_P`, `q_e` (a test keeps them equal to the built-in values).
- **Temperatures.** `x.to(UNIT)` converts inside an equation (`20 degC.to(K)`, `(a + b).to(cm)`; there is no `to()` function and no `kelvin()`), so `n * molar_gas_constant * T.to(K) / V` is the ideal gas law with `T` in degrees Celsius. A computed temperature (`p * V / (n * R)`, dimension K) converts to `K`, `degC` and `degF`, also with `--to`. `-40 degC` is a temperature point; a kelvin value scales (`2 * 20 degC.to(K)`); `20 degC + 30 degC` is `50 degC`. A point divided by a non-number is a rate of the interval (`20 degC / 2 s` is `10 delta_degC/s`); in a product or a denominator (`R * 27 degC`, `Ea / (R * T)`) it is ambiguous and refused, and `2 * 20 degC` stays refused.
- **Reading rules of `dimvexa calc`:** a unit belongs to the number before it and divides after a `/` (`10 m / 2 s` is `5 m/s`, `x / 2 s`), except that when everything before the `/` in the term is plain numbers or `pi` the unit is the unit of the whole term (`1/2 kg` is `0.5 kg`, `10/2 s` is `5 s`, `10/(2 s)` is `5 1/s`), a reciprocal unit may follow a number (`60 1/min`), a sum with different powers of pi is approximate (`1 + pi` is `≈ 4.14159...`) unless `--exact` / `exact=True` is given, and a temperature point is never scaled or divided by a temperature, its sign and magnitude keep the scale (`-(40 degC)`, `abs(-40 degC)`), a sum of points in two scales is refused unless `(a + b).to(UNIT)` converts both first (`2 * 20 degC`, `1/2 degC`, `20 degC / 300 K` are refused): write `20 degC.to(K)` or `20 delta_degC`. A name that is an ambiguous unit symbol (`ton`) is refused as a variable after a number (`2 ton`).
- **Options of `dimvexa calc`:** `--to UNIT`, `--exact` (the fraction), `--sci[=N]` (scientific notation, all digits or N significant digits from 1 to 17, rounded from the exact value, halves away from zero as `round` does), `--autoprefix` (with `--sci` it needs no exponent, `1.5 km`, and the prefix comes from the rounded number; the SI prefix that puts the number between 1 and 1000: `1500 m` is `1.5 km`; a compound unit takes the prefix on its one numerator unit (`1500 m/s` is `1.5 km/s`); units without prefixes, temperatures and `kg` stay; the tonne reads in `kg` and `g` below 1 t, `0.5 t` is `500 kg`, by the optional unit key `autoprefix_below` in the data and in a config `[[unit]]`; not with `--to`), `--json` (schema `dimvexa.calc/1`), `--pretty`, `--config`, and `--` before an expression that starts like an option. The same options are `calc(..., to=, exact=, sci=, autoprefix=)` in Python, an optional `{ exact, sci, autoprefix }` in WebAssembly, and `DIMVEXA.CALC(expression, to, [variables], [config])` and `DIMVEXA.CALCTEXT(expression, [to], [variables], [config], [format])` in Excel (tested with the mocked runtime, not in real Excel). One implementation for all front ends: `Formula::calculate`, `Report` and `Notation`.
- **Functions (ADR-029).** `Math` works on a `Number`: an exact `Quantity` whenever the mathematics is exact (`sqrt(9 m^2)` is `3 m`, `8^(1/3)` is `2`, `sin(30 deg)` is `1/2`, `acos(0.5)` is `pi/3`, `floor(7.8 m)` is `7 m`) and an explicitly labelled approximate `Approx` otherwise, which spreads to everything computed from it. Degree trigonometry reduces the exact angle to within 45 degrees of a quarter turn before the one rounding; roots take a power of ten out first (`hypot(1e200, 1e200)` works); an approximate result that would become `0` or a subnormal is an `overflow`, never a silent `0`. `log(x)` alone is refused as ambiguous.
- `examples/configs/engineering.toml`: the names a design office uses and dimvexa leaves to the user (`gpm`, `mph`, `cfm`, `ksi`, `rpm`, `rev`, `BTU`, `kcal`, `kVA`, ...), and the engineering tests of `docs/engineering-survey.md` (`crates/dimvexa-testkit/tests/engineering/`, one file per field).
- `dimvexa-calc` (ADR-027, beta): exact calculation with core quantities.
  `Calc::add` and `sub` across units (`1.5 km + 250 m = 1.75 km`); temperatures as states and
  rises (`20 degC + 5 K = 25 degC`, `80 degC - 20 degC = 60 delta_degC`, `T_in + Q/(m_dot*cp)`
  works, `20 degC + 41 degF` and `20 degC - 5 K` are refused as ambiguous); `weighted_mean` for
  mixing states (`2 kg/s` at `20 degC` with `1 kg/s` at `80 degC` gives `40 degC`); `neg`,
  `abs`, `pow`, `scale`, `div_scalar`; `eq` and `cmp` across units; `to_unit` and
  `to_f64_in`. Powers of ten are folded before a sum or comparison gives up; a different power
  of pi stays `unrepresentable`. The core, the CLI and the JSON schemas do not change.

## [0.10.0] - 2026-11-15
### Changed

- **Breaking:** the shipped config `us` is now `us-customary` (the name of the system, "United States customary units"), like `gb` became `imperial`: `--config us-customary`, `configs=["us-customary"]`, `bundled:us-customary`. `us` is no longer accepted. It also maps the bare names `gill`, `peck`, `bushel`, `minim` and `cwt` to the US units, and `mile`, `chain`, `link`, `rod` and `furlong` to the international units (the US survey foot was retired on 2023-01-01).
- **Breaking (ADR-026):** a unit has a `status`, `current` or `legacy`. `UnitDef` gains the field `status` (a struct literal of it must set it), `Unit::status()` and `Status` are public. `dimvexa units` prints a `status` column after `exactness` and `dimvexa units NAME` a `status` line; the JSON of `dimvexa.units/5` gains the field `status` (an added field, so the schema version stays); Python `unit_info` returns `status`. A config `[[unit]]` takes `status` too and `dimvexa configs` shows it (an added field in `dimvexa.configs/3`). The units built on the US survey foot are `legacy`.
- New shipped config `us-survey`: the bare `mile`, `chain`, `link`, `rod`, `furlong`, `fathom` and `cable` as the legacy US survey units, for land records from before 2023. The survey units' notes now say "legacy".

### Added

- US customary units, each with a NIST, NBS or statute source and a golden vector: `mil` (the US name of `thou`), survey `link_us_survey`, `rod_us_survey`, `chain_us_survey`, `furlong_us_survey`, `fathom_us_survey`, `cable_us_survey`; `section_us_survey`, `township_us_survey`; `minim_us`, `fl_dr_us`, `gill_us`, dry `pt_us_dry`, `qt_us_dry`, `pk_us`, `bu_us`, `bbl_us_dry`, `bbl_beer_us`, `acre_ft_us_survey`, `cord`, `board_ft`; `cwt_short`, `dwt`, `lb_troy`, `scruple_ap`, `dram_ap`; `ozf`, `kip`, `pdl`; the conventional pressure units `inHg`, `cmHg`, `ftHg`, `cmWC`, `inWC`, `ftWC`; and `ton_refrigeration`. The bare names `chain`, `link`, `rod`, `furlong`, `fathom`, `cable`, `gill`, `peck`, `bushel`, `minim`, `dram` and `cwt` list the US units as candidates.

## [0.9.0] - 2026-11-15
### Changed

- **Breaking:** the shipped config `gb` is now called `imperial` (`--config imperial`); `--config gb` is an unknown config and no alias is kept. It also maps the bare imperial names `chain`, `link`, `rod`, `furlong`, `league`, `cable`, `gill`, `peck`, `bushel`, `minim`, `dram` and `cwt`.

### Added

- Imperial units: `twip`, `thou`, `barleycorn`, `hand`, `link_int`, `rod_int`, `chain_int`, `furlong_int`, `league_int`, `fathom_ft`, `fathom_nmi`, `cable_int`, `perch_sq`, `rood`, `gill_imp`, `peck_imp`, `bushel_imp`, `quarter_vol_imp`, `minim_imp`, `scruple_fl_imp`, `drachm_fl_imp`, `dram_av`, `stone`, `quarter_mass_imp`, `cwt_long` and `slug`, each with a golden vector. The bare names that are ambiguous (`chain`, `dram`, `cwt`, `quarter`, ...) are refused with candidates.

## [0.8.0] - 2026-11-15
### Fixed

- `Ratio::checked_eq` no longer overflows: it compares values in 256 bits, so `1 * 10^100` and `2 * 10^100` are decided (`false`) and `10^-300` equals `10 * 10^-301`. It used to fold powers of ten into `i128` and fail with `overflow`.
- `Ratio::checked_cmp` forms its cross products in 256 bits, so two ordinary fractions near the `i128` limits (`i128::MAX` against `1/2`) compare instead of failing with `overflow`. Values with different exponents are still refused.
- `Ratio::is_integer` tests the value, not the representation: `1/2 * 10^1` (5) is an integer; `10^-1` and a value with pi are not.

### Changed

- **Breaking:** unused public items are removed from `dimvexa-core`: `TAGLINE`, `Registry::ambiguous_candidates` (the CLI reads `dimvexa::AMBIGUOUS`) and `Conversion::offset_f64` (the apply path uses the shift). The refusal of an angle and a cycle in one expression now says so ("different angular kind") instead of naming a reference state. The base-dimension constants `Dim::A`, `Dim::MOL` and `Dim::CD` stay.
- **Breaking (ADR-025):** a config `[[unit]]` has an `id` (what you type), an optional printed `symbol` and an optional full `name`, like a shipped unit. The old key `symbol` was the id: rename it to `id` (a unit without `id` is refused with that hint). The printed `symbol` is also accepted when typed. `dimvexa configs NAME --json` is now `dimvexa.configs/3` (`units[].symbol` renamed to `id`; `symbol` and `name` added; `-2` stays) and the text listing has the columns id, symbol, name. `ConfigUnit::symbol` is renamed to `id`, and `symbol` and `name` are new public fields. The example configs use `id`.
- **Breaking (ADR-024):** the `conditions` of a unit is removed (it was empty for every unit since ADR-023). `dimvexa units NAME --json` is now `dimvexa.units/5` without the `conditions` field (`docs/schemas/dimvexa.units-5.schema.json`; `-4` stays), the text output loses its `conditions` line, and the Python `unit_info` no longer returns `conditions`. In `dimvexa-core`, `Unit::conditions`, `Unit::with_conditions`, `UnitDef::conditions`, `UnitExpr::conditions`, `UnitExpr::reference_power` and `Kind::tracks_power` are removed. The `conditions` of a constant (ADR-018) is unchanged.
- **Breaking (ADR-023):** the gauge-pressure units `psig`, `barg` and `Pag` (and prefixed forms such as `kPag`) are removed, with the quantity kind `gauge_pressure`. A gauge reading is measured from an ambient pressure that varies with altitude and weather, so dimvexa cannot turn it into an absolute pressure without a number only the caller knows. The names now fail with `refused` and a message that says they are not implemented, why, and that a config unit with an `offset` (ADR-022, `examples/configs/ambient.toml`) is the way to state your own ambient pressure. The reference-state checks (ADR-013) that only these units used are removed with them: `Kind::is_reference` is gone and a config no longer checks a base for a reference power. `quantity_kind` in `dimvexa.convert/3` and `dimvexa.units/4` loses `gauge_pressure`. KL-22 is rewritten and KL-23 closed. Data version 23.
- **Breaking (ADR-021):** with `Nm3` gone, a unit symbol may no longer end in a digit (it was allowed for reference units only). The public `is_valid_symbol_for` and `is_superscript_digit` are removed from `dimvexa-core`; use `is_valid_symbol`. A config unit symbol that ended in a digit is now refused.
- **Breaking (ADR-021):** the gas volumes at stated reference conditions are removed: `Nm3` (`Nm³`) and `scf`, with the quantity kinds `normal_volume` and `standard_volume`. Relating such a volume to an actual one needs an equation of state or a gas model, which ADR-001 keeps out of the library for good. `Nm3`, `Sm3`, `scf` and multiples such as `MMscf/d` now fail with `refused` and a message that says they are not implemented, why, and that the step belongs in an engineering tool (it was `refused` across references and `unknown_unit` for `Sm3`). Gauge pressure (`psig`, `barg`, `Pag`) is unchanged. The `quantity_kind` enums of `dimvexa.convert/3` and `dimvexa.units/4` lose both values. Data version 22.
- **Breaking (ADR-020):** `rad/s` and `Hz` no longer convert into each other. `Hz` has the new quantity kind `cycle` and `rad`, `deg`, `arcmin`, `arcsec` and `grad` (and every unit built on them, including a config's `turn`) the kind `angle`; a conversion between the two kinds fails with `kind_mismatch` instead of returning the wrong number (`1 rad/s` was `1 Hz`; a frequency is `w / 2 pi`). Angle is still dimensionless: `deg` converts to `1`, `rad/s` to `1/s` and `deg/s`, `Hz` to `1/s`, `Bq` and `kHz`. The JSON `quantity_kind` field can now read `angle` or `cycle` (the enums of `dimvexa.convert/3` and `dimvexa.units/4` list them). Data version 21. KL-21 is closed.
- **Breaking (ADR-019, Proposed):** a sum, difference or ordering of two values with different exponents (`1 + pi`), a decimal expansion of a value with pi, and an exact offset with unlike powers of ten return the new error code `unrepresentable` (`Error::Unrepresentable`) instead of `overflow`. `overflow` now means only a number that does not fit its integers or an `f64`. The CLI never produces the new code; `dimvexa.convert/3` lists it.

### Added

- Config units may have an `offset` (ADR-022): `[[unit]]` takes an optional exact `offset`, the value of the unit's zero point in its `base` unit, so `value in base = factor * x + offset`. It gives a gauge reading with your own ambient pressure (`examples/configs/ambient.toml`: `2 barg_site` is `3.01325 bar`) or any other affine scale of your own. The base must be plain, prefixes must be `none`, and the unit cannot be part of a compound unit. `ConfigUnit` has a new public field `offset`; `dimvexa configs` shows an `offset` column and `dimvexa.configs/2` an `offset` field per unit (additive). `Unit::new` now accepts an offset on a plain unit, not only on an absolute temperature. The refusal between a gauge and a plain pressure now says that it needs the ambient pressure and points to this.

- `cargo xtask bench-impact --guard` and a pre-commit step: a commit that stages a hot-path file is blocked until `bench-impact` has run for the current hot-path files; commits that touch only docs, skills, workflows or other crates are not affected.
- Tests: `ratio_model` (equality, order and integrality against an independent `i128` model) and `roundtrip` (A to B to A is the identity in exact arithmetic and stays within 3 ulp, linear, or 8 ulp of the larger operand, affine, on the fast path).

## [0.7.0] - 2026-11-12
### Added

- **Constants in a value (ADR-018, step 3, closes KL-20).** `dimvexa convert 4pi rad deg` (also `4π`, `4 pi`, `pi/2`, `1/2*pi`, `2*pi^2`, `1/(2*pi)`, and with spaces `4 pi rad deg`, `pi ^ 2 rad deg`): a value may use `pi`, `*`, `/`, an integer power `^`, a sign and parentheses. Pi stays symbolic, so `4 pi rad` to `deg` is exactly 720. Plain numbers read as before. No addition; a constant that has a unit (`2*h_P`) is `refused`; a constant right after a quotient (`1/2pi`) is `ambiguous_expression` (it could be `pi/2` or `1/(2 pi)`); a pi value into a unit with an offset (`pi degC degF`) is `refused`; an unknown name is `invalid_number`.
- Library: `Ratio::parse_expression`, `Ratio::parse_expression_prefix` and `Registry::quantity_with(input, constants)`, which reads operators as part of the value (`10 / 2 s` is 5 and `s`). `Registry::quantity` still reads a plain number and is unchanged.
- WASM: `convertExact` and `convertQuantity` accept `pi` and operators in the value (`convertExact("4pi", "rad", "deg")` is 720), and the new `convertExactWith(value, from, to, density, config, configTexts)` does the same with the options of a worksheet. `convert`/`convertWith` take a number, unchanged.
- Excel: `DIMVEXA.CONVERTEXACT(value, from, to, [density], [config])` takes the value as text or a number and keeps it exact (`=DIMVEXA.CONVERTEXACT("4pi","rad","deg")` is 720). `CONVERT` and `CONVERTRANGE` still take numbers.
- Python: `convert("4pi", "rad", "deg")` (and `Conversion.__call__`) accept a string value, exact and rounded once; `quantity("pi/2 rad")` reads pi. The binding needs `dimvexa` 0.7.0 (the local `.cargo/config.toml` patch builds it against the workspace until it is published).

### Changed

- `Conversion::apply_exact` (and so `Quantity::to_unit`) returns `refused` instead of `overflow` for a value with pi through a conversion with an offset (`pi` in `degC` to `degF`): a multiple of pi plus a rational is not exact. Only the error code of that edge case changes.
- A constant that has a unit in a value (`dimvexa convert e m m`, `2*h_P`) is `refused`; it was `invalid_number`.
- `dimvexa convert 1 / s Hz` is `invalid_number` (exit 1); it was a usage error (exit 2), because the `/` is now read as part of the value.
- `0^0` in a value is `refused` (indeterminate).

## [0.6.0] - 2026-11-12
### Added

- **Constants table (ADR-018, step 2).** A new `[[constant]]` entry type: `id` (what you select, like a unit's id), a full `name` (`Planck constant`; never empty), an exact `value` (a fraction or decimal, optionally followed by `10^k` and `pi`), a `unit` (which gives the dimension), `exactness`, `conditions` (`none (defined)` for a defined value), `source`, and for a measured value the pinned `codata` edition. Built-in constants live in `crates/dimvexa-data/data/constants/*.toml` (`pi`, `h_P`, `e`, `k_B`, `N_A`; the SI defining constants are `defined`), are compiled by `build.rs`, covered by the data hash (data version 20) and checked by `cargo xtask validate-data`; each has a golden vector with its own citation in `data/vectors/constants.toml`.
- `dimvexa constants [NAME] [--config NAME_OR_PATH]... [--json]` lists name, value, unit, exactness, conditions, source and origin; JSON schema `dimvexa.constants/1`.
- Library: `ConstantDef` (core), `dimvexa_data::{CONSTANTS, constant}` (also re-exported by `dimvexa`), `dimvexa_config::{Constant, Density, reject_builtin_constants, BUILT_IN}`, `Constant::{from_def, is_density, to_density}`.
- `dimvexa_config::load`, `Loaded` and `DensityError`: the registry, constants and densities in effect are built in one place, so the CLI and the bindings cannot differ. `Constant::value_text`.
- WASM: `constants(config, configTexts)`, and `convertWith`/`withOptions` take your own config files as TOML text (last argument; **breaking**: pass `[]`). Python: `constants()`, and `convert`/`conversion` take `density=`, `configs=` (shipped names or file paths) and `config_texts=`. Both reject a config that redefines a built-in constant.
- **Breaking:** a constant's name is never also a unit's. The Planck constant is `h_P` (`h` is the hour); `load` refuses a constant named like a unit (an ambiguous bare symbol such as `ton` counts), and `validate-data` checks the built-in table. `examples/configs/angle.toml` names its unit `pirad` instead of `pi`, which is the constant. Python: `quantity()` takes `density=`, `configs=` and `config_texts=` (and `.to()` uses the density), `units()` and `unit_info()` take the configs and list their units (`defined_in`).
- A later config may replace a name, unit or constant of an earlier one (the later wins) but now with a `warning:` on stderr and a `warnings` array in the `--json` output of `convert`, `units` and `constants` (a field added within the current schema versions); a `UserWarning` in Python, `console.warn` in WASM; `dimvexa_config::Loaded::warnings`. Built-in constants and table units still cannot be replaced.
- A built-in constant cannot be redefined by a config (`invalid_definition`, "cannot be redefined"): a user-defined `pi` would silently change every angle.

### Changed

- **Breaking:** `[[density]]` is now a `[[constant]]` of a density unit (`unit = "kg/m3"`, `exactness = "measured"`); `[[density]]` is no longer a table. Config constants are checked when the config is loaded: an unknown unit is an `invalid_definition` with file and line.
- **Breaking:** `--const NAME_OR_VALUE` replaces `--density`, which is gone. It takes the name of a constant of a density unit or your own number (`998.2067kg/m3`); a constant of another dimension (`h_P`, `k_B`) is refused, and a constant is never applied silently. The convert JSON (`dimvexa.convert/3`) is unchanged except that the `file` of a number written on the command line is `--const`.
- **Breaking:** `dimvexa.configs/2` (new schema file; `/1` stays): the `densities` entries and count are now `constants`, each with `unit`, `exactness`, `codata`, `note`, `file` and `line`. `dimvexa.units/4` is unchanged: its `densities` still lists the constants of a density unit.
- **Breaking (library):** `dimvexa_config::Constant` is now the general constant and `ConstantKind` is gone; the old density-only type is `Density` (`density_needed`, `conversion`, `density_from_text`).

## [0.5.1] - 2026-11-12
### Changed

- `dimvexa --help` is reorganised to fit 80 columns: usage, one-line description, examples, commands, options, then precision and exit codes. A usage error now prints only the short usage and a pointer to `--help` instead of the whole help. `--help` and `--version` show the website (https://dimvexa.com, the package `homepage`) instead of the repository.

### Added

- Releases attach `dimvexa.dmg` for macOS: a universal (arm64 + x86_64) `dimvexa` binary, ad-hoc signed but not notarized, with a `dimvexa.dmg.sha256`.
- Colour in help pages and in `units` and `configs` text output (headings bold, command and option names cyan, column headers dim), with the same rules as before (`--color`, `NO_COLOR`, `CLICOLOR_FORCE`, never in JSON). The guide has a Colour section.
- Per-command help: `dimvexa convert|units|configs|update --help` and `dimvexa help COMMAND` (also `dimvexa 10 m km --help`). `dimvexa help NAME` for an unknown name is a usage error. `AGENTS.md` and the `api-change` skill now require the help to be updated with every CLI change.

### Fixed

- `--help` wins over a mistyped option again (the first of `--help` and `--version` wins), and `help COMMAND` with extra words is a usage error.
- The `units` and `configs` help pages list `--pretty`, `--color` and the exit codes; the `update` page says a declined update exits 0.
- The `--help` example `convert 1 bbl_oil L --config oil.toml` failed in any directory but the repository's. Every example in `--help` now works as typed from an empty directory, and a test (`help_examples_run_from_an_empty_directory`) runs each one.

## [0.5.0] - 2026-11-11
### Added

- Units `eV` (electronvolt, `defined`, 1.602176634e-19 J) and `Da` (dalton, `measured`, CODATA 2018 atomic mass constant 1.66053906660e-27 kg; the edition is pinned in the unit's source and note). They take SI prefixes and compose without overflow (`eV.eV`, `TeV.TeV`), because their power of ten is an exponent and not part of the fraction (ADR-018, step 1).
- `Ratio::PI`, `Ratio::with_exponents`, `ten_exp`, `pi_exp`, `has_exponents`, `folded`, `checked_eq` and `Ratio::parse_symbolic` (the table notation, `1/180 pi`, `1602176634 10^-28`); `UnitDef::factor_exp`.
- Benchmark rows for the angle conversion (`deg -> rad`: scalar apply, `apply_exact`, `apply_exact_f64`, parse+prepare) and for `eV` (`docs/benchmarks/v0.5.0.md`).
- Unit `ar` (are, 100 m^2, NIST SP 811 B.8) and the week aliases `wk` and `w`. `Nm3` has the printable symbol and alias `Nm³`; a reference unit may end in a superscript digit, no other symbol may (`m³` is still an error).
- Bare `a` (year or are), `month` and `mo` (no fixed length) are refused as ambiguous with the explicit choices.

### Changed

- **Breaking (ADR-018, step 1):** a `Ratio` is `num/den * 10^k * pi^m`. Multiplication, division and powers add and scale the exponents; addition and ordering of two non-zero numbers with different exponents are refused with `overflow`, never approximated; an offset keeps exponents 0. `==` compares the stored representation, `checked_eq` compares values. `Ratio::to_f64` folds a power of ten that fits and otherwise brackets the value with 128-bit directed rounding, so a value with pi is the correctly rounded `f64` or an error. `num()` and `den()` are the coefficient only. `UnitDef` gains the field `factor_exp` (0.x breaking change: add `factor_exp: (0, 0)` to a literal).
- **Breaking:** the angle units `deg`, `arcmin`, `arcsec` and `grad` are exact and `defined`: `deg` is `1/180 pi` rad. The convergent 245850922/78256779 is gone from tables, notes, tests and docs, so `convert 180 deg rad --exact` is `pi` (KL-19 closed). `examples/configs/angle.toml` defines `pi` and `turn` on `deg` and stays exact.
- **Breaking:** `--exact` prints the exact value and the decimal (`1/2 pi = 1.5707963267948966 rad`, `18/5 = 3.6 MJ`); a whole number is printed once (`36 km/h`). The decimal stays the default output.
- **Breaking:** JSON schemas move to `dimvexa.convert/3` and `dimvexa.units/4` (new files in `docs/schemas/`, the old ones stay): exact numbers (`exact.value`, `exact.factor`, units `factor`) may carry `pi` and a power of ten (`1/2 pi`), `exact.decimal` is new, and for a value with pi `output.value` is the rounded decimal with `truncated` true. `dimvexa.configs/1` does not change.
- An affine `Conversion` whose factor or offset carries pi or a power of ten is refused (`invalid_definition`) instead of losing accuracy silently; supporting it is a TODO (KL-25). No shipped unit is affected.
- Python: `Conversion.factor` and `Quantity.value` can read `1/180 pi`.
- The reference states of `Nm3` and `scf` print degrees as `°C` and `°F`.
- Data version 19.
- `cargo xtask ci` gains an `msrv` stage (a `cargo check` on Rust 1.85, read from `rust-version`), and the pre-commit hook runs fmt, clippy and `msrv` on staged Rust files, so code that only compiles on the pinned toolchain (a let chain) no longer reaches CI.

## [0.4.0] - 2026-11-11
### Changed

- **Breaking (ADR-017):** a unit has an `id`, a `symbol` and a `name`. What was `symbol` (the ASCII name the parser accepts, `degC`) is now `id`; `symbol` is the symbol to print (`°C`, `Ω`, `Å`, `t`; it is the id or an alias, so it reads back). `Unit::symbol()` is now `Unit::id()` and `Unit::symbol()` returns the printable one; `UnitDef` gains `id`. The unit tables use `id = ...` and an optional `symbol = ...`. `dimvexa units --json` and `units NAME --json` move to `dimvexa.units/3` (`symbol` renamed to `id`, `symbol` and `name` added; schema in `docs/schemas/dimvexa.units-3.schema.json`), and the `units` text table has `id` and `symbol` columns. Python `unit_info` returns `id` too.

### Added

- `dimvexa units NAME` names a single prefixed unit from its parts: `km` is `Kilometre`, symbol `km`, with `prefix` (`k`, kilo, exp 3, family `si`) and `base` (`m`, Metre) in `dimvexa.units/3`; `prefix` and `base` are null for table units and compounds. Library: `Registry::split_prefixed`, `Prefix::compose_name`, `Prefix::display_symbol` (micro always prints as the micro sign) and `PrefixFamily::name`. Compound expressions (`km/h`) are not named yet.
- Every table unit has a full name (`Pascal` for `Pa`, `Pound-force per square inch` for `psi`). `name` is mandatory in the unit tables (`validate-data` checks it), available as `Unit::name()` and `UnitDef::name`, shown by `dimvexa units` and `dimvexa units NAME`, and added as `name` to `dimvexa.units/3` and to the Python `unit_info`. A user unit without a name reads as its symbol.

## [0.3.0] - 2026-11-10
### Added

- Units `bbl` (petroleum barrel, 42 US gal), `psig`, `barg`, `Pag` (gauge pressure), `Nm3` (normal cubic metre, 273.15 K and 101 325 Pa) and `scf` (standard cubic foot, 60 degF and 14.696 psia), closing the gaps found by the comparison benchmark. Gauge pressures and gas volumes carry a reference state (ADR-013): `psig` to `barg`, `Nm3/h` to `Nm3/min` and `scf/min` to `scf/h` work and stay exact; `psig` to `bar`, `Nm3` to `m3`, `Nm3/h` to `m3/h` and `scf` to `Nm3` are refused with the code `refused`, never guessed. Combining two reference units in one expression is refused too.
- `quantity_kind` gains `gauge_pressure`, `normal_volume` and `standard_volume` in `dimvexa.convert/2` and `dimvexa.units/2` (additive; the field was an enum).
- A reference unit may end in digits (`Nm3`); `Nm3` and `Nm^3` are the same unit. Every other unit symbol is still letters only, so `m3` stays `m^3`.
- Units gain an optional `conditions` field: the reference state a unit is defined at (`273.15 K (0 degC), 101 325 Pa` for `Nm3`). It is mandatory for gauge and gas-volume units (`validate-data` checks it), shown by `dimvexa units NAME`, and added as `unit.conditions` (string or null) to `dimvexa.units/2`.
- A reference unit keeps the power of its reference: `Nm3/m3` and `m3/Nm3` do not convert, and the same reference cancels (`Nm3/Nm3` is a plain number). A density (`--density`) is refused for a gauge or reference volume. `Nm3` and `Nm^3` are an error (`ambiguous_expression`) while a unit `Nm` also exists, so a name never changes meaning. `(Nm3)^2` prints in a form that reads back.

### Changed

- `UnitDef` (a public struct, `dimvexa-core`) gains the field `conditions`; code that builds a `UnitDef` literal must add it (0.x breaking change). `quantity_kind` in `dimvexa.units/2` and `dimvexa.convert/2` gains three values.
- `cargo xtask bench-check --against REV`: A/B regression check of REV against the working tree on the same machine, no stored baseline (for shared cloud VMs). With `--layouts N` (opt-in, default 1) a row that stays slow is rebuilt under other `-C metadata` layouts so that a code-layout effect is much less likely to fail the check (at the price of sensitivity below the layout spread; the output says so when escalation cleared a row). A failing tiny micro row prints a hint to try `--layouts 5`.
- A config unit built on a reference unit (`MMscf` from `scf`, or `Mscfd` from `scf/d`) now also keeps its `conditions` (the reference kind was already kept), so `dimvexa units MMscf` shows the reference state and the unit stays refused against `m3` and `Nm3`. `UnitExpr::conditions()` and `Unit::with_conditions()` are new.
- Excel add-in: the manifest version follows the release (`0.3.0.0`); CI (`ci.yml`) builds and tests the add-in and packs `dimvexa-excel-addin-X.Y.Z.zip` on every pull request, and the release workflow attaches that zip (a sideload build, nothing is hosted) to the GitHub release. `scripts/check-versions.sh` now also checks the manifest and runs in CI, not only at release time. The add-in test fixture no longer hard-codes the data version and unit count.
- Python: `unit_info` also returns `conditions` (the reference state, or `None`).
- Data version 14.

## [0.2.2] - 2026-11-10

### Changed

- README: shortened to a tour (install, a few examples, links). The full unit list, `--config`, densities, your own units, the angle limitations and `dimvexa update` moved to `docs/guide.md`, still tested against the real CLI output. The GitHub issues badge is gone.

### Added

- `docs/brand`: the Dimvexa logo, app icons (16 to 512 px), lockups, GitHub social preview and design guidelines; the README header, the Excel add-in icons, every crate and binding README (so the crates.io, PyPI and npm pages) and the docs.rs logo and favicon use them.
- `bindings/excel`: spike of an Office.js custom functions add-in (`DIMVEXA.CONVERT`, `DIMVEXA.CONVERTRANGE`, `DIMVEXA.VERSION`) over the WASM build, ADR-016 (proposed). `DIMVEXA.CONVERT` and `DIMVEXA.CONVERTRANGE` take an optional `density` and an optional shipped `config` (ADR-014); the WASM binding gains `convertWith` and `DimvexaConversion.withOptions`. Tested with a mocked Excel runtime and by hand in Excel on the web and on Mac; Windows is untested.

## [0.2.1] - 2026-11-09

### Added

- `dimvexa update [--check] [-y]`: replaces the running binary with the latest GitHub release
  (ADR-015, modelled on `flatex-pdf-cli upgrade`). It verifies the published SHA-256 before it
  installs, asks first unless `-y`, never downgrades, and leaves Homebrew and `cargo install`
  copies to their own tools. `--check` only reports: exit 0 up to date, 3 newer release available,
  1 error. It uses the system `curl` and `tar`; the workspace stays free of dependencies.
- CLI: `--help` starts with name, version and tagline and ends with licence, authors, repository and a short disclaimer; `--version` lists the same facts.
- CLI: `--color auto|always|never` and `CLICOLOR_FORCE=1` control colour; `NO_COLOR` still wins over
  the environment, and `--color` wins over everything.
- CLI: `--pretty` prints the `--json` output indented (same fields and order; implies `--json`).
- CLI: colour for the result and for `error`, `hint` and `note` labels, only on a terminal and
  never with `NO_COLOR` set or `TERM=dumb`. JSON is never coloured.
- CLI: `° F` is read as `°F`, and a filler `to` is ignored (`dimvexa convert 0 °C to °F`).
- CLI: a bare `F` or `C` next to a
  temperature (or to each other, as in `0 C F`) hints at `degF`/`°F` (`F` is the farad).

## [0.2.0] - 2026-11-09

### Breaking

- Temperature arithmetic is removed (ADR-014): `Quantity::checked_add`, `Quantity::checked_sub`,
  `Kind::add`, `Kind::sub` and `UnitExpr::difference_counterpart` are gone, and so are the
  Python `Quantity.__add__`/`__sub__` and the WASM `addQuantities`. dimvexa converts; it does not
  calculate. `degC` to `K` and `delta_degF` to `delta_K` still convert, and a point to a difference
  is still a `kind_mismatch` that suggests the `delta_` unit. `Quantity` keeps `to_unit`,
  `checked_mul` and `checked_div`.
- `dimvexa-config`: `Bridge` and `BridgeKind` are now `Constant` and `ConstantKind`;
  `Config::bridges()` and `bridges()` are `constants()`. The config table `[[bridge]]` is
  `[[density]]` and has no `kind` key (a density name must start with a letter). The CLI option
  `--bridge NAME` is `--density NAME_OR_VALUE`; `--bridge` and `[[bridge]]` are refused with the new
  name in the message.
- JSON: `dimvexa.convert/2` and `dimvexa.units/2` replace `/1`. In convert, `bridge` is `density`
  and the always-null `profile` is removed; in units, `bridges` is `densities`. The `/1` schema
  files stay in `docs/schemas/` as history; the CLI emits `/2` only. The `config` array records a
  shipped config as `bundled:NAME`.
- The ambiguity message ends "or load a config that resolves it" (it used to say "choose a
  profile", which did not exist).

### Added

- One option for configs: `--config NAME_OR_PATH`. A bare name loads a config that ships with
  dimvexa: `us`, `imperial`, `metric-trade`, `year-julian`, `year-civil` and `water`. A value with a `/`
  or ending in `.toml` is a file. Loading is left to right and a later config wins; with no
  `--config` the names stay strict SI.
- `--density NAME_OR_VALUE`: a density from a loaded config, or your own number such as
  `998.2067kg/m3` (any unit of mass per volume), echoed as supplied by the caller. Results stay
  `measured`.
- Shipped densities of water at 25 degC and at its maximum density (3.983035 degC), with
  conditions and source, in the `water` config only. They still need a check against
  Table 1 of Tanaka et al. (2001); see `docs/known-limitations.md`.
- `dimvexa configs [NAME_OR_PATH]` (schema `dimvexa.configs/1`) shows the shipped configs and what
  one contains: names, units and densities with their conditions and sources.
- `dimvexa-config`: `BUNDLED`, `bundled`, `is_path`, `Bundled` and `Constant::density_from_text`.
- ADR-014 (one `--config` mechanism, shipped densities, conversion only).

### Changed

- Workspace version bumped to 0.2.0 (the API and JSON changes above are breaking, so the minor version moves while the crate is 0.x).

### Fixed

- A `--density` number the library refuses (an ambiguous unit such as `lb/gal`, not a density,
  not positive, overflow) now keeps the library's error code, exits 1 and says it came from
  `--density`; it used to be a `usage` error. Exponent form (`1e3 kg/m3`) is accepted.
- The shipped water densities say "air-free" in their conditions, as the source table does.
- The benchmark runners no longer call the removed addition; those cases count as not applicable
  for dimvexa instead of being scored as refused.
- A usage error carries the schema of the command word, not of any argument that happens to equal
  `units` (known limitation KL-3).

## [0.1.2] - 2026-11-09

### Added

- Releases attach prebuilt `dimvexa` binaries (macOS arm64/x86_64, Linux musl x86_64/aarch64, Windows x86_64 as a zip and as a loose `dimvexa.exe`) and a generated Homebrew formula (`dimvexa.rb`). Homebrew install (`brew install welworx/tap/dimvexa`) works from the first release that includes them.

### Added (docs)

- ADR-013 (proposed): named, exact reference states for `psig`, `barg`, `Nm3` and `scf`. Known limitations KL-22 (standard volumes and gauge pressure are not in the table) and KL-23 (gauge to absolute needs the ambient pressure), pinned by tests.

### Added (data version 11)

- Units: poise `P` and stokes `St` (CGS viscosity; NIST SP 811 Appendix B.8), with the SI prefixes (`cP`, `cSt`). New groups `dynamic_viscosity` and `kinematic_viscosity`. Converting between them is refused: it needs a density.

### Changed (data version 10)

- Unit table: citation strings corrected against the primary texts (BIPM table and chapter numbers, UK Weights and Measures Act parts, NIST Handbook 44 for relations SP 811 does not state); unverifiable secondary citations (DIN 66036, Mendenhall Order, 4th CGPM) dropped. No factor changed. See `docs/source-verification.md`.

### Changed

- Workspace version bumped to 0.1.2.
- Python binding: a contiguous `float64` array is converted through the core slice loop instead
  of an element-by-element `ndarray` iterator (the output keeps the input's C or Fortran order),
  and the release profile uses LTO. Results are bit-identical to the scalar path.
- WASM binding: `applyBatch` converts the copy it already receives in WASM memory instead of
  making a second one. Same results.
- Benchmarks: the WASM runner has an `inplace` mode (`applyInPlace` on one reused array).

### Added

- Benchmarks: runner for the Python binding (`benchmarks/python/run_dimvexa_py.py`), included in `benchmarks/run_all.sh` together with the WASM runner; comparison run 2 (`docs/benchmarks/comparison-run-2.md`); Dimvexa bars are orange in the charts.

- Python binding in `bindings/python` (PyO3 + maturin, `abi3`, NumPy arrays): `convert`, `conversion`,
  `quantity`, `units`, `unit_info`, and `DimvexaError` with the stable `code`, `suggestions` and
  `candidates`. Separate workspace, not part of `cargo xtask ci`. ADR-012; status and CI plan in
  `docs/python-binding.md`.
- WASM binding `bindings/wasm` (own workspace, wasm-bindgen; ADR-011): `convert`, `convertExact`, `convertQuantity`, `addQuantities`, `DimvexaConversion` with batch methods, `DimvexaError` with stable codes. `benchmarks/node/run_dimvexa_wasm.js` runs it through the Node comparison corpus.
- About 40 more units: angle (`rad`, `deg`, `arcmin`, `arcsec`, `grad`; pi as a fraction, KL-19), time (`week`, `yr_julian`, `yr_common`), area (`ha`, `acre_int`,
  `acre_us_survey`), speed (`kn`), length (`au`, `ly`, `angstrom`), mass (`grain`, `carat`), force
  and energy (`kgf`, `dyn`, `erg`), radiation and light (`Bq`, `Gy`, `Sv`, `lm`, `lx`, `kat`) and
  volume (`fl_oz_us`, `fl_oz_imp`, `cup_us`, `qt_us`, `qt_imp`, `tbsp_us`, `tsp_us`). The bare
  names `yr`, `year`, `acre`, `qt`, `cup`, `tbsp` and `tsp` are refused as ambiguous; `fl_oz_us`
  and `fl_oz_imp` are now candidates of `oz`. New groups: illuminance, catalytic_activity,
  absorbed_dose.
- ADR-010: pi as 245850922/78256779 for the angle units; `eV` and `Da` are not added yet because
  their factors do not fit the exact `i128` arithmetic (options written down).
- README: an "Angles and pi: limitations" section, `examples/configs/angle.toml` (your own `pi`
  and `turn`), and KL-20 and KL-21.
- README: a "Combining units" section (`m3/s` to `L/d` and friends) and what is left out on purpose.
- M0 bootstrap: workspace, lints, CI, community files, licences.
- `dimvexa-core`: `Dim`, `Ratio`, `Error`, `Kind`, `Shape`, parser, `Registry`, `Conversion`, `Quantity`.
- `dimvexa-data`: seed table of about 60 units with sources and golden vectors.
- `dimvexa-cli`: `convert` with `--exact` and `--json`.
- `dimvexa-cli`: `dimvexa units` lists the supported units grouped by quantity (length, mass,
  volume, pressure, ...) with kind, exactness, prefixes, aliases and source, plus the refused
  ambiguous symbols and their candidates. `units --groups` lists only the groups, `units GROUP`
  one group, `units UNIT` the details of one unit (also aliases, `km`, `kW.h`) with its exact
  factor and offset. All with `--json` (schema `dimvexa.units/1` in `docs/schemas/`, errors
  included).
- `xtask validate-data`.
- `xtask bench-check`: regression guard for the hot-path benchmark rows (scalar apply,
  `apply_slice`, `apply_in_place`, `apply_exact_f64`) against `docs/benchmarks/baseline-m0.tsv`.
- ADR-001 to ADR-008, benchmark report for M0.
- The config layer (`--config`, `dimvexa-config`) is marked beta in the README, the crate docs,
  the CLI help and ADR-009. A property test (`config_invariant`) checks that applying a config
  never changes what an existing name means and never hides a prefixed name.
- `docs/known-limitations.md`: limitations we accept for now (KL-n), pinned by tests.
- ADR-009: user config files with name mappings, extra units and caller-supplied bridge
  constants such as a density. Accepted for `[map]`, density bridges and `[[unit]]`.
- `--config FILE` (repeatable): your own names for units in `[map]`, e.g. `mt = "tonne"`, and
  `[[bridge]]` densities for mass to volume (`--bridge NAME`, e.g. litres of water to kilograms
  with a density you state, its conditions and its source; the result is `measured`, the
  assumption is printed and recorded in the JSON `bridge`) and `[[unit]]` for your own units as
  an exact multiple of an existing one (`bbl_oil` = 42 `gal_us`, with source and exactness; they
  never take an existing name; `units` marks them and the JSON has an `origin`). Examples:
  `examples/configs/water.toml`, `examples/configs/oil.toml`.
  The new `dimvexa-config` crate holds `Config` and `apply`; the core only gains
  `Registry::add_alias` (plus the read-only helpers `Registry::name_is_free` and
  `Registry::prefix_clash`). A prefix on an ambiguous name now stays ambiguous when another
  reading exists. Config files are regular files of at most 1 MiB. JSON output gains `config` (files and hashes) and `bridge`;
  `dimvexa.units/1` gains `config`, `mappings`, `bridges`, a per-unit `origin` and, for a
  queried name of yours, `mapping`.
- `Conversion::apply_exact_f64`: the correctly rounded `f64` of the exact result (0 ulp), with
  a test that proves the rounding against both neighbours.
- `docs/precision.md`: ulps, the guarantee (linear at most 1 ulp, affine at most 2 ulp),
  behaviour near zero points and for NaN, infinities, signed zero and subnormals, and when to
  use the exact path. The bound is stated on every public conversion method.
- Aliases for the temperature-difference units (`ΔK`, `Δ°F`, `Δ°R`; `Δ°C` existed) and
  golden vectors for K as an interval inside compound units.
- `cargo xtask ci`: one local command that runs what CI runs (fmt, clippy, tests, doc tests,
  docs, data validation, package check, example); a `ci` build profile.
- CI workflows rewritten: least-privilege permissions, concurrency, timeouts, `merge_group`,
  `--locked`, an MSRV job, a nightly advisory job with a pinned cargo-deny, an aggregate
  `ci-success` job, SHA-pinned actions (see `docs/ci-pinning.md`), and PR-title and DCO checks
  that use no third-party action.
- Issue forms (bug, feature, unit request) with a security contact link, a new pull request
  template, `AGENTS.md`, `CLAUDE.md`, a private-reporting `SECURITY.md`, a `Citing` section.
- `Error::suggestions()`; kind and offset errors now name the delta unit to use (for example
  `20 degC + 5 K` suggests `delta_K`). The CLI JSON error has a `suggestions` field.

### Changed

- The unit tables moved from `data/` to `crates/dimvexa-data/data/` so the published crate is
  self-contained. Data version 2.
- The differential test is a hard-failing check of the documented bounds (it previously
  tolerated the affine case through a term-relative allowance).
- Owner placeholders replaced (GitHub handle, repository URL, citation authors).
- `mt` is now an ambiguous symbol (SI milli-tonne = 1 kg versus the trade abbreviation for metric
  ton = 1000 kg): it used to convert silently as milli-tonne. Use `tonne` (or `t`) for the metric
  ton and `mtonne` for the milli-tonne. Data version 3.

### Fixed

- `30 °C - 20 °C` printed the unit `delta_°C`, which does not parse; the difference unit is now
  looked up in the registry (`delta_degC`).
- PLAN cookbook text said `20 degC + 5 K` works; it is an error, `20 degC + 5 delta_K` works.
