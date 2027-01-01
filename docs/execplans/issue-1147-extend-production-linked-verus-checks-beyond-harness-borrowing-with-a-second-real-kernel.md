# Extend production-linked Verus checks beyond harness borrowing with a second real kernel (#1147)

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances (exception triggers)`, `Risks`, `Progress`,
`Surprises & discoveries`, `Decision log`, `Outcomes & retrospective`,
`Conformance basis`, `Verification plan`, and `Assumptions and limits` must be
kept up to date as work proceeds.

Status: IN PROGRESS

Branch:

```text
issue-1147-extend-production-linked-verus-checks-beyond-harness-borrowing-with-a-second-real-kernel
```

Issue: [#1147](https://github.com/leynos/rstest-bdd/issues/1147). Parent
programme tracker: [#1134](https://github.com/leynos/rstest-bdd/issues/1134).
First additional proof owner:
[#1137](https://github.com/leynos/rstest-bdd/issues/1137).

## Purpose / big picture

The first Verus proof verifies the production harness-borrow kernel, but the
Makefile, lint bridge scripts, contract tests, and proof workflow each name
that one root. This work makes proof infrastructure registry-driven so both the
existing harness-borrow proof and the step-resolution production fold are
verified, negatively controlled, trust-audited, and routed through CI from one
authoritative mapping. It also makes copied or disconnected proofs, missing or
duplicate registry entries, misrouted controls, wrong-region failures,
timeouts, and missing tools fail visibly rather than passing as proof evidence.

The proof implementations and theorem ownership stay with
[#1137](https://github.com/leynos/rstest-bdd/issues/1137). This plan owns the
proof registry, linkage checks, runner, Make delegation, workflow contract, and
infrastructure fixtures.

## Constraints

- Reuse the pinned `rust-prover-tools` runner, Verus `0.2026.11.02.8bf68ee`,
  Z3 4.16.0, and existing Make target names.
- Keep one authoritative mapping in `tools/verus/roots.json`; the Makefile and
  workflow must not carry parallel root, control, or trust lists.
- Preserve the harness-specific bridge checks and all six harness-borrow
  controls, and verify the shipped production declarations and executable
  bodies rather than a copied proof implementation.
- Attribution matters: a failure must name its root, control, or audit target;
  a missing control, wrong-region failure, timeout, or missing tool cannot
  count as a successful negative check.
- Cover production-only changes, shared verifier helpers, tool pins, and
  manifests in both CI event filters, and preserve scheduled and manual runs
  and lint integration.
- Do not add `[skip ci]` or similar markers to pull-request titles or
  descriptions. Keep proof controls distinct from generated Rust mutations.
- Keep Kani coverage explicitly bounded where used; do not add a second prover
  merely to duplicate an existing Verus theorem.
- Keep Python modules within the repository's 400-line limit and pass Ruff,
  Pylint, docstring, type, formatting, and Markdown gates.

## Tolerances (exception triggers)

- If the pinned `prover-tools` runner cannot attribute a root or control without
  introducing a second parser or weakening the zero-trust policy, stop and
  record the exact limitation with evidence.
- If a bridge check cannot establish that a production body is the imported
  body, keep the universal linkage rule failing and record the repository shape
  that needs support before widening it.
- If CI routing or a fixture cannot be exercised deterministically as
  infrastructure, record the command and log location rather than treating a
  skipped or vacuous test as green.

## Risks

- The registry validation is syntactic. A changed production body can invalidate
  a Verus proof while linkage still passes; per-root Verus transcripts remain
  the authority.
- The pinned `audit trust` command collided when several entry roots were passed
  in one invocation, so the runner uses one target per invocation.
- Hosted CI is path-filtered and not a required check; local pinned runs and
  workflow contract tests provide evidence until the pull-request lane runs.

## Progress

- [x] (2027-01-01) Confirm the pinned `prover-tools` capabilities:
  single and repeated `--proof-file` runs,
  `verus analyse-log --require-full --format json --expect-failure`, and
  `audit trust --prover verus --format json`.
- [x] (2027-01-01) Add the authoritative schema version 1 registry in
  `tools/verus/roots.json` for `harness_borrow` (N0–N5) and `step_resolution`
  (S0–S4), including shared trigger paths.
- [x] (2027-01-01) Add typed registry model, validation, generic linkage, and
  bridge dispatch: `scripts/verus_registry_model.py`,
  `scripts/verus_registry_validation.py`, `scripts/verus_proof_registry.py`,
  `scripts/verus_bridge_common.py`, `scripts/verus_proof_linkage.py`, and
  `scripts/check_verus_proofs.py`.
- [x] (2027-01-01) Refactor the two bridge scripts onto shared import and
  declaration helpers while preserving their exported checks and errors.
- [x] (2027-01-01) Add the bounded runner and thin Make delegation:
  `scripts/verus_proof_command.py`, `scripts/verus_proof_runner.py`,
  `scripts/run_verus_proofs.py`, and the `verus-check`, `verus`,
  `verus-negative`, and `verus-trust-audit` recipes in the Makefile.
- [x] (2027-01-01) Add registry, linkage, runner, Make-contract, fixture,
  workflow-contract, and bridge tests, including missing, duplicate,
  disconnected, copied, and misrouted fixtures, timeout and missing-tool
  failures, and a production-only edit that leaves the proof tree unchanged.
- [x] (2027-01-01) Regenerate both workflow event path filters from the registry
  (80 paths) and add `make build-python` and `make verus-check` to the proof
  lane while retaining schedule, dispatch, permissions, and artefacts.
- [x] (2027-01-01) Run the pinned positive gates on the worktree:
  `make verus` reports 43 verified for `harness_borrow` and 48 for
  `step_resolution`; `make verus-negative` rejects all 11 controls at their
  registered regions; `make verus-trust-audit` audits 13 targets with zero
  trusted items. Evidence is retained under `target/verus-run/`.
- [x] (2027-01-01) Run `make lint-python` green and all 114 proof infrastructure
  tests green before documentation and full repository gates.
- [x] (2027-01-01) Commit the registry-driven infrastructure as `e228ca628`,
  push the branch, and open draft pull request
  [#1170](https://github.com/leynos/rstest-bdd/pull/1170) stacked on #1137's
  branch. The push and pull-request proof workflows both passed on that
  revision, while CI's type-check step caught a typed-callable issue in the
  registry test and CodeScene flagged the new Python modules.
- [x] (2027-01-01) Address every local CodeRabbit review finding: remove dated
  verification counts from maintained documentation; scope `VERUS_FLAGS` to
  positive runs and fresh-evidence guarantees to the three runner targets; add
  structured NumPy docs to public interfaces and dataclasses; include module
  visibility and explicit `#[path]` resolution in linkage; reject escaped proof
  inputs using resolved containment; scan the proof root for copied production
  items; centralize normalized region paths in validation; parse structured
  JSON from stdout only; and pass `--no-install-missing` on every `verus run`.
  Added regression tests for visibility-qualified conditional modules, explicit
  module-entry paths, proof-root copies, escaped and negative-tree proof
  inputs, stdout/stderr separation, and positive-only `VERUS_FLAGS` forwarding.
