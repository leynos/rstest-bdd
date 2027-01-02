# Releasing rstest-bdd crates

This guide summarizes the steps for publishing the `rstest-bdd` workspace
crates to [crates.io](https://crates.io/). Each release assumes the workspace
version in `Cargo.toml` has already been bumped and the changelog entries are
prepared. The workspace currently contains seven publishable libraries and the
`cargo-bdd` support tool, so follow the sequence below to keep the dependency
graph satisfied.

After bumping workspace versions:

- Run `make update-ui-lints-lock` and commit the updated
  `crates/rstest-bdd/tests/ui_lints/Cargo.lock` to capture any new transitive
  dependencies introduced since the last release.
- Run `make e2e-published-gpui` to execute the isolated, nightly-pinned
  crates.io GPUI stateful scenario. This validates the packaged
  `rstest-bdd-harness-gpui` surface separately from the stable workspace test
  matrix.

## Unified release invariant

When a publishable workspace crate adds, removes, or changes a public API that
another publishable workspace crate consumes, increment the unified workspace
version and release the dependent crates with internal dependency lower bounds
matching that version. Publish dependencies before their dependents: for
example, publish `rstest-bdd-patterns` before `rstest-bdd-macros` when macro
code uses a new `rstest-bdd-patterns` API.

`make publish-check` is mandatory before merge. It checks every generated
package `Cargo.toml` in the configured release order and fails when a published
workspace dependency has a lower bound older than the workspace release. This
protects package verification, where Cargo removes local `path` dependencies
and resolves the declared crates.io versions. The design rationale is recorded
in
[section 3.15 of the design document](rstest-bdd-design.md#315-unified-workspace-release-invariant).

`rstest-bdd-macros` generated wrappers reference the hidden
`rstest_bdd::step_return` bridge. Release compatible macro and runtime versions
together: a newer macro with an older runtime lacks that bridge, while a newer
runtime remains compatible with generated wrappers that do not use it.

`rstest-bdd-harness-gpui` remains developed against the workspace-local GPUI
shim through a `version` plus `path` workspace dependency, so local builds use
the stable-compatible shim while the publish path still declares the matching
crates.io `gpui` version.

1. **Run the full quality gate.** Execute `make fmt`, `make lint`,
   `make markdownlint`, and `make test` from the workspace root. Resolve any
   failures before proceeding.
2. **Run the publish dry run.** Execute `make publish-check`, which delegates to
   `lading publish --workspace-root . --allow-unpublished-workspace-deps` using
   the release order in `lading.toml`. The unpublished-workspace override is
   for dry runs only; it lets CI validate a release train whose workspace
   crates share a new version before any crate has been uploaded.
3. **Qualify the retained candidate at the declared Rust floors.** Execute
   `make release-qualify` from the workspace root. It packages the eight crates
   once into `target/release-candidate`, inspects each archive's normalized
   `Cargo.toml`, and runs the fresh consumer matrix described in
   [Rust floor qualification](#rust-floor-qualification) at the declared floors
   — 1.88 for the non-GPUI libraries and adapters, 1.89 for `cargo-bdd`, and
   1.100 for the GPUI adapter. The run writes
   `target/release-candidate/report.json` bound to the archive digests. It
   needs no publish credentials and performs no upload. Resolve any failing
   case through shipped dependency constraints; do not raise a declared floor,
   pin the repository lockfile, or override the consumer.
4. **Admit and publish the crates.** Optionally execute `make release-admit`
   first to re-check the report against the retained archives, the source
   revision, the target, the compiler versions and the complete case matrix
   without touching credentials. Execute `make release-publish`, which repeats
   that admission check itself and then uploads the admitted archives in
   `lading.toml` order through the crates.io publish envelope. The upload
   targets are:

   - `rstest-bdd-patterns`
   - `rstest-bdd-policy`
   - `rstest-bdd-harness`
   - `rstest-bdd-macros`
   - `rstest-bdd`
   - `rstest-bdd-harness-gpui`
   - `rstest-bdd-harness-tokio`
   - `cargo-bdd`

   `rstest-bdd-server` remains excluded from publication by `lading.toml`. The
   publisher uploads only the admitted archive bytes, waits for each version to
   appear in the index with the expected checksum before moving to the next
   crate, and on resume skips only versions whose published checksum matches
   the qualified digest. A checksum mismatch or an ambiguous outcome stops the
   run. The token is read from `CARGO_REGISTRY_TOKEN` after admission and is
   never written to the report or logs.
5. **Verify the published crates at their floors.** After every crate is
   indexed, execute `make release-qualify-registry`. It downloads each exact
   published archive, verifies its checksum against the report, and repeats the
   representative selections (ordinary, diagnostics, Tokio, GPUI adapter and
   the CLI binary) against the exact crates.io versions with fresh resolver 2
   and a recorded resolver-3 control and no candidate patches. A discrepancy is
   reported as an incomplete release verification: do not tag or move the
   baselines while it stands.
6. **Tag the release.** Create a git tag matching the published version and
   push it to the repository.

    - `git tag -a vX.Y.Z -m "rstest-bdd vX.Y.Z"`
    - `git push origin vX.Y.Z`

7. **Move the public-API baselines.** Set `published-version` in
   `tools/public-api/gate.toml`, `tools/public-api/harness.toml`, and
   `tools/public-api/patterns.toml` to the versions just published and commit
   them. The recorded surfaces should already match the published code; moving
   the baseline makes the next `make public-api` compare against the new
   releases rather than reporting the whole release as unreleased work. See
   [`tools/public-api/README.md`](../tools/public-api/README.md).

## Rust floor qualification

The release gate qualifies the retained archives where a fresh downstream
consumer meets them, under the floors the crates declare:

- Six library and adapter crates — `rstest-bdd-patterns`,
  `rstest-bdd-policy`, `rstest-bdd-harness`, `rstest-bdd-macros`, `rstest-bdd`
  and `rstest-bdd-harness-tokio` — declare `rust-version = "1.88"`. Their cases
  run at Rust 1.88.0 and must not reach `cargo-bdd` or `ortho_config`.
- `cargo-bdd` declares `rust-version = "1.89"`. Its case builds and smokes the
  packaged `cargo-bdd` binary at Rust 1.89.0 in its own workspace and must
  include `ortho_config` and the candidate harness.
- `rstest-bdd-harness-gpui` declares `rust-version = "1.100"`, the measured
  stable floor of GPUI 0.3.0: its dependencies need Rust 1.89 and its macros
  and utilities use unstable standard-library APIs until 1.100. Its case runs
  at Rust 1.100.0 against crates.io `gpui 0.3.0`.

Each case resolves with `[workspace] resolver = "2"` and
`resolver.incompatible-rust-versions = "allow"` in a fresh workspace outside
the checkout: no lockfile is carried in, the `CARGO_HOME` and target directory
are private, and inherited `CARGO_*`, `RUSTFLAGS` and wrapper variables are
scrubbed. Candidate archives are substituted through a temporary Git repository
holding the unpacked archives, and every resolved first-party package is
checked against the inventory. A separate workspace with `resolver = "3"` and
`incompatible-rust-versions = "fallback"` is resolved as a recorded control; it
never decides the verdict, because resolver 2 is what existing lockfiles and
fresh consumers use. A control record is still required for every floor that
supports resolver 3, and admission refuses a passing verdict that stopped at
the graph stage rather than compiling the canary.

The matrix of cases:

- `library-scenario` — ordinary Gherkin scenario through `rstest_bdd::prelude`.
- `library-scenario-nodefault` — the same scenario with
  `default-features = false`, asserting the `diagnostics` feature is off.
- `library-diagnostics` — a diagnostics canary for the `diagnostics` feature.
- `macros-ctv` — compile-time validation selection with valid steps.
- `macros-strict` — the `strict-compile-time-validation` selection.
- `tokio-scenario` — a Tokio scenario with an awaited step, the
  `#[harness_context]` marker step and `TokioHarness`.
- `harness-test-support` — the harness `test-support` selection.
- `patterns-policy-macros` — minimal direct compile canaries for the patterns,
  policy and macros packages.
- `gpui-adapter` — the GPUI adapter consumer pinned to crates.io `gpui 0.3.0`,
  declaring `rstest-bdd`, `rstest-bdd-macros`, `rstest-bdd-harness-gpui`,
  `gpui` (with `test-support`, defaults off) and `rstest` directly, at the
  adapter's 1.100 floor.
- `cli-binary` — the unpacked `cargo-bdd` package as its own workspace member.

### GPUI prerequisites

`gpui-adapter` compiles against crates.io `gpui 0.3.0` with `test-support` and
default features off. That feature selection leaves the optional `scap`
screen-capture dependency disabled, and the published `gpui 0.3.0` crate links
no Wayland or X11 backend for it, so the case needs no desktop development
packages beyond the Rust 1.100.0 toolchain. (The `published-gpui` CI job still
installs the system packages for its own published-GPUI fixtures.) A host
without the desktop libraries can therefore run the GPUI qualification; its
`gpui-adapter` report entry still has to reach the compiled build and scenario
test stages, not stop at the graph stage. `make check-published-gpui` and
`make e2e-published-gpui` remain separate checks of the published GPUI surface.

Consumer workspaces are created under
`${XDG_CACHE_HOME:-$HOME/.cache}/rstest-bdd-release-qualification`, outside the
checkout. Building them inside the repository would let Cargo read the
repository's `.cargo/config.toml`, whose nightly-only flags fail on the stable
floor compilers. Each run recreates the per-case consumer directories, CLI
archive staging directory and candidate repository before writing them, so a
repeated qualification or registry verification against the same scratch
directory starts fresh. Candidate archives and the report remain in
`target/release-candidate`; the candidate directory carries a
`.source-revision` stamp binding the retained archives to the commit that
packaged them, and qualification repackages when the stamp is absent or names
another revision. Packaging also refuses to run while the working tree has
uncommitted tracked changes or untracked non-ignored files (ignored build
output is exempt); commit or remove them first so the archives match the
recorded revision.

### Report, failure and resume

`make release-qualify` writes `target/release-candidate/report.json`. It
records the source revision, target triple, `rustc --version` and
`cargo --version` for each floor, every archive's SHA-256, each case's feature
selection, active package list and verdict, the failure stage and dependency
chain when a case fails, the generated lockfile digest, and the complete
resolved graph for each verdict and control: every package, every resolve node
with its enabled features, and every edge with its dependency kinds, target cfg
and whether it was active. Keep the report and generated lockfiles for
diagnosis; they are never reused as resolution inputs. Admission re-checks the
recorded Cargo versions against the expected floor toolchains, and registry
verification requires each first-party package to resolve to the exact
qualified version from crates.io.

If a case fails, its report entry names the stage (`write`, `resolve`, `graph`,
`build`, `test` or `run`) and, for a floor violation, the active dependency
chain that reaches the offending package. Cases whose canary declares a
`#[scenario]` run `cargo test --locked --offline` as well as the binary, so the
generated scenario test executes. Re-run `make release-qualify` after fixing
the owning crate.

`make release-admit` verifies the report and archives without reading
`CARGO_REGISTRY_TOKEN` or contacting crates.io. `make release-publish` resumes
a partially completed publication safely: a version already in the index with
the admitted checksum is skipped, while upload, checksum or indexing problems
stop the run for inspection. Admission, publication and packaging are separate:
neither `make release-admit` nor `make release-publish` repackages or builds
the candidate; re-run `make release-qualify` to produce a new candidate after
any source or archive change. Both refuse a candidate whose `.source-revision`
stamp is absent or differs from the current commit.

`lading publish` stages a clean workspace copy, strips local patches according
to `publish.strip_patches = "per-crate"`, runs pre-flight Cargo checks, and
then packages and publishes crates in the configured order. Cargo enforces that
published dependencies already exist on crates.io. This is why the crates must
be released in the order shown above.
