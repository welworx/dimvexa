# ADR-034: An MCP server for LLM clients: a `dimvexa-mcp` crate, read-only, config per call

Status: Accepted (confirmed by the owner, 2026-12-02)

## Context

LLMs convert units badly: they guess, round and mix up `gal_us` and `gal_imp`. Dimvexa refuses to
guess (ADR-001, ADR-006), which is exactly what a model needs from a tool. The Model Context
Protocol (MCP) is how current LLM clients (Claude Desktop, Claude Code, editors) call such a tool.

The workspace has no third-party dependency and builds offline (ADR-003), and library code is
panic-free (`panic-free` skill). The CLI already prints stable JSON (`dimvexa.convert/3`) and
stable error codes, with `candidates` for an ambiguous symbol. Most of what a model needs is a
thin wrapper around that, shaped for a reader who pays per token and cannot be trusted to
read a long object carefully.

SolidCraft (an open-source Rust CAD program) ships an MCP server and is a useful comparison: a
hand-written JSON-RPC 2.0 loop over stdio with only `serde_json` as a dependency, JSON-Schema
checked arguments, tool failures as results with `isError`, read-only tools annotated with
`readOnlyHint`, and a small default tool list because every listed tool costs tokens on every
conversation.

## Decision

1. **A new crate `dimvexa-mcp`** holds the protocol, the tools and the JSON reader. It has no
   conversion logic of its own: it calls `dimvexa-ops` (ADR-035), the same functions as the CLI,
   so the two cannot disagree. A document that belongs to an operation is built in
   `dimvexa-ops` (`dimvexa.convert/3`, `calc/1`, `units/5`, `configs/3`, `mcp-find/1`,
   `mcp-validate/1`, `version/1`). The two that exist only to be read by a model,
   `dimvexa.mcp-convert/1` and `dimvexa.mcp-batch/1`, are laid out here from facts that
   `dimvexa-ops` computes (the decimal and its kind, the exactness, the sources). Its entry point takes a reader and a writer, so it is tested without a
   process. The `dimvexa mcp` subcommand of `dimvexa-cli` only wires standard input and
   output to it (OPEN 1).
2. **No dependency.** The JSON reader is written for this crate (`json.rs`): strict (no trailing
   commas, no duplicate keys, no lone surrogates, no control characters in strings), with caps
   on depth (32), members of an object (256), items of an array (10 000), the length of a number
   (64 characters) and of a line (1 MiB). It keeps a number as its source text, so no value
   passes through `f64`. `serde_json` was considered and rejected: a first dependency with a
   large tree, against ADR-003. It is covered by hostile-input tests
   (`crates/dimvexa-testkit/tests/hostile_inputs.rs`, `crates/dimvexa-mcp/tests/protocol.rs`); a
   fuzz target (`fuzz/`) is still to be added.
3. **Transport: stdio**, one JSON-RPC 2.0 message per line, protocol version 2025-06-18 (older
   2025-03-26 and 2024-11-05 are answered with the version the client asked for). Batches are not
   supported (removed from the protocol in 2025-06-18). A Streamable HTTP transport is out of
   scope for now; if added it binds to loopback by default, requires a token, checks `Host` and
   `Origin` (`--allowed-host` behind a proxy), and keeps **one state object per
   `Mcp-Session-Id`, never shared between sessions**.
4. **Every tool is read-only** and says so (`readOnlyHint: true`, `idempotentHint: true`,
   `destructiveHint: false`, `openWorldHint: false`). The server reads no file and writes none.
   It does not edit the unit tables (rule 3 of AGENTS.md: a unit needs a primary source and a
   reviewed vector), does not run `update` (ADR-015) and offers no equation of state (ADR-001).
5. **A config lives for one call.** `convert` takes `profiles` (names of shipped configs, which
   are compiled in), `density` (a number such as `998.2067kg/m3`, or the name of a constant),
   and `config` (TOML text in the ADR-009/ADR-014 format, at most 64 KiB, origin `inline`). All
   are applied to a fresh registry that is dropped when the call ends. Nothing is stored, no
   path is accepted (a profile name that is not a shipped name is an error, never a file), and
   the shared tables are never changed. Every result echoes the configs used (origin and hash),
   the density and any replaced entry, and the result says `measured` when the number is the
   caller's. There is no session-level `set_config` in this version.
