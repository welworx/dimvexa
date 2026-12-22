---
name: api-change
description: Use when changing a public item, an error code, the CLI output or the JSON schema.
---

# Changing the public API

* Semver: the crate is 0.x, but treat breaking changes as such. Enums that may grow are
  `#[non_exhaustive]`. Removing or renaming an error code or a JSON field is breaking;
  adding a JSON field is allowed within the current schema version (`dimvexa.convert/3`, `dimvexa.calc/1`, `dimvexa.units/5`, `dimvexa.configs/3`, `dimvexa.constants/1`, `dimvexa.version/1`, `dimvexa.mcp-convert/1`, `dimvexa.mcp-batch/1`, `dimvexa.mcp-find/1`, `dimvexa.mcp-validate/1`, `docs/schemas/`); removing or renaming one needs a new version and a new schema file. Error codes live
  in `Error::ALL_CODES` and are tested in `crates/dimvexa-cli/tests/cli_errors.rs`.
* Every public item has rustdoc (`missing_docs` is denied) and a compiling example; a public
  conversion API states its accuracy guarantee (`docs/precision.md`). Enforced by
  `cargo xtask ci docs doctest`.
* The CLI holds no conversion logic: it calls the library and `dimvexa-ops` (`crates/dimvexa-cli/src/`, one module per command). A JSON document is written once, in `crates/dimvexa-ops/src/` (ADR-035), and printed by both the CLI and the MCP server.
  Update the snapshots deliberately (see the `tests` skill).
* Update the CLI help in the same change: the overview and the page of the command concerned
  (`HELP`, `HELP_CONVERT`, `HELP_UNITS`, `HELP_CONFIGS`, `HELP_CONSTANTS`, `HELP_UPDATE`, `HELP_MCP`), with working examples, in
  at most 80 columns. A new command gets its own page and an entry in `HELP_PAGES` in `cli_help.rs`.
* Update `CHANGELOG.md` (Added, Changed, Fixed) and the docs that mention the item.
* Once a release exists, run `cargo semver-checks` against it; before that, review the diff of
  the public items by hand.
* A change of policy (ambiguity, exactness, scope) needs an ADR (`adr` skill).
* Renaming or removing a JSON field means a new schema version in the same change: bump
  the table `SCHEMAS` in `crates/dimvexa-ops/src/json.rs` (the one list behind `schema_id`, the `version` document and `check-docs`), add `docs/schemas/dimvexa.<cmd>-N.schema.json`
  (keep the old file), update the `--help` text, the version strings in `AGENTS.md` and this
  skill, `crates/dimvexa-cli/tests/support/json.rs` and the `cli_*.rs` tests, regenerate the snapshots
  (`DIMVEXA_UPDATE_SNAPSHOTS=1 cargo test -p dimvexa-cli`, then read the diff) and the guide's
  examples. Record the decision in an ADR (ADR-017 is the model).
* Library code must build on the MSRV (1.85): no let chains, no newer std APIs. `cargo xtask ci
  msrv` checks it.

## Red flags

| Thought | Do instead |
|---|---|
| "Renaming this JSON field is harmless" | Removing or renaming is breaking: new schema version, new file under `docs/schemas/`, ADR. |
| "I added a field, so I bump the schema" | Adding a field stays in the current version; do not bump. |
| "The snapshot diff is just formatting, regenerate" | Read the diff line by line before committing the snapshots. |
| "The help text can wait for a follow-up" | Help, `Examples:`, `docs/guide.md` and `CHANGELOG.md` change in the same commit. |
| "Schema versions, I will copy them from memory" | `cargo xtask check-docs` fails when `AGENTS.md` or this skill differs from the CLI. |
| "I will remove an error code, nobody uses it" | `Error::ALL_CODES` is a stable contract; removal is breaking. |
