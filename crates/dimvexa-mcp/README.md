<p align="center"><img src="https://raw.githubusercontent.com/welworx/dimvexa/main/docs/brand/icon-256.png" alt="Dimvexa" width="96" height="96"></p>

# dimvexa-mcp

**Beta.** An [MCP](https://modelcontextprotocol.io) server for [dimvexa](../../README.md):
exact, cited unit conversion for LLM clients, and the same loud failures. Design and limits:
[ADR-034](../../docs/adr/034-mcp-server.md).

* **Read-only.** No tool reads or writes a file, edits the unit tables or updates the binary.
* **Eight tools.** `convert`, `convert_batch`, `find_unit`, `describe_unit`, `list_profiles`,
  `validate_config`, `calc` and `version`.
* **No logic of its own.** The operations and their JSON documents are
  [`dimvexa-ops`](../dimvexa-ops/README.md), the same functions the command line uses
  (ADR-035). This crate checks the arguments of a call, chooses how much to say and words a
  failure for a model.
* **Config per call.** `profiles` (shipped configs by name), `density` and `config` (TOML text)
  apply to one call and are dropped; nothing is stored and no path is accepted.
* **Shaped for a model.** `detail` is `result` (the shortest text, with a marker when an
  assumption was used), `compact` (default, schema `dimvexa.mcp-convert/1`) or `full`
  (`dimvexa.convert/3`).
* **No dependency** outside the workspace; the JSON reader is strict and capped.

```rust
let request = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"convert","arguments":{"value":"5","from":"gal_us","to":"L","detail":"result"}}}"#;
let reply = dimvexa_mcp::handle_line(request).unwrap_or_default();
assert!(reply.contains("18.92705892 L"));
```

`serve(reader, writer)` runs the protocol over any `BufRead` and `Write`. The command line wires
it to standard input and output: `dimvexa mcp` (for example `claude mcp add dimvexa -- dimvexa mcp`).

Licensed under MIT OR Apache-2.0.
