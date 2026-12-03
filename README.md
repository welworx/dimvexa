# Dimvexa

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/brand/dimvexa-lockup-dark.svg">
    <img alt="Dimvexa" src="docs/brand/dimvexa-lockup-light.svg" width="360">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/welworx/dimvexa/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/welworx/dimvexa/ci.yml?branch=main&label=CI&logo=github"></a>
  <a href="https://crates.io/crates/dimvexa"><img alt="crates.io" src="https://img.shields.io/crates/v/dimvexa?logo=rust&color=orange"></a>
  <a href="https://docs.rs/dimvexa"><img alt="docs.rs" src="https://img.shields.io/docsrs/dimvexa?logo=docs.rs"></a>
  <a href="https://pypi.org/project/dimvexa/"><img alt="PyPI" src="https://img.shields.io/pypi/v/dimvexa?logo=pypi&logoColor=white"></a>
  <a href="https://www.npmjs.com/package/@dimvexa/wasm"><img alt="npm" src="https://img.shields.io/npm/v/%40dimvexa%2Fwasm?logo=npm"></a>
  <a href="Cargo.toml"><img alt="MSRV 1.85" src="https://img.shields.io/badge/MSRV-1.85-informational?logo=rust"></a>
  <a href="#licence"><img alt="Licence: MIT OR Apache-2.0" src="https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-blue"></a>
</p>

**Exact factors. Loud failures. Zero guessing.**

