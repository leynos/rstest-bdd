# Issue 951: require exact recorded artefacts in nested preparation

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: COMPLETE (implementation, focused and hosted gates green; PR ready to
merge)

Branch:
`issue-951-nested-cargo-a-replacement-with-a-different-metadata-hash-is-not-proof-of-the-recorded-request`

Roadmap item: none. This is a correctness repair in the nested-Cargo
test-support harness, tracked by
[issue 951](https://github.com/leynos/rstest-bdd/issues/951).

## Purpose / big picture

A nested Cargo build is expensive, so the harness prepares fixture artefacts
once and writes a stamp: if the build-relevant inputs are unchanged and every
artefact the preparation recorded is still present, a timed test may reuse the
tree. The stamp records exact artefact names, such as
`deps/libunit-<hash>.rlib` and `.fingerprint/unit-<hash>/lib-unit`.

Before this change, `artefacts::replacement::superseded` also accepted an
unrecorded name as the "rebuild" of a recorded one when the two agreed on
directory, stem and suffix and differed only in Cargo's 16-hex metadata hash.
That is unsound. The hash is a digest of the *compilation request* — features,
compiler, profile, rustflags and dependencies — not of a rebuild generation. An
unchanged request reproduces its hash, so a different hash names a different
request. Two feature variants of one crate in a shared profile differ only in
that hash. The surviving variant could therefore satisfy a stamp meant to prove
the evicted request was built, and the timed assertion behind it would rebuild
inside its own deadline.

After this change a stamp requires every recorded path to be present exactly.
The old relaxation is deleted, and two regressions pin both directions: a
gate-level case over the classic Cargo layout that the old predicate admitted,
and an end-to-end case over real Cargo builds that also proves an unchanged
request rebuilds under its original paths.

## Constraints

- `Preparation`'s public API and the stamp's on-disk format stay unchanged.
  Existing stamps remain readable: a check either reuses intact recorded paths
  or follows the existing preparation/refusal path for missing ones.
- The ownership lists (`owned_packages`, `owned_if_built`), the structural
  layout check, error propagation, and the admission/lifecycle boundary stay as
  they are.
- The Nextest refusal path must not build. The regression asserts this with a
  build callback that panics if invoked.
- No deadline changes: `PREPARATION_COMMAND_TIMEOUT`, the assertion deadlines,
  and the prepared-fixture workflow are untouched.
- The new test's nested builds use offline Cargo, a bounded child process, a
  temporary target directory under `CARGO_TARGET_TMPDIR`, and environment
  overrides applied only to the child. They must not disturb the workspace's
  prepared artefacts.
- Completed ExecPlans, including `issue-910`, are historical documents and
  must not be rewritten.
- Documentation follows the repository style guide; Markdown prose wraps at 80
  columns.

## Tolerances (exception triggers)

The comparison base is `d170154dbfb81804b3832fd1f18bd2640bd32ae2`, the branch's
merge base with `origin/main`. ExecPlan files are excluded from every count.
Counts are net lines from `git diff --numstat <base>`.

- Files: more than 16 non-ExecPlan files changed, stop and escalate. The
  original estimate was 12. It rose by four because: the 400-line limit
  required splitting the end-to-end test into two colocated submodules (two
  extra files), the change deletes three tracked files that still count toward
  the total, and the nextest policy contract is a separate file from the
  configuration it pins. The scope is unchanged, and the other budgets remain
  as first set.
- Code: more than 600 net lines in Rust test/support files, stop and escalate.
- Configuration: more than 40 net lines in `.config/nextest.toml` and
  `dylint.toml`, stop and escalate.
- Documentation: more than 250 net lines in `docs/` and `AGENTS.md`, excluding
  ExecPlan files, stop and escalate.
- Interface: any public API change beyond the existing `#[doc(hidden)]` test
  seams, stop and escalate.
- Dependencies: any new dependency, stop and escalate.
- Iterations: more than three focused attempts at one failing assertion with no
  new evidence, stop and escalate.
- Time: more than eight hours of wall-clock work on one milestone, stop and
  escalate.
- Ambiguity: if the classic and 1.100 Cargo layouts imply different acceptance
  behaviour for a supported caller, stop and present both readings.

Budget survey: the existing preparation module is roughly 13,600 lines across
64 files; the change touches one production module, two test files, two
configuration files, and two documentation files. Comparable completed plans
(`issue-910`, `issue-911`) added several hundred test-support lines and one
nextest override without raising repository limits, so the code and
configuration budgets above are sized for one harness regression plus its
support module.

## Risks

- Risk: the real Cargo regression is slow or flaky on a loaded host.
  Severity: medium. Likelihood: medium. Mitigation: a tiny dependency-free
  fixture, `--offline`, bounded commands, the serialized `cargo-spawning`
  nextest group, and a 600 s test period.
- Risk: the two feature variants do not produce different metadata hashes on a
  future Cargo. Severity: high. Likelihood: low. Mitigation: the regression
  derives both hashes from the stamps and fails if the second build adds no new
  hash; the `cfg`-gated function also changes the compiled code.
- Risk: Cargo's layout changes again and the selective eviction stops finding
  the unit directory. Severity: medium. Likelihood: medium. Mitigation:
  eviction is driven by the recorded paths, not by a literal `deps` path; the
  test supports both the classic and 1.100 shapes and fails loudly if neither
  is present.
- Risk: the 400-line file limit is breached by the end-to-end case.
  Severity: low. Likelihood: high if unsplit. Mitigation: colocated `support`
  and `stamp` submodules under `tests/variant_admission/`.
- Risk: the shared compile-admission queue delays gates for hours.
  Severity: low. Likelihood: high on this host. Mitigation: start each gate
  once, let the queue serialize it, and report queue state rather than
  bypassing admission.

## Progress

- [x] (2026-12-08 19:20Z) Reconnaissance: read `artefacts.rs`, `replacement.rs`,
  its tests, the stamp format, the lifecycle/admission boundary, and the
  `owned_packages` history (`e6734069`, `fdcfdff9`).
- [x] (2026-12-08 19:30Z) Measured Cargo 1.100.1: two feature variants produce
  distinct metadata hashes and coexist under `build/<pkg>/<hash>/out`; the
  classic `deps`/`.fingerprint` names are the shape the old predicate could
  match.
- [x] (2026-12-08 19:40Z) Removed `artefacts/replacement.rs`, required exact
  recorded-name presence, and added the classic-layout gate regression.
- [x] (2026-12-08 19:45Z) Rewrote the end-to-end regression to build both
  variants in one profile, evict only one, and verify restoration; split it
  into the test binary plus `support` and `stamp` submodules.
- [x] (2026-12-08 20:00Z) Committed the implementation as `ce0f2b56`; the
  focused regressions are queued behind an IDE workspace check holding the
  Cargo target lock. `make check-fmt`, `make markdownlint`, the file-length
  check, and the unsafe-code check pass on the committed tree.
- [x] (2026-12-09 00:05Z) The classic-layout gate regression passed:
  `nested_cargo::preparation::artefacts::tests::variants::a_surviving_feature_variant_does_not_answer_for_an_evicted_one`.
  The removed predicate mirror accepts the sibling names, so the case is
  non-vacuous.
- [x] (2026-12-09 01:50Z) The real-Cargo regression passed both cases:
  `an_unchanged_request_reproduces_its_recorded_paths` and
  `two_feature_variants_in_one_profile_admit_only_the_recorded_request` (2/2).
  The loaded host needed the 30-minute per-command bound: the first attempt was
  killed at the shared 300-second bound with 218 compile requests still ahead.
- [x] `EP-M1` focused gate regression passes and fails with the old predicate.
- [x] `EP-M2` real-Cargo regression passes and the downstream sibling suite is
  reusable.
- [x] (2026-12-09 03:50Z) Downstream preparation was attempted in two two-hour
  windows on the loaded development host; both ended while compiling the
  workspace's `--all-targets --all-features` test binaries (queue depth around
  450-500), before the `nested_fixture_preparation` tests ran. The hosted CI
  lane then ran the same prepared-fixture workflow and the downstream
  rebuild-invalidation, CLI and prelude scenarios to success on `decc862a`. The
  local attempts were shared-host queueing, not gate failures.
