# Refactor plan: no Rust file above 1000 lines (release 0.14.0)

Why: the review of 0.13.0 found six results that were wrong only when operations were combined.
The rules behind them (what is a temperature point, what is approximate, which kinds convert)
were spread over files of 1800 to 5000 lines, so no single place stated a rule. The limit is
enforced by `cargo xtask check-size`; `docs/size-baseline.txt` lists the files above it,
each with a ceiling equal to its length that must be lowered whenever the file shrinks. This plan
says how they are split and in which order. An independent review of the first version of this
plan (an Opus agent reading the code) corrected rules 3, 5 and 8 and the order; those fixes are in.

## Rules for every step

1. **No behaviour change.** A split moves code and nothing else: no renamed public item, no new
   logic, no edited test. The public API (`cargo doc`, the doc tests) and every snapshot stay
   byte-identical (except that rustdoc may list the methods of a type split across child
   modules in a different order). A bug found on the way gets its own commit with a regression test first.
2. **One file per commit**, in the order of the table: tests first, then library files from the
   leaves up. `cargo xtask ci` exits 0 on every commit, so any commit can be reverted alone.
3. **Split by concern, not by line count, and plan the visibility.** A child module sees the
   private items of its *parent*, but a parent or a sibling does not see a child's. So the shared
   types stay in `mod.rs` (the parent), and a helper used by two children becomes `pub(super)`.
   Each step lists the items whose visibility changes; nothing becomes `pub` unless the step
   is an API change with the `api-change` skill. The `unreachable_pub` and
   `module_name_repetitions` lints decide the exact form: check them in the first commit of a step.
4. **Hot paths are measured.** `dimvexa-core/src/` (and `dimvexa/benches`) is a hot path: after a
   core step run `cargo xtask bench-impact` and paste it into the commit message (the pre-commit
   hook asks for it). A pure move shows noise only; a function that was inlined in one module and
   is now `pub(super)` in another is a finding.
5. **Docs and paths.** `cargo xtask check-docs` checks only `AGENTS.md`, `CONTRIBUTING.md`,
   `CLAUDE.md` and the skills. These name the files by path and are updated by hand in the same
   commit: `crates/dimvexa-cli/tests/cli.rs` (5 files), `docs/how-numbers-work.md` (lines 482, 486,
   496: `ratio.rs`, `math.rs`, `calc/tests/math.rs`), `docs/engineering-survey.md:9`
   (`formula.rs`), `docs/guide.md:6`. Find the rest with `grep -rn '<old path>' --include=*.md .`.
6. Set the ceiling in `docs/size-baseline.txt` to the new length with each step (it fails
   otherwise) and delete the line when the file is within 1000. The last step leaves the baseline
   empty and the limit is simply the rule.
7. Long runs go through `scripts/dev/bg.sh` (`docs/operating-rules.md`). The test count is the
   check of a test split: `cargo test --workspace -- --list 2>/dev/null | grep -c ': test$'` is
   identical before and after (150 `#[test]` in `cli.rs` today, 6 more in `composition.rs`).

## Order and target layout