- [x] (2027-01-01) Refactor the new Python modules for CodeScene health:
  validation, linkage, bridge, model, runner, and command modules all score
  10.00. Re-ran `make check-fmt`, `make markdownlint`, `make lint-python`
  (including interrogate, Ruff, Pylint, the df12 plugin, and ambrleaks),
  targeted proof tests (128 passed), full `pytest scripts/tests` (1,241 passed),
  `make test-workflow-contracts` (566 passed), `make verus-check`, and the
  pinned `make verus`, `make verus-negative`, and `make verus-trust-audit`
  gates (43/48 verified, all 11 controls rejected at their regions, 13 targets
  with zero trusted items). `make typecheck` was not run locally because the
  Cargo compile queue was saturated and pinned `ty` 0.0.74 was unavailable
  offline; the changed Python files pass the installed `ty` 1.5.0 check, and
  hosted CI owns the pinned type check.
- [x] (2027-01-01) Repair the three hosted CI failures reported on `ed665a404`
  (run 53074747038): record the `score::SpecificityScore` path change in
  `tools/public-api/rstest-bdd.api`; bump the published-GPUI fixture cache
  generation to `v3` and stamp staged crate mtimes with `tar -xzmf` plus a
  behavioural freshness test; pass the test interpreter as `PROJECT_PYTHON` from
  `run_make` so Windows recipe shells do not strip the native uv path, and
  emit POSIX relative import paths in the step-resolution bridge fixture.
- [x] (2027-01-01) Repair the remaining Windows failure on `12181d0a1`: the
  recipe reached the Python runner, which cannot execute the POSIX shell
  stand-in as a native child (WinError 193). Generate the stand-in as a Python
  script run by the test interpreter (`a6b2293ae`), which keeps the contract
  tests portable.
- [x] (2027-01-01) Confirm hosted CI and CodeScene green on `a6b2293ae`
  (CI run 53084152991): `lint` including the public-API recording,
  `published-gpui`, `build-test (linux, default features)`, both Windows
  `build-test` legs, MSRV 1.88/1.89, CodeScene, and Proofs (push and pull
  request) all pass. The local CodeRabbit review of the repair commit is clean
  and the full scripts suite passes (1,243 tests).
- [ ] Mark the pull request ready, clear any review threads, and merge after
  #1137 lands; verify the landing SHA and post-merge main CI.

