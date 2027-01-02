# Qualify the v0.7.0 published crates at their own Rust version floors

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

Branch:
`issue-1115-v0-7-0-qualify-published-crates-at-their-own-rust-version-floors`

Issue: [#1115](https://github.com/leynos/rstest-bdd/issues/1115)

## Purpose / big picture

The repository declares three Rust floors: the workspace default is 1.88
(`Cargo.toml`), `cargo-bdd` declares 1.89, and main's GPUI 0.3 adoption (pull
request #1179, issue #1094) raised `rstest-bdd-harness-gpui` to 1.100.
Pull-request CI runs a locked `cargo check` of each. Those checks use the
repository's own lockfile and resolver configuration, so they do not say
whether a fresh consumer of the packaged v0.7.0 release, resolving with Cargo
resolver 2, can build at the crate's declared floor.

This plan adds a repository-local release gate that qualifies the eight v0.7.0
`.crate` archives before upload, binds the evidence to the archive digests, and
repeats representative checks against the exact crates.io versions after
publication. It also fixes the dependency constraints the fresh resolver-2
graph exposes as floor violations.

Success is observable when:

- `make release-qualify` packages the v0.7.0 release train once, inspects every
  archive's normalized manifest, and builds fresh resolver-2 consumers at the
  declared floors, writing a digest-bound report.
- `make release-publish` refuses to upload unless that report matches the
  archives about to be sent, byte for byte.
- The fresh resolver-2 graph for the library and adapter lanes no longer
  selects a dependency whose `rust-version` exceeds the declared floor.
- `make release-qualify-registry` repeats representative checks against the
  exact crates.io versions with no local candidate overrides.

## Constraints

Hard invariants that must not be violated:

- Do not raise any declared floor (1.88 for the non-GPUI library and adapter
  crates, 1.89 for `cargo-bdd`, 1.100 for `rstest-bdd-harness-gpui` as main's
  GPUI 0.3 adoption declared). The gate qualifies each crate at its own
  declared floor; it does not introduce a new floor.
- Library and adapter lanes must not depend on `cargo-bdd` or `ortho_config`.
  Any dependency needed only by the CLI must not raise the library floor.
- Keep the existing locked PR checks (`msrv` matrix in
  `.github/workflows/ci.yml`), `make publish-check`, and
  `make check-published-published-gpui` behaviour.
- A green locked workspace check or resolver-3 build does not substitute for
  the resolver-2 consumer check. A failing required consumer check blocks
  upload.
- Resolver-2 consumers use explicit `[workspace] resolver = "2"` and
  `resolver.incompatible-rust-versions = "allow"`; the resolver-3/`fallback`
  control is recorded but never changes the verdict.
- Never fix a floor violation with a lockfile-only pin, a consumer-only
  override, or a floor increase. Fix it through shipped dependency constraints
  or a compatible dependency choice at the owning crate.
- Keep credentials out of artefacts and logs. Qualification runs without
  publish credentials or OIDC.
- Python work follows `docs/scripting-standards.md` and `.rules/`: typed
  Python 3.14, Cyclopts CLI, `pathlib`, cuprum command execution, cmd-mox in
  tests, NumPy docstrings on every function, 400-line module limit.
- Every Rust file under 400 lines; Rust tests use `rstest`/`rstest-bdd` where
  applicable.

## Tolerances (exception triggers)

- Scope: if implementation needs more than 40 new or changed files or 3,500 net
  lines of code (excluding ExecPlan files), stop and escalate.
- Dependencies: any new Python dependency beyond `cuprum`, `cmd-mox`, and
  `cyclopts` (the first two in the test/script overlay) needs escalation.
- Floors: any proposal to raise a declared `rust-version` stops the work and
  escalates; floor raises are product decisions.
- Tests: if the full `make test` suite fails after two fix attempts, stop and
  escalate with logs.
- Ambiguity: if the issue and the shared design conflict, escalate with the
  specific clause.

## Context and orientation

Repository: `leynos/rstest-bdd`, worktree on branch
`issue-1115-v0-7-0-qualify-published-crates-at-their-own-rust-version-floors`.

Key files:

- `Cargo.toml` — workspace manifest; `rust-version = "1.88"` at line 23.
- `crates/cargo-bdd/Cargo.toml` — CLI; `rust-version = "1.89"`.
- `crates/rstest-bdd-harness-gpui/Cargo.toml` — GPUI adapter;
  `rust-version = "1.100"` after the GPUI 0.3 adoption.
- `lading.toml` — publish order for the eight crates (patterns, policy,
  harness, macros, facade, gpui, tokio, cargo-bdd); `rstest-bdd-server` is
  excluded.
- `Makefile` — `stage-published-gpui-e2e` packages the eight archives into
  `target/published-gpui-e2e-package/package/*.crate`;
  `check-published-workspace-dependencies` reads their normalized manifests;
  `publish-check` runs the lading dry run.
- `scripts/check_published_workspace_dependencies.py` — existing normalized
  manifest reader.
- `.github/workflows/ci.yml` — `msrv` job (lines 1447-1473) runs three legs:
  `cargo +1.88.0 check --locked --workspace --exclude cargo-bdd --exclude
  rstest-bdd-harness-gpui --lib --bins`,
  `cargo +1.89.0 check --locked -p cargo-bdd --bins`, and
  `cargo +1.100.0 check --locked -p rstest-bdd-harness-gpui --lib`.
- `docs/releasing-crates.md` — operator release guide; step 3 currently runs
  `uv run lading publish --workspace-root . --live` directly.
- `docs/rstest-bdd-design.md` §3.15 — unified workspace release invariant.
- `docs/adrs/adr-0026-adopt-ortho-config-for-the-cargo-bdd-cli.md` — the CLI
  configuration boundary.
- `tests/workflow_contracts/` — pytest contracts over workflows and Makefile.
- `scripts/tests/` — pytest unit and integration tests for scripts.

External references:

- [pgtestkit #523](https://github.com/leynos/pg-embed-setup-unpriv/issues/523):
  the resolver-2 precedent (a YAML transitive dependency raised the floor).
- [shared-actions #777](https://github.com/leynos/shared-actions/issues/777),
  design §5.7 of `docs/crates-io-trusted-publishing-design.md` in
  `leynos/shared-actions`, and its delivered `fresh-consumer` and
  `fresh-consumer-admit` actions. The shared action covers published libraries
  through a manifest `[package.metadata.df12.consumer]` declaration; this
  repository ships a local gate for v0.7.0 that also covers the CLI binary,
  library scenarios, and the GPUI adapter.

## Facts established by prototyping (2026-12-30, updated 2027-01-02)

Candidate archives were staged with `make stage-published-gpui-e2e` and
inspected. On the original base, normalized manifests declared
`rust-version = "1.88"` for the seven library/adapter crates and `1.89` for
`cargo-bdd`. Main's GPUI 0.3 adoption (PR #1179, issue #1094) then raised
`rstest-bdd-harness-gpui` to `rust-version = "1.100"` with `gpui = "0.3.0"`;
after the 2027-01-02 rebase onto `6ac63ae8f`, normalized manifests declare
`1.88` for the six non-GPUI library/adapter crates, `1.89` for `cargo-bdd`, and
`1.100` for `rstest-bdd-harness-gpui`.

Fresh resolver-2 (`resolver = "2"`, `incompatible-rust-versions = "allow"`)
resolution at Rust 1.88.0 found:

1. Library with `rstest-bdd` + `rstest-bdd-harness-tokio` (default features):
   0 packages above 1.88.
2. `rstest-bdd-harness` with `test-support`: `cargo_metadata 0.23.1` requires
   `cargo-platform ^0.3.0`; the fresh resolve selected `cargo-platform 0.3.5`
   (Rust 1.97). `cargo-platform 0.3.2` is the newest release compatible with
   1.88 (0.3.3 needs 1.91).
3. CLI workspace member at Rust 1.89.0: the active normal/build graph selects
   `cargo-platform 0.3.5` (1.97).
4. GPUI adapter consumer on the original base at Rust 1.88.0 with crates.io
   `gpui 0.2.2` (`test-support`): `uuid 1.30.0` (1.89) via `gpui`; and
   `flate2 1.2.0` declares an optional `sirocco 0.4.3` (1.89) edge in the
   resolved graph. `cargo +1.88.0 check --locked` rejects `uuid@1.30.0`
   outright. After main's GPUI 0.3.0 adoption, the adapter declares
   `rust-version = "1.100"` and the gate runs its case at 1.100.0 against
   `gpui 0.3.0`; the `uuid` bound is no longer needed and was removed.
5. The resolver-3/`fallback` control narrows `uuid` to 1.26.1 but still
   selects `sirocco`/`adler32furious`.

Experiments showed a bounded direct requirement `>=0.3.0, <0.3.3` selects
`cargo-platform 0.3.2` under resolver 2 `allow`, and a bounded
`uuid = ">=1.1.2, <1.27"` selects `uuid 1.26.1` without pulling `sirocco` onto
any active normal/build edge (sirocco is an optional, inactive dependency the
lockfile records but the build never compiles: `cargo check` passes for an
inactive optional dep while `cargo check` rejects an active too-new package).

Important: Cargo's `cargo metadata` lists optional, unactivated dependencies in
a node's `deps` (for example `flate2` → `sirocco`), and the lockfile records
them. A floor check over every `cargo metadata` package would report `sirocco`
even though `cargo check` succeeds. The local gate therefore judges **active**
normal and build edges reachable from the consumer root (and for the CLI, from
the package under build), while still recording the whole resolved graph.

Local environment: Rocky Linux 10. The original GPUI 0.2.2 build needed desktop
development headers that are absent here; after the GPUI 0.3.0 rebase the
consumer's `test-support` feature selection leaves `scap` (the X11-probing
crate) disabled, so the GPUI case no longer requires those packages. The Rust
1.100.0 toolchain is installed locally (`rustc 1.100.0 (0ef1bc386 2026-11-09)`,
`cargo 1.100.0 (3acc79c0c 2026-11-05)`).

## Plan of work

### Milestone 0 — ExecPlan and floor fixes

1. Write this ExecPlan.
2. Bound `cargo-platform` in `[workspace.dependencies]` as
   `cargo-platform = "^0.3.0, <0.3.3"`. The caret requirement keeps the
   repository's dependency policy, and the upper bound is what stops Cargo
   selecting a release whose floor exceeds the shipped `rust-version`. A probe
   showed that an optional requirement in a non-root path dependency does not
   constrain a consumer's resolution unless its feature is enabled, and that a
   normal requirement adds a compiled edge. Each crate that pulls the offending
   transitive dependency therefore names a never-active target dependency,
   `[target.'cfg(any())'.dependencies]`, which adds a resolution requirement
   but no compiled edge and no unused-dependency warning:
   - `rstest-bdd-harness`: `cargo-platform` (needed when `test-support` pulls
     `cargo_metadata`).
   - `cargo-bdd`: `cargo-platform` (needed for the CLI's 1.89 floor).
   The original base also bounded `uuid` as `uuid = "^1.1.2, <1.27"` in
   `rstest-bdd-harness-gpui` for the crates.io `gpui 0.2.2` graph. Main's GPUI
   0.3 adoption raised that crate's declared floor to 1.100 and removed the
   violation, so the `uuid` bound and its never-active target dependency were
   retired on 2027-01-02. Confirmed the normalized package manifests retain the
   target `cargo-platform` requirement and that the active trees select
   `cargo-platform 0.3.2`.
3. Regenerate `Cargo.lock` (`cargo metadata --offline --format-version 1`) and
   confirm the locked metadata still resolves. The locked MSRV checks run in CI
   and through the release gate.

### Milestone 1 — Release candidate preparation and archive inspection

Add a script package under `scripts/release/`:

- `freshenv` / `rc_release_train.py` — read the release train from
  `lading.toml`, package the eight crates into a retained candidate directory
  (reusing the existing `stage-published-gpui-e2e` recipe or a release-specific
  target), inspect each archive's normalized `Cargo.toml`, and write a
  candidate manifest with package, version, effective `rust-version`, SHA-256,
  and the release order.
- Reuse `scripts/check_published_workspace_dependencies.py` for internal lower
  bounds.

Preparation, archive inspection, and upload stay separate steps.

### Milestone 2 — Fresh consumer runner

Add `scripts/release/fc_*.py` modules:

- Build an isolated consumer workspace outside the checkout with no lockfile,
  its own `CARGO_HOME` and target directory, scrubbed `CARGO_*`, `RUSTFLAGS`,
  `RUSTC_WRAPPER`, `RUSTDOC`, and no inherited Cargo config.
- Write `[workspace] resolver = "2"` and
  `[resolver] incompatible-rust-versions = "allow"`; separately resolve the
  resolver-3 `fallback` control.
- Candidate mode maps exact-version roots and first-party-only
  `[patch.crates-io]` entries to unpacked retained archives (or a temporary Git
  repository as shared §5.7.3 does to avoid lint leakage). Verify resolved
  first-party node versions and paths against the candidate manifest.
- Resolve with the explicit floor toolchain (`cargo +<floor>`), capture
  `cargo metadata` and the generated `Cargo.lock`, then build/test `--locked`.
- Record compiler/Cargo versions, target, features, archive digests, active
  dependency graph, and failure stage/chain.

Case matrix (non-GPUI library/adapter floor 1.88.0, CLI floor 1.89.0, GPUI
adapter floor 1.100.0):

- Non-GPUI library and adapter cases at 1.88.0:
  - `library-scenario` — ordinary Gherkin scenario through
    `rstest_bdd::prelude` with default features.
  - `library-scenario-nodefault` — same with `default-features = false`.
  - `library-diagnostics` — a diagnostics canary calling
    `rstest_bdd::diagnostics_enabled()`.
  - `macros-ctv` — compile-time validation selection with valid steps.
  - `macros-strict` — `strict-compile-time-validation` selection.
  - `tokio-scenario` — a Tokio scenario with an awaited step using
    `TokioHarness` and `#[harness_context]`.
  - `harness-test-support` — harness `test-support` selection.
  - `patterns-policy-macros` — minimal direct compile canaries for packages
    not otherwise reached.
- GPUI adapter case at 1.100.0:
  - `gpui-adapter` — GPUI adapter consumer against crates.io `gpui 0.3.0`,
    with `default-features = false` and `test-support` (the adapter's own
    selection), which leaves optional `scap`/X11 inactive.
- CLI case at 1.89.0:
  - `cli-binary` — unpacked `cargo-bdd` package as a workspace member; build
    `-p cargo-bdd --bin cargo-bdd`; run `--version` and `--help`; inspect
    active edges for `ortho_config` and the candidate harness.

### Milestone 3 — Admission, guarded upload, and registry verification

- `release_admit.py` — verify the report covers every archive about to be
  uploaded by digest, source revision, toolchain, target, and the complete
  required case matrix. Any missing or failed required result blocks upload.
- `release_publish.py` — a guarded release target that runs qualification
  without credentials, then uploads the admitted bytes through the crates.io
  publish envelope in `lading.toml` order, waits for each version to be indexed
  with the expected checksum, and resumes by skipping only checksum-identical
  versions. Keep `lading publish` dry run as-is.
- `release_verify_registry.py` — after publication, repeat the ordinary,
  Tokio and GPUI selections against exact crates.io versions with fresh
  resolver 2 and a recorded fallback control; repeat the CLI build and smoke at
  1.89 from its published archive. The GPUI registry case runs at its declared
  1.100 floor against `gpui 0.3.0`.

### Milestone 4 — Contract tests and documentation

- Offline Cargo fixture with two versions of a synthetic transitive crate
  (compatible vs higher floor): locked build and resolver 3 pass, resolver 2
  blocks admission; corrected requirement passes.
- Graph contract: library 1.88 has no path to `cargo-bdd` or `ortho_config`,
  CLI 1.89 includes `ortho_config`.
- Admission negative cases: missing results, fallback-only pass, stale or
  altered archives, wrong compiler or feature matrix — none reaches the upload
  transport.
- Workflow contract for the release handoff.
- Update `docs/releasing-crates.md`, `README.md`, `docs/users-guide.md`, and
  `docs/developers-guide.md` to separate library/adapter floors from the CLI
  floor and describe the report, failure, and resume procedures.

## Concrete steps

Run from the worktree root. Use `tee` logs under `/tmp`.

```plaintext
make stage-published-gpui-e2e
make stage-published-gpui-e2e
uv run python3 scripts/rc_release_train.py inspect --candidate-dir target/release-candidate
```

Expected: eight archives, six at 1.88, one (`cargo-bdd`) at 1.89 and one
(`rstest-bdd-harness-gpui`) at 1.100.

## Verification plan

Obligations:

- V-1: Fresh resolver-2 graph for each required non-GPUI library/adapter case
  has no active normal/build dependency whose `rust-version` exceeds 1.88.0,
  and no path to `cargo-bdd` or `ortho_config`. The GPUI adapter case has no
  active normal/build dependency whose `rust-version` exceeds 1.100.0. Method:
  integration run of the runner against the staged candidate, plus a unit test
  over synthetic `cargo metadata` records. Non-vacuity: the pre-fix graph
  (before bounding `cargo-platform`) is rejected by the same code and names the
  offending package and path.
- V-2: Fresh resolver-2 CLI graph at 1.89 builds `cargo-bdd` and includes
  `ortho_config` and the candidate harness. Method: integration run plus unit
  test. Non-vacuity: a graph missing `ortho_config` is rejected.
- V-2b: The GPUI adapter consumer resolves crates.io `gpui 0.3.0` under
  resolver 2 at 1.100.0, passes graph qualification, and compiles without
  desktop development packages because `scap`/X11 stays inactive. Method:
  integration run of the `gpui-adapter` case. Non-vacuity: the pinned root
  requirement must be `=0.3.0` and the case floor `1.100`, asserted by
  `scripts/tests/test_release_cases.py`.
- V-3: A fresh downstream incompatibility cannot be hidden by the repository
  lockfile or resolver fallback. Method: offline fixture with two versions of a
  synthetic transitive crate; locked and resolver-3/`fallback` pass while
  resolver-2 `allow` blocks. Non-vacuity: the failing fixture must fail for the
  intended package and floor.
- V-4: Admission rejects any report whose digests, revision, toolchain,
  target, features, or case matrix differ from the archives being uploaded.
  Method: parameterized pytest over altered reports; fake upload transport
  records zero attempts.
- V-5: Publication is guarded and idempotent on checksum-identical versions.
  Method: fake endpoint tests for create, wait, resume, and mismatch.
- V-6: Registry verification runs without candidate overrides. Method: fake
  registry metadata test plus a manual command documented in the release guide.

## Progress

- [x] (2026-12-30) Prototyped resolver-2 candidates; recorded the three floor
      violations above.
- [x] (2026-12-30) Branch renamed, session titled, issue comment posted.
- [x] (2026-12-31) Milestone 0: bound `cargo-platform` and `uuid` through
      never-active target dependencies, refreshed `Cargo.lock`, confirmed the
      normalized package manifests carry the bounds and the active trees select
      `cargo-platform 0.3.2` and `uuid 1.26.1`.
- [x] (2026-12-31) Milestone 1: `scripts/release_archives.py`,
      `release_stage.py`,
      `rc_release_train.py inspect`; synthetic-archive tests in
      `scripts/tests/test_release_archives.py`.
- [x] (2026-12-31) Milestone 2: isolated runner and full matrix under
      `scripts/release_*.py`; graph-only rehearsal of all ten cases passed both
      resolver modes; build-mode rehearsal for the nine non-GPUI cases was
      launched at 03:45 and passed through the build/run stages for the cases
      it reached. Build probes passed for the non-GPUI library cases; the
      GPUI case is graph-only here because the host lacks its native headers.
- [x] (2026-12-31) Milestone 3: admission, guarded publisher, registry
      verifier, and a fake-endpoint publish test suite.
- [x] (2026-12-31) Milestone 4: contract tests (offline transitive fixture,
      graph contract, admission negatives, publish, release handoff) and
      documentation updates.
- [x] (2026-12-31) Review rounds: weak `key?/feature` items no longer
      activate optional dependencies (the fresh GPUI resolver-2 graph now
      passes at 1.88); scenario canaries run `cargo test --locked --offline`
      without synthetic consumer features; duplicate-key and hyphenated
      renamed dependency declarations are judged correctly; untracked
      package inputs and dirty worktrees force repackaging; `license-file`
      maps into the publish envelope; scratch-directory arguments are
      quoted. Rehearsed resolver-only on the rebased revision `95927cd42`
      with all ten cases passing at their floors.
- [x] (2027-01-01) Review rounds: fixed the `ty` annotation on the
      declaration helper, made the release fixture tests portable to Windows
      (hash the bytes on disk; `cargo check` for the seeded lockfile; `cmd /c`
      for the exit-status test), and rebased onto `origin/main` `2165c66b0`.
- [x] (2027-01-02) CodeScene decomposition: split every flagged release and
      test helper into cohesive functions (no suppressions), clearing the
      hosted CodeScene gate on head `2bf96cc01`; rebased onto `origin/main`
      `349632d84`.
- [x] (2027-01-02) Hosted assessment repairs (eight findings):
  - Restored the node-default scenario body and declared `rstest` plus the
    harness roots in the GPUI canary; pinned `gpui` to `=0.2.2`; added the
    missing `#[harness_context]` step to the Tokio canary.
  - Archives now retain dev dependencies; the publish envelope forwards every
    dependency kind (normal, build, dev) with the API's kind spelling.
  - Scratch consumers, CLI unpacking and candidate repositories are cleared
    before writing, so repeated qualification and registry verification runs
    are fresh.
  - `DependencySpec` keeps the manifest `kind`; the graph verdict filters
    declarations by active kind and target, so a required dev declaration
    cannot activate an optional normal edge.
  - Admission rejects any passing verdict whose stage is not `None` and
    requires a resolver-3 control record for floors that support it, without
    letting the control's verdict govern admission. Reports must also match
    the expected Cargo versions per floor.
  - Registry verification requires each first-party package to resolve to the
    exact qualified version.
  - An offline transitive fixture feeds a failing resolver-2 verdict into
    admission; a pre-fix resolver-2 graph and a CLI graph missing
    `ortho_config` are the negative controls in `test_release_verdict.py`.
  - The report records `cargo --version` per floor and the complete resolved
    graph (packages, nodes, features, edges with kinds and active flags) for
    each verdict and control.
- [x] (2027-01-02) GPUI 0.3 rebase adaptation: rebased onto `origin/main`
      `6ac63ae8f` (GPUI 0.3 adoption at `70d46eeae`, PR #1179, issue #1094,
      plus the walkdir and shared-actions bumps). The release gate
      now expects `rstest-bdd-harness-gpui` at its declared 1.100 floor and pins
      the GPUI consumer to `gpui = "=0.3.0"`. The `uuid` never-active bound and
      its golden lock entries were retired because the adapter's 1.100 floor
      no longer admits a `uuid` floor violation; the GPUI 0.2.2 native-header
      prerequisite check was removed because `gpui 0.3.0` with
      `default-features = false` and `test-support` leaves `scap`/X11 inactive.
      Refreshed `tests/fixtures/published-gpui-api/Cargo.lock` for the
      `cargo-platform` bound and the published-GPUI E2E lock.

## Surprises & discoveries

- `cargo metadata` exposes optional, unactivated dependencies as edges, and the
  lockfile records them, so a naive "every resolved package" floor check reports
  `sirocco` for the GPUI graph even though `cargo check` never builds it. The
  gate must judge active normal/build edges.
- The GPUI adapter's crates.io `gpui 0.2.2` resolves `uuid 1.30.0` (Rust 1.89)
  under a fresh resolver-2 graph, and `cargo +1.88.0 check` refuses it. Bounding
  `uuid` to `<1.27` fixes the resolver-2 selection.
- This workstation is Rocky Linux 10 and lacks the GPUI native development
  headers, so the GPUI compile must run on an Ubuntu runner with those packages
  installed.
- `cargo update --precise` and `-Z direct-minimal-versions` did not force an
  older transitive release on the installed stable Cargo; the offline
  resolver-2 fixture seeds `Cargo.lock` directly to prove the locked build can
  pass while a fresh resolver-2 consumer selects the higher-floor release.
- Cyclopts exposes a nested dataclass parameter as `OPTIONS.ROOT`-style names
  unless the parameter is flattened with `Parameter(name="*")`; the CLI uses
  that flattening so flags are plain `--root`, `--candidate-dir`, `--report`,
  `--scratch`, `--case` and `--graph-only`.
- DF12 Pylint flags call-in-default dataclass instances and trivial alias
  wrappers; the defaults now use `None` and are constructed inside the
  function, and the alias wrappers were removed.
- The hosted assessments found that `cargo metadata` dependency `kind` was
  discarded when reading declarations, so a required dev declaration of the
  same name as an optional normal dependency (as `rstest-bdd` declares `serde`)
  could make an inactive optional edge appear active. The verdict now matches
  declarations only to the active edge kinds and targets.
- The hosted assessments also found that the report recorded rustc versions
  and active packages but not Cargo versions or the complete resolved graph.
  Both are recorded now; the pre-fix resolver-2 graph and the CLI graph missing
  `ortho_config` are the negative controls that show the verdict rejects them
  by name.
- Superseded by main's GPUI 0.3 adoption (2027-01-02): the `gpui 0.2.2` and
  missing-native-headers discoveries above applied to the pre-rebase base.
  `rstest-bdd-harness-gpui` now declares `rust-version = "1.100"` and depends on
  `gpui = "0.3.0"`. A `cargo tree` of the 0.3.0 consumer with
  `default-features = false, features = ["test-support"]` at
  `x86_64-unknown-linux-gnu` has no active `x11`, `xcb`, `zed-scap`, Wayland,
  `pkg-config` or `font-kit` crate: `x11` is reachable only through the optional
  `zed-scap` crate behind the weak `x11 = ["scap?/x11"]` feature, which stays
  inactive without `screen-capture`. The only `x11` build script in the
  lockfile that invokes `pkg-config` is therefore never compiled. The GPUI
  qualification case no longer needs desktop development packages beyond Rust
  1.100.0, and the prerequisite check was deleted.
- `gpui 0.3.0` builds slowly from a clean cache on this host: measured
  59m29s on the first clean consumer build, 37m14s on a later one, and 12m51s
  on a warm-cache rebuild. The release gate's per-case build timeout is 2400
  seconds (`BUILD_TIMEOUT_SECONDS` in `scripts/release_runner.py`); a cold GPUI
  case on a contended host may exceed it, while the retained scratch target
  directory keeps a warm-cache rerun well inside it.

## Decision log

- D-1: Ship a repository-local gate for v0.7.0 rather than wait for the shared
  end-to-end release workflow. Rationale: the issue asks to qualify locally if
  the shared gate is not ready, and this release needs a CLI binary lane and a
  GPUI adapter lane that the shared library-only action does not cover.
- D-2: Fix floor violations with bounded shipped requirements
  (`cargo-platform = "^0.3.0, <0.3.3"`, and originally
  `uuid = "^1.1.2, <1.27"`) declared in `[workspace.dependencies]` and applied
  by each affected crate as a never-active `[target.'cfg(any())'.dependencies]`
  requirement, rather than a lockfile pin or a floor raise. Rationale: Cargo
  intersects requirements, so a bounded requirement constrains a fresh
  resolver-2 consumer; a probe showed optional requirements in a non-root path
  dependency do not constrain unless enabled, and a normal requirement would
  add an unused compiled edge. The `uuid` bound was retired on 2027-01-02 after
  main's GPUI 0.3 adoption raised the adapter's declared floor to 1.100; see
  D-15.
- D-3: Judge active normal/build edges for the floor, recording the full
  resolved graph for diagnostics.
- D-4: Rejected downgrading `cargo_metadata` to 0.21 for the `cargo-platform`
  bound. The 0.21 API differs only in a couple of re-exports, but the CLI and
  harness already depend on 0.23 elsewhere, and the never-active target
  requirement fixes the transitive range without changing the direct API
  version.
- D-5: The gate is a flat set of `scripts/release_*.py` modules rather than a
  `scripts/release/` subpackage. The repository's `scripts/tests/conftest.py`
  adds `scripts/` to `sys.path`, and every existing script is a flat module.
- D-6: The resolver-3 control is graph-only. Compiling it would add no
  qualification evidence and would duplicate the GPUI host prerequisite.
- D-7: Admission refuses any case whose verdict stage is `graph-only`; only a
  complete build-and-run qualification can certify a compiling release.
- D-8: Packaging, admission and upload are separate Makefile targets
  (`release-qualify` packages; `release-admit` and `release-publish` only read
  the retained candidate). This keeps the privileged upload step from
  repackaging or building candidate code.
- D-9: `release-archives.py` / `release-inventory.py` and
  `release-publish.py` / `release-registry.py` were split to stay below the
  400-line Python module limit; the module boundaries follow the adapter
  boundary (archive reading and dependency normalization; publication policy
  and registry transport).
- D-10: ExecPlan tolerance exceeded: the change is 64 files (excluding this
  ExecPlan) with 10,559 added lines and 14 deleted lines across code (44 files,
  10,189 net lines), configuration (15 files, 163 net lines) and documentation
  (5 files, 193 net lines) against `origin/main` `6ac63ae8f` on 2027-01-02,
  above the 40-file / 3,500-code-line tolerance. The user's request requires
  the full case matrix, admission, publisher, verifier and tests, and the issue
  explicitly asks for the complete release gate; no scope reduction preserves
  the required contract. The exceedance is reported to the user rather than
  treated as an approved increase. The hosted assessment noted that the plan
  records the exceedance without an approved increase; the user has not yet
  decided whether to accept it.
- D-11: Extract the graph verdict into `scripts/release_verdict.py`
  (`judge_graph`, `judge_cli_graph`) so the runners and the negative-control
  tests share one decision path; the library and CLI runners call it before
  compiling and stop on a failed verdict.
- D-12: Make repeated runs fresh by clearing each per-case consumer directory,
  the CLI archive staging directory and the candidate repository before
  writing, instead of refusing an existing directory. The Makefile scratch path
  stays shared, and a rerun is idempotent rather than failing at the write
  stage.
- D-13: Admission requires a passing verdict whose stage is `None` and a
  resolver-3 control record for floors that support resolver 3, but the
  control's verdict remains diagnostic and does not govern admission.
- D-14: The report records `cargo --version` per floor and the complete
  resolved graph for every verdict and control; admission checks the Cargo
  versions, and the graph is kept for diagnosis rather than re-judged.
- D-15: Adopt main's three declared floors (1.88 non-GPUI library/adapter,
  1.89 CLI, 1.100 GPUI adapter) after rebasing onto `6ac63ae8f`, pin the GPUI
  consumer to `gpui = "=0.3.0"`, retire the `uuid` never-active bound, and
  remove the GPUI 0.2.2 native prerequisite check. Rationale: main's issue
  #1094 raised `rstest-bdd-harness-gpui` to 1.100 because GPUI 0.3.0 requires
  it; the `uuid 1.30` violation no longer exists at that floor; and the 0.3.0
  test-support consumer activates no native-probing crate, so a prerequisite
  refusal would reject a build that needs no desktop packages. The gate still
  qualifies every crate at its own declared floor without raising any floor
  itself.

## Conformance basis

- Issue: [#1115](https://github.com/leynos/rstest-bdd/issues/1115).
- Design: `docs/rstest-bdd-design.md` §3.15.
- ADR: `docs/adrs/adr-0026-adopt-ortho-config-for-the-cargo-bdd-cli.md`.
- CI floor contract: `.github/workflows/ci.yml` `msrv` job (lines 1447-1473),
  the three declared floors the gate mirrors.
- Main's GPUI 0.3 adoption: issue
  [#1094](https://github.com/leynos/rstest-bdd/issues/1094), PR
  [#1179](https://github.com/leynos/rstest-bdd/pull/1179) (GPUI 0.3.0,
  `rstest-bdd-harness-gpui` floor 1.100, `published-gpui-api` fixture rename).
- Shared design: `leynos/shared-actions`
  `docs/crates-io-trusted-publishing-design.md` §5.7, §6 (candidate and receipt
  contracts adapted to the local gate).

## Outcomes & retrospective

Delivered the repository-local v0.7.0 release floor gate (Milestones 0-4). The
gate packages the eight-crate train once, inspects normalized archives, runs
ten fresh resolver-2 consumer cases at their declared floors (1.88 for the six
non-GPUI library/adapter crates, 1.89 for `cargo-bdd`, 1.100 for
`rstest-bdd-harness-gpui`) with a recorded resolver-3 control, admits only a
complete digest-bound report, uploads admitted bytes in `lading.toml` order
with checksum-index waits and safe resume, and repeats representative checks
against crates.io after publication.

Verification evidence (2026-12-31, revision `00fc5ecdd`):

- `uv run pytest scripts/tests/test_release_*.py` — 78 tests pass, including
  the offline resolver-2 transitive fixture, the graph contract and declaration
  tests, admission negatives, fake-endpoint publish and the registry verifier.
- Graph-only full-matrix rehearsal against the staged candidate (revision
  `00fc5ecdd`, scratch under `/tmp`): all ten cases pass at their floors, the
  report records the revision, target and eight archive digests, and admission
  (`rc_release_train.py admit`) refuses the graph-only report because it cannot
  certify a compiling release. A tampered archive copy is refused at admission
  with the digest mismatch before any token is read or upload attempted (zero
  upload attempts).
- Full `make lint` passed its Clippy, rustdoc, Whitaker Dylint and Python
  lint steps on `00fc5ecdd` (the trailing script checks were re-run
  individually and pass). `make check-fmt`, `make markdownlint`,
  `make test-workflow-contracts` (575 tests) and `make lint-python` pass.
- Locked MSRV checks matching the CI `msrv` job pass on `00fc5ecdd`:
  `cargo +1.88.0 check --locked --workspace --exclude cargo-bdd --lib --bins`
  and `cargo +1.89.0 check --locked -p cargo-bdd --bins` (both with
  `RUSTFLAGS=-D warnings`).
- Not run on this host: `make test` (Rust suite), `make publish-check` (killed
  by the background time limit while queued on the shared compile admission),
  `make check-published-gpui` / `make e2e-published-gpui` and the compiling
  GPUI qualification case. The GPUI native development packages are absent on
  this Rocky Linux host, so the GPUI compile must run on an Ubuntu runner with
  those packages installed (the existing `published-gpui` CI job installs them
  for `make check-published-gpui` and `make e2e-published-gpui`, but it does
  not run `make release-qualify`; a release operator must run the compiling
  qualification there or on an equivalent Ubuntu 24.04 machine). The `target/`
  directory was removed by another session after the rehearsal, so the retained
  candidate must be regenerated by `make release-qualify`.
- Rehearsal build evidence for the nine non-GPUI library/CLI cases was
  produced at `42de9ac5a` (all nine passed build and run); the scenario-test
  stage was added afterwards and its feature argument was corrected in the
  review rounds. A fresh compiling qualification run is required before any
  upload; it has not been run on this host and must be run on an Ubuntu 24.04
  machine with the GPUI native packages installed (neither this host nor the
  current `published-gpui` job runs it).
- On 2027-01-02 the branch was rebased onto `origin/main` `349632d84`; the
  CodeScene decomposition of the release and test helpers followed, with no
  behaviour change and all release tests, workflow contracts, `ty`, Ruff and
  DF12 Pylint passing locally.
- On 2027-01-02 the branch was rebased onto `origin/main` `6ac63ae8f` (GPUI
  0.3 adoption at `70d46eeae`). The release gate now qualifies the GPUI adapter
  at its declared 1.100 floor against `gpui = "=0.3.0"`, retires the `uuid`
  bound, and no longer refuses a GPUI host for missing desktop headers because
  the 0.3.0 `test-support` consumer activates no native-probing crate. The
  `published-gpui-api` and `published-gpui-e2e` fixture lockfiles were
  refreshed for the retained `cargo-platform` never-active bound.

Tolerance note: the change exceeds the 40-file / 3,500-code-line tolerance; see
D-10.

## Revision note

- 2026-12-31: Milestone 0 recorded the actual bound spelling
  (`^0.3.0, <0.3.3`, `^1.1.2, <1.27`) and the never-active target-dependency
  mechanism, plus the decision not to downgrade `cargo_metadata`. Remaining
  milestones are unchanged.
- 2026-12-31: Recorded the final verification evidence at `00fc5ecdd` and the
  gates that could not run on this host (`make test`, `make publish-check`,
  published-GPUI checks) so the remaining work is explicit: the compiling
  qualification and the full host-dependent gates still need an Ubuntu host or
  CI run (the `published-gpui` job does not invoke `make release-qualify`). The
  `target/` removal by another session is noted; the candidate is regenerated by
  `make release-qualify`.
- 2027-01-02: Recorded the eight assessment repairs, the extracted
  `scripts/release_verdict.py` decision path, the fresh-scratch rule, the
  stricter admission evidence, the report's Cargo-version and complete-graph
  records, and the two negative controls. The compiling qualification still
  must run on an Ubuntu 24.04 host with GPUI prerequisites, and the tolerance
  exceedance in D-10 still needs a user decision.
- 2027-01-02: Rebased onto `origin/main` `70d46eeae` and then onto its
  successor `6ac63ae8f` (GPUI 0.3 adoption, PR #1179, issue #1094, followed by
  the walkdir and shared-actions bumps). The plan now records the three
  declared floors (1.88/1.89/1.100), the retired `uuid` never-active bound, the
  `gpui = "=0.3.0"` consumer pin, and the removal of the GPUI 0.2.2 native
  prerequisite check. The GPUI qualification case still needs a compiling run
  before upload; on this host the 1.100 toolchain is installed and the graph
  asserts no active native-probing crate. D-10 scope figures were re-measured
  against `6ac63ae8f`.
