<p align="center"><img src="https://raw.githubusercontent.com/welworx/dimvexa/main/docs/brand/icon-256.png" alt="Dimvexa" width="96" height="96"></p>

# dimvexa-ops

**Beta.** The operations behind the [dimvexa](../../README.md) commands (`convert`, `calc`,
`units`, `configs`, `constants`) as library functions, with the JSON documents they print. Shared
by the command-line tool (`dimvexa-cli`) and the MCP server (`dimvexa-mcp`), so each operation
exists once and the two front ends cannot disagree (ADR-035).

It has no conversion logic of its own (it calls `dimvexa`, `dimvexa-calc` and `dimvexa-config`) and
reads no file: a caller passes the text of a config or the name of a shipped one.

```rust
use dimvexa_ops::{convert, load};
let loaded = load::load(&[])?;
let outcome = convert::compute(&loaded, "5", "gal_us", "L", None)?;
let json = convert::render_json(&outcome)?;
assert!(json.contains("\"schema\":\"dimvexa.convert/3\""));
# Ok::<(), dimvexa::Error>(())
```

Licensed under MIT OR Apache-2.0.
