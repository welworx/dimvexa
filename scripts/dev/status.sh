#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# One-glance health check. Run it first after any restart, and whenever work "seems slow".
set -u
dir=${DIMVEXA_RUN_DIR:-/tmp/dimvexa-run-$(basename "$(git rev-parse --show-toplevel 2>/dev/null || pwd)")}
echo "== host"; uptime; free -m | sed -n 1,2p
echo "== git"; git log --oneline -n 3 2>/dev/null; echo "uncommitted paths: $(git status --short 2>/dev/null | wc -l)"
echo "last commit age: $(( $(date +%s) - $(git log -1 --format=%ct 2>/dev/null || echo 0) )) s"
echo "== processes"; ps -eo pid,etime,args | grep -E "cargo|rustc|maturin|wasm-bindgen" | grep -v grep | cut -c1-120
echo "== bg jobs ($dir)"
for l in "$dir"/*.log; do [ -f "$l" ] || continue
  printf '%s: ' "$(basename "$l" .log)"; if grep -q '^rc=' "$l"; then tail -n 1 "$l"; else echo running-or-died; fi
done
