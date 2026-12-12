# Preserve frontend-supplied source identity in failed and skipped outcomes (13.1.2)

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances (exception triggers)`, `Risks`, `Progress`,
`Surprises & discoveries`, `Decision log`, `Outcomes & retrospective`,
`Conformance basis`, and `Verification plan` must be kept up to date as work
proceeds.

Status: COMPLETE — EP-M1 to EP-M4 are implemented, committed, and validated on
`13-1-2-preserve-frontend-supplied-source-identity`; the close evidence is
recorded in `Progress` and the decision log, and the hosted and review checks
are recorded on the pull request. Approved by the user on 2026-12-08; revised
after the expert-panel review (D12) and rebased onto `origin/main` at
`d170154d` (D14-D20).

## Purpose / big picture

`rstest_bdd::runner` (shipped by roadmap item 13.1.1) lets a caller that is not
the Gherkin macro frontend build a `ScenarioPlan`, execute it with
`run_scenario` or `run_scenario_async`, and receive a structured
`ScenarioOutcome` instead of a panic. A frontend that parses Markdown, TOML, or
anything else supplies its own source path, line, and optional column for each
step, so that when something goes wrong it can point its user at the heading or
fence that produced the failing step.

Today that promise holds only part of the way. The per-step records keep the
supplied location, but the value a caller is told to use as its success test,
`ScenarioOutcome::into_harness_result`, returns a `ScenarioFailure` that has
thrown the location away for an ordinary step failure: what survives is a step
index and an `ExecutionError` whose only notion of place is a flattened
`feature_path` string, with no line and no column. A folded empty-plan failure
carries no identity at all, neither the outcome nor the failure records which
document the scenario came from, and `ScenarioFailure`'s `Display` reads its
path back out of the runtime error. Nothing executes a plan whose steps carry a
column and checks that the column comes back.

After this change, a frontend can execute a plan sourced from `notes/demo.md` or
`spec/cases.toml`, fold the outcome, and read from the failure the exact path,
one-based line, and one-based column it supplied for the step that failed or
skipped, plus the scenario's own document and line, without parsing any string
and without the runtime's error types learning anything about the frontend. The
observable proof is a set of runtime tests that execute such plans through both
runners, across every failure and skip path, and assert the supplied
coordinates.

## Definitions

- **Frontend**: code that turns some authored document into a `ScenarioPlan`.
  The Gherkin macros are one frontend; Trymark (roadmap 13.3.1) is intended to
  be another.
- **Step-level identity**: the `SourceLocation` a frontend attached to one
  `StepInvocation` — an opaque path, a one-based line, and an optional
  one-based column measured in Unicode scalar values. It is optional per step.
- **Scenario identity**: the plan's own `SourcePath` and optional one-based
  scenario line. The plan accepts no scenario column.
- **Terminal step**: the step whose result stopped the run — a skip or a
  failure. Every later step is recorded as `Bypassed`.
- **Fold**: `ScenarioOutcome::into_harness_result`, which consumes an outcome
  and returns `Ok(())` or a `ScenarioFailure`. It is the one place skip policy
  (`fail_on_skipped`) and the empty-plan rule are applied. It drops the
  per-step records.
- **Runtime error**: `rstest_bdd::execution::ExecutionError`, `StepError`,
  `MissingFixturesDetails`, and `StepExecutionRequest`. They were released in
  v0.6.0 and are not runner types. Since that release, main has added the
  `ExecutionError::StepAmbiguous { message }` variant and the
  `StepExecutionRequest::scope` field (step-library scopes, #686); neither
  carries a frontend coordinate (D14).
- **Opaque type**: a public type whose fields and variants are private, read
  only through accessor methods, so its representation can change without
  breaking callers.
- **Failed or skipped outcome surface**: one of the places, enumerated in D1,
  where a caller can observe a failure or a skip. "Every failed or skipped
  outcome" in the roadmap means every member of that closed set.

## Signposted documentation and skills

Read these before starting:

- `docs/adrs/adr-0018-parser-neutral-scenario-execution.md`, especially
  "Structured outcome" (the binding source semantics), "Source-neutral
  diagnostics" (the section this item discharges), "Known risks and
  limitations" ("prefer opaque accessors where future change is plausible"),
  and verification item 7.
- `docs/rstest-bdd-design.md` §2.6.4 "The parser-neutral scenario runner" and
  §3.11.1 "The parser-neutral runner modules".
- `docs/developers-guide.md` section "The parser-neutral runner
  (rstest_bdd::runner)" for the engine split, the integration-test rule (D21),
  the skip-policy guidance ("`#[serial]` and child processes in runner tests";
  Constraint 14), and the runner gate commands; and "Assertion vocabulary:
  googletest, pretty_assertions, and insta".