6. **Results are shaped for a model.** `detail` selects the size:
   `result` (one line, `18.92705892 L`), `compact` (the default: a small JSON object) or `full`
   (the unchanged `dimvexa.convert/3` object). The compact object has its own versioned schema,
   `dimvexa.mcp-convert/1` (`docs/schemas/dimvexa.mcp-convert-1.schema.json`), under the rules
   of the `api-change` skill. `result` mode never hides an assumption: when the result is not
   `defined`, or a config, density or replaced entry was used, or the decimal is rounded, the
   line ends with a marker, `[measured; density water_25C 998.2067 kg/m3]`. Errors are always
   the compact error object (the `full` error is the `dimvexa.convert/3` one) and a failed tool
   call has `isError: true`; JSON-RPC errors are for protocol problems only (-32700, -32600,
   -32601, -32602).
7. **Free-text hints, no profile contract.** An ambiguous symbol lists its `candidates` (ids)
   and a `hint` in plain words that names each candidate. A hint is free text and may change
   between releases; only `code`, `candidates` and `suggestions` are part of the schema.
8. **The server tells the model how to use it** in the `instructions` field of the `initialize`
   result: never do the arithmetic yourself, pass numbers as strings or JSON numbers, ask the user
   when a symbol is ambiguous, report the assumptions that came back, never invent a source.

Tools, all read-only: `convert` (one value), `convert_batch` (up to 1000 items under one config,
a failed item reported in its place), `find_unit` (search by id, symbol, alias, name or group),
`describe_unit` (`dimvexa.units/5`), `list_profiles` (`dimvexa.configs/3`), `validate_config`
(`dimvexa.mcp-validate/1`), `calc` (`dimvexa.calc/1`) and `version` (`dimvexa.version/1`). The
documents of the CLI are returned as they are; the new ones (`dimvexa.mcp-convert/1`,
`dimvexa.mcp-batch/1`, `dimvexa.mcp-find/1`, `dimvexa.mcp-validate/1`, `dimvexa.version/1`) have
files in `docs/schemas/`. `profiles`, `density` and `config` are arguments of the tools that
need a vocabulary (`convert`, `convert_batch`, `find_unit`, `describe_unit`, `calc`; `profiles`
also of `validate_config`).

Confirmed by the requester in conversation on 2026-12-02, and accepted with the ADR by the owner
the same day: a documented, versioned compact schema; free-text hints; the `result`
detail level with its marker; stdio first; no session-level config; `calc` in scope; the
hand-written JSON reader.

## Open sub-decisions

The ADR is accepted. OPEN 1 to 3 are decided (below). OPEN 4 keeps its recommendation (no cache)
until a measurement says otherwise, and OPEN 5 (an HTTP transport) is not built and not decided:
accepting the ADR does not decide them.

* **OPEN 1: resolved.** `dimvexa mcp` is a subcommand of `dimvexa-cli` that hands standard input
  and output to `dimvexa_mcp::serve` (the requester confirmed it on 2026-12-02). It takes no
  arguments and no options: a config is part of a call to a tool. It has its own help page, a
  section of the guide and a test over a real pipe. `dimvexa-mcp` is a normal crate that
  `dimvexa-cli` depends on, so it is published before it (`release.yml`, `docs/releasing.md`).
* **OPEN 2: decided**, no longer open: the hand-written reader (point 2). The number is kept
  so the references to it stay valid.
* **OPEN 3: resolved.** The convert flow is not written twice: it moved into `dimvexa-ops`
  (ADR-035) and both front ends call it. The comparison test is gone because nothing is left to
  compare. The number is kept so the references to it stay valid.
* **OPEN 4: cost of a fresh registry per call.** `dimvexa::registry()` builds the table on
  every call. Measured in the test run of this change (debug build, not a benchmark): the protocol tests, about
  25 conversions each with a fresh registry, take 0.01 s in all, so the cost is small. Recommended: keep it as it is, and re-measure with `cargo xtask bench-impact` only if a
  hot path changes. A cache would be a second place where a config could leak between calls.
* **OPEN 5: HTTP transport**, if hosting is wanted (behind a reverse proxy; see point 3).

## Consequences

An LLM client gets exact, cited conversions and loud errors it can act on, at a small token cost,
and can bring its own vocabulary or density for one call without a file on disk. The tool
descriptions are an API: they are tested like one. The cost is a new crate, a parser to maintain (point 2) and the wording of error hints for a
model, which is the one thing written in this crate (the facts behind a hint are in
`dimvexa-ops`). Forbidden by this ADR: a tool that writes a file, edits the tables, updates the binary
or derives a number from an equation of state; a config that survives its call; any state shared
between sessions.
