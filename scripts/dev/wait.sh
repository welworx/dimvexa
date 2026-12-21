#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Wait (at most N seconds, default 90 — keep every tool call under ~100 s) for a bg.sh job.
#   scripts/dev/wait.sh <name> [seconds]
# Exit: 0 finished rc=0, 1 finished rc!=0, 3 still running, 4 DIED (no rc= line, process gone: restart or kill).
set -eu
name=$1; secs=${2:-90}
dir=${DIMVEXA_RUN_DIR:-/tmp/dimvexa-run-$(basename "$(git rev-parse --show-toplevel 2>/dev/null || pwd)")}
log="$dir/$name.log"; pidf="$dir/$name.pid"
[ -f "$log" ] || { echo "no such job: $name" >&2; exit 2; }
i=0
while [ "$i" -lt "$secs" ]; do
  if grep -q '^rc=[0-9]*$' "$log"; then
    tail -n 25 "$log"; rc=$(sed -n 's/^rc=\([0-9]*\)$/\1/p' "$log" | tail -n 1)
    [ "$rc" = 0 ] && exit 0 || exit 1
  fi
  if [ -f "$pidf" ] && ! kill -0 "$(cat "$pidf")" 2>/dev/null; then
    # the job may have written rc= between the check above and the exit of its process
    sleep 1
    if grep -q '^rc=[0-9]*$' "$log"; then continue; fi
    tail -n 15 "$log"; echo "JOB DIED without rc= (container restart or kill): rerun it" >&2; exit 4
  fi
  sleep 3; i=$((i + 3))
done
tail -n 8 "$log"; echo "still running after ${secs}s" >&2; exit 3