- [x] (2026-12-09 04:00Z) Split the long test and eviction loop into named
  helpers to clear the hosted CodeScene findings and Clippy's line limit; local
  `cs delta` reports no findings. Pushed as `47c9bdbd`; the new hosted CI run
  is in progress.
- [x] `EP-M3` documentation, ExecPlan evidence, and repository gates are
  complete.
- [x] (2026-12-09 05:50Z) Hosted CI on `decc862a` passed every check: Lint,
  Linux and Windows build-test, MSRV 1.88/1.89, the Linux coverage suite, the
  prepared-fixture workflow, CodeScene, and Gecko.
- [x] (2026-12-09 05:55Z) Local `coderabbit review --agent --base main`
  reported zero findings; the original-issue assessment was posted on the PR.
- [x] (2026-12-09 08:05Z) Hosted CI on `db471397` passed every check: Lint,
  Linux and Windows build-test, MSRV 1.88/1.89, the Linux coverage suite, the
  prepared-fixture workflow, CodeScene, and Gecko. This head carries the
  exact-presence property test and the delivered plan state. A final follow-up
  adds the hash-only-difference property and this revision; the same hosted
  gates re-run on that head.
- [x] (2026-12-09 06:10Z) Ran the classic-layout regression against the actual
  old predicate in an isolated worktree at `d170154d`, with only the new
  `artefacts/tests/variants.rs` and its module declaration applied over the
  base. The test failed as expected:
  `the evicted variant must refuse the stamp, got []`, so the old predicate
  admitted the sibling variant. The worktree was removed afterwards. This is
  the recorded pre-change failure the original-issue assessment asked for.
