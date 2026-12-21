#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Validates real CLI and MCP output against docs/schemas with an independent validator.

The repository's own tests use a small schema checker written in Rust; this script uses the
`jsonschema` package (Draft 2020-12), so a schema and the output cannot agree by sharing a bug.

    pip install jsonschema
    cargo build -p dimvexa-cli && scripts/validate-schemas.py [path/to/dimvexa]
"""
import json
import pathlib
import subprocess
import sys

import jsonschema

ROOT = pathlib.Path(__file__).resolve().parent.parent
BIN = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target" / "debug" / "dimvexa")


def schema(name):
    return json.loads((ROOT / "docs" / "schemas" / f"dimvexa.{name}.schema.json").read_text())


def cli(*args):
    out = subprocess.run([BIN, *args], capture_output=True, text=True, check=False)
    return json.loads(out.stdout or out.stderr)


def mcp(tool, arguments):
    request = {
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {"name": tool, "arguments": arguments},
    }
    out = subprocess.run(
        [BIN, "mcp"], input=json.dumps(request) + "\n", capture_output=True, text=True, check=True
    )
    return json.loads(json.loads(out.stdout.splitlines()[0])["result"]["content"][0]["text"])


ITEMS = [
    {"value": "1", "from": "in", "to": "mm"},
    {"value": "1", "from": "eV", "to": "J"},
    {"value": "1", "from": "zzz", "to": "mm"},  # a failed item is reported in its place
]

CASES = [
    ("convert-3", "cli convert", cli("convert", "1", "in", "mm", "--json")),
    ("convert-3", "cli convert (tiny value)", cli("convert", "1", "eV", "J", "--json")),
    ("convert-3", "cli convert (error)", cli("convert", "1", "zzz", "mm", "--json")),
    ("calc-1", "cli calc", cli("calc", "max(1, 2) + 1 m / 1 m", "--json")),
    ("mcp-convert-1", "mcp convert compact", mcp("convert", {"value": "1", "from": "in", "to": "mm"})),
    ("mcp-convert-1", "mcp convert (error)", mcp("convert", {"value": "1", "from": "zzz", "to": "mm"})),
    ("mcp-batch-1", "mcp batch compact", mcp("convert_batch", {"items": ITEMS})),
    ("mcp-batch-1", "mcp batch full", mcp("convert_batch", {"items": ITEMS, "detail": "full"})),
]

failed = 0
for name, label, doc in CASES:
    try:
        jsonschema.Draft202012Validator(schema(name)).validate(doc)
        print(f"ok    {label} against dimvexa.{name}")
    except jsonschema.ValidationError as e:
        failed += 1
        print(f"FAIL  {label} against dimvexa.{name}: {e.message}")
sys.exit(1 if failed else 0)