| # | File (lines) | Becomes | Visibility and placement notes |
|---|---|---|---|
| 1 | `dimvexa-calc/tests/math.rs` (1402) | top-level test files `tests/math_arithmetic.rs`, `math_roots.rs`, `math_extremes.rs`, `math_logs.rs`, `math_trig.rs`, `math_prefixes.rs`, with `tests/support/mod.rs` for `reg()` and `n()` | Cargo builds only `tests/*.rs` and `tests/<dir>/main.rs`, so a `tests/math/arithmetic.rs` would silently not run. Each new binary repeats the `#![allow(clippy::...)]` header of the old file, and `support` carries `#![allow(dead_code)]` (a binary that uses only part of it must not fail `-D warnings`). |
| 2 | `dimvexa-cli/tests/cli.rs` (5083) | one test file per command: `cli_convert.rs`, `cli_calc.rs` (46 tests), `cli_units.rs`, `cli_configs.rs`, `cli_constants.rs`, `cli_help.rs`, `cli_mcp.rs`, `cli_docs.rs` (guide, readme, known limitations), `cli_errors.rs` (`every_error_code_has_a_cli_test` covers all commands, so it gets its own file); the helpers (`dimvexa`, `snapshot`, `stable`, `Run`) go to `tests/support/mod.rs` next to `json.rs` | Snapshot files keep their names (paths use `CARGO_MANIFEST_DIR`). Update the five docs that name `cli.rs`. Done: `cli_calc_units.rs` and `cli_densities.rs` were added, because `calc` and configs alone were still above 1000 lines, and `cli_update.rs` for the command this list left out. |
| 3 | `dimvexa-core/src/registry.rs` (1105) | `registry/mod.rs` (`Registry`, `new`, `register`, `get`, `units`, `units_of`, `name_is_free`, `prefix_clash`, `add_alias`, `declare_ambiguous`, `UnitSpelling`, `kinds_compatible`), `resolve.rs` (`split_prefixed`, `resolve_symbol`, `resolve`, `resolve_factor`, `parse`, `parse_as`, `unit_expr`), `suggest.rs` (`suggestions`, `out_of_scope`, the gas-volume and gauge lists), `quantity.rs` (`conversion`, `quantity`, `quantity_with`, `finish_quantity`), `tests.rs` | `suggestions`, `out_of_scope` and `unit_expr` are called by `resolve_symbol`: `pub(super)`. The `registry` path stays public through the existing `pub use`. Done: no `suggest.rs`. `out_of_scope` and its lists already live in `out_of_scope.rs` since 0.13.1, so `suggestions` sits in `resolve.rs` beside its only caller, and no visibility changes. |
| 4 | `dimvexa-core/src/ratio.rs` (1836) | `ratio/mod.rs` (`Ratio`, constructors, accessors, `gcd`, error helpers), `arith.rs` (`checked_*`, `mul_fraction`, `compare_aligned`), `exponent.rs` (`folded`, `strip_tens`, `times_ten_to`, `symbolic`), `float.rs` (`to_f64`, `from_f64`), `parse.rs` (`scan_decimal`, `parse_*`, `parse_prefix`, `FromStr`), `format.rs` (`Display`, `to_decimal`, `to_fraction_string`), `tests.rs` (650 lines) | `pow10` (parsing) is used by `folded` and `mul_fraction`: it lives in `mod.rs` as `pub(super)`. `mul_fraction` (arith) is used by `folded` (exponent): `pub(super)`. The struct keeps its private fields in `mod.rs`, so every child can build one. Done: `symbolic` is in `format.rs` beside its two callers. `pow10`, `gcd` and the error helpers stay private in `mod.rs` (children see them); `mul_fraction`, `strip_tens` and `times_ten_to` are `pub(super)`. |
| 5 | `dimvexa-calc/src/formula.rs` (1590) | `formula/mod.rs` (`Formula`, `CalcStep`, `CalcError`, limits), `lexer.rs` (`Tok`, `normalise`, `lex`, `scan_*`, `number_over_quantity`), `parser.rs` (`Parser`, its `impl`), `functions.rs` (`IMPLEMENTED`, `function_list`, `implemented_names`) | `Tok` is used by the lexer, the parser and `Formula::names_after_numbers`: defined in `lexer.rs`, `pub(super)`. `Parser { .. }` is built with a literal inside `Formula`: give it a `pub(super) fn new` or keep its fields `pub(super)`. Done: the fields are `pub(super)`; `parse_error` and `next` stay private in `mod.rs`, which `lexer.rs` and `parser.rs` both see. |
| 6 | `dimvexa-config/src/lib.rs` (2044) | `parse.rs` (TOML subset: `Section`, `TableKind`, `Pending`, `section_header`, `split_entry`, `strip_comment`, `parse_key`, `parse_string`), `unit.rs` (`finish_unit`, `define_unit`, `check_autoprefix_below`), `constant.rs` (`Constant`, `finish_constant`, `value_text_of`, `decimal_parts`, `reject_builtin_constants`), `density.rs` (`Density`, `DensityError`, `Direction`), `bundled.rs` (a direct sibling of `lib.rs`, because its `include_str!("../configs/...")` paths are relative to the file), `apply.rs` (`Applied`, `Loaded`, `apply`, `load`, `replacements`, `upsert`, `at`, `fnv1a64`), `tests.rs` (413 lines); `lib.rs` keeps `Config`, `ConfigUnit`, `Mapping` and re-exports every public item (`Constant`, `Density`, `Bundled`, `BUNDLED`, `BUILT_IN`, `bundled`, `is_path`, `constants`, `reject_builtin_constants`, `apply`, `load`, `Applied`, `Loaded`, `DensityError`) under the same paths | `Config`'s private fields (`lib.rs:72-78`) are read by the children and stay in `lib.rs`, the parent. |
| 7 | new, from the review | the kind rules in one place: `Kind` already lives in `dimvexa-core/src/kind.rs`, and `Conversion::between` holds `angular_to_plain`. Add to `kind.rs` (not a new file): one function for "may a unit of kind A convert to a unit of kind B" and one for the kind of a product or quotient (today `UnitExpr::composed_kind`); both used by `Conversion::between`, `Calc` and `Math` | Not a pure move, and it is public API (`Calc` and `Math` are in another crate), so it needs the `api-change` skill and an ADR (new `Proposed`). A rule by kind alone cannot say "gauge pressure is a point": `barg_site` has `Kind::Plain` and an offset (`dimvexa-calc/src/lib.rs`, `has_offset`). The rule is therefore "point or difference" (kind and offset), and `offset_arithmetic` moves to `dimvexa-calc/src/affine.rs`. Touches `conversion.rs` (hot path): `bench-impact`. Safety net: `crates/dimvexa-cli/tests/composition.rs`, plus a new property test that `convert` and `calc` agree on whether a result is a temperature point. |
| 8 | `dimvexa-calc/src/math.rs` (2325) | `math/mod.rs` (`Math`, and the shared types `Approx`, `Number`, `Si` with their private fields), `arithmetic.rs`, `convert.rs`, `roots.rs`, `extremes.rs` (`min`, `max`, `DECISIVE`), `whole.rs`, `prefixes.rs`, `logs.rs`, `trig.rs`, `hyperbolic.rs`, `helpers.rs` | Last and largest, after step 7 so the kind rule moves once. `Approx` is built with a struct literal about 20 times across the groups, so it stays in `mod.rs` (children see its private fields). Helpers used across groups (`normalise`, `dimensionless`, `point_with`, `approx_of`, `linear_only`) go to `helpers.rs` as `pub(super)`. The approximation rule of ADR-029 ends up in `mod.rs` (`Approx`, `Number`) and `extremes.rs`. |