Website: [dimvexa.com](https://dimvexa.com). Documentation: the [user guide](docs/guide.md).

Dimvexa converts units. Every factor is an exact fraction with a cited source, and anything
ambiguous is an error instead of a guess. It is a Rust library with a command-line tool and
Python and JavaScript (WASM) bindings.

```rust
use dimvexa::registry;

let conv = registry()?.conversion("m/s", "km/h")?; // parse once, convert many times
assert_eq!(conv.apply(10.0), 36.0);
```

```console
$ dimvexa convert 10 m/s km/h
36 km/h
$ dimvexa convert 1 ton kg
error[ambiguous_symbol]: 'ton' is ambiguous: use ton_short or ton_long or tonne, or load a config that resolves it
```

## Why Dimvexa

- **Exact.** Factors are rational numbers with a source and an exact/measured flag;
  `--exact` prints the exact value (a fraction, with pi where it has one) and its decimal.
- **Loud.** Ambiguous names (`ton`, `gal`, `oz`), overflow and unsupported requests are errors
  with stable codes.
- **Right about temperature.** Points (`degC`) and differences (`delta_degC`) are different
  units, and mixing them is an error that names the right one.
- **Fast and precise.** A prepared conversion is a multiply (and an add for temperature scales):
  about 0.5 ns each in a loop, within 1 ulp of the exact answer (2 ulp for temperature scales);
  see [precision](docs/precision.md), [how the numbers work](docs/how-numbers-work.md) and
  [benchmarks](docs/benchmarks/history/M0.md).
- **Extensible by data.** About 100 units (SI with prefixes, US customary, imperial, pressure,
  energy, power, temperature) in cited tables. Your own names, units and densities go in a
  small config file.

## Install

```console
$ cargo add dimvexa                 # Rust library
$ cargo install dimvexa-cli         # the `dimvexa` command-line tool
$ brew install welworx/tap/dimvexa  # the CLI, prebuilt (Homebrew)
$ pip install dimvexa               # Python, with NumPy arrays
$ npm install @dimvexa/wasm         # JavaScript / WASM
```

Prebuilt CLI binaries for Linux, macOS and Windows are on the
[releases page](https://github.com/welworx/dimvexa/releases); they update themselves with
`dimvexa update`. Dimvexa is pre-1.0: the API and the unit table may change between minor
versions ([changelog](CHANGELOG.md)).

## Using the CLI

Units combine with `*`, `/` and powers, and prefixes work on SI units:

```console
$ dimvexa convert 1 L/min m3/h
0.06 m^3/h
$ dimvexa convert 1 ton_short tonne --exact
45359237/50000000 = 0.90718474 tonne
$ dimvexa units mass         # every mass unit, and the names refused as ambiguous
$ dimvexa units ton_short    # one unit: factor, exactness, source
```

Ambiguous names can be resolved on purpose with a config, and mass to volume needs a density
you state:

```console
$ dimvexa convert 1 ton kg --config us-customary
907.18474 kg
$ dimvexa convert 1 L kg --const 998.2067kg/m3
0.9982067 kg
note: used density --const (998.2067 kg/m3; supplied by the caller on the command line; the conditions are not known; source: none: supplied by the caller; --const)
```

## Equations with units: `dimvexa calc`

`dimvexa calc` evaluates an equation with units, exact where the mathematics is exact, and says
so when it is not (`≈`). The unit of the result follows the arithmetic (`--to` converts it):

```console
$ dimvexa calc "2 kip/ft * (20 ft)^2 / 8" --to kN*m
135.58179483314004 kN*m
$ dimvexa calc "sqrt(9 m2)"
3 m
$ dimvexa calc "sqrt(2 m2)"
≈ 1.4142135623730951 m
```

Write the values in the equation or name them with `--var`; `x^0.5`, `x^(1/2)` and `sqrt(x)`
are the same. `sqrt`, `cbrt`, `ln`, `exp`, `log10`, `log2`, `sin`, `cos`, `tan`, `asin`, `atan2`,
`min`, `max`, `abs` and more work, the SI constants (`planck_constant`, `boltzmann_constant`, `avogadro_constant`, `speed_of_light`, `molar_gas_constant`, `elementary_charge`, `pi`) are built-in
names, and `--sci` writes the number in scientific notation. The same
calculation is
`dimvexa.calc(...)` in Python and `calc(...)` in JavaScript. Convert inside an equation with
`.to`: `n * molar_gas_constant * T.to(K) / V` with `T` in degrees Celsius (`20 degC.to(K)` is `293.15 K`). What it supports, and its limits, is
in the [user guide](docs/guide.md#equations-dimvexa-calc).

The [user guide](docs/guide.md) has the full unit list, configs and densities, units of your
own, the angle limitations and self-update. The Python and WASM bindings have their own
READMEs in [`bindings/`](bindings); an Excel add-in is an early spike ([docs](docs/excel.md)).

## Use it from an LLM client: `dimvexa mcp`

`dimvexa mcp` is a [Model Context Protocol](https://modelcontextprotocol.io) server on standard
input and output, so an LLM client converts units with exact, cited factors instead of guessing.
Install the CLI (see [Install](#install)), then register it with your client:

```console
$ claude mcp add dimvexa -- dimvexa mcp
```

Any other MCP client that starts a stdio server takes the same command (`dimvexa`, argument
`mcp`); for a JSON config file that is:

```json
{ "mcpServers": { "dimvexa": { "command": "dimvexa", "args": ["mcp"] } } }
```

It has eight read-only tools: `convert`, `convert_batch`, `find_unit`, `describe_unit`,
`list_profiles`, `validate_config`, `calc` and `version`. An ambiguous symbol (`gal`, `ton`) is
an error that lists the candidates, never a guess. A config is passed with each call; the server
stores nothing and reads and writes no file. More in the [user guide](docs/guide.md#an-llm-client-dimvexa-mcp)
and [ADR-034](docs/adr/034-mcp-server.md).

### Skill for Claude

The [`unit-conversion` skill](integrations/claude/skills/unit-conversion/SKILL.md) makes the
agent convert with Dimvexa (this MCP server if connected, otherwise the CLI) instead of from
memory, and never guess an ambiguous unit. To install it for all your projects in Claude Code:

```console
$ mkdir -p ~/.claude/skills/unit-conversion
$ curl -fsSL -o ~/.claude/skills/unit-conversion/SKILL.md \
    https://raw.githubusercontent.com/welworx/dimvexa/main/integrations/claude/skills/unit-conversion/SKILL.md
```

For one project only, use `.claude/skills/unit-conversion/` inside it instead, and commit it to
share it with your team. Claude loads it when you ask for a unit conversion; the skill needs the
`dimvexa` CLI or the MCP server above to do the work.

## Benchmarked against

**The aim is to be the most accurate and the fastest unit-conversion library.** That is the goal
every release is measured against, not a claim: what Dimvexa does and does not achieve is stated
only by the dated comparison of each release (see [`docs/benchmarking.md`](docs/benchmarking.md)),
including the rows where another library wins.

[uom](https://github.com/iliekturtles/uom) (Rust), [Pint](https://github.com/hgrecco/pint),
[Astropy](https://github.com/astropy/astropy) and [unyt](https://github.com/yt-project/unyt)
(Python), [math.js](https://github.com/josdejong/mathjs),
[convert-units](https://github.com/convert-units/convert-units) and
[js-quantities](https://github.com/gentooboontoo/js-quantities) (JavaScript), on speed,
accuracy and how each handles ambiguous input. Method and results:
[`docs/benchmarking.md`](docs/benchmarking.md). Dimvexa is independent and not affiliated with
any of them.

## Contributing

Missing a unit? Open a *Unit request* issue with a primary source. For code, see
[`CONTRIBUTING.md`](CONTRIBUTING.md); `cargo xtask ci` runs everything CI runs. Report
vulnerabilities privately as described in [`SECURITY.md`](SECURITY.md). Plans are in
[`ROADMAP.md`](ROADMAP.md).

## How to cite

```text
Liemberger, W. (2026). Dimvexa: exact, fast unit conversion. https://github.com/welworx/dimvexa
```

Please add the version or commit you used. BibTeX and other formats: GitHub's "Cite this
repository" button, which reads [`CITATION.cff`](CITATION.cff).

## Licence

`MIT OR Apache-2.0`, at your option ([`LICENSE-MIT`](LICENSE-MIT),
[`LICENSE-APACHE`](LICENSE-APACHE)). Provided as is, without warranty: verify results you
depend on against the primary source. More in [`docs/licensing.md`](docs/licensing.md).