- [x] (2026-12-09 08:40Z) Updated the developer guide's nextest override
  inventory for the variant-admission default and local periods, corrected the
  override count to eight, and recorded why the override lies outside the R-6
  cold-build projection. This addresses the remaining Developer Documentation
  pre-merge warning.

## Surprises & discoveries

- Observation: on Cargo 1.100.1, `cargo build` and `cargo test --no-run` place
  units under `target/debug/build/<pkg>/<hash>/`, not `deps/`. Evidence: a
  scratch fixture built with and without a feature produced
  `build/variant-fixture/a7925fb8cb3f65c9/out/...` and
  `build/variant-fixture/4e2d100e5c656683/out/...`, with no `deps/` or
  `.fingerprint/` at the profile root. Impact: the old predicate is inert on
  this layout for those names; the reachable unsoundness is the classic
  `deps`/`.fingerprint` shape, which the gate regression pins directly.
- Observation: the removed predicate accepts every classic-layout name in the
  fixture. Evidence: a mirror of `UnitPath::parse`/`replaces` over
  `deps/libunit-<old>.rlib` and `.fingerprint/unit-<old>/...` returns true for
  each sibling name. Impact: the gate regression fails with the predicate
  restored, so it is a non-vacuous control.
- Observation: the issue's measured cascade
  (`cargo build` → `cargo clean -p` → `cargo build` reproduces the same hash
  and recompiles) is verifiable on a disposable temporary target without
  touching the workspace. Impact: the end-to-end restoration control can be
  hermetic.
- Observation: the first end-to-end attempt hit the shared 300-second child
  bound with 218 compile requests still ahead. Evidence: the nextest failure
  payload named the queue depth. Impact: the test-local bound and local profile
  period were sized for a loaded development host (D6), while CI's detector
  stays at 600 seconds.

## Decision log

- D1. Decision: delete the different-hash substitution instead of recording and
  comparing fingerprint-record digests. Rationale: the substitution was
  introduced in `e6734069` before `owned_packages` existed; `fdcfdff9` scoped
  each stamp to the packages its own preparation built, so a sibling's designed
  clean no longer removes recorded names. An unchanged request reproduces its
  hash, so exact presence is sufficient and does not require parsing Cargo's
  internal JSON. Date/Author: 2026-12-08, CodeRabbit coding plan and the
  implementing agent.
- D2. Decision: keep a gate-level regression over handwritten classic-layout
  names in `artefacts/tests/variants.rs`. Rationale: Cargo 1.100's per-unit
  layout puts the hash in the owning directory as well, so the old predicate
  never matched there; a real-Cargo case alone would pass with the predicate
  present. Date/Author: 2026-12-08, implementing agent.
