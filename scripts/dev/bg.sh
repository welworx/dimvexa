#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Start a long command detached from the calling tool call, with a log and an exit-code sentinel.
#   scripts/dev/bg.sh <name> <command...>   (the pattern of the agent-first-tasks repo)
# Needs `setsid` (Linux; on macOS `brew install util-linux`, or run the command in a terminal).
# Output: $DIMVEXA_RUN_DIR/<name>.log (default /tmp/dimvexa-run). The last line is `rc=<exit code>` when done.
# Poll with scripts/dev/wait.sh. A container restart kills the job; no `rc=` line then means "died".
set -eu
[ $# -ge 2 ] || { echo "usage: bg.sh <name> <command...>" >&2; exit 2; }
name=$1; shift
dir=${DIMVEXA_RUN_DIR:-/tmp/dimvexa-run-$(basename "$(git rev-parse --show-toplevel 2>/dev/null || pwd)")}
mkdir -p "$dir"
log="$dir/$name.log"
rm -f "$log" "$dir/$name.pid"
# Throttled for small cloud containers; set both variables to raise it.
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2} RUST_TEST_THREADS=${RUST_TEST_THREADS:-2}
setsid nohup sh -c '"$@"; echo "rc=$?"' sh "$@" >"$log" 2>&1 </dev/null &
echo $! >"$dir/$name.pid"
echo "started $name pid $! log $log"
