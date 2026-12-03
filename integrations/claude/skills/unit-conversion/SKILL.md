---
name: unit-conversion
description: Use when the user asks to convert a quantity between units, asks how many X are in Y, or needs an equation with units evaluated. Uses the Dimvexa MCP server if connected, otherwise the `dimvexa` CLI. Never converts from memory.
---

# Unit conversion with Dimvexa

Do not convert units in your head or from remembered factors. Dimvexa uses exact, cited factors and fails loudly instead of guessing.

## Which interface

1. The `dimvexa` MCP server is connected (tools `convert`, `convert_batch`, `find_unit`, `describe_unit`, `calc`): use it.
2. Otherwise run `dimvexa --version`. If it exists, use the CLI.
3. Neither: say so and give the install line (`cargo install dimvexa-cli`, or `brew install welworx/tap/dimvexa`) plus `claude mcp add dimvexa -- dimvexa mcp`. Do not fall back to mental math without telling the user.

## CLI

```console
$ dimvexa convert 1 L/min m3/h
$ dimvexa convert 1 ton_short tonne --exact
$ dimvexa convert 1 ton kg --config us-customary
$ dimvexa convert 1 L kg --const 998.2067kg/m3
$ dimvexa calc "2 kip/ft * (20 ft)^2 / 8" --to kN*m
$ dimvexa units ton_short
```

## Rules

* An ambiguous symbol (`gal`, `ton`) is an error that lists the candidates. Ask the user which one they mean; never pick one.
* Mass to volume needs a density the user gave. Pass it (`--const`, or `density` in the MCP call) and repeat the stated density in your answer.
* Report the result with its unit. Keep every marker of inexactness (`≈`, a trailing `…`, `[measured; …]`) and any `note:` line. Use `--exact` or `describe_unit` when the user asks for the source or exactness.
* On any error, show the error code and message. Do not retry with a changed input unless the user agrees.

## Red flags

| Shortcut | Do instead |
|---|---|
| "I know 1 gal is 3.785 L" | Run the conversion; `gal` is ambiguous. |
| Choosing a density for the user | Ask for it, or ask them to state the conditions. |
| Rounding the output before quoting it | Quote it as printed. |
| Dropping `≈`, `…` or a `note:` line | Keep them; they mark an inexact or assumed result. |