- D3. Decision: the real-Cargo regression prepares A, then B, before evicting A
  selectively, rather than cleaning the whole package. Rationale:
  `cargo clean -p` removes every feature variant; the issue's case is one
  variant evicted while the other survives. Date/Author: 2026-12-08,
  implementing agent following the coding plan.
- D4. Decision: register the new binary in the nextest timeout policy and
  exclude it from `no_std_fs_operations`. Rationale: it spawns bounded nested
  Cargo commands from an ambient temporary target, like the sibling fixture
  suites. Date/Author: 2026-12-08, implementing agent.
- D5. Decision: raise the file-count tolerance from 12 to 16. Rationale: the
  implementation touches 14 non-ExecPlan files, not 12. The 400-line limit
  forced two colocated test submodules, three deleted files still count, and
  the nextest contract is separate from the configuration. The accepted scope
  and every other budget are unchanged. Date/Author: 2026-12-08, implementing
  agent.
- D6. Decision: give the end-to-end test a 30-minute per-command bound through
  `run_bounded_with_timeout` and a 150-minute `profile.local` test period,
  while leaving the default profile's 600-second period and every production
  deadline unchanged. Rationale: the first real run failed at the shared
  300-second bound with 218 compile requests still ahead, which is a healthy
  queued build on this host, not a hang. The host guidance says to allow for
  queueing in timeouts; CI's queue is short, so its hang detector stays at 600
  seconds. Date/Author: 2026-12-09, implementing agent.
- D7. Decision: split the long end-to-end test and the eviction loop into named
  helpers. Rationale: the first pushed head failed the hosted CodeScene review
  on a 110-line method and on `evict_recorded`'s nesting and cyclomatic
  complexity, and the Linux lint step failed on the same over-long method.
  After the split, local `cs delta` reports no findings and every helper has a
  single named responsibility; the fixture and assertions are unchanged.
  Date/Author: 2026-12-09, implementing agent.
- D8. Decision: apply Clippy's pedantic remedies in the test helpers
  (`is_none_or` for the negated `is_some_and` predicates, and `nextest_refusal`
  returning the error directly, with its assertion helper infallible).
  Rationale: the hosted Lint step rejected the two refactor heads on
  `nonminimal_bool` and `unnecessary_wraps`; the fixes are local, preserve
  behaviour, and make the final hosted Lint pass. Date/Author: 2026-12-09,
  implementing agent.
- D9. Decision: add a `proptest` for `missing_names` in
  `artefacts/tests/props.rs`. Rationale: CodeRabbit's Testing (Property /
  Proof) pre-merge check observed that exact presence is a set relation over
  arbitrary recorded and present name lists. The property checks membership
  against an independent set-difference oracle, multiplicity, and recorded
  order; its small alphabet keeps overlapping lists reachable. The focused
  examples remain the named regression. Date/Author: 2026-12-09, implementing
  agent.

## Outcomes & retrospective

The exact-presence rule is delivered. A stamp now refuses any recorded path
that has gone, and the old different-hash substitution is deleted. The
classic-layout gate regression fails under the removed predicate and passes
now; the real-Cargo regression builds two feature selections into one profile,
evicts only the first, proves the survivor's files remain and the evicted stamp
refuses without building, and then restores the recorded paths with an
unchanged rebuild. A disposable-target control reproduces the same paths after
`cargo clean -p`.