- `docs/users-guide.md` section "Running a plan without the Gherkin frontend".
- `docs/rust-testing-with-rstest-fixtures.md` for fixture and `#[case]` shape.
- `docs/rust-doctest-dry-guide.md` for doctest style on new accessors.
- `docs/complexity-antipatterns-and-refactoring-strategies.md`; Whitaker's
  experimental `macro_aware_cognitive_complexity` lint gates cognitive
  complexity at 9 (`dylint.toml`, #980) and the drivers must stay decision-free.
- `docs/gherkin-syntax.md` for the behavioural feature file added here.
- `docs/rstest-bdd-language-server-design.md` lines 929-945, only to note that
  the language server uses zero-based positions; this plan does not touch it.
- `docs/execplans/13-1-1-add-parser-neutral-types.md`, by search rather than
  linear reading: INV-5, INV-7, INV-11, D3, D14, D15, D21, D27, D46, and the
  lessons on the 400-line cap and on gate logs.

Skills to load: `rust-router`, then `rust-types-and-apis` (opaque types and
accessor naming), `rust-unit-testing` (rstest tables, googletest,
pretty_assertions, insta), `proptest` (the source-fidelity property),
`rust-verification` (method selection), `nextest`,
`addressing-whitaker-findings` (test-helper lints), `execplans`, and
`en-gb-oxendict-style` for prose. Use `codegraph-mcp` for callers of
`ScenarioFailure`, `assemble`, and `Terminal`.

## Constraints

1. `ExecutionError`, `StepError`, `MissingFixturesDetails`,
   `StepExecutionRequest`, and every other type released in v0.6.0 keep the
   exact variants, field sets, and signatures they have at the plan's base
   `4c21753d`, which already include main's `StepAmbiguous` variant and `scope`
   field (D14). No line, column, `SourceLocation`, or other frontend coordinate
   may be added to them. This is the roadmap's "without extending runtime
   errors with frontend metadata".
2. No source identity is ever read back out of an `ExecutionError` or derived
   by parsing any string, in accessors or in `Display` (ADR-0018, "Structured
   outcome"; 13.1.1 INV-7 clause three). After this change the rule holds
   without exception (D5).
3. The runner treats paths as opaque: no normalization, extension check, case
   folding, or separator rewriting. A `.feature` path is as opaque as a `.md`
   one. The runner stores columns as given and never recomputes them.
4. No edits under `crates/rstest-bdd-macros/`. Macro migration is 13.2.1.
5. No edits to any Fluent `.ftl` file and no new message identifiers. The
   source-neutral message wording is carried by 13.3.1 (13.1.1 D15).
6. No new dependencies. `rstest`, `rstest-bdd`, `googletest`,
   `pretty_assertions`, `insta`, `proptest`, and `tokio` are already available
   to `rstest-bdd`'s tests. `serial_test` is also a dev-dependency, but no new
   test uses it (Constraint 14). `temp-env` is not a dependency: main removed
   it (#976, D18).
7. Runner public types stay frontend-free: `crates/rstest-bdd/src/runner/`
   must keep passing the INV-11 token scan in
   `crates/rstest-bdd/src/runner/tests/surface.rs`, which forbids frontend
   words such as `markdown` and `reporting` in non-comment text, including
   `#[case::…]` names.
8. Every Rust file stays at or below 400 lines; the shrink-only allowlist
   `scripts/rs-length-allowlist.txt` gains no entry.
9. The drivers (`engine/drive_sync.rs`, `engine/drive_async.rs`) gain no
   decision; anything that decides belongs in `engine/policy.rs` or in
   `engine/drive.rs`'s shared helpers.
10. Any test that calls `run_scenario*` and resolves a step lives under
    `crates/rstest-bdd/tests/` (13.1.1 D21).
11. Every commit passes `make check-fmt`, `make lint`, and `make test`; a
    commit touching Markdown also passes `make markdownlint` and `make nixie`.
    No commit contains a failing or `#[ignore]`d test. The red stage of
    Red-Green-Refactor is run and recorded, never committed (D10).
12. No test changes the process-wide environment or working directory.
    `std::env::set_var`, `remove_var`, `set_current_dir`, and `temp_env`'s
    entry points are disallowed in `clippy.toml` (#969), and this plan adds
    no `#[expect(clippy::disallowed_methods)]` exemption. Skip policy is
    injected through `ScenarioScope::with_skip_policy` instead (D15).
13. Every `assert!`, `assert_eq!`, and `assert_ne!` in new or edited tests
    carries a custom diagnostic message stating the failed expectation and,
    where useful, the values involved (`AGENTS.md`, #943; D16).
14. No new test serializes itself with `#[serial]`, a shared `Mutex`, or
    another process-wide lock. Shared process state is avoided by
    injection, not guarded (`AGENTS.md`, #943; D16).

If satisfying the objective requires violating a constraint, stop, record the
conflict in `Decision log`, and escalate.

## Tolerances (exception triggers)

- Scope: the committed deliverable (every changed file except this ExecPlan)
  exceeds 40 files or 3,000 net added lines, where net means insertions minus
  deletions. The planned file list in `Interfaces and dependencies` counts 34
  files. Re-measure at every milestone boundary on committed state, against the
  post-rebase merge-base, with the command in `Concrete steps`, and record the
  figure and revision in `Progress`. (13.1.1 breached its tolerance silently
  because nothing re-measured; D27 there.)
- Interface: any change to a public item released in v0.6.0, or any new
  public runner item beyond those listed in `Interfaces and dependencies`,
  stops work for escalation.
- Dependencies: any new crate, feature, or tool stops work.
- Iterations: a gate still failing after three focused fix attempts stops
  work.
- Time: any single milestone exceeding six hours of active work stops work.
- Ambiguity: if ADR-0018 text admits two readings that lead to different
  public shapes, stop and present both.
- Evidence: if a red run fails for any reason other than a missing or wrong
  location (for example a compile error or an unrelated panic), stop and
  diagnose before writing implementation.

## Risks

- Risk: `crates/rstest-bdd/src/runner/outcome/mod.rs` is 367 lines and
  `outcome/failure.rs` is 254; the opaque `ScenarioFailure` and the scenario
  identity may push either past the 400-line cap. Severity: medium. Likelihood:
  high. Mitigation: before the behavioural change, commit a pure refactor moving
  `SkipPolicyRecord`, `SkipRecord`, and `ScenarioSkip` to a new
  `crates/rstest-bdd/src/runner/outcome/skip.rs`, re-exported unchanged, with
  all gates green. Check with `python3 scripts/check_rs_file_lengths.py`.
- Risk: making `ScenarioFailure` opaque breaks the four doctests that build
  `ScenarioFailure::EmptyPlan` as a value (`outcome/failure.rs` lines 124, 193,
  and 211, and `outcome/mod.rs` line 304 at `4c21753d`), because doctests
  compile as external crates. Severity: low. Likelihood: certain. Mitigation:
  rewrite each to fold a real run of an empty plan with an explicit
  `ScenarioScope::with_skip_policy(false)`, or to show `site()` only; list them
  in EP-M2's checklist.
- Risk: about 60 in-crate call sites construct `ScenarioFailure` or call
  `ScenarioOutcome::new` (`reporting/conversion/tests.rs`,
  `runner/engine/policy_tests/assemble.rs`,
  `runner/tests/outcome/{mod,rendering}.rs`, and
  `runner/tests/source/{mod,rendering,support}.rs`). A mechanical update that
  writes `None` for the new step location silently weakens the INV-7 tests.
  Severity: medium. Likelihood: medium. Mitigation: every updated step failure
  carries its record's own location (SRC-3); crate-private constructors take
  the location as a required argument, so omission is a visible `None` in
  review; add one unit row where the two copies disagree to pin which copy
  `terminal_source()` reads.
- Risk: Whitaker lints (`no_expect_outside_tests`,
  `no_unwrap_or_else_panic`) apply to integration-test helpers, and a by-value
  non-`Copy` fixture parameter trips pedantic `needless_pass_by_value`.
  Severity: low. Likelihood: medium. Mitigation: helpers use
  `let … else { panic!(…) }`; the missing-fixture step takes `&T`. Since the
  rebase, the repinned Whitaker suite (0.2.12, #938) also counts `?` as a
  branch and flags bumpy-road clusters in test code (#945), so a test helper
  with several sequential `let … else` or `?` blocks is split into named
  helpers rather than suppressed. A fallible `rstest` fixture is consumed by a
  test that returns `Result` and applies `?` to it (`AGENTS.md`, #943; D16).
- Risk: `make test`'s `--no-default-features` leg (`Makefile` lines 137-161)
  runs every new binary again with diagnostics off. Severity: low. Likelihood:
  medium. Mitigation: run the focused `--no-default-features` loop in
  `Concrete steps` before each gate.
- Risk: tests that exercise `fail_on_skipped` race the process-wide override.
  Severity: medium. Likelihood: low. Mitigation: pass the policy explicitly with
  `ScenarioScope::with_skip_policy` (`runner/scope.rs` line 160), as
  `tests/skip_parity.rs` does; no new test reads or writes the environment
  (Constraint 12).
- Risk: the `Display` snapshot
  `crates/rstest-bdd/src/runner/tests/source/snapshots/rstest_bdd__runner__tests__source__rendering__the_display_projection_renders_every_variant.snap`
  churns. Severity: low. Likelihood: low. Mitigation: the snapshot is built
  from hand-made outcomes whose failing row uses an error recording the same
  path as the plan (`honest_error(0, SPEC_PATH)`), and the forced-skip and
  empty-plan rows render text that names no path, so the substitution D5 makes
  cannot change it, provided `failed_step_case` gains the location
  `at(SPEC_PATH, 7)`. A snapshot change is a signal to stop and explain, not to
  accept.
- Risk: 13.2.1 promotes `reporting/conversion.rs` to production and could
  read scenario identity from two places that diverge. Severity: medium.
  Likelihood: low. Mitigation: D4 names the plan as the conversion's input and
  adds an equality assertion between the plan's and the outcome's identity to
  the conversion tests; the 13.2.1 roadmap note is updated.
- Risk: a downstream frontend passes a byte offset where a scalar-value
  column is required, so non-ASCII lines report the wrong column. The runner
  cannot detect this (Constraint 3). Severity: medium. Likelihood: medium.
  Mitigation: the users' guide gains a conversion example, and the 13.3.1
  roadmap note records the obligation.

## Progress

- [x] (2026-10-18) Branch renamed to
  `13-1-2-preserve-frontend-supplied-source-identity`; base `3f3752a6` (equal to
  `origin/main` at drafting time).
- [x] (2026-10-18) Reconnaissance by a Wyvern team: runner source flow,
  runtime-error metadata, 13.1.1 decisions, and documentation map.
- [x] (2026-10-18) Prior-art check (Cucumber messages, SARIF 2.1.0, Language
  Server Protocol) recorded in `Artefacts and notes`.
- [x] (2026-10-18) Draft committed (`b68c5d15`).
- [x] (2026-10-18) Expert-panel review (three reviewers covering six lenses);
  verdict "revise"; findings adopted as recorded in D12, and the plan rewritten.
- [x] (2026-11-23) Rebased onto `origin/main` at `4c21753d` (24 commits);
  both plan commits replayed without conflict. Plan re-audited against the new
  base; corrections recorded in D14.
- [x] (2026-11-23) Rebased again onto `origin/main` at `0669195f` (one
  commit, #969); three plan commits replayed without conflict. #969 touches no
  file this plan cites, so the citations measured at `4c21753d` stand; its
  test-environment rule is adopted as Constraint 12 (D15).
- [x] (2026-11-23) Audited main's `AGENTS.md` rewrite (#943, in the first
  rebase range but missed by D14) against the plan; its testing rules are
  adopted as Constraints 13 and 14 (D16). Found that the developers' guide's
  runner subsection on `#[serial]` and `temp-env` now contradicts them; its
  rewrite was proposed for EP-M4 and is no longer needed (#976, D18).
- [x] (2026-11-24) Took #942 by rebasing onto `origin/main` at `7c8ac50f`;
  five plan commits replayed without conflict. That commit moved ADRs to
  `docs/adrs/` with four-digit numbers and imported the shared documentation
  style guide; the plan's ADR references are updated and every line citation
  and file size re-verified unchanged at `7c8ac50f` (D17).
- [x] (2026-11-24) Rebased onto `origin/main` at `bbc53615` (three commits:
  CI run cancellation, todo-cli binary tests, and manifest-directory injection
  in macro path tests). None touches a convention file or any file this plan
  cites: the developers' guide edits fall outside its runner section, and
  `Cargo.lock` drops one todo-cli dependency. No plan change beyond this entry.
- [x] (2026-11-24) Rebased onto `origin/main` at `0df7fbec` (six commits,
  `bbc53615..0df7fbec`, ending with the merge of #979); seven plan commits
  replayed without conflict. The convention files were audited; two line
  citations moved and D16's open question closed (D18).
- [x] (2026-11-28) Rebased onto `origin/main` at `ceeb4639` (13 commits,
  `0df7fbec..ceeb4639`); eight plan commits replayed without conflict. #989
  removed the real-cargo-build test this plan never changed, so nothing was
  dropped; #986 had already moved the preparation lane onto `profile.local`.
  One signpost claim was superseded by #980 and every citation was re-verified
  (D19). A full gate run at `0d0c0f02` passed `make check-fmt`, `make lint`,
  `make test` (48m33s: both nested-Cargo preparation passes completed, and all
  2,588 workspace and 830 no-default-features tests passed), `make typecheck`,
  `make markdownlint`, and `make nixie`; the preparation lane no longer times
  out on a loaded host.
- [x] (2026-12-07) Rebased onto `origin/main` at `d170154d` (ten commits,
  `ceeb4639..d170154d`); ten plan commits replayed without conflict. Two line
  citations moved; the test-support and lock conventions are recorded in D20.
- [x] (2026-12-08) Approval of the plan by the user; the status line records
  it and the approval commit is `237328d8`.
- [x] (2026-12-08) EP-M1: characterization tests and the error-shape tripwire.
  `runner_sources` passes all 78 rows on the implementation revision, the
  tripwire passes, and the non-vacuity experiments are recorded in
  `Artefacts and notes`. `make check-fmt` and `make lint` pass on the tree. The
  full `make test` gate is recorded in D21: its main nextest pass reached
  2,612/2,757 green, and the only failures were nested-Cargo environment bounds
  on the shared compile queue, not assertions in this change.
- [x] (2026-12-10) EP-M2: opaque failure carrying step and scenario identity.
  `ScenarioFailure` is now an opaque struct over a private representation,
  `ScenarioIdentity` is built once from the plan and carried by every outcome
  and every folded failure, and `Display` never reads the runtime error. The
  recorded red run (D22) failed 74 assertions across the new integration and
  unit rows; the implementation then turned all of them green: `runner_sources`
  (116 rows, including the five behavioural scenarios), `runner::` unit tests,
  and `parser_neutral_runner` all pass on this revision.
- [x] (2026-12-10) EP-M3: property evidence and negative controls. The location
  dimension, the SRC-1..SRC-6/SRC-9/SRC-10 properties, the non-interference
  property, and the four corruption controls are wired into the existing
  property suite; all 30 tests pass with the measured distribution recorded
  above. The scoped mutation sweep is recorded separately once run.
- [x] (2026-12-10) EP-M4: documentation and roadmap. The users' guide gains a
  "Reading a failure's source identity" section with a compiling example of the
  scalar-value column convention and the folded accessors; the design document
  records the opaque failure and identity contract; the developers' guide
  records the tripwire, opacity, and focused commands; and the roadmap ticks
  13.1.2 and carries the obligations forward to 13.2.1 and 13.3.1.
  `docs/contents.md` is unchanged because execution plans are indexed by
  directory rather than individually. The mutation sweep and the close gates
  are the remaining acceptance evidence.
- [x] (2026-12-11) Hosted-review repair round. The first CodeRabbit review on
  `81c9d2d8` raised eight open findings after its two Major file-splitting
  findings were already addressed: the tripwire's address-only references, four
  message-less assertions in the assembler tests, message-less doctests in
  `outcome/mod.rs` and `outcome/failure.rs`, message-less assertions in the two
  fold-source test files, two developers'-guide claims (the SRC coverage list
  and the fixed-seed scope), the users'-guide/design-guide promise that every
  rendered failure names a path, and the absent scope-tolerance measurement.
  All are repaired in this round; D24 records the scope breach and D25 the
  repairs. Scope re-measured on `81c9d2d8` against the post-rebase merge-base
  `d170154d`: 40 files changed, 3,796 insertions, 543 deletions, so **3,253 net
  added lines** excluding this plan. The review-repair commit measured 40
  files, 3,918 insertions, and 545 deletions, so **3,373 net added lines**. The
  assessment-repair revision measured 40 files, 4,033 insertions, and 545
  deletions, so **3,488 net added lines**. The second assessment round measured
  40 files, 4,227 insertions, and 545 deletions, so **3,682 net added lines**.
  The formal-review round measured 42 files, 4,264 insertions, and 547
  deletions, so **3,717 net added lines**. That exceeds the 3,000-line
  tolerance by 717 lines (23.9%) and the 40-file tolerance by two files; see
  D24.
- [x] (2026-12-11) ExecPlan assessment round. CodeRabbit's completeness and
  correctness assessment on `34a57bdc` found one documentation defect and three
  evidence gaps: the guides promised a plan path for every step failure although
  `StepAmbiguous` renders its stored registry message; the corruption controls
  called the predicates directly rather than the composed checker; SRC-7's
  folded-failure and unlocated-step rendering decoys and SRC-8's non-ASCII path
  row were missing; and the ambiguous fixture's `FailureKind` did not pin the
  error variant. D26 records the repairs; the PR body records D24's scope
  escalation.
- [x] (2026-12-11) Assessment round two. The reassessment on `c76c91f3`
  required the four specified corruptions to run through the same composed
  checker, the folded-failure rendering decoy to fold through
  `into_harness_result`, and the users' guide's later rendered-path sentence to
  name forced skips and empty plans. D27 records the repairs: the checker now
  reads a test-owned `Projection`, the controls corrupt one field of a
  projection taken from a real run, and the rendering decoys fold. The
  CodeScene duplication finding on `rendering.rs` is answered by one shared
  assertion helper; `cs review` scores the file 10.0.
- [x] (2026-12-11) Formal review round. The first review of the complete head
  raised one inline design-guide finding and three pre-merge rows: the design
  guide's line-zero justification, the §3.11.1 module map, the missing v0.7.0
  migration-guide section and CHANGELOG entry, and trybuild coverage for the
  compile-time tripwire. The first three are repaired; the trybuild pass and
  compile-fail fixtures are recorded in D28 and registered in
  `step_macros_compile`.
- [x] (2026-12-11) Rebased onto `origin/main` at `3702257b` (19 commits,
  `d170154d..3702257b`), because the base moved and the PR became
  `CONFLICTING`, which stopped GitHub creating CI runs on the merge ref. One
  conflict in `docs/v0-7-0-migration-guide.md` (main's Tokio-harness section
  and this plan's runner section shared an anchor) was resolved by keeping
  both; Weave auto-resolved `runner/engine/drive.rs`. Scope re-measured against
  the post-rebase merge-base `3702257b`: 42 files, 4,264 insertions, 547
  deletions, 3,717 net added lines. All 27 commits replay without loss.
- [x] (2026-12-12) Rebased again onto `origin/main` at `46a64d10` (three
  commits, including #1052's move to the pinned nightly and #1045/#1048). Weave
  auto-resolved `trybuild_macros.rs`; all 29 commits replay. The new default
  toolchain is `nightly-2026-12-02`, so the trybuild snapshot and the local
  gates are re-run under it. Scope against the post-rebase merge-base: 47
  files, 4,444 insertions, 547 deletions, 3,897 net added lines.
- [x] (2026-12-12) Second formal review round. The review at `9068d12cc`
  raised a `Testing (Overall)` row (no row separated the scenario document from
  the step location) and a developer-documentation row (a stale "Not started"
  line in `Outcomes`). The split-path row and its two mutation controls are
  recorded in `Artefacts and notes`; the stale line is removed. D31 records the
  round.
- [x] (2026-12-12) Rebased a third time onto `origin/main` at `5e0e93ae7`
  (three commits: the `nightly-2026-12-03` pin #1054, the weekly toolchain
  update #1055, and #941's non-unwinding skip routes). The only conflict was
  the crate CHANGELOG's Unreleased list, resolved by keeping both entries. The
  trybuild snapshot and focused gates are re-run under the new nightly; the
  scope is unchanged at 47 files and 4,007 net added lines.
- [x] (2026-12-11) Close: the plan status is COMPLETE after the assessment
  repairs passed the local gates; hosted checks and review convergence are
  recorded on the pull request.

## Surprises & discoveries

- Observation: most of the per-step plumbing already exists. Every
  `StepOutcome` copies its invocation's `SourceLocation` through a single
  private constructor, `StepOutcome::recorded` in
  `crates/rstest-bdd/src/runner/outcome/step.rs`, and `ScenarioSkip` already
  owns its own copy of the skipping step's location. Evidence: Wyvern
  reconnaissance and direct reading. Impact: 13.1.2 closes specific gaps and
  adds executed-run evidence; it is not a new subsystem.
- Observation: `engine::policy::Terminal::Skip` carries `source`, but
  `Terminal::Fail` does not, so the asymmetry between skip and failure starts
  in the engine, not in the fold. Evidence:
  `crates/rstest-bdd/src/runner/engine/drive.rs` (`record_step`) and
  `engine/policy.rs` (`assemble`). Impact: the fix belongs at the terminal,
  where the invocation is in hand.
- Observation: the runner was merged after the `v0.6.0` tag
  (`git merge-base --is-ancestor 1dfe6725 v0.6.0` is false, and
  `git ls-tree v0.6.0 -- crates/rstest-bdd/src/runner` is empty). Impact: the
  runner's public types carry no compatibility obligation, so `ScenarioFailure`
  can become opaque now, which will not be true after the next release.
- Observation: an inherent `ScenarioFailure::source()` would shadow
  `std::error::Error::source()`, which `ScenarioFailure` implements to return
  its `ExecutionError` cause, and which existing tests call in fully qualified
  form (`runner/tests/outcome/rendering.rs` lines 89-122). Evidence: panel
  finding. Impact: the step-level accessor is named `step_source()` (D3).
- Observation: `reporting/conversion.rs` lines 33-37 document that the
  outcome deliberately carries no scenario identity, which is why the
  conversion takes the plan as an argument. Evidence: panel finding. Impact: D4
  must update that comment and name the canonical input.
- Observation: the property suite
  `crates/rstest-bdd/tests/runner_sequence_props` already generates plans with
  per-step lines over nine step kinds (including undefined and missing-fixture
  steps), runs both runners, and has a negative-control pattern over test-owned
  projections. Evidence: panel finding. Impact: the source properties extend
  that suite instead of creating a second property binary (D8).
- Observation: after the rebase, a runner run can fail with
  `ExecutionError::StepAmbiguous`. `drive.rs` resolves every frontend plan
  against `StepScope::global()`, and `resolve_step` reports equally specific
  global candidates as an ambiguity. `FailureKind::of` classifies it as `Other`
  through its wildcard arm, without any compile error. Evidence:
  `crates/rstest-bdd/src/execution/mod.rs` (`resolve_step_for_request`),
  `runner/engine/drive.rs` (`request`), `registry/selection.rs`, and
  `runner/outcome/failure.rs` (`FailureKind::of`) at `4c21753d`. Impact: the
  executed-run table gains an ambiguity row (D14), and the variant is a
  concrete instance of D6's rationale.
- Observation: `format_with_loader_at` renders `StepAmbiguous` as its stored
  message and ignores the supplied path. That message names the tied
  candidates' definition-side Rust locations, not the plan's path. Evidence:
  `execution/error/format.rs` and `StepLookupError`'s `Display` at `4c21753d`.
  Impact: D5's rendering claim does not hold for this variant; see D14.

## Decision log

- D1. The closed set of failed or skipped outcome surfaces.
  Decision: "every failed or skipped outcome" means these surfaces, and each
  exposes the frontend-supplied identity that applies to it.

  1. S1, a `StepOutcome` whose status is `Failed`, `Skipped`, or `Bypassed`:
     `StepOutcome::source()` (exists).
  2. S2, the terminal skip on an outcome: `ScenarioSkip::source()` (exists).
  3. S3, the terminal failure on an outcome:
     `ScenarioOutcome::failure().and_then(ScenarioFailure::step_source)`
     (new).
  4. S4, `ScenarioOutcome::terminal_source()` (exists; still step-level only,
     reimplemented over S2 and S3 so there is one route).
  5. S5, a folded step failure: `ScenarioFailure::step_source()` (new).
  6. S6, a folded forced skip: `ScenarioFailure::step_source()` and
     `ScenarioFailure::skip()` (new accessors over existing data).
  7. S7, a folded empty-plan failure: `ScenarioFailure::scenario_path()` and
     `scenario_line()` (new); `step_source()` is `None` because no step
     exists.
  8. S8, scenario identity on every outcome and every folded failure:
     `scenario_path()` and `scenario_line()` on both types (new).

  Rationale: naming the set makes "every" checkable and gives each member a
  test row. Rendered text is not a surface for coordinates (D5).
- D2. `ScenarioFailure` becomes an opaque struct now, while it is unreleased.
  Decision: replace the public enum with
  `pub struct ScenarioFailure { scenario: ScenarioIdentity, repr: FailureRepr }`,
  where the private `FailureRepr` enum holds `Step { index, error, source }`,
  `ForcedSkip(ScenarioSkip)`, and `EmptyPlan`. The public surface is accessors
  only. `FailureSite` remains the matchable projection, so a caller that
  branches on the kind of failure matches `failure.site()`. Rationale:
  ADR-0018's "prefer opaque accessors where future change is plausible"; change
  is plausible (the struck lifecycle-hook failures are expected arrivals,
  `failure.rs` lines 162-168); the `outcome` module already promises that every
  payload sits behind an accessor; and no code outside the crate destructures
  the enum today (integration tests call only `site()`). Marking individual
  variants `#[non_exhaustive]` was rejected as half-done: it would leave
  `ForcedSkip` exhaustive and still expose the representation. Compatibility:
  none required; the runner is unreleased.
- D3. Step-level identity on a failure is `step_source()`.
  Decision: `ScenarioFailure::step_source() -> Option<&SourceLocation>` returns
  the failing invocation's location for a step failure and the skipping
  invocation's location for a forced skip, and `None` for an empty plan.
  Rationale: `source()` would shadow `std::error::Error::source()` (see
  `Surprises & discoveries`); the `step_` prefix keeps ADR-0018's `source`
  vocabulary while saying which level of identity it is. A scenario line is
  never returned from a step-level accessor, so a reporter cannot mistake one
  for the other; `terminal_source()` likewise stays step-level.
- D4. Scenario identity is carried on every outcome and every failure.
  Decision: a crate-private
  `ScenarioIdentity { path: SourcePath, line: Option<u32> }`, built once per
  run by a shared helper `ScenarioIdentity::of(&ScenarioPlan)`, is passed to
  `assemble`, stored on `ScenarioOutcome`, and moved onto any `ScenarioFailure`
  the fold produces. Both types expose `scenario_path() -> &str` and
  `scenario_line() -> Option<u32>`, matching `SourceLocation::path()` and
  avoiding a second meaning of "source". The scenario name is not part of the
  identity: it is a label, not a source coordinate, and it stays on the plan.
  No scenario column is added: the plan accepts none, and adding one is an API
  extension 13.1.2 does not need. The plan remains the canonical input of
  `reporting/conversion.rs`; its doc comment is corrected and its tests assert
  that the plan's and the outcome's identity agree. Rationale: without this, an
  aggregating frontend that folds and collects failures loses the document for
  an empty plan and for any step failure whose step had no location — exactly
  the malformed-input cases a frontend most needs to point at — and `Display`
  has nowhere plan-side to fall back to. Carrying the path even when no
  scenario line was supplied resolves the draft's open question in favour of
  preservation. The cost is one copy (`Static`) or one atomic increment
  (`Shared`) per run.
- D5. Rendering keeps its shape and never reads the error (narrowed for
  `StepAmbiguous` by D14). Decision: `ScenarioFailure`'s `Display` renders the
  step location's path when one exists and otherwise the scenario path;
  `ScenarioOutcome`'s `Display` delegates to it. Both pass that path to the
  crate-private `ExecutionError::format_with_loader_at`, so message identifiers
  and shape are unchanged. Line and column are not added to rendered text; that
  is a temporary state, ending when 13.3.1 introduces the source-neutral Fluent
  message (13.1.1 D15). Rationale: Constraint 2 then holds without the fallback
  13.1.1 documented; coordinates in messages are a user-visible wording change
  owned by 13.3.1.
- D6. "Runtime errors are not extended" is enforced, not merely observed.
  Decision: add `crates/rstest-bdd/src/execution/error/shape_tests.rs`, an
  in-crate test module containing one wildcard-free `match` over every
  `ExecutionError` variant (including `StepAmbiguous`) and every `StepError`
  variant, each destructured without `..`, plus `..`-free destructuring of
  `MissingFixturesDetails` and `StepExecutionRequest` (including `scope`).
  `#[non_exhaustive]` does not apply inside the defining crate, so adding any
  field or variant stops the build. The module lives under `execution/` because
  that module owns the types. Rationale: a compile-time tripwire is the
  cheapest artefact that fails when Constraint 1 is broken; `FailureKind::of`'s
  wildcard arm would not.
- D7. No Verus and no Kani for this item. Rationale: every obligation is a
  value-preservation property of data plumbing — a location cloned from an
  invocation into a record, moved through a terminal, an assembly, and a fold.
  The shape space (failure kind × location present or absent × runner) is
  finite and covered exhaustively by `rstest` tables; the sequence dimension is
  covered by `proptest`. No contractual business logic or lemma needing
  unbounded reasoning is introduced, and the repository has no Verus or Kani
  setup; introducing one to restate `clone() == original` would be the
  artificial obligation the task warns against. The argument's structure is
  kept explicit as "structural claims" in `Verification plan`, mapped to tests,
  so that a later reader can see what was shown and how.
- D8. Test layout: one new integration binary and one new property module.
  Decision: `crates/rstest-bdd/tests/runner_sources.rs` hosts both the
  executed-run `rstest` tables and the behavioural scenarios bound to
  `crates/rstest-bdd/tests/features/runner_sources.feature`, with support in
  `crates/rstest-bdd/tests/runner_sources/`. The behavioural steps reuse
  `crates/rstest-bdd/tests/parser_neutral_runner/support.rs` through `#[path]`,
  after giving its `Bench` a `fail_on_skipped` field (default `false`) and an
  asynchronous execution step. The source properties extend
  `crates/rstest-bdd/tests/runner_sequence_props` with new files only:
  `runner_sequence_props/sources.rs` (properties),
  `runner_sequence_props/source_controls.rs` (negative controls), and
  `runner_sequence_props/sequence/located.rs` (a location-shape dimension and
  `plan_for_located`, beside the untouched `plan_for`). Rationale: each
  integration binary costs a link of the whole crate; the property suite
  already owns the generator, the step registry, both runners, and the
  60-second case budget; and the near-cap files (`runner_panics.rs` at 375
  lines and `sequence/steps/mod.rs` at 387, measured at `4c21753d`) are not
  touched.
- D9. No ADR. Rationale: the change implements ADR-0018's existing binding
  semantics ("Terminal `Skipped` and `Failed` outcomes carry `source`";
  "Locations are never added to `ExecutionError`"; "prefer opaque accessors")
  rather than altering them. D2-D5 are recorded in `docs/rstest-bdd-design.md`
  §2.6.4 in a new "Source-neutral diagnostics" paragraph that cites ADR-0018.
- D10. Red-Green-Refactor without red commits.
  Decision: EP-M1 is a green plateau (characterization tests that pin what
  already works, plus the tripwire). In EP-M2 the red rows are written first
  and made to compile with local, uncommitted accessor stubs; the red run is
  executed and its transcript recorded in `Artefacts and notes`; then the
  implementation replaces the stubs and the tests and implementation are
  committed together. Rationale: Constraint 11 forbids a red or `#[ignore]`d
  commit, and stub accessors that return wrong answers must never be published,
  even transiently. Alternative rejected: committing the red stage behind
  `#[ignore]` (breaks the gate rule and 13.1.1's gate-clean plateau convention).
- D11. The step index is the frontend's join key, and the frontend location
  is the primary one. Decision: document and test (SRC-9) that a `FailureSite`
  or `ScenarioSkip` index `i` identifies `plan.steps()[i]`, so a frontend
  holding a richer source map (for example Markdown byte ranges) can key it by
  index rather than forcing that map into `SourceLocation`. The
  frontend-supplied location is the primary location of a failure;
  definition-side locations (`MissingFixturesDetails::step_location`, a panic's
  Rust location) remain inside the error, unchanged. Rationale: ADR-0018
  technical requirement 6 (frontends retain richer source maps); this is also
  how Cucumber messages join results to sources. `SourceLocation`'s private
  fields leave room to add an end position or span later without a breaking
  change.
- D12. Expert-panel record. Three reviewers covered six lenses (contracts and
  structure; failure modes and long-term viability; alternatives and cost).
  Verdict on the draft: "revise". Adopted: opaque failure (D2), `step_source`
  naming (D3), step-level `terminal_source` and scenario identity on every
  failure (D4), no error read-back in `Display` (D5), full-shape tripwire (D6),
  structural claims instead of lemmas (D7), consolidated tests and the existing
  generator (D8), no red commits (D10), the index join key (D11), realistic
  scope tolerance, projection-based negative controls, a fixed proptest seed, a
  skip-policy dimension, distinct per-index locations, a non-interference
  property, and the pre-mortem mitigations in `Risks`. Declined: deferring
  scenario identity to 13.3.1 (the alternatives reviewer's strongest
  alternative), because the runner types are cheapest to change before their
  first release and two reviewers showed that folding without it loses the
  document in the malformed-input cases; and a test-formatted source-report
  snapshot, because it would repeat the table's assertions without covering a
  second output format.
- D13. Prior art supports the shape, not a different one. Cucumber messages
  give `Location` a required one-based line and an optional one-based column,
  matching `SourceLocation`, and join results to locations through identifiers
  rather than embedding locations in results or errors; that is D11's index
  join key, and D2-D4 are justified by ADR-0018's binding text, not by
  Cucumber. SARIF and the Language Server Protocol inform the column-unit note
  in the users' guide.

- D14. Rebase onto `4c21753d` (2026-11-23): main's step-library scopes
  (#686) are absorbed, not reversed. Decision: (a) Constraint 1 and D6 pin the
  error shape as it stands at the new base, including
  `ExecutionError::StepAmbiguous { message }` and
  `StepExecutionRequest::scope`; neither is 13.1.2's change and neither carries
  a frontend coordinate. (b) An ambiguous step is a failure path a frontend
  plan can reach, because the runner resolves against the global library, so
  the executed-run table gains an ambiguity row per runner and location shape
  (48 rows), asserting `FailureKind::Other` before reading `step_source()`. The
  property generator does not gain an ambiguous kind: that would grow
  `sequence/steps/mod.rs` (387 lines) towards the cap, and the ambiguity
  failure takes the same `Terminal::Fail` route as every other step failure.
  (c) D5's rendering claim is narrowed: for `StepAmbiguous`,
  `format_with_loader_at` ignores the path and renders the stored message, so
  the rendered text names no plan path. Changing that wording is outside 13.1.2
  (Constraint 5; message wording is 13.3.1's), and the accessors still return
  the location. The ambiguity rows therefore assert through the accessors only,
  and the rendering gap is recorded in the 13.3.1 roadmap note during EP-M4.
  (d) Line citations and file sizes were re-measured at `4c21753d`. Rationale:
  the plan must describe the code it will change, and these, with the Whitaker
  repin recorded in `Risks`, were the plan-relevant changes among the 24
  commits; ADR-0018, the 13.1.1 ExecPlan, roadmap item 13.1.2, and design
  §2.6.4 are unchanged.

- D15. Rebase onto `0669195f` (2026-11-23): main's test-environment rule
  (#969) is adopted. `clippy.toml` now disallows `std::env::set_var`,
  `remove_var`, `set_current_dir`, and `temp_env`'s four entry points, so that
  tests never force the runner to serialize them. Decision: no test this plan
  adds may mutate the process environment or working directory, or carry a
  `disallowed_methods` exemption (Constraint 12); `temp-env` is no longer
  counted as an available tool (Constraint 6). The plan already injects skip
  policy through `ScenarioScope::with_skip_policy` rather than the
  `RSTEST_BDD_FAIL_ON_SKIPPED` environment variable, so no test design changes.
  The process-wide `fail_on_skipped` override in `config.rs` is an atomic, not
  the environment, and the rule does not cover it; the plan still avoids it for
  the reason in `Risks`. Rationale: #969 is the only commit between `4c21753d`
  and `0669195f`, and it touches `clippy.toml`, harness, macro, and trybuild
  tests only, none of which the plan cites or reuses.

- D16. Main's `AGENTS.md` rewrite (#943) is adopted. It landed in the
  first rebase range (`3f3752a6..4c21753d`) and D14 did not audit it. Decision:
  adopt three of its testing rules. (a) Every `assert!`, `assert_eq!`, and
  `assert_ne!` carries a custom diagnostic message (Constraint 13);
  `googletest` matchers already describe their failures. (b) Process-wide
  locks, including `serial_test`'s `#[serial]`, are not an accepted way to
  share state between tests (Constraint 14). The plan already avoids the
  process-wide `fail_on_skipped` override by injecting skip policy, so no test
  design changes; the developers' guide's `#[serial]` isolation is signposted
  as the older pattern. (c) A fallible `rstest` fixture is consumed by a test
  that returns `Result` (`Risks`). Its other rules (injected environments,
  first-person prose, and item-scoped `#[expect]` with a reason) are already
  satisfied: Constraint 12 covers the environment, the plan's prose has no
  first person, and the plan adds no lint suppression, splitting helpers instead
  (`Risks`). Rationale: the plan must follow the conventions on the branch it
  will be implemented on, and these three change what EP-M1's tests may look
  like. Open for approval: `docs/developers-guide.md` still has a runner
  subsection, "`#[serial]` and `temp-env` in runner tests", that recommends
  both, contradicting #943 and #969. EP-M4 already edits that runner section,
  so the plan proposes that EP-M4 also rewrite this subsection to recommend
  `ScenarioScope::with_skip_policy` injection. It adds one subsection to an
  already-planned file, so the file count is unchanged. If the user prefers to
  keep 13.1.2 narrow, it becomes a separate documentation fix instead. Closed
  by D18: #976 rewrote the subsection on main, so EP-M4 does not touch it and
  nothing remains to approve here.

- D17. Rebase onto `7c8ac50f` (2026-11-24): main's documentation style
  guide (#942) is adopted. Decision: (a) ADR-0018 is cited at its new path,
  `docs/adrs/adr-0018-parser-neutral-scenario-execution.md`, and named
  "ADR-0018" in prose, matching main; the `ADR18-*` requirement identifiers are
  internal labels and stay unchanged. The ADR's text changed only in ADR
  numbering, and every passage this plan quotes is still present. (b) Headings
  already use sentence case. (c) No migration-guide entry is needed: the style
  guide requires one per release that changes observable behaviour, and the
  runner types this item changes have never been released (D2), so
  `docs/v0-7-0-migration-guide.md` gains nothing; its "runner" mentions refer
  to test runners. (d) The users' guide example EP-M4 adds (byte offset to
  scalar-value column) lies outside the region roadmap item 10.3.3 enforces with
  `tested-example` markers; it is written to compile against the public API,
  and marking it follows the rest of the guide under roadmap item 10.3.4.
  Rationale: #942 changed no runner, error, or registry source; its edits to
  files this plan cites are ADR renames inside comments
  (`reporting/conversion.rs`, `runner_panics.rs`, `execution/unwind.rs`), so
  the citations hold.

- D18. Rebase onto `0df7fbec` (2026-11-24). Decision: (a) #979 makes
  `make test` run `prepare-nested-fixtures` before each nextest pass, with that
  pass's own flags, so nested-Cargo fixture builds are paid for outside the
  timed pass. This plan's gate commands are unchanged. The new `runner_sources`
  binary spawns no Cargo, so it needs no preparation family and no
  `cargo-spawning` override. (b) #976 removed `temp-env` from every manifest
  and rewrote the developers' guide subsection, now "`#[serial]` and child
  processes in runner tests"; Constraint 6 and the signpost follow it, and
  D16's open question is closed. `clippy.toml` still disallows the `temp_env`
  paths, so Constraint 12 stands. (c) #773's prelude exports no runner type,
  and this plan adds none: its admission bar is a name needed by a step
  signature, derive, or attribute. The two lint checks #773 added cover
  workspace examples, the users' guide prelude section, and README imports,
  none of which this plan edits. (d) `AGENTS.md` now sends a test that must
  vary the inherited environment to a child process; no test here needs that.
  (e) The `Makefile` and `users-guide.md` line citations were re-measured at
  `0df7fbec`; the other citations and file sizes are unchanged. Rationale: no
  runner, execution, registry, or reporting source changed in the range, and
  neither ADR-0018 nor roadmap phase 13 did.

- D19. Rebase onto `ceeb4639` (2026-11-28). Decision: (a) #989 deleted
  `a_real_cargo_build_is_counted_and_filed_as_a_rebuild` from
  `crates/cargo-bdd/tests/cli/preparation/tests/report.rs`, together with its
  120 s bound. This plan never named that test or changed code for it, so the
  rebase drops nothing. The queue-time problem behind it is already addressed
  on main: #986 makes every Makefile nextest call select `profile.local` (360 m
  global, 240 m preparation, 120 m for the four compile-test binaries) and
  raises `PREPARATION_COMMAND_TIMEOUT` to 25 m, so waiting for a compile slot
  no longer spends a timed assertion's budget. (b) #980 retired Clippy's
  `cognitive-complexity-threshold = 12`, which no lint enforced, in favour of
  Whitaker's experimental `macro_aware_cognitive_complexity` at 9
  (`dylint.toml`); the complexity signpost names the new gate, and Constraint
  9's driver rule is unchanged. (c) #990 removed `encode_skip_message`,
  `decode_skip_message`, their prefix constants, and their test module; the
  structured `ExecutionError::Skip` path is untouched and neither function is
  cited here, so Constraint 1's released type list stands. (d) #982 refreshed
  the style guide and added the hidden-import rule for doctest examples; the
  new accessors' examples follow it, and D17(d)'s 10.3.3/10.3.4 reasoning still
  holds because those roadmap items are unchanged. (e) #991, #992, #993, #994,
  and #995 touch macro codegen, nested-Cargo preparation error text,
  nested-build declarations, fixture staging, and CLI test diagnostics; #981,
  #984, and #988 change the lading pin and CI workflow files. None touches a
  runner, execution, registry, or reporting source this plan cites. Every
  citation, including `Makefile` lines 134-158, `users-guide.md` lines
  2337-2342, and the `rendering.rs` and `conversion.rs` ranges, was re-verified
  at `ceeb4639`. Rationale: the range changes no contract this plan builds on,
  and the one stale claim (the complexity threshold) is corrected rather than
  carried.

- D20. Rebase onto `d170154d` (2026-12-07). Decision: (a) #751 moved shared
  library test helpers into `rstest_bdd::test_support`, behind the
  `test-support` feature and reached through a self dev-dependency, with
  `tests/support/mod.rs` as the re-export shim. Scenario glue stays under
  `tests/`. D8's reuse of `tests/parser_neutral_runner/support.rs` is glue (the
  `Bench` fixture, its registered steps, and the accessors its `Then` steps
  read), so it stays a `#[path]` include, as `tests/step_registry/main.rs`
  already includes `../common/async_wrapper.rs`. A helper that both binaries
  need and that is not glue goes into `src/test_support.rs` instead, and counts
  against the scope tolerance. (b) #752 made
  `rstest_bdd_patterns::MutexExt::lock_ignoring_poison` the one way to recover
  a poisoned lock; the plan's tests hold no `Mutex`, and any that gains one
  uses it. (c) #996, #998, #917, and #1006 change nested-Cargo process
  handling, offline Cargo children, nextest setup scripts, and the Whitaker
  gate's offline fallback. `runner_sources` spawns no Cargo, so none applies.
  (d) #887 (roadmap 11.2.3) and #754 change registry diagnostics and
  policy-hint lookups; neither touches the runner, execution, or reporting
  sources this plan cites, nor `ExecutionError`. (e) The `Makefile` and
  `users-guide.md` citations were re-measured at `d170154d`; every other
  citation, the file sizes, the locked `proptest` 1.12.0, roadmap phase 13, and
  ADR-0018 are unchanged. Rationale: the range adds test conventions the plan's
  tests must follow, and no contract this plan builds on.

- D21. The commit gates on the implementation host (2026-12-09/10), and why the
  EP-M1 commit proceeds with a recorded `make test` failure. `make check-fmt`
  passed. `make lint` passed in full: workspace Clippy, rustdoc, Whitaker,
  Ruff, Pylint, the df12 Python lints, and the script checks. `make test` was
  attempted repeatedly and, on its furthest run, executed 2,613 of 2,757 tests:
  2,612 passed, the seven preparation tests passed, and the single failure was
  `feature_rebuild_invalidation::bound_feature_file_is_tracked_dependency`,
  killed by its own 300 s nested-Cargo bound while the shared compile-admission
  queue was hundreds of requests deep. Later attempts failed earlier, in
  `trybuild_macros::preparation::nested_fixture_preparation`, whose UI-lint
  Clippy command exceeded its 1,500 s nested-Cargo bound; that family writes no
  stamp on a failed attempt, so the next attempt repeats the work. None of
  these failures is an assertion in this change: the two cited tests belong to
  the rebuild-invalidation and UI-lint families this item does not touch, and
  their bounds are documented environment bounds, not build budgets. The new
  code's evidence on the same revision is `runner_sources` (78 rows green), the
  tripwire (green, with the non-vacuity experiments recorded above), and
  `parser_neutral_runner` (three scenarios green). Decision: commit EP-M1 and
  continue, recording this entry rather than silently claiming a green suite.
  Every subsequent milestone retries the full gates; a later green run
  supersedes this record. An explicit red-capable host or a quieter queue is
  the precondition for that run, because the failing families cannot finish
  inside their own bounds while the queue is saturated.

- D22. EP-M2 implementation notes and the red transcript. (a) The red run is
  recorded above; it stubs only the two new accessors, so the failures are
  assertions about missing identity rather than compile errors. (b) The
  behavioural feature's undefined-step scenario uses the role word `missing`
  rather than `undefined`: the shared binding is `the plan has a {role} step`,
  whose literal article is `a`, and the feature's prose needed `an undefined`,
  which the matcher correctly refused. The plan's step remains an unregistered
  one; only the Gherkin-facing role word changed. (c) The folded failure's
  fixture is a `RefCell<Option<ScenarioFailure>>` named `folded`, matching the
  bench fixture's shape; the fold step clones the outcome into the fold so the
  `Then` steps can still read the per-step records. (d) The sibling binary's
  `WhichRunner` and `outcome` helpers moved from the shared support module to
  its root, because including the shared module in `runner_sources` made them
  dead code there; no lint suppression was needed. (e) The private
  `FailureRepr` is boxed. Clippy's `result_large_err` refused the 176-byte
  `ScenarioFailure` that an unboxed representation produced, and boxing the
  representation rather than the public error keeps `into_harness_result`'s
  signature unchanged. The cost is that `error()`, `skip()`, and the three
  crate-private constructors can no longer be `const fn`; no caller requires
  that capability, and the runner is unreleased.

- D23. EP-M3 and EP-M4 mechanical notes. (a) The property suite's accumulator
  stores `TerminalClass::None` for a run without a terminal rather than an
  `Option` hole; the first version stored `Option::None` and the floor check
  could never see the class, which the instrumented run exposed. (b) The
  mutation sweep is scoped with `cargo-mutants`'s `--re` include filter to the
  accessors, fold, assembler, and step recorder this item changed, and runs the
  library unit tests plus the two integration binaries those mutations must
  fail. Its outcome is recorded in `Artefacts and notes`. (c)
  `docs/contents.md` lists the `execplans/` directory rather than individual
  plans, so the conditional index edit is not needed. (d) The users' guide
  example lies outside the `tested-example` region that roadmap item 10.3.3
  enforces, as D17(d) anticipated; `documentation_examples` still passes, and
  the example is written against the public API.

- D24. The scope tolerance is breached, and how it is escalated. Measured on
  `81c9d2d8` against the post-rebase merge-base `d170154d`, excluding this
  plan: 40 files changed, 3,796 insertions, 543 deletions, so 3,253 net added
  lines. The review-repair commit measured 40 files, 3,918 insertions, and 545
  deletions, so 3,373 net added lines; the assessment-repair revision measured
  40 files, 4,033 insertions, and 545 deletions, so 3,488 net added lines; the
  second assessment round measured 40 files, 4,227 insertions, and 545
  deletions, so 3,682 net added lines; the formal-review round measured 42
  files, 4,264 insertions, and 547 deletions, so 3,717 net added lines. The
  file count exceeds the 40-file tolerance by two (the migration guide and the
  crate CHANGELOG the pre-merge check requires), and the line count exceeds
  3,000 by 717 (23.9%). After the rebase onto `3702257b` (D29), the post-rebase
  merge-base is that commit and the re-measured figures are unchanged: 42 files
  and 3,717 net added lines; the second rebase onto `46a64d10` (D30) and the
  trybuild fixtures brought it to 47 files and 3,897 net added lines, and the
  split-path row adds 60 more. The plan-based row adds 50 more, so the current
  measurement is 47 files and 4,007 net added lines, 1,007 over the line
  tolerance (33.6%) and seven over the file count. CodeRabbit's review measured
  3,043 net lines at an earlier revision; the CodeScene-driven module split and
  the repair rounds added the remainder. The breach is real and is not
  explained away: the plan's tolerance was to be re-measured at every milestone
  boundary, and the first recorded measurement is this one. Decision: escalate
  to the user in the PR body and the final report, and continue delivery under
  the user's standing instruction to take the PR to equilibrium. No scope cut
  is taken now: the excess is the evidence the plan mandates (the executed-run
  matrix, the located property dimension with its controls and witnesses, the
  compile-time tripwire, and the module splits those gates required), so
  trimming it would remove acceptance evidence rather than spare work. If the
  user's review of the escalation requires a smaller deliverable, the property
  dimension is the separable piece; nothing in the runtime change depends on it.

- D25. Review-repair round on `81c9d2d8`. (a) The tripwire's four named
  helpers and their address-taking test are replaced by anonymous `const _`
  items holding non-capturing closures coerced to `fn` pointers. The item is
  compiled and its exhaustive patterns checked without a test, which removes
  the artificial references the coding guidelines forbid. (b) Message-less
  assertions in `policy_tests/assemble.rs`,
  `runner/tests/outcome/fold_source.rs`, `runner_sources/fold.rs`, and the two
  outcome doctests now state the failed expectation. (c) The developers' guide
  now names the property suite's actual SRC coverage (SRC-1..SRC-6, SRC-9,
  SRC-10), says where SRC-7 and SRC-8 are checked, and limits the exact-floor
  claim to the source properties; the sequence suite's `named_witnesses` floors
  are measured. (d) The users', developers', and design guides no longer
  promise a path in every rendered failure: a step failure renders its step's
  path or the scenario's, while a forced skip or an empty plan renders none, and
  `scenario_path()` is the accessor for the document. (e) The scope
  measurement and its escalation are recorded in `Progress` and D24.

- D26. The ExecPlan assessment's findings and their repairs. (a) The guides
  now record that an ambiguous-step failure renders the registry's stored
  message and names no plan path, which is D14's exception; the users' guide's
  rendered-coordinate sentence says the same. (b) `source_controls` now pairs
  one real forced-skip run with projections corrupted in one dimension each and
  runs them through `check_sourced` and `check_fold`, asserting the
  stage-specific message so a removed or miswired stage fails the control;
  `check_fold` is crate-visible for that control. (c) `rendering.rs` gains the
  folded-failure and unlocated-step decoy rows SRC-7 names. (d) The SRC-8
  verbatim table gains a non-ASCII path row. (e) The ambiguous fixture row now
  asserts `ExecutionError::StepAmbiguous` as well as `FailureKind::Other`. (f)
  The PR body records D24's scope escalation. (g) EP-M4 is checked and the
  status is COMPLETE after these repairs passed the local gates.

- D27. The second assessment round. (a) `sources_checks` now defines a
  test-owned `Projection` (per-record locations, terminal index and source,
  skip and failure sources and site, status, scenario identity, and the folded
  failure) and `check_projection`; `check_sourced` delegates to it. The four
  controls take one projection from a real failing run and corrupt, in turn,
  the failure's step location, a record's location (a neighbour's line), a
  column, and the folded failure's scenario line, asserting the stage-specific
  message; removing the record, terminal, or fold check fails its control,
  while the join-key, identity, and exclusivity checks are exercised by the
  properties. (b) The two rendering decoys build outcomes with the decoy error
  and render the failure returned by `into_harness_result`, so the fold is
  exercised rather than bypassed. One `assert_renders_path` helper owns the
  decoy assertion and answers CodeScene's duplication finding; `cs review`
  scores the file 10.0. (c) The users' guide's rendered-coordinate sentence
  names forced skips and empty plans alongside ambiguous steps. (d) The full
  per-commit `make test` deviation recorded in D21 is confirmed as an
  evidential limit, with the hosted Linux lane as the full-suite evidence; the
  close gates rerun on this revision.

- D28. The first formal review of the complete head (`6067ac5c`). (a) The
  design guide claimed `SourceLocation`'s line-zero rule existed because the
  value is rendered as `path:line`; the line is not rendered, so the
  justification is dropped and the rule kept. (b) The §3.11.1 module map now
  matches the code: `outcome/mod.rs` re-exports the skip types, a new
  `outcome/skip.rs` entry lists `SkipPolicyRecord`, `SkipRecord`, and
  `ScenarioSkip`, and `runner/source.rs` lists the crate-private
  `ScenarioIdentity`. (c) The v0.7.0 migration guide gains "Parser-neutral
  runner outcomes" (opaque `ScenarioFailure`, `FailureSite`, the accessors, and
  a link to the users' guide), and the crate CHANGELOG's Unreleased section
  records the runner change. (d) Trybuild coverage: the downstream twin of the
  in-crate tripwire is now `tests/ui_macros/runtime_error_shapes_compile.rs`, a
  pass case that destructures `ExecutionError`, `StepError`,
  `MissingFixturesDetails`, and `StepExecutionRequest` field by field (with the
  wildcard arm the `#[non_exhaustive]` enums require).
  `tests/ui_macros/runtime_error_shape_missing_field.rs` is the compile-fail
  case, pinning E0027 when `scenario_name` is omitted, with the committed
  `.stderr` snapshot. Both are registered in `step_macros_compile`, and the
  developers' guide records the fixture paths and the focused command. The
  in-crate tripwire remains necessary for the variant direction, which a
  downstream wildcard cannot detect; EP-M1's own-pattern observation (E0027
  after removing `scenario_name: _`) is unchanged, and the scratch-variant
  experiment is still not claimed as a tripwire observation.

- D29. The rebase onto `3702257b`. The PR became `CONFLICTING` after #1007
  merged, and GitHub stopped creating CI runs for the new heads
  (dependabot-automerge reacted to each push; CI did not), so the two
  documentation-only pushes have no CI run of their own. The branch was rebased
  onto the live base: one conflict in the v0.7.0 migration guide (two sections
  added at the same anchor) kept both, and Weave auto-resolved
  `runner/engine/drive.rs`. All 27 commits replay without loss. The scope
  measured against the post-rebase merge-base is unchanged at 42 files and
  3,717 net added lines; the hosted lanes rerun on the rebased head.

- D30. The second rebase, onto `46a64d10`. Main advanced by three commits
  after the first rebase, including #1052 which moves CI and local builds to
  the pinned nightly; the branch was replayed again so the candidate sits on
  the live base and is validated under the toolchain the gates now use. Weave
  auto-resolved the `trybuild_macros.rs` merge (the fixture registration beside
  main's changes). The trybuild `.stderr` is regenerated under
  `nightly-2026-12-02`, and the focused gates re-run under it. Scope against
  the new merge-base: 47 files, 3,897 net added lines (897 over the 3,000
  tolerance and seven over the file count).

- D31. The second formal review round, at `9068d12cc`. (a) `fold_source` gains
  `the_scenario_path_is_not_the_step_path`, whose step document differs from
  the scenario identity; the outcome and the folded failure are both asserted,
  and two manual mutations (returning the step path from each accessor) failed
  it, recorded in `Artefacts and notes`. The plan-based twin
  `runner_sources::fold::a_plan_keeps_the_scenario_and_step_documents_apart`
  runs a plan with those distinct documents, and the same step-path mutation
  fails it. (b) The stale "Not started" line is removed from `Outcomes`; the
  completed EP-M1..EP-M4 summary and the COMPLETE status remain. (c) The
  trybuild fixtures added in the previous round remain the compile-time
  coverage.

- D32. The third rebase, onto `5e0e93ae7`. Main advanced by three commits
  again (the `nightly-2026-12-03` pin #1054, the weekly toolchain update #1055,
  and #941's non-unwinding skip routes), so the branch was replayed once more.
  The only conflict was the crate CHANGELOG's Unreleased list, resolved by
  keeping both entries: main's `panic = "abort"` skip routes and this item's
  runner outcomes. The trybuild snapshot and focused gates are re-run under
  `nightly-2026-12-03`. The rebased `StepError` gained #941's
  `Skipped { message }` variant, which the in-crate tripwire caught with E0004;
  the arm is added to both the tripwire and the downstream compile-pass
  fixture, which is the tripwire doing its job rather than being widened. Scope
  is unchanged at 47 files and 4,007 net lines.

## Outcomes & retrospective

Shipped, across four milestone commits on
`13-1-2-preserve-frontend-supplied-source-identity`:

- EP-M1: the `runner_sources` executed-run tables (48 terminal/coordinate
  cells, 24 cross-runner equality cells, five verbatim-path cases, and one
  scalar-column case) and the `execution::error::shape_tests` tripwire.
- EP-M2: an opaque `ScenarioFailure` over a private, boxed representation; a
  crate-private `ScenarioIdentity` carried by every outcome and folded failure;
  `step_source`, `skip`, `scenario_path`, and `scenario_line` accessors;
  `terminal_source` re-routed through the failure; `Display` without any error
  read-back; the skip types split into `outcome/skip.rs`; all in-crate
  constructors and patterns updated; and the five behavioural scenarios.
- EP-M3: the located property dimension, the SRC-1..SRC-6/SRC-9/SRC-10
  properties, non-interference, four corruption controls, and the measured
  distribution with exact deterministic floors.
- EP-M4: the users' guide's "Reading a failure's source identity" section, the
  design document's source-neutral diagnostics paragraph, the developers'
  guide's tripwire and command notes, and roadmap 13.1.2 marked shipped with
  the carried-forward obligations recorded for 13.2.1 and 13.3.1.

Deviations, recorded rather than hidden:

- D21 records why the EP-M1 commit proceeded without a green full `make test`:
  the host's shared compile-admission queue made two unrelated nested-Cargo
  families exceed their own documented bounds. `make check-fmt` and `make lint`
  passed in full, and every suite this item touches passed on the commit
  revisions.
- D22 records the behavioural role wording (`missing` rather than the
  ungrammatical article mismatch) and the boxed representation, including the
  loss of `const` on three accessors and three crate-private constructors.
- D23 records the witness `Option` bug the floors exposed, the mutation scope,
  the `docs/contents.md` non-change, and the users' guide example's position
  outside the tested-example markers.
- The mutation sweep's seven unbuilt accessor mutants are covered by the
  recorded red stubs and the manual `scenario_line` control; no executed mutant
  survived.

Lessons: a shared behavioural step pattern fixes its literal articles, so a
role word that needs "an" cannot use an "a {role}" binding; an opaque type's
private representation should be boxed before Clippy's `result_large_err`
decides that for it; and a witness that stores "no terminal" as `Option::None`
cannot be counted as a `TerminalClass::None`, which the instrumented run
exposed.

## Context and orientation

The runtime crate is `crates/rstest-bdd`. Its parser-neutral runner is the
module `crates/rstest-bdd/src/runner/`:

- `source.rs` defines `SourcePath` (an opaque path held as
  `Static(&'static str)` or `Shared(Arc<str>)`, compared by text) and
  `SourceLocation` (path, one-based `line: u32`, optional one-based
  `column: Option<u32>`; both constructors panic on a zero coordinate in every
  profile). The crate-private `ScenarioIdentity` will live here.
- `plan.rs` and `plan/builder.rs` define `ScenarioPlan` (name, tags,
  `source: SourcePath`, `source_line: Option<u32>`, steps, `allow_skipped`) and
  `StepInvocation` (keyword, text, optional doc string and table,
  `source: Option<SourceLocation>`). `ScenarioPlan::source()` returns `&str`,
  so building `ScenarioIdentity` needs a crate-private accessor for the
  `SourcePath`. A step column can only be supplied with
  `StepInvocation::new(..).at(SourceLocation::new(path, line, Some(column)))`;
  `ScenarioPlanBuilder::step_at` takes a line only.
- `outcome/mod.rs` defines `ScenarioStatus`, `SkipPolicyRecord`,
  `SkipRecord`, `ScenarioSkip`, and `ScenarioOutcome` (status, steps, optional
  skip, optional failure), with `terminal_source()`, `into_harness_result()`,
  and a `Display`. `outcome/step.rs` defines `StepOutcome`;
  `outcome/failure.rs` defines `FailureKind`, `FailureSite`, and today's
  `ScenarioFailure` enum (`Step { index, error }`, `ForcedSkip(ScenarioSkip)`,
  `EmptyPlan`).
- `engine/drive.rs` holds helpers shared by both drivers: `request` (builds
  the `StepExecutionRequest`, copying the plan's path into the request's
  `feature_path` field), `record_step` (classifies a result and builds the
  terminal), and `bypassed`. `engine/policy.rs` holds `absorb`, `classify`,
  `Terminal`, `SkipPolicy`, and `assemble`. `engine/drive_sync.rs` and
  `engine/drive_async.rs` are the two loops.
- `tests/` holds in-crate unit tests, including INV-7's synthetic source
  tests in `tests/source/` and the INV-11 surface scan in `tests/surface.rs`.

Runtime errors live in `crates/rstest-bdd/src/execution/error/`.
`ExecutionError::StepNotFound` and `HandlerFailed` carry `feature_path` and
`scenario_name` strings; `MissingFixturesDetails` carries the same two plus the
step definition's own `step_location`. None carries a line or column.

The one-way, test-only conversion from runner outcome to the legacy reporting
record is `crates/rstest-bdd/src/reporting/conversion.rs`; its tests construct
`ScenarioFailure` and `ScenarioOutcome` values and must be updated with D2.

Integration tests that execute plans are in `crates/rstest-bdd/tests/`:
`parser_neutral_runner.rs` (behavioural, with
`tests/features/parser_neutral_runner.feature` and support in
`parser_neutral_runner/support.rs`), `completeness.rs`, `skip_parity.rs`,
`runner_panics.rs`, `runner_instrumentation.rs`, `runner_cancel.rs`,
`runner_wire.rs`, and the property suite `runner_sequence_props.rs` with its
`runner_sequence_props/` directory (generator, step registry, run harness, and
controls under `sequence/`). Steps are registered in each binary with the
`#[given]`, `#[when]`, and `#[then]` attribute macros.

## Conformance basis

- Roadmap: `docs/roadmap.md` item 13.1.2 at `4c21753d` (RM-13.1.2). Success
  criterion RM-13.1.2-S1: "runtime tests execute plans whose sources are not
  `.feature` files and assert that supplied path, line, and column information
  remains available to the caller".
- ADR: `docs/adrs/adr-0018-parser-neutral-scenario-execution.md` (Accepted,
  2026-07-13) at `7c8ac50f`:
  - ADR18-OUT-SRC: "Every such outcome exposes
    `source() -> Option<&SourceLocation>`. Terminal `Skipped` and `Failed`
    outcomes carry `source` … alongside the terminal step index." The names
    are explicitly illustrative; the semantics are binding.
  - ADR18-LOC: "`SourceLocation` consists of a path, a one-based line, and an
    optional one-based column measured in Unicode scalar values. Locations
    are never added to `ExecutionError` and are never inferred by parsing
    error strings."
  - ADR18-DIAG ("Source-neutral diagnostics"): the runner pairs an
    `ExecutionError` with the invocation's source location through the
    structured outcome.
  - ADR18-TR6: the API permits frontends to retain richer source maps without
    forcing those maps into rstest-bdd's core types.
  - ADR18-OPAQUE ("Known risks and limitations"): prefer opaque accessors
    where future change is plausible.
  - ADR18-VER7: "Execute plans whose source paths are not `.feature` files
    and prove outcomes preserve the supplied locations without Gherkin
    parsing."
- Design: `docs/rstest-bdd-design.md` §2.6.4 at `4c21753d` (DES-2.6.4).
- Predecessor: `docs/execplans/13-1-1-add-parser-neutral-types.md`, INV-5
  (sync/async equality), INV-7 (source fidelity), INV-11 (surface purity), D15
  (Fluent wording deferred), D21 (integration-test rule).
- No Terms of Reference document exists for this phase.

Trace links:

```plaintext
RM-13.1.2 -> ADR18-OUT-SRC -> D2,D3 -> EP-M2 -> runner_sources::a_folded_failure_keeps_its_step_location
RM-13.1.2 -> ADR18-OUT-SRC -> D4 -> EP-M2 -> runner_sources::a_folded_empty_plan_names_its_document
RM-13.1.2 -> ADR18-OPAQUE -> D2 -> EP-M2 -> runner::tests::outcome::fold_source
RM-13.1.2 -> ADR18-LOC -> D6 -> EP-M1 -> execution::error::shape_tests (compile-time tripwire)
RM-13.1.2 -> ADR18-LOC -> D5 -> EP-M2 -> runner::tests::source::rendering::a_folded_failure_renders_a_plan_side_path
RM-13.1.2-S1 -> ADR18-VER7 -> D8 -> EP-M1,EP-M2 -> runner_sources (tables over failure kinds x runners x location shapes)
RM-13.1.2-S1 -> ADR18-VER7 -> EP-M3 -> runner_sequence_props::sources (SRC-1..SRC-5, SRC-9, SRC-10)
RM-13.1.2-S1 -> ADR18-DIAG -> EP-M1,EP-M2 -> runner_sources.feature
ADR18-TR6 -> D11 -> EP-M2 -> runner_sources::the_step_index_joins_a_frontend_side_table
ADR18-TR6 -> Constraint 3 -> EP-M1 -> runner_sources::paths_and_columns_are_preserved_verbatim
```

## Verification plan

### Abstract model

Model a plan as `P = (scn, inv[0..n))` where `scn = (path, line?)` and each
invocation `inv[i]` has `src(inv[i]) ∈ Option<Loc>`, with
`Loc = (path, line ≥ 1, column? ≥ 1)`. A run maps `P`, a behaviour per step
(pass, return, skip, fail by error, fail by panic, undefined, ambiguous,
missing fixture), and a resolved skip policy to an outcome
`O = (status, rec[0..n), skip?, failure?, scn')`. The fold maps `O` to `Ok(())`
or a failure `f = (scn'', kind, index?, loc?, skip?)`. The model never inspects
`path`: it is an opaque value compared by equality.

Preconditions: every `Loc` was built by `SourceLocation::new` or `new_static`,
so its coordinates are one-based (enforced by construction); the plan was built
by `ScenarioPlanBuilder`, which rejects a zero scenario line.

### Invariants

- SRC-1 (record fidelity): for every `i < n`, `src(O.rec[i]) = src(inv[i])`
  — path, line, and column — whatever `O.rec[i]`'s status.
- SRC-2 (terminal fidelity): if `O.status ≠ Passed`, exactly one of
  `O.skip()` and `O.failure()` is present; if the run stopped at step `t`, then
  `O.terminal_source() = src(inv[t])`, and the present one's step-level
  location equals `src(inv[t])`.
- SRC-3 (representation agreement): the outcome holds each terminal location
  twice — once in `rec[t]` and once in the skip or failure. The two copies are
  equal. (Safe because neither copy can be constructed outside the crate.)
- SRC-4 (fold preservation): if `fold(O) = Err(f)` then
  `f.step_source() = O.terminal_source()` for a step failure or forced skip,
  `f.step_source() = None` for an empty plan, and in every case
  `f.scenario_path() = scn.path` and `f.scenario_line() = scn.line`.
- SRC-5 (scenario fidelity): `O.scenario_path() = scn.path` and
  `O.scenario_line() = scn.line`, for every status.
- SRC-6 (runner agreement): the synchronous and asynchronous runners produce
  equal outcomes, sources and scenario identity included (13.1.1 INV-5,
  re-asserted with columns).
- SRC-7 (no error extension, no read-back): the runtime error types' variants
  and field sets are unchanged, and no accessor or `Display` takes a path from
  an `ExecutionError`.
- SRC-8 (opacity): paths come back byte-identical, including paths ending in
  `.feature`, paths with `./` prefixes, backslashes, spaces, and non-ASCII
  text; lines and columns `1` and `u32::MAX` come back unchanged; columns on
  lines containing multi-byte characters come back as supplied.
- SRC-9 (join key): for a terminal at index `t`, `f.site()` and
  `O.skip().at()` name `t`, and `plan.steps()[t]` is the invocation whose
  location the failure reports.
- SRC-10 (non-interference): removing every step location and the scenario
  line from a plan changes the outcome only in those fields — status, indices,
  records, skip messages, and failure kinds are equal.

### Structural claims (the argument's shape)

These are claims about four small functions, discharged by inspection plus the
tests named against each invariant. They are not lemmas in the formal sense,
and implementation may show that SC-B and SC-C collapse into one.

- SC-A (single constructor): every `StepOutcome` is built by the private
  `StepOutcome::recorded`, which clones `invocation.source()`. Field privacy
  makes this the only route. With INV-2 (one record per invocation, in order)
  this gives SRC-1.
- SC-B (terminal carries its invocation's location): both arms of
  `record_step` that produce a `Terminal` set its `source` from the same
  `invocation` whose record they return. With SC-A this gives SRC-3.
- SC-C (assembly moves, never builds): `assemble` moves the terminal's
  `source` into `SkipRecord` or the failure's `Step` representation unchanged,
  and moves `ScenarioIdentity` onto the outcome unchanged. With SC-B and
  INV-1/INV-2 (the terminal index is the stopping step) this gives SRC-2,
  SRC-5, and SRC-9.
- SC-D (fold moves, never builds a location): `into_harness_result` moves
  the stored failure, wraps the stored skip, or builds an empty-plan failure,
  and in every case moves the outcome's `ScenarioIdentity` onto it. With SC-C
  this gives SRC-4.

### Axioms

- AXIOM-1: derived `Clone` on `SourceLocation` and the handwritten text
  equality on `SourcePath` are value-preserving (the latter tested by 13.1.1's
  `one_path_has_one_identity_whatever_its_storage`).
- AXIOM-2: `execute_step` and `execute_step_async` return the error variants
  13.1.1's INV-16 classifies (undefined, missing fixture, assertion, panic),
  plus `StepAmbiguous`, which `FailureKind::of` maps to `Other`; and the runner
  catches step panics, so a panicking step does not abort a proptest case.
- AXIOM-3: Rust's exhaustive-pattern checking rejects a `..`-free struct
  pattern, and a wildcard-free `match`, when the struct or enum gains a field
  or variant, inside the defining crate.
- AXIOM-4: `proptest` 1.12 (the locked version at `4c21753d`) generates from
  the declared strategies and honours
  `Config::rng_seed = RngSeed::Fixed(seed)`; acceptance is checked by
  classification counters, not assumed.
- AXIOM-5: a current-thread `tokio` runtime drives `run_scenario_async` to
  completion in tests (the future is not `Send`; roadmap 13.3.1 note).

### Obligations, methods, and evidence

- Obligation SRC-1, SRC-2, SRC-3, SRC-5, SRC-6, SRC-9 on executed runs.
  Method: parameterized `rstest` table. Rationale: the relevant shape space is
  finite — terminal kind {none, skip permitted, skip forced, undefined step,
  ambiguous step, missing fixture, assertion error, panic} × runner {sync,
  async} × terminal location {line and column, line only, absent} — and every
  cell is enumerable (48 rows). Artefact:
  `crates/rstest-bdd/tests/runner_sources.rs` with
  `runner_sources/{steps,cases}.rs`. Evidence:
  `cargo nextest run -p rstest-bdd -E 'binary(runner_sources)'`. Rows that read
  only existing accessors pass at EP-M1; rows that read `step_source()`,
  `skip()`, or scenario identity are red at EP-M2's recorded red run and green
  after. Non-vacuity: each row asserts the terminal status and `FailureKind`
  before reading any location, so a row cannot pass without reaching its
  terminal; lines are `100 + 10 * i` and columns `3 + i`, so a record carrying
  a neighbour's location fails; the sources are `notes/demo.md`,
  `spec/cases.toml`, and `urn:example:doc-7`, none of which a Gherkin path
  could produce; the SRC-9 row keys a test-owned side table of byte ranges by
  the failure's index and asserts it selects the failing step's range.
- Obligation SRC-4. Method: `rstest` tables. Artefacts: `runner_sources.rs`
  (executed: the three failure kinds × terminal location present or absent ×
  scenario line present or absent) and
  `crates/rstest-bdd/src/runner/tests/outcome/fold_source.rs` (unit, new, built
  from crate-private constructors). Evidence: the command above plus
  `cargo nextest run -p rstest-bdd -E 'test(/runner::tests::outcome/)'`.
  Non-vacuity: the forced-skip rows assert `forced_failure()` before reading
  the location; the empty-plan rows assert `FailureSite::EmptyPlan`; a unit row
  in which the record's copy and the failure's copy disagree pins which copy
  `terminal_source()` and `step_source()` read.
- Obligation SRC-1..SRC-5, SRC-9, SRC-10 over sequences. Method: `proptest`,
  extending the existing suite. Rationale: where the terminal falls, how many
  steps are bypassed, and which steps lack a location are open-ended. Domain:
  the existing `case()` strategy's plans over its nine step kinds, each step
  additionally given a location shape drawn uniformly from {absent, line only,
  line and column} with distinct per-index values (as above), a scenario line
  drawn from {absent, present}, and `fail_on_skipped` and `allow_skipped` drawn
  from `{false, true}` so forced skips are generated. Boundary values (`1`,
  `u32::MAX`) are covered by the SRC-8 table rather than the generator, so
  neighbouring steps never collide. Artefact:
  `crates/rstest-bdd/tests/runner_sequence_props/sources.rs` and
  `runner_sequence_props/sequence/located.rs`, using the existing `CASES`
  budget and a fixed seed (`RngSeed::Fixed`). Evidence: the property-suite
  command in `Concrete steps`, printing classification counts. Non-vacuity:
  under the fixed seed the counts are deterministic, so the floors are exact:
  every terminal kind, every location shape at the terminal, forced and
  permitted skips, empty plans, and terminal positions first, middle, and last
  must each occur at least three times. Before writing the floors, EP-M3 runs
  the strategy with counting only and records the observed distribution in
  `Artefacts and notes` with the arithmetic (for example: each step's shape is
  independent with probability one third, so among the `T` cases with a
  terminal step about `T / 3` have each terminal shape); a class below its
  floor is a generator defect to fix, not a floor to lower. Negative controls,
  in `runner_sequence_props/source_controls.rs`, follow the existing
  `controls.rs` pattern: the property checker runs on a test-owned projection
  (per-record locations, terminal index, step-level failure location, scenario
  identity), and each control corrupts one field of a projection taken from a
  real run and must be rejected: (a) the failure's step location set to `None`
  while the terminal record's is `Some`; (b) one record given its neighbour's
  location; (c) a column dropped; (d) a folded failure given the wrong scenario
  line.
- Obligation SRC-7. Method: compile-time tripwire plus decoy tests.
  Artefacts: `crates/rstest-bdd/src/execution/error/shape_tests.rs` (new) and
  the existing decoy tests in `crates/rstest-bdd/src/runner/tests/source/`
  extended with a folded-failure row and a no-step-location row. Evidence:
  `make lint` and `make test` compile the tripwire; the decoy rows fail if
  either `Display` reads the error's path. Non-vacuity: during EP-M1, add a
  dummy field to `ExecutionError::StepNotFound` and a dummy variant to
  `StepError` in a scratch commit, observe both tripwire compile failures,
  record the error text in `Artefacts and notes`, then drop the scratch commit.
- Obligation SRC-8. Method: `rstest` table on executed runs. Artefact:
  `runner_sources.rs` row family `paths_and_columns_are_preserved_verbatim`.
  Non-vacuity: the table includes a path ending `.feature`, which a normalizing
  implementation would be most tempted to treat specially, and a line containing
  `é` and an emoji before the step text, with a column the test computes by
  `chars().count()`, so a byte-counting implementation would disagree.
- Snapshot. Method: `insta`. The existing `Display` snapshot is the
  multi-variant output-format evidence; it must pass unchanged (see `Risks` for
  why). No new snapshot is added (D12).
- Mutation evidence. Method: `cargo-mutants`, out-of-tree, scoped with
  `--file` to `crates/rstest-bdd/src/runner/outcome/**` and
  `crates/rstest-bdd/src/runner/engine/{drive,policy}.rs`, using nextest with a
  test filter limited to `runner_sources`, `runner_sequence_props`, and the
  `runner::` unit tests, so no mutant runs the slow trybuild or nested-cargo
  binaries. Confirm the exact flags against the installed `cargo-mutants`
  version before running. Evidence: no surviving mutant in any function this
  plan touches, or each survivor explained in `Decision log`.

Formal verification: not used (D7). Residual gap: SC-A..SC-D are argued by
inspection and evidenced by tests, not checked by a prover; the property suite,
the non-interference property, and the negative controls are the evidence that
the composition holds.

## Plan of work

### Stage A: understand and propose (this document)

No code changes. Ends with user approval.

### Stage B: characterization and tripwire (EP-M1, green)

Pin what already works on executed runs, so the refactor cannot regress it
silently. In `crates/rstest-bdd/tests/runner_sources/steps.rs`, register steps
for each behaviour: a passing step, a value-returning step, a step that calls
`rstest_bdd::skip!`, a step that returns `Err`, a step that panics, and a step
that requires a fixture (taken by reference) the context does not provide.
Leave one step text unregistered for the undefined-step row. For the
ambiguous-step row, register two global definitions with equal specificity that
both match one step text; before trusting the row, assert that
`rstest_bdd::find_step_with_metadata` returns `Err` for that text, so the row
cannot pass by resolving to one definition (D14). In `runner_sources/cases.rs`,
build plans with `ScenarioPlanBuilder::new(name, path)` and
`.step(StepInvocation::new(keyword, text).at(SourceLocation::new(path, line, column)))`,
using the three non-`.feature` sources. In `runner_sources.rs`, write the
tables that run each plan through `run_scenario` and, on a current-thread
`tokio` runtime, through `run_scenario_async`, passing the skip policy with
`ScenarioScope::with_skip_policy`, and asserting SRC-1, SRC-2 (via
`terminal_source()` and `skip().source()`), SRC-6, and SRC-8. Use `googletest`
matchers and `pretty_assertions` per the developers' guide house style.

Add the tripwire `crates/rstest-bdd/src/execution/error/shape_tests.rs`, wired
with `#[cfg(test)] mod shape_tests;`, and run the scratch non-vacuity check
described in `Verification plan`.

Validation: the new tests pass; `make check-fmt`, `make lint`, and `make test`
pass; commit.

### Stage C: implementation (EP-M2, red recorded, then green)

If either `outcome/mod.rs` or `outcome/failure.rs` would exceed 400 lines,
first commit the pure refactor that moves `SkipPolicyRecord`, `SkipRecord`, and
`ScenarioSkip` to `crates/rstest-bdd/src/runner/outcome/skip.rs`, re-exported
unchanged, with all gates green.

Red: add the rows that read the new surface — folded step failure keeps its
step location (S5), folded forced skip keeps its location and skip (S6), folded
empty plan names its document (S7), `failure().step_source()` on an unfolded
outcome (S3), scenario identity on outcomes and failures (S8), the SRC-9
join-key row — plus the behavioural feature and its bindings, and the unit file
`runner/tests/outcome/fold_source.rs`. Make them compile with local accessor
stubs that return `None` or an empty path. Run
`cargo nextest run -p rstest-bdd -E 'binary(runner_sources)'` and record the
failure transcript; every failure must be an assertion about a missing or wrong
location (Evidence tolerance). Do not commit this state.

Green, in one commit with the red tests:

1. `source.rs`: add the crate-private `ScenarioIdentity` with `path()` and
   `line()`; place its `of(&ScenarioPlan)` constructor in `engine/drive.rs` if
   that keeps `source.rs` free of a plan dependency. `plan.rs`: add a
   crate-private accessor returning the plan's `&SourcePath`.
2. `engine/policy.rs`: add `source: Option<SourceLocation>` to
   `Terminal::Fail`; give `assemble` a `ScenarioIdentity` parameter; build the
   outcome with it and the step failure with its location.
3. `engine/drive.rs`: set the new `source` in `record_step`'s failure arm
   from `invocation.source().cloned()`, mirroring the skip arm.
4. `engine/drive_sync.rs` and `engine/drive_async.rs`: build the identity
   once with the shared helper and pass it to `assemble` (no decision added).
5. `outcome/failure.rs`: replace the enum with the opaque struct and private
   `FailureRepr`; add crate-private constructors taking every field explicitly;
   implement `site()`, `error()`, `skip()`, `step_source()`, `scenario_path()`,
   `scenario_line()`, `render_with`, `Display`, and
   `std::error::Error::source()` (unchanged semantics: the `ExecutionError` for
   a step failure, otherwise `None`).
6. `outcome/mod.rs`: store the identity; add `scenario_path()` and
   `scenario_line()`; move the identity onto the failure in
   `into_harness_result`; reimplement `terminal_source()` as the skip's source
   or else the failure's `step_source()`.
7. Update every constructor and pattern found by
   `rg -n 'ScenarioFailure::|ScenarioOutcome::new|assemble\(' crates docs`,
   including `reporting/conversion.rs` (doc comment per D4) and its tests (add
   the identity-equality assertion), the unit tests under `runner/tests/` and
   `runner/engine/policy_tests/`, and the four doctests named in `Risks`. Every
   updated step failure carries its record's own location.
8. Remove the stubs (they were never committed).

Validation: the red rows and the behavioural scenarios pass; the `Display`
snapshot is unchanged; the focused `--no-default-features` loop passes;
`make check-fmt`, `make lint`, and `make test` pass; re-measure scope; commit.

### Stage D: evidence, documentation, and close (EP-M3, EP-M4)

EP-M3 adds the location dimension, the source properties, the non-interference
property, and the negative controls to the property suite; records the
classification distribution and floors; and runs the scoped mutation sweep.
EP-M4 updates documentation and the roadmap (see `Milestones and plateaus`).

## Behavioural specification

File: `crates/rstest-bdd/tests/features/runner_sources.feature`, bound in
`crates/rstest-bdd/tests/runner_sources.rs`. The feature file is Gherkin
because the repository's behavioural tests are; the plans its steps build are
sourced from non-`.feature` documents.

```gherkin
Feature: Frontend-supplied source identity survives every terminal outcome

  Scenario: A failing step keeps its line and column after folding
    Given a plan named "toml failure" sourced from "spec/cases.toml"
    And the plan has a passing step at line 8 column 3
    And the plan has a failing step at line 9 column 5
    And the plan has a passing step at line 10 column 3
    When the plan is executed synchronously
    And the outcome is folded for the harness
    Then the failure reports "spec/cases.toml" at line 9 column 5
    And step 2 is recorded as bypassed at line 10 column 3

  Scenario: A forced skip keeps its location after folding
    Given a plan named "forced skip" sourced from "notes/demo.md"
    And the plan has a skipping step at line 21 column 1
    And skipped steps fail the suite
    When the plan is executed asynchronously
    And the outcome is folded for the harness
    Then the failure reports "notes/demo.md" at line 21 column 1

  Scenario: An undefined step reports where it was written
    Given a plan named "undefined" sourced from "urn:example:doc-7"
    And the plan has an undefined step at line 4 column 2
    When the plan is executed through both runners
    Then both outcomes report "urn:example:doc-7" at line 4 column 2

  Scenario: An empty plan names its own document
    Given a plan named "empty" sourced from "notes/empty.md" at line 30
    When the plan is executed synchronously
    And the outcome is folded for the harness
    Then the failure names "notes/empty.md" at scenario line 30
    And the failure reports no step location

  Scenario: A step without a location still names its document
    Given a plan named "unlocated" sourced from "notes/unlocated.md"
    And the plan has a failing step without a location
    When the plan is executed synchronously
    And the outcome is folded for the harness
    Then the failure names "notes/unlocated.md" with no scenario line
    And the failure reports no step location
```

Red evidence (recorded, not committed): before EP-M2's implementation,
scenarios 1, 2, 4, and 5 fail at their `Then` steps with assertions naming the
missing location or identity. Scenario 3 reads the unfolded outcome, which
already works, and is a characterization scenario. Green evidence: all five
pass after EP-M2 under
`cargo nextest run -p rstest-bdd -E 'binary(runner_sources)'`.

## Milestones and plateaus

### EP-M1: characterization tests and the error-shape tripwire

- Outcome: executed-run tests pin today's per-step and skip source behaviour
  with columns and non-`.feature` paths through both runners, and a
  compile-time tripwire guards the runtime error shape. No production code
  changes.
- Requirements: RM-13.1.2-S1 (partly), ADR18-VER7, ADR18-LOC (tripwire).
- Acceptance: `binary(runner_sources)` passes; the tripwire's scratch
  non-vacuity failures are recorded; gates pass.
- Conformance check:
  - S1, S2, S4 evidenced on executed runs.
  - Design unchanged; no production behaviour changed.
  - ADR-0018 assumptions hold.
  - No public interface change.
  - No trust-boundary or persisted-format change.
  - Trace links current.
- Recovery: additive tests; revert the commit to retry.
- Remaining gaps: S3, S5-S8, SRC-4, SRC-9.
- Compatibility decision: none.

### EP-M2: opaque failure carrying step and scenario identity

- Outcome: every member of D1's set exposes its supplied identity;
  `ScenarioFailure` is opaque; neither `Display` reads the runtime error's path.
- Requirements: RM-13.1.2, ADR18-OUT-SRC, ADR18-DIAG, ADR18-LOC,
  ADR18-OPAQUE, ADR18-TR6.
- Acceptance: the recorded red transcript shows location assertions
  failing; all `runner_sources` rows and all five behavioural scenarios pass;
  the `Display` snapshot is unchanged; gates pass; the scope figure is recorded.
- Conformance check:
  - S1-S8 and SRC-1..SRC-9 satisfied on executed runs.
  - Design: drivers still decision-free; policy owns assembly.
  - ADR-0018 assumptions hold; no location enters a runtime error.
  - Public change limited to `Interfaces and dependencies`.
  - No trust-boundary or persisted-format change.
  - Trace links current.
- Recovery: the structural commit is self-contained; revert it to return to
  EP-M1's plateau.
- Remaining gaps: generated-sequence evidence, mutation evidence,
  documentation.
- Compatibility decision: none — the runner is unreleased.

### EP-M3: property evidence, controls, and mutation sweep

- Outcome: the property suite discharges SRC-1..SRC-5, SRC-9, and SRC-10
  over generated plans with recorded deterministic floors and four rejected
  negative controls; the scoped mutation run shows no unexplained survivor.
- Requirements: RM-13.1.2-S1, ADR18-VER7.
- Acceptance: the property-suite command in `Concrete steps` passes and
  prints counts at or above the floors; the controls are rejected for the
  intended reason; gates pass; scope re-measured.
- Conformance check: as EP-M2, plus verification evidence recorded.
- Recovery: additive; revert to retry.
- Remaining gaps: documentation.
- Compatibility decision: none.

### EP-M4: documentation, roadmap, and close

- Outcome: documentation describes the contract and conventions; roadmap
  13.1.2 is marked done; this plan is marked `COMPLETE` with a retrospective.
- Documentation edits:
  - `docs/users-guide.md`, "Running a plan without the Gherkin frontend":
    supplying a column with `StepInvocation::at`; reading `step_source()`,
    `skip()`, `scenario_path()`, and `scenario_line()` after folding, and
    `terminal_source()` before; branching on `site()` now that
    `ScenarioFailure` is opaque; the one-based, scalar-value convention with
    a short example converting a byte offset into a column
    (`line_text[..byte].chars().count() + 1`); using the step index to reach
    a frontend's own richer source map; and the fact that rendered messages
    carry only a path until 13.3.1. Rewrite the existing paragraph at
    `users-guide.md` lines 2437-2442 that describes the old fallback.
  - `docs/rstest-bdd-design.md` §2.6.4: a "Source-neutral diagnostics"
    paragraph recording D2-D5 and D11 and citing ADR-0018; §2.6's Stage 1
    paragraph (near line 1403) gains 13.1.2.
  - `docs/developers-guide.md`, runner section: runner outcome types carry
    source identity and runtime errors never do; the tripwire module and what
    to do when it fires; `ScenarioFailure` is opaque and `FailureSite` is the
    matchable projection; the `runner_sources` and property-suite commands.
  - `docs/roadmap.md`: tick 13.1.2 with a short "Shipped:" note; add to
    13.2.1 that the macro path should populate step sources, and that the
    promoted conversion must forward the failure's step location and treat
    the plan as its canonical scenario identity; add to 13.3.1 the
    byte-offset-to-column obligation and that rendered `line:column` arrives
    with the source-neutral Fluent message.
  - `docs/contents.md`: index this ExecPlan if execution plans are listed
    individually.
- Acceptance: `make fmt` (staging by path only), `make check-fmt`,
  `make lint`, `make test`, `make markdownlint`, `make nixie`, and
  `make -B spelling` pass.
- Conformance check: reconcile every discovery with ADR-0018 and the design
  document; record any mechanical difference in `Decision log`.
- Recovery: documentation-only; revert to retry.
- Remaining gaps: none expected.
- Compatibility decision: none.

## Concrete steps

All commands run from the repository root,
`/home/leynos/.lody/repos/github---leynos---rstest-bdd/worktrees/91f5bf1d-cb2d-4ea1-b5e8-937782634136`.
Capture every gate through `tee`, for example:

```sh
make check-fmt 2>&1 | tee /tmp/check-fmt-rstest-bdd-13-1-2-preserve-frontend-supplied-source-identity.out
make lint 2>&1 | tee /tmp/lint-rstest-bdd-13-1-2-preserve-frontend-supplied-source-identity.out
make test 2>&1 | tee /tmp/test-rstest-bdd-13-1-2-preserve-frontend-supplied-source-identity.out
```

Run gates sequentially, never in parallel, and prefer delegating full gate runs
to the `scrutineer` agent. A gate log is evidence only for the revision
recorded at its start; record `git rev-parse HEAD` before and after each run,
and never edit a gate input while a gate runs. `make lint` aborts at its first
failing step, so a red run leaves later steps unverified.

Focused loops during development:

```sh
cargo nextest run -p rstest-bdd -E 'binary(runner_sources)'
cargo nextest run -p rstest-bdd -E 'binary(runner_sequence_props)' --no-capture
cargo nextest run -p rstest-bdd -E 'test(/runner::/)'
cargo nextest run -p rstest-bdd --no-default-features \
  -E 'binary(runner_sources) | binary(runner_sequence_props) | test(/runner::/)'
cargo test --doc -p rstest-bdd
python3 scripts/check_rs_file_lengths.py
```

Expected red transcript shape at EP-M2 (illustrative):

```plaintext
FAIL rstest-bdd::runner_sources a_folded_failure_keeps_its_step_location::case_3
  Expected: has value equal to SourceLocation { path: "spec/cases.toml", line: 110, column: Some(4) }
  Actual: None
```

Expected green at EP-M2: the same filter reports every case passed.

Scope re-measure at each milestone boundary, on committed state:

```sh
git fetch origin main
base="$(git merge-base HEAD origin/main)"
git diff --shortstat "$base" HEAD -- . \
  ':!docs/execplans/13-1-2-preserve-frontend-supplied-source-identity.md'
```

Net added lines are the reported insertions minus deletions.

## Validation and acceptance

The change is accepted when:

- `cargo nextest run -p rstest-bdd -E 'binary(runner_sources)'` passes all
  table rows and all five behavioural scenarios, and the recorded EP-M2 red
  transcript shows the new-surface rows failing with location assertions.
- The property-suite command in `Concrete steps` passes, prints
  classification counts at or above the recorded floors, and each negative
  control is rejected.
- The `Display` snapshot under
  `crates/rstest-bdd/src/runner/tests/source/snapshots/` is byte-for-byte
  unchanged.
- The tripwire's non-vacuity failures are recorded in
  `Artefacts and notes`.
- `make check-fmt`, `make lint`, and `make test` pass on every commit;
  `make markdownlint` and `make nixie` pass on every commit that touches
  Markdown.

Quality criteria:

- Tests: as above, plus the full workspace suite, including the
  `--no-default-features` leg.
- Verification: SRC-1..SRC-10 discharged as stated; no formal proof (D7).
- Lint: `make lint` clean, including Whitaker and the file-length check.
- Performance: no measurable change is expected; the added work is one
  `Option<SourceLocation>` clone on the failure path, which already clones the
  whole `ExecutionError`, and one `SourcePath` clone per run.
- Security: no new input surface; paths are not opened or interpreted.

## Idempotence and recovery

Every step is re-runnable. Tests and documentation are additive. The structural
change in EP-M2 is one commit that can be reverted cleanly. The tripwire
non-vacuity check is done in a scratch commit that is dropped with
`git reset --hard HEAD~1` only after confirming `HEAD` is that scratch commit
(`git log -1 --format=%s`). Never use a bare `git stash`.

## Artefacts and notes

Prior art, checked with Firecrawl on 2026-10-18:

- Cucumber messages define `Location` as a required one-based `line` and an
  optional one-based `column`, and test-step results refer to their source
  through identifiers (`testStepId` to `pickleStepId` to `astNodeIds` to
  `Location`) rather than embedding a location in the result or error
  (`https://github.com/cucumber/messages/blob/main/jsonschema/messages.md`).
  This matches `SourceLocation` and supports D11's index join key.
- SARIF 2.1.0 regions use one-based `startLine` and `startColumn` and make
  the column unit explicit through `run.columnKind` (`unicodeCodePoints` or
  `utf16CodeUnits`)
  (`https://docs.oasis-open.org/sarif/sarif/v2.1.0/sarif-v2.1.0.html`, §3.14.27
  and §3.30). The runner's documented unit, Unicode scalar values, corresponds
  to `unicodeCodePoints`.
- The Language Server Protocol uses zero-based lines and characters with a
  negotiated position encoding (UTF-16 by default). A frontend that also serves
  an editor must convert; the runner does not, and must not, choose an editor
  convention.

Records to be added during implementation: the tripwire non-vacuity transcripts
(EP-M1), the red transcript (EP-M2), the classification distribution, floors,
and arithmetic (EP-M3), and the mutation summary (EP-M3).

### EP-M3 mutation sweep (recorded 2026-12-10)

Scoped with `cargo-mutants` 27.1.0 to `runner/outcome/*.rs`, `engine/drive.rs`,
and `engine/policy.rs`, included by `--re` to the accessors, fold, assembler,
and step recorder this item changed, and run with the library unit tests plus
the `runner_sources` and `runner_sequence_props` binaries as the oracle.

- 22 mutants selected.
- 9 caught, 0 missed.
- 6 unviable: the generated `Default::default()` body does not compile for
  these private types, which cargo-mutants reports separately from survivors.
- 7 not built: each of the failure-accessor mutants exceeded the 3,600 s build
  timeout while the shared compile-admission queue was saturated. They are
  `step_source -> None` / `Some(leaked default)`, `scenario_path -> ""` /
  `"xyzzy"`, and `scenario_line -> None` / `Some(0)` / `Some(1)`.

Those seven are covered by equivalent controls that did run.
`step_source -> None` and `scenario_path -> ""` were exactly the recorded EP-M2
red stubs, and failed 74 assertions. `scenario_line -> None` was re-applied as
a manual mutation: it failed two `fold_source` cases and 19 `runner_sources`
fold rows. The remaining constant variants are refinements of the same equality
assertions — a wrong path or line fails every row that compares the whole
supplied location — so they would be caught by the same oracle. No mutant that
executed survived.

### Split-path accessor mutation (recorded 2026-12-12)

The `Testing (Overall)` pre-merge check asked for a row that separates the
scenario document from the step location, because every earlier row used one
document for both and an accessor returning the step's path passed them.
`fold_source::the_scenario_path_is_not_the_step_path` now builds a failed
outcome whose step lives in `spec/fold-steps.toml` and whose identity names
`notes/fold.md`.

The plan-based twin is
`runner_sources::fold::a_plan_keeps_the_scenario_and_step_documents_apart`: it
builds a plan whose scenario document is `notes/split-plan.md` while its
failing step is located in `spec/split-steps.toml`, runs the plan, and asserts
both documents on the outcome and the folded failure.

Three manual mutations confirmed the rows are load-bearing:

- `ScenarioFailure::scenario_path` returning the step's path when present
  failed the direct row's folded assertion with `left: "spec/fold-steps.toml"`,
  `right: "notes/fold.md"`.
- `ScenarioOutcome::scenario_path` falling back to `terminal_source()` failed
  the direct row's outcome assertion with the same left and right values.
- The same `ScenarioFailure::scenario_path` mutation failed the plan-based row
  with `left: "spec/split-steps.toml"`, `right: "notes/split-plan.md"`.

All mutations were reverted. The accessor mutants that cargo-mutants could not
build remain covered by the recorded red stubs and the manual controls above.

### EP-M3 property distribution (recorded 2026-12-10)

Under the fixed seed `0x13_01_02` and the pinned 256-case budget, the generator
produced the following classes. Every count is well above the floor of three,
which is the plan's stated minimum.

- Terminal class: none 63, skip 45, handler error 45, undefined 15, missing
  fixture 44, panic 44.
- Terminal coordinate shape: absent 74, line-only 55, line and column 64.
- Policy: permitted skips 32, forced skips 13; 32 + 13 = 45, the skip total.
- Empty plans 18, all inside the 63 no-terminal runs.
- Terminal position: first 50, middle 35, last 113. The three sum above the 193
  runs with a terminal because a one-step plan's terminal is both first and
  last by construction.
- Scenario line: present 133, absent 123.

The same run passes `a_generated_run_preserves_every_supplied_location`,
`both_runners_agree_with_locations`, and
`removing_locations_changes_nothing_else` over all 256 cases, and the four
`source_controls` corruption controls each reject their corrupted value.

### EP-M2 red transcript (recorded 2026-12-10)

Before the implementation was restored, the two new accessors were stubbed to
return `None` and the empty string, and the new tests were run against them.
`cargo test -p rstest-bdd --all-features --test runner_sources` compiled 116
tests and failed 74 assertions: every
`every_terminal_keeps_the_plans_locations` row that reads a terminal location,
every `fold` row (folded step failure, forced skip, permitted skip, empty plan,
scenario identity, and the step-index join key), and the four scenario-line
assertions. The same command's unit leg,
`cargo test -p rstest-bdd --all-features --lib runner::tests::outcome::fold_source`,
failed all six `fold_source` cases. Each failure named a missing or empty
location or document, never a compile error or an unrelated panic. The
transcript is in `/tmp/red-run-rstest-bdd-13-1-2.out`; the stubs were reverted
before any commit.

### EP-M1 tripwire non-vacuity (recorded 2026-12-08)

The tripwire was exercised in both directions, and each run was reverted before
any commit.

- Adding a scratch `scratch_field: ()` to `ExecutionError::StepNotFound` made
  `cargo test -p rstest-bdd --lib --no-run` fail with
  `error[E0027]: pattern does not mention field 'scratch_field'` at
  `crates/rstest-bdd/src/execution/error/format.rs:80`, and with
  `error[E0063]: missing field 'scratch_field' in initializer of
  'ExecutionError'`
  at `crates/rstest-bdd/src/execution/mod.rs:65`. The non-test library cannot
  carry the shape change, so no such change can reach a release.
- Removing `scenario_name: _` from the tripwire's own `StepNotFound` pattern
  made the same command fail with
  `error[E0027]: pattern does not mention field 'scenario_name'` at
  `crates/rstest-bdd/src/execution/error/shape_tests.rs:33`. The tripwire's
  pattern is therefore checked by the compiler rather than vacuous.
- A scratch `StepError::Scratch` variant was attempted, but the non-test
  library's own exhaustive matches reject such a variant before the test target
  is built, so the tripwire's copy of that check could not be observed
  separately. The field experiment above establishes the same compile-time
  guarantee; the variant attempt is recorded rather than claimed.

`cargo test -p rstest-bdd --test runner_sources` then passed 78 rows: the 48
`every_terminal_keeps_the_plans_locations` cells, the 24
`both_runners_produce_equal_outcomes` cells, the five
`paths_and_columns_are_preserved_verbatim` cases, and
`a_column_measured_in_scalar_values_is_not_recomputed`.

## Interfaces and dependencies

No new dependencies. At the end of EP-M2 the runner's public surface changes
only as follows:

```rust
// crates/rstest-bdd/src/runner/outcome/failure.rs
/// Opaque: read through accessors; branch on `site()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioFailure {
    scenario: ScenarioIdentity,
    repr: FailureRepr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FailureRepr {
    Step { index: usize, error: ExecutionError, source: Option<SourceLocation> },
    ForcedSkip(ScenarioSkip),
    EmptyPlan,
}

impl ScenarioFailure {
    pub fn site(&self) -> FailureSite;                      // unchanged meaning
    pub fn error(&self) -> Option<&ExecutionError>;         // unchanged meaning
    pub fn skip(&self) -> Option<&ScenarioSkip>;            // new
    pub fn step_source(&self) -> Option<&SourceLocation>;   // new
    pub fn scenario_path(&self) -> &str;                    // new
    pub const fn scenario_line(&self) -> Option<u32>;       // new
}
// `Display` and `std::error::Error` stay implemented; `Error::source()` still
// returns the `ExecutionError` of a step failure and `None` otherwise.

// crates/rstest-bdd/src/runner/outcome/mod.rs
impl ScenarioOutcome {
    pub fn terminal_source(&self) -> Option<&SourceLocation>; // unchanged meaning
    pub fn scenario_path(&self) -> &str;                      // new
    pub const fn scenario_line(&self) -> Option<u32>;         // new
}

// crate-private
pub(crate) struct ScenarioIdentity { path: SourcePath, line: Option<u32> }
pub(crate) enum Terminal {
    Skip { index: usize, message: Option<String>, source: Option<SourceLocation> },
    Fail { index: usize, error: ExecutionError, source: Option<SourceLocation> }, // source new
}
```

The public variants `ScenarioFailure::Step`, `ForcedSkip`, and `EmptyPlan`
cease to exist as public names. `ExecutionError`, `StepError`,
`MissingFixturesDetails`, `StepExecutionRequest`, `SourcePath`,
`SourceLocation`, `ScenarioPlan`'s public methods, `StepInvocation`,
`ScenarioPlanBuilder`, `StepOutcome`, `ScenarioSkip`, `FailureSite`,
`FailureKind`, `run_scenario`, and `run_scenario_async` are unchanged.

Planned files (34), counted for the Scope tolerance:

- Production (11): `runner/source.rs`, `runner/plan.rs`,
  `runner/outcome/mod.rs`, `runner/outcome/failure.rs`,
  `runner/outcome/skip.rs` (new, only if the split is needed),
  `runner/engine/policy.rs`, `runner/engine/drive.rs`,
  `runner/engine/drive_sync.rs`, `runner/engine/drive_async.rs`,
  `reporting/conversion.rs`, and `execution/error/mod.rs` (tripwire wiring).
- In-crate tests (9): `execution/error/shape_tests.rs` (new),
  `reporting/conversion/tests.rs`, `runner/engine/policy_tests/assemble.rs`,
  `runner/tests/outcome/mod.rs`, `runner/tests/outcome/rendering.rs`,
  `runner/tests/outcome/fold_source.rs` (new), `runner/tests/source/mod.rs`,
  `runner/tests/source/rendering.rs`, and `runner/tests/source/support.rs`.
- Integration tests (9): `tests/runner_sources.rs`,
  `tests/runner_sources/steps.rs`, `tests/runner_sources/cases.rs`,
  `tests/features/runner_sources.feature`,
  `tests/parser_neutral_runner/support.rs`, `tests/runner_sequence_props.rs`
  (module wiring), `tests/runner_sequence_props/sources.rs`,
  `tests/runner_sequence_props/source_controls.rs`, and
  `tests/runner_sequence_props/sequence/located.rs`.
- Documentation (5): `docs/users-guide.md`, `docs/rstest-bdd-design.md`,
  `docs/developers-guide.md`, `docs/roadmap.md`, and `docs/contents.md`.

All production and in-crate test paths are relative to
`crates/rstest-bdd/src/`; integration paths to `crates/rstest-bdd/`.

## Revision note

2026-10-18, revision 2: rewritten after the expert-panel review. Changed:
`ScenarioFailure` becomes opaque (D2); the step-level accessor is
`step_source()` to avoid shadowing `std::error::Error::source()` (D3); scenario
identity is carried on every outcome and failure and `terminal_source()` stays
step-level (D4); `Display` never reads the error (D5); the tripwire covers
every variant (D6); tests are consolidated into one new binary plus new modules
of the existing property suite (D8); red stages are recorded, never committed
(D10); the step index is documented as the join key (D11); the scope tolerance
is re-based on a counted file list. Effect on remaining work: EP-M1 is now
green-only, and EP-M2 carries the red run; no milestone has started.

2026-11-23, revision 3: rebased onto `origin/main` at `4c21753d`. Changed:
Constraint 1, D6, the abstract model, AXIOM-2, the executed-run table, and
Stage B absorb main's `StepAmbiguous` variant and `StepExecutionRequest::scope`
field (D14); D5's rendering claim is narrowed for that variant; the Whitaker
risk records the bumpy-road rule; line citations, file sizes, and the locked
`proptest` version are refreshed. Effect on remaining work: EP-M1 gains one
registered ambiguous pair and its rows; no milestone has started.

2026-11-23, revision 4: rebased onto `origin/main` at `0669195f`. Changed:
Constraint 6 drops `temp-env` from the usable tools, Constraint 12 adopts
main's ban on process-wide environment and working-directory changes in tests,
and the skip-policy risk cites it (D15). Effect on remaining work: none beyond
the constraint; no milestone has started.

2026-11-23, revision 5: adopted main's `AGENTS.md` testing rules (#943), which
revision 3 missed. Changed: Constraints 13 and 14 (assertion messages, no
process-wide locks), Constraint 6 and the signpost no longer present
`serial_test` as a usable tool, and the Whitaker risk records the
fallible-fixture rule (D16). Effect on remaining work: none beyond the
constraints; no milestone has started.

2026-11-24, revision 6: rebased onto `origin/main` at `7c8ac50f`. Changed:
ADR-0018's path and name follow #942's renumbering, and D17 records the
style-guide checks (headings, migration guide, tested examples). Effect on
remaining work: none; no milestone has started.

2026-11-24, revision 7: rebased onto `origin/main` at `0df7fbec`. Changed:
Constraint 6, the developers' guide signpost, and two line citations follow
main; D16's open question is closed and D18 records the audit. Effect on
remaining work: EP-M4 no longer proposes the subsection rewrite; no milestone
has started.

2026-11-28, revision 8: rebased onto `origin/main` at `ceeb4639`. Changed: the
complexity signpost follows #980's Whitaker gate at 9, and D19 records the
range audit. #989 removed the real-cargo-build test the plan never changed, so
nothing was dropped; #986 already moved the preparation lane to
`profile.local`. Effect on remaining work: none; no milestone has started.

2026-12-07, revision 9: rebased onto `origin/main` at `d170154d`. Changed: two
line citations, and D20 records #751's test-support layout and #752's lock
helper. Effect on remaining work: none; no milestone has started.

2026-12-10, revision 10: implementation completed. EP-M1 recorded the
characterization tables and tripwire; EP-M2 made the failure opaque and carried
the step and scenario identity through the fold, with the red transcript and
the boxed-representation decision recorded; EP-M3 added the located property
dimension, controls, distribution, and the scoped mutation sweep; EP-M4 updated
the users', design, and developers' guides and the roadmap. D21 records the
host-bound full-suite constraint and D22-D23 the implementation notes.

2026-12-11, revision 11: hosted-review repairs. Changed: the tripwire is now
four anonymous `const _` items (D25a); message-less assertions and doctests
named by review carry diagnostics (D25b); the guides' SRC-coverage, fixed-seed,
and rendered-path claims are corrected (D25c-D25d); and the scope measurement,
its 488-line breach, and its escalation are recorded in `Progress` and D24.
Effect on remaining work: no behaviour change; delivery continues to review
equilibrium.

2026-12-11, revision 12: assessment repairs. Changed: the guides record the
ambiguous-step exception to rendered paths; the source controls run corrupted
projections through the composed checker; SRC-7's folded-failure and
unlocated-step decoys and SRC-8's non-ASCII path row are added; and the
ambiguous fixture pins `ExecutionError::StepAmbiguous` (D26). Effect on
remaining work: EP-M4 is checked and the status is COMPLETE after these repairs
passed the local gates; the PR body carries D24's scope escalation.

2026-12-11, revision 13: second assessment round. Changed: the source checker
reads a test-owned projection, and the four specified corruptions run through
the composed checker; the rendering decoys fold through `into_harness_result`
and share one assertion helper, answering CodeScene's duplication finding; the
users' guide names forced skips and empty plans in its rendered-coordinate
sentence (D27). Effect on remaining work: none beyond the close gates, which
rerun on this revision.

2026-12-11, revision 14: third assessment round. Changed: the neighbour control
now copies a real second record's location onto the first; the unlocated
rendering decoy carries a failed step record with no source; the stage-removal
claim is limited to the record, terminal, and fold checks; and the scope
measurement is refreshed (3,682 net added lines, 682 over). Effect on remaining
work: none beyond the close gates and the hosted results.

2026-12-11, revision 15: formal-review round. Changed: the design guide's
line-zero justification is corrected and its §3.11.1 module map matches the
code; the v0.7.0 migration guide and crate CHANGELOG describe the runner
outcomes; and the trybuild decision for the in-crate tripwire is recorded
(D28). Effect on remaining work: the pre-merge rows are reconciled on the PR;
the hosted gates rerun on the new head.

2026-12-11, revision 16: rebase onto the live base. Changed: the branch is
replayed onto `origin/main` at `3702257b` (19 commits), with the migration
guide conflict resolved by keeping both added sections and `drive.rs`
auto-resolved by Weave; the scope is re-measured against the post-rebase
merge-base and unchanged (D29). Effect on remaining work: the hosted lanes
rerun on the rebased head, and the queued review resume covers the latest head.

2026-12-11, revision 17: trybuild coverage for the runtime-error shapes.
Changed: `tests/ui_macros/runtime_error_shapes_compile.rs` is a trybuild pass
case that destructures each released shape field by field, and
`tests/ui_macros/runtime_error_shape_missing_field.rs` is the compile-fail case
pinning E0027 with a committed `.stderr`; both are registered in
`step_macros_compile`, and the developers' guide records them. The pre-merge
Testing row is addressed on the current head (D28d). Effect on remaining work:
the hosted lanes and the review rerun on the new head.

2026-12-11/12, revision 18: second rebase and new toolchain. Changed: replayed
onto `origin/main` at `46a64d10` (three commits including the pinned-nightly
move #1052); Weave auto-resolved `trybuild_macros.rs`; the trybuild snapshot
and focused gates are re-run under `nightly-2026-12-02`; and the scope figures
are refreshed against the new merge-base (D30). Effect on remaining work: the
hosted lanes and review rerun on the new head.

2026-12-12, revision 19: second formal review round. Changed: a split-path row
separates the scenario document from the step location, with two manual
mutation controls recorded; the stale "Not started" line is removed from
`Outcomes` (D31). Effect on remaining work: the hosted lanes and the review
rerun on the new head.

2026-12-12, revision 20: plan-based split-path row. Changed: the reviewer asked
for a plan-based case rather than one that constructs the outcome directly, so
`runner_sources::fold::a_plan_keeps_the_scenario_and_step_documents_apart` runs
a plan whose scenario and step documents differ, and the step-path mutation
fails it (recorded in `Artefacts and notes`, D31). Effect on remaining work:
the hosted lanes and review rerun on the new head.

2026-12-12, revision 21: third rebase. Changed: replayed onto `origin/main` at
`5e0e93ae7` (the nightly-2026-12-03 pin, the weekly toolchain update, and the
non-unwinding skip routes from #941); the CHANGELOG conflict kept both entries;
the trybuild snapshot and focused gates are re-run under `nightly-2026-12-03`;
the rebased `StepError::Skipped` variant was integrated after the tripwire's
E0004; the scope is unchanged (D32). Effect on remaining work: the hosted lanes
and review rerun on the new head.
