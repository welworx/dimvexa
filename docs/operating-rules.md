# Operating rules for long-running and agent-driven work

Learned from the `agent-first-tasks` repository, where a finished agent run was never committed and
a restarted container went unnoticed for hours. A cloud container runs only while the orchestrating
turn is active, and a restart kills every foreground and background process. Follow these rules so
lost time is minutes, not hours.

## Every implementer (human or agent)

1. **Commit early.** After `cargo xtask ci` is green, commit. Finished work is never left uncommitted.
2. **For an agent: no tool call longer than about 100 seconds** (a person at a terminal may wait). `cargo xtask ci` on a cold build, `bench-impact`,
   a wheel build and fuzzing go through `scripts/dev/bg.sh` and are polled with
   `scripts/dev/wait.sh`:

   ```console
   scripts/dev/bg.sh ci cargo xtask ci
   scripts/dev/wait.sh ci 90     # exit 0 passed, 1 failed, 3 still running, 4 died (no rc= line)
   scripts/dev/status.sh         # first thing after any restart
   ```

   A job without an `rc=` line and without a live process died: rerun it. The log is in
   `/tmp/dimvexa-run-<checkout name>/` (override with `DIMVEXA_RUN_DIR`); `bg.sh` needs `setsid` and
   limits cargo to 2 jobs unless `CARGO_BUILD_JOBS` is set.
3. **An agent never uses `git commit --no-verify`** (the hook's header allows a person to, once, because CI
   runs every check anyway). Rerun the commit instead; a commit that skipped the hook is not verified.
4. **Verify the final commit.** Report which commit each result (`cargo xtask ci`, `bench-impact`,
   the bindings tests) belongs to; a result of an earlier tree does not count.
5. **Finish means commit and report**: the commit hash, what ran, the exit status and what did not run.

## An orchestrator

- Never end a turn while a sub-agent is running; poll with foreground loops of at most 95 s until
  every agent has reported.
- Brief every sub-agent with these rules and tell it to commit before running slow verification.
- Never start two agents that edit the same files.
- A review agent is read-only: it reports findings and changes nothing.

## Size of a file

A Rust file has at most 1000 lines (`cargo xtask check-size`, stage `size` of `cargo xtask ci`).
The files that were longer when the limit was introduced are in `docs/size-baseline.txt` with a
ceiling that only goes down, and `docs/refactor-plan.md` says how and in which order they are split.
Split by concern into modules (one rule, one file), not by line count; a new file is a directory
with a `mod.rs` or a sibling file per concern, and its tests move with it.