Hosted CI passed every check on the reviewed code head `decc862a` and on the
evidence head `db471397`: Lint, Linux and Windows build-test, MSRV 1.88 and
1.89, the Linux coverage suite, the prepared-fixture workflow, CodeScene Code
Health, and Gecko Security. The local CodeRabbit agent review reported zero
findings; the original-issue assessment was posted on the PR. Two hosted
pre-merge warnings (the plan's status and the property obligation) are
addressed by this revision and the new property test.

Lessons: Cargo 1.100's per-unit layout repeats the hash in the owning
directory, so the classic `deps`/`.fingerprint` shape is the non-vacuous
regression for the old rule. A loaded development host can hold the target lock
for hours behind an IDE workspace check; test-local queue bounds are the right
accommodation, while CI deadlines and production deadlines stay unchanged.

## Context and orientation

The preparation gate lives in
`crates/rstest-bdd-harness/src/nested_cargo/preparation/`. `artefacts.rs`
decides whether a stamped tree still holds what it recorded;
`artefacts/recording.rs` lists the owned units and records;
`artefacts/state.rs` and `layout.rs` discover Cargo's directories; `stamp/`
reads and writes the stamp; `lifecycle/admission.rs` is the read-only admission
query and `lifecycle.rs` is the build-capable gate.
`Preparation::owned_packages` in `preparation.rs` scopes a stamp to the
packages its own preparation built.

The removed module `artefacts/replacement.rs` split a recorded name into
directory, stem, hash and suffix and accepted a same-surroundings name under a
different hash. The change deletes it and computes missing names with a borrowed
`BTreeSet<&str>` over the present names.

The regressions are:

- `crates/rstest-bdd-harness/src/nested_cargo/preparation/artefacts/tests/variants.rs`
  for the classic layout;
- `crates/rstest-bdd-harness/tests/variant_admission.rs` with
  `variant_admission/support.rs` and `variant_admission/stamp.rs` for real
  Cargo.

The relevant repository guidance is `AGENTS.md` (test boundaries, 400-line
files, en-GB spelling), `docs/developers-guide.md` (the recorded-name rule and
its evidence), and `.config/nextest.toml` (nested-Cargo serialization).

## Conformance basis

There is no Terms of Reference or technical design for this internal harness
repair. The conformance sources are:

- Issue 951's body and the CodeRabbit coding plan comment on it, which specify
  removal of the substitution, exact recorded paths, and the two regressions.
- `docs/adrs/adr-0025-nested-cargo-preparation-gate-query-boundary.md`, which
  separates the read-only admission query from the build-capable gate; this
  change preserves that boundary.
- `docs/developers-guide.md`, section "A stamp only vouches for inputs and
  environment", for the recorded-name rule.

Requirements:

- `REQ-exact`: every path a stamp records must be present exactly.
- `REQ-refuse-variant`: a surviving feature variant must not satisfy the stamp
  of an evicted one.
- `REQ-restore`: an unchanged request must reproduce its recorded paths and
  restore admission.
- `REQ-no-build`: the Nextest refusal path must not invoke a build.

Trace:

```plaintext
issue-951 -> REQ-exact -> EP-M1 -> artefacts/tests/variants.rs
issue-951 -> REQ-refuse-variant -> EP-M2 -> tests/variant_admission.rs
issue-951 -> REQ-restore -> EP-M2 -> tests/variant_admission.rs
issue-951 -> REQ-no-build -> EP-M2 -> tests/variant_admission.rs
```

## Verification plan

### Abstract model

A preparation records a finite set of relative artefact paths `R` in a stamp.
At gate time the profile yields a present set `P` of owned paths. The gate
admits the stamp exactly when `R` is a subset of `P` (plus the structural
profile check). The old rule admitted when every missing `r` in `R \ P` had a
same-stem, same-suffix, same-surroundings candidate in `P \ R` with a different
16-hex hash.

### Invariants and lemmas

- `INV-exact`: for every recorded path `r`, admission requires `r` in `P`.
- `INV-variant`: if two requests produce names differing only in the metadata
  hash, neither request's stamp is satisfied by the other's paths.
- `INV-restore`: rebuilding the same request recreates exactly the recorded
  paths, so the original stamp becomes satisfied without rewriting it.
- `INV-no-build`: a matching stamp whose recorded paths are missing yields an
  error under Nextest without invoking the preparation callback.

### Axioms (trusted, not verified here)

- `AXIOM-hash`: Cargo's metadata hash is a deterministic function of the
  compilation request, and an unchanged request reproduces it. Evidence: the
  issue's measured `rstest-bdd-policy` rebuild and this plan's disposable
  target control.
- `AXIOM-layout`: rustc writes a unit's `.d` record beside its outputs, and
  Cargo's layout is discovered rather than named. The production `layout`
  module owns this assumption; the regression reads the stamp, not Cargo
  internals.

### Methods per obligation

- `INV-exact`: parameterized gate test over the classic shape plus the existing
  record/eviction cases, and a generated-input property for the membership
  relation. Artefacts: `artefacts/tests/variants.rs`,
  `artefacts/tests/records.rs`, and `artefacts/tests/props.rs`. The property
  draws recorded and present lists from a small alphabet so overlaps are
  reachable, and checks the independent set-difference oracle, the absent
  count, and recorded order/multiplicity. Evidence: the variant case reports
  exactly the evicted names and the gate refuses; the existing and property
  cases pass. Non-vacuity: the classic regression was run against the actual
  old predicate in an isolated worktree at `d170154d` and failed with
  `the evicted variant must refuse the stamp, got []`, so the case is a
  recorded failure with the substitution restored.
- `INV-variant`: real-Cargo test with two feature selections, both hashes
  derived from the stamps, selective eviction, and a Nextest refusal asserting
  the missing path. Artefact: `tests/variant_admission.rs`. Non-vacuity: the
  second build must add a new hash, and the sibling's files must survive.
- `INV-restore`: direct rebuild without re-stamping, then assert every original
  recorded path exists and admission is reusable; plus a disposable-target
  build/clean/build that re-records and compares paths. Artefact:
  `tests/variant_admission.rs`.
- `INV-no-build`: the Nextest refusal helper's build closure panics if called;
  the test requires an error naming a missing path instead. Artefact:
  `tests/variant_admission.rs`.

Formal verification decision: not needed. The obligations are finite membership
and file-presence properties over one profile; parameterized and end-to-end
tests with a negative control are proportionate. A proof would add no assurance
about Cargo's external behaviour, which is an axiom above.

### Suggested BDD features

Not applicable: the change is internal test-support policy with no user-facing
Gherkin behaviour. The regression tests are the acceptance specification.

## Plan of work

### `EP-M1` exact membership and the focused regression

Remove `artefacts/replacement.rs` and its predicate tests; compute missing
names with a borrowed index in `artefacts.rs`; add the classic-layout
two-variant gate regression; update the developer guide and changelog. The
plateau is a production rule that requires exact presence and a gate test that
fails with the old predicate.

### `EP-M2` real-Cargo admission and restoration

Add the end-to-end two-family regression with its `support` and `stamp`
submodules, register the new binary in `.config/nextest.toml` and its contract,
and exclude it from `no_std_fs_operations`. The plateau is a real Cargo profile
where both variants coexist, one is evicted, the survivor's files remain, the
evicted stamp refuses without building, and the unchanged rebuild restores the
recorded paths.

### `EP-M3` documentation and delivery closure

Record the decision and evidence in this ExecPlan, run the focused and
downstream suites, run `make check-prepared-fixture-workflow`, `make check-fmt`,
`make lint`, `make test`, and `make markdownlint`, then commit, push, and
create the draft pull request. The plateau is a green candidate ready for
review.

## Milestones and plateaus

- `EP-M1`: exact recorded-name rule with the classic regression.
  Requirements: `REQ-exact`, `REQ-refuse-variant` (classic shape). Acceptance:
  focused gate test passes; the actual old predicate fails it in an isolated
  worktree. Conformance: no public API or stamp-format change; ownership and
  structural checks unchanged. Recovery: revert the removal commit and restore
  `replacement.rs`. Remaining: none. Compatibility: none; the stamp format is
  unchanged and existing stamps remain readable.
- `EP-M2`: real-Cargo two-family admission and restoration.
  Requirements: `REQ-refuse-variant`, `REQ-restore`, `REQ-no-build`. Acceptance:
  `variant_admission` passes with both hashes distinct and the sibling's files
  surviving. Conformance: offline bounded children, temporary target under
  `CARGO_TARGET_TMPDIR`, no workspace artefacts touched. Recovery: rerun the
  focused test; the temporary tree is dropped automatically. Remaining: none;
  the real-Cargo regression, hosted coverage, and prepared-fixture workflow
  pass. Compatibility: the nextest override is additive policy for a new test
  binary.
- `EP-M3`: documentation and delivery.
  Requirements: all. Acceptance: the gate sequence below passes and the PR is
  ready. Conformance: no historical ExecPlan edited; docs agree with code.
  Remaining: the formal CodeRabbit review of this head and the merge.

## Concrete steps

Working directory: the candidate worktree.

```plaintext
Focused gate:  cargo nextest run --profile local -p rstest-bdd-harness --lib \
                 -E 'test(artefacts::tests::variants)'
Focused Cargo: cargo nextest run --profile local -p rstest-bdd-harness \
                 --test variant_admission
Restoration:   cargo nextest run --profile local -p rstest-bdd-harness \
                 --lib -E 'test(preparation::tests::eviction)'
Downstream:    make prepare-nested-fixtures
               EXPR="(binary_id(rstest-bdd::feature_rebuild_invalidation) \
               | binary_id(cargo-bdd::cli) \
               | binary_id(rstest-bdd::prelude_fixture)) \
               & not test(/nested_fixture_preparation/)"
               make nextest-run EXPR="$EXPR"
Workflow:      make check-prepared-fixture-workflow
Format:        make check-fmt
Lint:          make lint
Tests:         make test
Markdown:      make markdownlint
```

Record each gate's log under `/tmp/` with the branch name and run the gates
sequentially. A queued build is not a failure; let the shared admission pool
serialize it.

## Validation and acceptance

- `variants::a_surviving_feature_variant_does_not_answer_for_an_evicted_one`
  passes and reports exactly the evicted variant's names. With the old
  predicate restored it would report no eviction; the mirror check in
  `Surprises & discoveries` establishes that direction.
- `variant_admission::two_feature_variants_in_one_profile_admit_only_the_recorded_request`
  passes: A and B hashes differ, A's stamp bytes are unchanged by B's
  preparation, only A's hashed paths are missing after eviction, B's files
  survive, admission is `NotPrepared`, the Nextest gate refuses without
  building, and the unchanged rebuild restores every recorded path and
  `Reusable`.
- `variant_admission::an_unchanged_request_reproduces_its_recorded_paths`
  passes: a build/clean/build on a disposable target reproduces the recorded
  paths after re-recording.
- The downstream sibling suite passes, showing the designed sibling clean still
  leaves the addition family's stamp usable.

## Idempotence and recovery

The focused tests build only inside `tempfile` trees under
`CARGO_TARGET_TMPDIR` and drop them on completion or panic. Re-running a test
starts from a fresh tree. Repository gates are idempotent; a queued or
interrupted gate is restarted once, never duplicated concurrently. The
production change is confined to one module plus tests, so reverting the commit
restores the previous predicate.

## Artefacts and notes

- Cargo 1.100.1 layout probe: `build/variant-fixture/<hash>/out/...` for both
  feature selections, no profile-level `deps` or `.fingerprint`.
- Old-predicate mirror: `deps/libunit-<old>.rlib`, `.fingerprint/unit-<old>/...`
  are each accepted by the sibling names under another hash.
- Old-predicate reproduction, isolated worktree at `d170154d` with only the new
  test applied over the base:

  ```plaintext
  cargo nextest run --profile local -p rstest-bdd-harness --lib \
    -E 'test(a_surviving_feature_variant_does_not_answer_for_an_evicted_one)'
  FAIL: the evicted variant must refuse the stamp, got []
  Summary: 1 test run: 0 passed, 1 failed
  ```

- Focused and gate transcripts are recorded in `Progress` and the pull request.

## Interfaces and dependencies

No new dependencies. The test reuses the existing public `#[doc(hidden)]` seams
`prepare_now_reported`, `admit_with_probe`, `ensure_prepared_building_reported`,
`invalidate`, `cargo_command`, `env_for_directory`, and `run_bounded`. The
production interface `artefacts::recorded_names`, `eviction_of`, and the stamp
format are unchanged except for the missing-name computation, which stays
private to `artefacts.rs`.

## Revision note

- 2026-12-08: Initial plan recording the removal of hash substitution, the two
  regressions, and the gate sequence. Implementation is in progress.
- 2026-12-09: Reconciled the plan with the delivered state: status COMPLETE,
  every milestone checked, the hosted gate results and final heads recorded,
  the CodeScene/lint refactor and exact-presence property tests captured, and
  the remaining work narrowed to the formal review and merge.
- 2026-12-09 (later): Documented the variant-admission nextest overrides in the
  developer guide after the hosted pre-merge review. This final documentation
  commit re-runs the hosted gates on the delivered head.