Steps 1 to 3 carry no library risk. Steps 4 to 6 are moves with visibility changes, step 7 is the
only change of semantics' placement and has its own changelog entry.

## Gates per step

- `cargo xtask ci` (includes `size`, `msrv`, clippy `-D warnings`, doc tests, `check-docs`).
- `typos` and `taplo fmt --check`; `scripts/validate-schemas.py` when `dimvexa-ops` or `dimvexa-mcp` moved.
- `cargo xtask bench-impact` for steps 3, 4 and 7 (hot path), pasted into the commit message.
- Python and WASM suites (CI job `bindings`) at the end of steps 4 and 8.
- The test count before and after (rule 7).

## Next in line

Files under the limit but close, which the next feature can push over: `dimvexa-mcp/src/convert.rs`
(959), `xtask/src/validate.rs` (939), `dimvexa-testkit/tests/config.rs` (934),
`dimvexa-cli/src/update.rs` (912). Split them when they are touched, not before.

## Done when

- `docs/size-baseline.txt` has no entries and `check-size` passes with the plain limit.
- Each rule of the review has one home: kinds in `kind.rs`, affine arithmetic in
  `dimvexa-calc/src/affine.rs`, approximation in `dimvexa-calc/src/math/mod.rs` and `extremes.rs`.
- Out of scope here, and listed in the review: independent numerical references in `extras/`, a
  cross-interface conformance corpus, machine-readable provenance, UCUM and new features. They
  come after this plan, in 0.15.
