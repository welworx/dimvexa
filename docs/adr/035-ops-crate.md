# ADR-035: The operations behind the commands live once, in `dimvexa-ops`; the CLI and the MCP server call it

Status: Accepted (confirmed by the owner, 2026-12-02)

## Context

`dimvexa-cli` held, in its command modules, the logic and the JSON documents of five commands
(`convert`, `calc`, `units`, `configs`, `constants`): parsing the value and the units, the
density fallback, the decimal, the exactness, the sources, the evaluation of an equation, the
unit detail, and the objects of schemas `dimvexa.convert/3`, `dimvexa.calc/1`, `dimvexa.units/5`,
`dimvexa.configs/3` and `dimvexa.constants/1`. They were private, took the CLI's argument types
and read config files from disk.

The MCP server (ADR-034) needs the same operations: a model converts, calculates, looks a unit up
and reads a config. A first version of `dimvexa-mcp` wrote the convert steps a second time and
relied on a test that compared its output with the CLI's. The owner rejected that as a rule
(2026-12-02): logic is never written twice; when a second consumer needs it, it moves into one
shared crate in the same change. `dimvexa-mcp` cannot depend on `dimvexa-cli`, because the
`dimvexa mcp` subcommand makes `dimvexa-cli` depend on `dimvexa-mcp`.

## Decision

1. **A new crate `dimvexa-ops`** holds each operation once: `convert` (compute, decimal,
   exactness, sources, hints, the `dimvexa.convert/3` object), `calc` (evaluate, the
   `dimvexa.calc/1` object), `units` (groups, listing, detail, search, their objects), `configs`
   and `constants` (their objects), `version`, `load` (configs from text or by shipped name) and
   `json` (escaping, `schema_id`, the error object). It depends on `dimvexa`, `dimvexa-calc` and
   `dimvexa-config`, has no conversion logic of its own and **reads no file**.
2. **The front ends keep only what is theirs.** `dimvexa-cli` parses arguments, reads config
   files and passes the text on, prints text, colours it, and words a failure with its own option
   names. `dimvexa-mcp` checks tool arguments, chooses how much to say and words a failure for a
   model. Neither builds the JSON document of an operation; the one exception is a document
   that exists only to be read by a model (`dimvexa.mcp-convert/1`, `dimvexa.mcp-batch/1`), which
   `dimvexa-mcp` lays out from facts `dimvexa-ops` computes. A fact about a failure (`Hint`,
   `FailureAt`, `Refusal`) is detected in `dimvexa-ops` and worded by each front end.
3. **One list of schema ids.** `SCHEMAS` (the table of ids and versions), `schema_id` and the `version` document are in `dimvexa-ops`;
   `cargo xtask check-docs` reads them there (and `xtask` calls it, so the list
   exists once). New schemas: `dimvexa.version/1`, `dimvexa.mcp-convert/1`, `dimvexa.mcp-batch/1`,
   `dimvexa.mcp-find/1`, `dimvexa.mcp-validate/1`, each with a file in `docs/schemas/`.
4. **No change of output.** The move changes no byte the CLI prints: the CLI tests and their
   snapshots are the guard and were not edited.
5. **Publishing.** `dimvexa-ops` is a normal crate that `dimvexa-cli` depends on: it is in the
   publish order of `release.yml` before `dimvexa-cli`, and its first version is published by
   hand with a trusted publisher set up by the owner, as for `dimvexa-calc` and `dimvexa-units`
   (`docs/releasing.md`).

## Consequences

A new front end (the MCP server now, a language binding later) calls the same functions and
cannot disagree with the CLI. A change to a document or to a rule is made in one place and shows
in both. The cost is one more crate in the publish chain and a public API to keep stable
(beta until the owner confirms it): the functions are public so that two crates can share them.
`dimvexa-ops` is not re-exported by the `dimvexa` facade. Forbidden by this ADR: a JSON document
of an operation, or a step of one, written in a front end; a file read in `dimvexa-ops`.