## Surprises & discoveries

- The pinned `verus run` accepts repeated `--proof-file` arguments, but runs
  them as an ordered fail-fast batch. Per-root calls retain per-root
  transcripts, analyser JSON, and failure attribution.
- `audit trust` accepts multiple paths syntactically, but a combined invocation
  over the checked-in roots collided on module path resolution. Per-target
  invocations return schema version 1 reports with `provers: ["verus"]`,
  positive `files_audited`, and an `items` list.
- The analyser is authoritative for normalized control regions (for example
  N5's `negative/../model_lemmas.rs:88-98`); evidence records both the
  registered region and the analysed result.
- The minimum proof fixture needed realistic gated/shipped declarations and a
  contracted function so the existing harness bridge handler could operate
  against a temporary `VERUS_REPO_ROOT`.

## Decision log

- D1 (2027-01-01): Use one JSON registry with schema version 1 rather than
  Makefile variables or workflow-only lists. Validation and linkage run before
  Verus so malformed mappings cannot silently narrow proof coverage.
- D2 (2027-01-01): Keep the existing two bridge scripts as registry-dispatched
  handlers, and move shared import/module/witness logic into
  `scripts/verus_bridge_common.py` rather than duplicating condition and
  duplicate checks.
- D3 (2027-01-01): Invoke the pinned runner once per registered root, control,
  and trust-audit target. Batch `verus run` is fail-fast, and combined
  `audit trust` collided on module paths.
- D4 (2027-01-01): Derive workflow path filters from `registry.trigger_paths()`
  and assert exact equality for both `push` and `pull_request` in the workflow
  contract test, rather than maintaining a second path list.
- D5 (2027-01-01): Treat a negative control as successful only when it exits
  non-zero and `verus analyse-log --require-full --expect-failure` returns
  schema version 1 JSON with `outcome: "errors"`, `run_mode: "full"`,
  `passed: true`, and `expectation.matched: true`.
- D6 (2027-01-01): Reject trust reports unless `provers == ["verus"]`,
  `files_audited > 0`, and `items` is empty; write one report per target and a
  summary rather than accepting an aggregate command's unchecked exit code.
- D7 (2027-01-01): Do not add Kani harnesses for these kernels. The existing
  Verus theorems are unbounded; bounded Kani enumeration would duplicate them,
  and any future use must document bounds and commands separately.
- D8 (2027-01-01): Group runner CLI options into `ProofGateOptions` and Make
  invocation options into `MakeOptions` to keep CLI, helper, and lint parameter
  surfaces small without suppressions.

## Outcomes & retrospective

Implementation, review remediation, and local pin-level verification are
complete; hosted CI and merge are in progress. The proof evidence is
reproducible with `make verus-check`, `make verus`, `make verus-negative`, and
`make verus-trust-audit` using the pins in `tools/`; evidence directories are
retained under `target/verus-run/`. The missing, duplicate, disconnected,
copied, misrouted, timeout, missing-tool, wrong-region, visibility-qualified
conditional module, explicit `#[path]`, and production-only change cases are
covered by the new Python tests. The fresh evidence directories from the final
local run are `target/verus-run/positive-1e7mt2wa`,
`target/verus-run/negative-_q0aqgp5`, and
`target/verus-run/trust-audit-mixse2cj`.

This change set modifies no Rust production code, so it adds no mutation
targets of its own. The domain mutation evidence remains the `cargo-mutants`
run recorded for the step-resolution fold in the #1137 ExecPlan: 35 mutants over
`resolution.rs` and `score.rs` (22 caught, 7 unviable, 3 equivalent missed
inside an outer `!=` guard, and 3 timeouts, two non-terminating loop-counter
mutants and one build-lock timeout subsequently caught in isolation). The new
proof infrastructure preserves the distinction between those generated Rust
mutations and the 11 seeded Verus proof controls.

## Conformance basis

Upstream requirements are issue #1147's acceptance criteria and verification
section, the #1134 programme criteria, and #1137's ownership of the
step-resolution kernel and theorem. Architecture references are
[ADR-0041](../adrs/adr-0041-typed-harness-context-extractors.md) for the first
proof and
[ADR-0045](../adrs/adr-0045-registry-driven-verus-proof-infrastructure.md) for
the registry and runner decision. Documentation references are
`tools/verus/README.md`, `docs/developers-guide.md` proof inventory,
`docs/testing-strategy.md` negative-control and proof-limit sections, and
`docs/repository-layout.md` formal verification section.

## Verification plan

Obligations and evidence:

1. Registry and linkage: load the real registry and both roots; accept a
   minimal linked fixture; reject missing, duplicate, disconnected,
   unregistered, conditional, copied, and misrouted entries through both unit
   and Make contract tests. Evidence:
   `scripts/tests/test_verus_proof_registry.py`,
   `scripts/tests/test_verus_proof_linkage.py`,
   `scripts/tests/test_check_verus_proofs.py`, and
   `scripts/tests/test_verus_makefile_fixture_contract.py`.
2. Pinned execution and attribution: run both positive roots, all 11 controls,
   and all 13 trust-audit targets with the pinned tools; require per-root and
   per-control evidence; exercise wrong-region, unexpectedly verified, timeout,
   missing-tool, missing-control, and trusted-item failures with deterministic
   stand-ins. Evidence: `make verus`, `make verus-negative`,
   `make verus-trust-audit`, `scripts/tests/test_run_verus_proofs.py`, and
   `scripts/tests/test_verus_makefile_contract.py`.
3. CI routing as infrastructure: assert both event path filters exactly match
   the registry, cover production-only sources, module entries, shared helpers,
   pins, manifests, and workflow, and preserve schedule, dispatch, permissions,
   and uploaded evidence. Evidence:
   `scripts/tests/test_verus_makefile_workflow_contract.py` and YAML parsing.
4. Production-only change: edit only a fixture production source while keeping
   the proof tree byte-identical, then run `make verus` and confirm the proof
   root still executes and retains evidence. Evidence:
   `test_production_only_change_still_runs_the_unchanged_proof`.
5. Repository gates: run Python lint, typecheck, formatting, Markdown,
   spelling, and full test gates as required by the branch, then publish the
   draft pull request for hosted CI and review.

## Assumptions and limits

- Assumption: the Cargo module entry and production source paths in the
  registry identify the files compiled by the workspace; `make verus-check`
  checks module declaration resolution and proof-root imports.
- Assumption: the pinned tool's analyser and audit JSON schema version 1 is
  stable for Verus `0.2026.11.02.8bf68ee`; any bump follows the documented
  release-bump procedure and re-runs all gates.
- Boundary: the proofs are unbounded over the modelled sequences but establish
  only the imported pure kernels. Adapter candidate construction, regex
  matching, runtime selection wiring, editor diagnostics, and mutation parity
  remain with property, parity, behavioural, and mutation tests owned by the
  domain work.
- Boundary: the trust audit's zero-trusted-items result applies to the
  registered Verus files under the current policy; it does not audit the
  production Rust bodies or their conventional test suite.
- Boundary: `VERUS_TIMEOUT_SECONDS` bounds each child process tree (default
  900 s) and evidence directories are fresh per invocation; pinned archives are
  Linux x86_64. The workflow is path-filtered and not a required check.
- Outstanding claim: the stacked pull request is not yet merged. Obstacle:
  #1137 owns the prerequisite branch and has not landed; the child cannot merge
  before its base. Compensating evidence: hosted pull-request CI on `a6b2293ae`
  (run 53084152991) is green for `lint` (including the public-API recording and
  type check), `published-gpui`, all three `build-test` legs, MSRV 1.88/1.89,
  CodeScene, and both proof workflows; the retained `verus-transcripts`
  artifact from Proofs run 53084152998 records both positive roots, all 11
  controls, and 13 zero-trust audit targets; local formatting, Markdown,
  spelling, Python lint, full script tests (1,243 passed), workflow contracts
  (566 passed), and the repair-commit CodeRabbit review are clean; the #1134
  tracker evidence comment is posted at issuecomment-8273283484. Follow-up:
  once #1137 lands, rebase the child on `main`, re-run the gates, mark ready,
  and merge; verify the landing SHA and post-merge main CI.
- Outstanding claim: Kani does not cover either kernel. Obstacle: both kernels
  have unbounded Verus proofs; a bounded harness would duplicate rather than
  strengthen them. Compensating evidence: the Verus theorem, witnesses, seeded
  controls, and trust audit. Follow-up: any future Kani work must state its
  explicit bounds and runnable command separately.
- Outstanding claim: the best-candidate fold's independent proptest oracle is
  test-only. Compensating evidence: `resolution_props.rs` comparison and the
  production import in `verus/step_resolution/main.rs`; follow-up: keep any
  reference implementation test-only.

## Revision note

2027-01-01: Created the living plan while implementing #1147 on the stacked
branch from #1137's proof work; recorded the registry, linkage, runner,
fixture, workflow, and pinned proof results.

2027-01-01: Repaired the hosted CI failures on the initial pull-request head
(public-API recording, stale published-GPUI cache rlib, and Windows recipe and
stand-in invocation paths), confirmed every hosted check green on `a6b2293ae`,
and recorded the prerequisite-blocked merge state.

2027-01-01: Renumbered this plan's decision record from ADR-0043 to ADR-0045
because `main` allocated ADR-0043 to capability-scoped preparation filesystem
access and the GPUI 0.3 branch reserved ADR-0044, updating every inbound link.
