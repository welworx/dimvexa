# Refactor plan: no Rust file above 1000 lines (release 0.14.0)

Why: the review of 0.13.0 found six results that were wrong only when operations were combined.
The rules behind them (what is a temperature point, what is approximate, which kinds convert)
were spread over files of 1800 to 5000 lines, so no single place stated a rule. The limit is
enforced by `cargo xtask check-size`; `docs/size-baseline.txt` lists the seven files above it,
each with a ceiling that only goes down. This plan says how they are split and in which order.

## Rules for every step

1. **No behaviour change.** A split moves code and nothing else: no renamed public item, no new
   logic, no edited test. The public API (`cargo doc`, the doc tests) and every snapshot stay
   byte-identical. A bug found on the way gets its own commit with a regression test first.
2. **One file per commit**, in this order: tests first (cheap, safe), then the library files from
   the leaves up. `cargo xtask ci` exits 0 on every commit, so any commit can be reverted alone.
3. **Split by concern, not by line count.** The unit of a module is one rule or one policy. A
   child module sees the private items of its parent, so `impl Ratio` may be spread over several
   files without widening any visibility. New visibility is `pub(crate)` at most.
4. **Hot paths are measured.** `dimvexa-core/src/` is on the benchmark list: after a core step run
   `cargo xtask bench-impact` and report it. A move should show noise only; an inlining change
   (a function that was in the same module and is now `pub(crate)` in another) is a finding.
5. **Docs and paths.** Five files name `crates/dimvexa-cli/tests/cli.rs`; `cargo xtask check-docs`
   finds the rest. Update them in the same commit.
6. Lower the ceiling in `docs/size-baseline.txt` with each step and delete the line when the
   file is within 1000. The last step leaves the baseline empty and the limit is simply the rule.
7. Long runs go through `scripts/dev/bg.sh` (`docs/operating-rules.md`).

## Order and target layout

| # | File (lines) | Becomes | Notes |
|---|---|---|---|
| 1 | `dimvexa-calc/tests/math.rs` (1402) | `tests/math/` as separate test files by group: `arithmetic`, `roots`, `extremes`, `logs`, `trig`, `prefixes`; shared helpers in `tests/support/` | Each test file is its own binary: keep shared `reg()` and `n()` in `support`. |
| 2 | `dimvexa-cli/tests/cli.rs` (5083) | one test file per command: `convert`, `calc` (46 tests), `units`, `configs`, `constants`, `help`, `mcp`, `docs` (guide, readme, known-limitations); `tests/support/` already holds `json.rs` | Snapshot names must not change. The 165 tests are counted before and after: the number is the check. |
| 3 | `dimvexa-core/src/registry.rs` (1105) | `registry/mod.rs` (type, `register`, lookup), `resolve.rs` (`resolve`, `resolve_symbol`, `split_prefixed`, `parse`), `suggest.rs` (suggestions, `out_of_scope`), `tests.rs` | Smallest library split, a first test of rule 4. |
| 4 | `dimvexa-core/src/ratio.rs` (1836) | `ratio/mod.rs` (type, constructors, accessors), `arith.rs` (`checked_*`, `cmp`, `eq`), `exponent.rs` (powers of ten and pi, `folded`), `float.rs` (`to_f64`, `from_f64`), `parse.rs` (`parse_*`, decimals), `format.rs` (`Display`, `to_decimal`, `symbolic`), `tests.rs` | The in-file `mod tests` is 650 lines on its own. |
| 5 | `dimvexa-calc/src/formula.rs` (1590) | `formula/mod.rs` (public type), `lexer.rs` (`normalise`, `lex`, `scan_*`), `parser.rs` (`Parser`), `functions.rs` (the `IMPLEMENTED` table and the call dispatch) | The lexer has no dependency on the parser: split it first. |
| 6 | `dimvexa-config/src/lib.rs` (2044) | `parse.rs` (TOML subset), `unit.rs` (`finish_unit`, `define_unit`, autoprefix), `constant.rs`, `density.rs`, `bundled.rs`, `apply.rs` (`apply`, `load`, `Loaded`); `lib.rs` keeps only the public re-exports | `Config`, `ConfigUnit` and `Applied` are public: re-export them from the same paths. |
| 7 | `dimvexa-calc/src/math.rs` (2325) | `math/mod.rs` (`Math`), `number.rs` (`Approx`, `Number`, `Si`), `arithmetic.rs`, `convert.rs`, `roots.rs`, `extremes.rs` (min, max), `whole.rs`, `prefixes.rs`, `logs.rs`, `trig.rs`, `hyperbolic.rs`, `helpers.rs` | Last and largest: it contains the approximation rules of ADR-029. Done after step 8's `approx` module exists, so the rule moves once. |
| 8 | new, from the review | `dimvexa-core/src/kind_rules.rs`: one function for "may a unit of kind A convert to a unit of kind B" (used by `Conversion::between`, `Calc` and `Math`) and one for the kind of a product or quotient (`composed_kind`) | The only step that is not a pure move. It is a refactor with the regression tests of 0.13.1 (`crates/dimvexa-cli/tests/composition.rs`) as its safety net. Add a property test: for generated unit expressions, `convert` agrees with `calc` on whether a result is a temperature point. |

Steps 1 to 3 can land in 0.14.0-alpha form without any library risk. Steps 4 to 7 change library
files, step 8 changes semantics' placement, so it comes with its own changelog entry.

## Gates per step

- `cargo xtask ci` (includes `size`, `msrv`, clippy `-D warnings`, doc tests, `check-docs`).
- `typos` and `taplo fmt --check`; `scripts/validate-schemas.py` when `dimvexa-ops` or `dimvexa-mcp` moved.
- `cargo xtask bench-impact` for steps 3 and 4 (hot path), pasted into the commit message.
- Python and WASM suites (CI job `bindings`) once at the end of steps 4 and 7.
- Before and after: `cargo test --workspace -- --list | grep -c ': test'` is identical.

## Done when

- `docs/size-baseline.txt` has no entries and `check-size` passes with the plain limit.
- Each rule of the review has one home: kinds in `kind_rules.rs`, approximation in `math/number.rs`
  (`Approx` and `Number`), affine arithmetic in `dimvexa-calc/src/lib.rs` (`offset_arithmetic`, to be
  moved to `dimvexa-calc/src/affine.rs` in step 8).
- Out of scope here, and listed in the review: independent numerical references in `extras/`, a
  cross-interface conformance corpus, machine-readable provenance, UCUM and new features. They
  come after this plan, in 0.15.
