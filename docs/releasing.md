# Releasing

One version number for everything: the Rust crates (crates.io), the Python package
`dimvexa` (PyPI), the npm package `@dimvexa/wasm` and the Excel add-in (its manifest carries the
same version plus a fourth part `.0`, as Office requires). `.github/workflows/release.yml` builds and
publishes all of them from `main`.

## Cutting a release

1. Follow the `release` skill (`skills/release/SKILL.md`): bump the version in
   `Cargo.toml`, `bindings/python/Cargo.toml` (also its `dimvexa = "x.y.z"` dependency) and
   `bindings/wasm/Cargo.toml` and `bindings/excel/manifest.xml` (`<Version>X.Y.Z.0</Version>`),
   refresh the root `Cargo.lock`, both bindings' `Cargo.lock` and `benchmarks/runners/dimvexa-rs/Cargo.lock`,
   update `CHANGELOG.md`.
2. `scripts/check-versions.sh` prints the version if every file agrees, and fails otherwise. It
   also runs on every pull request (the `excel add-in` job in `ci.yml`), so a forgotten bump is
   caught before the release.
3. Merge to `main`. The workflow runs:
   `plan` (is `vX.Y.Z` already tagged? if so everything else is skipped) -> `verify`
   (`cargo xtask ci`) -> wheels (Linux x86_64/aarch64, macOS arm64/x86_64, Windows), sdist,
   npm package, Excel add-in (built and tested with the real WASM), crates package check -> **approval of the `release` environment** ->
   crates.io (core, data, config, dimvexa, calc, units, ops, mcp, cli; the order is dependency order and is checked by `scripts/check-versions.sh`) -> PyPI and npm -> tag `vX.Y.Z` and GitHub release
   (with the CLI binaries and `dimvexa-excel-addin-X.Y.Z.zip`).
4. A failed run can be re-run: versions already on a registry are skipped (a release that stopped half way through the crates, for example `dimvexa-cli` before `dimvexa-calc`, is finished by re-running the run after the fix is on `main`, or with `workflow_dispatch`). The tag is created
   last, so it also marks a complete release.

Merges to `main` that do not change the version publish nothing.

## Excel add-in

CI (`ci.yml`, job `excel add-in`) builds the add-in with `bindings/excel/build.sh`, runs
`bindings/excel/test/functions.test.js` and `cells.test.js` (the real WASM, a mocked Excel) and
packs `dimvexa-excel-addin-X.Y.Z.zip` with `scripts/package-excel-addin.sh` on every pull request.
The release workflow does the same and attaches the zip to the GitHub release. It is a
**sideload build**: the manifest points at `https://localhost:3000` (ADR-016), so nothing is
hosted and nothing is submitted to AppSource or a store; those are owner decisions (ADR-016, open
item 5). Mocked tests prove the functions, not Excel itself.

## Homebrew (no Rust needed)

The workflow builds the `dimvexa` binary for macOS (arm64, x86_64) and Linux (musl, x86_64,
aarch64), attaches the tarballs, their `.sha256` files and a generated `dimvexa.rb` formula to the
GitHub release. After each release, copy `dimvexa.rb` to `Formula/dimvexa.rb` in the tap repo
`welworx/homebrew-tap` (create it once, public) and push. Users then run
`brew install welworx/tap/dimvexa`. Not yet run on GitHub: the first release that includes these
jobs is the test.

## One-time setup (owner)

* GitHub: create the environment `release` (Settings, Environments) with the owner as required
  reviewer. This is the "publishing is an owner decision" gate.
* crates.io: crates can only be configured for trusted publishing after they exist. Publish
  `0.1.0` once by hand with a scoped token, then for each crate add a trusted publisher
  (repository `welworx/dimvexa`, workflow `release.yml`, environment `release`).
  `dimvexa-calc` (ADR-027) was published by hand at 0.10.0 on 2026-11-16 and has had its
  trusted publisher since the same day, like the other crates.
* PyPI: add a (pending) trusted publisher for project `dimvexa`: same repository, workflow and
  environment.
* npm: the org `dimvexa` must exist. After the first manual publish, add a trusted publisher for
  `@dimvexa/wasm` (workflow `release.yml`, environment `release`). Before that first publish
  works through OIDC the package must exist.
* Branch protection stays on `ci-success`; this workflow is not part of it.

## Status

`0.1.0` is out on all three registries (run for PR 11). The crates were published by hand
beforehand, so the workflow's crates.io step skipped them: crates.io publishing from the
workflow is untested. If trusted publishing cannot be set up there, store a
`CARGO_REGISTRY_TOKEN` secret on the `release` environment and pass it as
`CARGO_REGISTRY_TOKEN` in `publish-crates` instead of the auth action's token.

## Notes

* Wheels are `abi3` (one per platform for Python >= 3.9). They are built against the workspace
  sources (`bindings/python/.cargo/config.toml`) because the version being released is not on
  crates.io yet at that point; the sdist builds against the published crates.
* Published so far: crates.io `dimvexa`, `dimvexa-core`, `dimvexa-data`, `dimvexa-config`,
  `dimvexa-cli` and PyPI `dimvexa` at 0.1.1, npm `@dimvexa/wasm` at 0.1.0 (checked 2026-11-09).
  The one-time setup above is already done for the registries that carry these versions; check
  the registry settings before relying on it for a new package.
* crates.io `dimvexa-calc` 0.10.0 was published by hand on 2026-11-16 (the first version of a
  new crate); its trusted publisher is set up (owner, 2026-11-16).
* crates.io `dimvexa-units` 0.11.1 was published by hand on 2026-12-01 (the first version of a
  new crate, ADR-032), from the branch before the merge; the files of the published package
  match the branch. Its trusted publisher still has to be added (repository `welworx/dimvexa`,
  workflow `release.yml`, environment `release`) before a release can publish it through the
  workflow. The next release publishes `dimvexa-units` at the new workspace version.
* crates.io `dimvexa-ops` 0.12.1 and `dimvexa-mcp` 0.12.1 were published by hand on 2026-12-02
  (the first versions of new crates, ADR-035 and ADR-034), from the branch before the merge, at
  commit `de3c692` with a clean tree; the files of both packages are identical to the repository
  at that commit. Their trusted publishers (repository `welworx/dimvexa`, workflow `release.yml`,
  environment `release`) must be set up before a release can publish them through the workflow;
  without that the publish loop stops at `dimvexa-ops`. The next release publishes both at the new
  workspace version, in the order ops, mcp, cli. `dimvexa-cli` 0.12.1 on crates.io predates
  `dimvexa mcp`: the subcommand reaches crates.io with the next version.
* The Python and npm packages do not wait for each other, only for crates.io.
