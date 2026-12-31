# Share deterministic collision allocation for generated scenario and Examples case names (issue 1142)

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

Branch:
`issue-1142-share-deterministic-collision-allocation-for-generated-scenario-and-examples-case-names`

Issue: [issue 1142](https://github.com/leynos/rstest-bdd/issues/1142), part of
the NIH reduction programme
[issue 1134](https://github.com/leynos/rstest-bdd/issues/1134).

## Purpose / big picture

The macro crate generates two kinds of Rust test-function names that must be
unique within one expansion: `scenarios!` test names (for example
`billing_late_pay_1`) and `Scenario Outline` row labels (for example
`repeated_same_2` emitted as `#[case::repeated_same_2(...)]`). The two paths
solved the same "first unused name" problem differently. Scenario naming
(`macros/scenarios/naming.rs`, `dedupe_name`) restarted at suffix `1` for every
collision, so `n` identical names cost quadratic candidate probes. Outline row
naming (`parsing/case_names.rs`, `CaseNamer`) remembered a per-stem cursor
starting at suffix `2`, trimmed keyword underscores from the stem, and advanced
the cursor with an unchecked `suffix += 1` that would wrap.

After this change one deterministic first-free allocator owns the used-name set
and the monotone per-stem cursor. Scenario names and outline row labels use
separate allocator instances (separate namespaces) and express their different
initial-suffix and stem rules through thin adapters. Every emitted name,
reservation order, snapshot, and test selector stays exactly as it is, and
exhaustion of the suffix space becomes an explicit error instead of a wrapped
counter.

Observable success:

1. Existing snapshots, `--list`/`--exact` behavioural fixtures, and
   compile-pass/compile-fail fixtures produce the same names and selectors as
   before.
2. A large run of identical names probes each suffix at most once per stem;
   measured candidate probes and allocations are recorded below.
3. `proptest` differential tests compare the shipped allocator on both
   policies against a slow test-only first-free oracle.
4. Verus proves freshness, preservation of prior reservations, and
   least-eligible-suffix selection for the production-linked allocator kernel;
   Kani checks explicit exhaustion and cursor overflow in a stated bound where
   practical; focused `cargo-mutants` results are recorded separately.
5. `make check-fmt`, `make lint`, `make typecheck`, and `make test` pass.

## Constraints

- Keep `sanitize_ident`, public types, and macro syntax unchanged.
- Keep the scenario namespace and the outline-row namespace distinct; each
  macro entry point creates its own allocator.
- Preserve expansion-wide feature-level reservations before Rule-owned names:
  every feature-level name is reserved across all feature files (sorted order,
  tag-filtered cases excluded) before any Rule-owned name is allocated.
- Preserve row names allocated in source order before tag filtering, with
  all-empty rows excluded from allocation and consuming no label; the label is
  stored on `OutlineRow` before filtering.
- Express the two policies' initial suffix (`1` for scenarios, `2` for rows)
  and stem rules (`base` unchanged for scenarios; trailing `_` trimmed for
  rows) through adapters, retaining existing sanitization, keyword handling,
  and numeric-prefix (`v_`) conventions.
- Never wrap a suffix counter: exhaustion returns an explicit error.
- Keep the shared allocator private (`pub(crate)`) under
  `crates/rstest-bdd-macros`; it must not depend on `syn`, `quote`, or token
  emission.
- Keep any independent reference allocator (slow first-free oracle) under test
  configuration only.
- No admissions, trusted proof bodies, or `external_body` additions to the
  proof tree; the proof lane must report zero trusted items.
- Coordinate the row model with #1141 and PR #1110: do not reshape
  `ExampleTable` or block-local headers here; the allocator adapter is
  independent of how `collect_rows` obtains blocks and cells.
- Every source file at or below 400 lines (both
  `scripts/check_rs_file_lengths.py` and Whitaker `module_max_lines`); every
  module begins with `//!`; every assertion carries a diagnostic message.
- Implementation proceeds under the user's explicit instruction to implement
  the supplied coding plan; that instruction satisfies the ExecPlan approval
  gate.

## Tolerances (exception triggers)

Comparison base is `1bf8d5eab` (the branch point on `main`). ExecPlan files are
excluded from every size budget.

- Files: more than 30 non-ExecPlan files changed — stop and escalate.
- Code (production, tests, and fixtures under `crates/` and `scripts/`):
  more than 1,600 net lines — stop and escalate.
- Configuration (`Cargo.toml`, `Makefile`, `.github/workflows/*`,
  `scripts/tests`): more than 250 net lines — stop and escalate; any new
  dependency is outside this plan.
- Documentation (`docs/` excluding `docs/execplans/`): more than 250 net
  lines — stop and escalate.
- Proof: any change requiring an `assume`, `admit`, `external_body`, or
  weakened contract in the proof tree — stop and escalate instead.
- If a focused test or proof still fails after three distinct attempts, stop
  and escalate with the failing log.

Budgets were set from a survey at `1bf8d5eab`: the allocator module and its
unit/property/measurement tests (~600 lines), the two adapters and their
call-site migrations (~250 lines), Kani harnesses if wired (~120 lines), the
Verus proof tree and negative controls (~500 lines), Python bridge-checker and
contract-test updates (~150 lines), and developer-guide updates (~80 lines). No
historical ExecPlan raised budgets in this area.

## Risks

- Risk: a difference between the old `dedupe_name` and `CaseNamer` semantics
  changes an emitted name. Severity: high. Likelihood: medium. Mitigation: run
  the characterization suites before editing, keep snapshots and
  `--list`/`--exact` fixtures as independent evidence, and add a differential
  proptest against a slow oracle that encodes the documented rules.
- Risk: the Verus bridge proves only a model and not the shipped function.
  Severity: high. Likelihood: medium. Mitigation: import the production
  allocator kernel with `#[path]` exactly as the harness-borrow root does,
  extend `scripts/check_verus_kernel_bridge.py` to cover the second root, and
  record any residual unverified seam (hash-collection semantics) explicitly.
- Risk: local `prover-tools` is older than the pin and cannot run `--z3 pinned`
  or `analyse-log` against the sandbox binary. Severity: medium. Likelihood:
  high. Mitigation: run the pinned-version Verus binary directly for
  development evidence, record the exact binary and version, and leave the
  authoritative `make verus`/`make verus-negative`/`make verus-trust-audit` to
  CI's pinned runner; report the local limitation in the outcomes.
- Risk: Kani is not yet wired into this repository (no `tools/kani/VERSION`
  or Make target). Severity: low. Likelihood: high. Mitigation: add bounded
  `#[cfg(kani)]` harnesses if they can be run locally with the installed Kani
  and declared cfg; otherwise record the obstacle, the local Kani version,
  compensating exhaustive tests, and a follow-up.
- Risk: build admission contention slows gates. Severity: low. Likelihood:
  high. Mitigation: run gates sequentially and allow queueing; never bypass
  `RUSTC_WRAPPER`.

## Progress

- [x] 2026-12-31: Branch renamed and pushed, Lody session renamed, session
  link commented on issue 1142.
- [x] 2026-12-31: Reconnaissance of naming code, fixtures, proof tree,
  bridge checker, and Make targets complete; Verus baseline
  `verus/harness_borrow/main.rs` verified 43 functions with 0 errors using the
  sandbox Verus `0.2026.11.02.8bf68ee`.
- [x] 2026-12-31: Task 1 baseline recorded:
      `cargo test -p rstest-bdd-macros --all-features --lib --offline` passed
      985 tests; the `outline_case_names`
      behavioural fixture was started from the unchanged tree (log
      `/tmp/issue1142-baseline-outline.log`) and its build queue waited on
      contended compile admission.
- [x] 2026-12-31: Task 2 implementation in progress: new
  `utils/name_allocation` module (`kernel.rs` shared allocator with explicit
  `usize::MAX`/bounded exhaustion, `ScenarioNameAllocator` and
  `OutlineRowNameAllocator` adapters, unit and proptest suite) added;
  `reserve_feature_level_names`, `ScenarioProcessor`, `generate_scenario_test`,
  `resolve_test_ident`, `CaseNamer` and `collect_rows` migrated; `dedupe_name`
  and the old `CaseNamer` state removed. First full check is queued behind host
  compile admission.
- [x] 2026-12-31: Macros library suite green (1,000 tests, including the
  allocator unit/proptest/measurement suite and new entry-point oracle
  proptests for both `extract_examples` and `scenarios!` expansion); macros
  Clippy clean; Verus second proof root verified 20 functions with 0 errors,
  `make verus` covers both roots (43 + 20 verified), five name-allocation
  negative controls A0–A4 are rejected at their named regions, and
  `make verus-trust-audit` reports zero trusted items for every root.
- [x] 2026-12-31: Focused `cargo-mutants` pass over
  `utils/name_allocation/kernel.rs` and `utils/name_allocation/mod.rs`
  completed. The first run tested the 35 mutants generated before the `Default`
  refactor: 30 caught, 2 missed (`Display` and `Debug` formatting), and 3
  timeouts (the two `with_max_suffix -> Default::default()` mutants, which
  recurse into themselves once `Default` delegates to `with_max_suffix`, and the
  `if !self.used.contains` inversion that loops forever). Follow-up changes
  added tests for `Display`, `Debug`, requested suffix ceilings and cursor
  state at exhaustion; made `Default` construct `new_allocator` directly; made
  the outline adapter's `with_max_suffix` test-only; and lowered measurement
  ceilings to 10,000 so a looping fault fails at the ceiling instead of
  hanging. The two formatting mutants re-ran and are both caught; the remaining
  mutants were re-run in the final configuration below.
- [x] 2026-12-31: Test-only reference allocator moved to
  `utils/name_allocation/oracle.rs` (helpers `Policy`, `Adapter`,
  `FirstFreeOracle`, `Request`, generators and `scenario_with_ceiling`/
  `outline_with_ceiling`), with adapter tests split into `adapter_tests.rs` to
  keep every file under the 400-line cap. Unit tests now assert the requested
  `max_suffix` is retained by `with_max_suffix`.
- [x] 2026-12-31: `make check-fmt` passed (Rust, published-GPUI fixtures,
  Ruff, mdtablefix), `make lint` passed (Clippy, rustdoc, Whitaker Dylint,
  lint-python, file-length/unsafe/links/GPUI/prelude/bridge/serial-matrix
  checks), and `make typecheck` passed (cargo check and `ty`). Whitaker's
  `bumpy_road_function` flagged clustered nesting in
  `reserve_feature_level_names`; the per-entry work now lives on the
  `FeatureReservation` context type.
- [ ] The first `make test` reached the preparation pass and passed three of
  seven preparation tests (`cargo-bdd::cli`, `feature_rebuild_invalidation`,
  `prelude_fixture`) before the 2-hour background command limit interrupted
  `rstest-bdd::trybuild_macros` preparation with SIGTERM; it was not a test
  failure. The trybuild preparation was re-run separately with
  `make nextest-run` and passed; its timed `step_macros_compile` and the
  outline fixtures remain in progress.
- [x] 2026-12-31: Draft PR #1164 opened with the session link, `Closes #1142`,
  and a `## References` section; results linked in #1134 (comment 8258380780).
  Two `coderabbit review --agent` rounds ran: the first produced seven findings
  (all addressed in commit `670c30328`), the second produced none.
- [x] 2026-12-31: Hosted `CodeScene Code Health Review (main)` failed on the PR
  head for one critical finding (`expected_owned_cases` Bumpy Road Ahead) and
  eight advisory findings (`Complex Method`/`Large Method` on `allocate` and
  the four regenerated negative controls, `String Heavy Function Arguments`,
  `Code Duplication` in `case_names.rs`, and
  `Excess Number of Function Arguments` on the reservation helper). All were
  cleared by refactoring (details in the decision log); `cs check` reports
  10.00 for every touched file. Verus re-verified 43 + 25 functions, all 11
  negative controls matched at their updated regions, and the trust audit
  reports zero trusted items across 13 roots;
  `scripts/check_rs_file_lengths.py` and `cargo fmt --check` pass.
- [x] 2026-12-31: After the CodeScene refactor, `make lint` (Clippy,
  rustdoc, Whitaker Dylint, Python linters, and the script checks) and
  `make typecheck` passed again;
  `cargo test -p rstest-bdd-macros --all-features --lib` passed 1,005 tests,
  `make check-fmt`, `make spelling`, and `make markdownlint` passed, and
  `cs delta origin/main` reported no findings.
- [x] 2026-12-31: Committed and pushed the CodeScene refactor rebased onto
  `origin/main`; after the rebase, `scripts/check_doc_examples.py` and the
  macros Clippy target with the new workspace `missing_errors_doc` lint pass.
- [ ] Seek equilibrium (hosted CI, assessments, CodeRabbit review) and merge.

## Surprises & discoveries

- The pinned Verus `vstd` provides `StringHashSet` and `StringHashMap<Value>`
  wrappers whose `View` is `Set<Seq<char>>` / `Map<Seq<char>, Value>` and whose
  methods are `external_body` trusted wrappers, so a production allocator using
  them can be imported directly into a proof root without
  `obeys_key_model::<String>()` goals. `std::hash` on `usize` is likewise
  covered by `obeys_key_model::<usize>()`.
- `HashSet::insert`/`HashMap::insert` specs exist, but
  `obeys_key_model::<String>()` is not provable from the pinned `vstd`, which
  makes the wrapper types the practical production representation for a direct
  proof.
- The existing bridge checker assumes a single proof root and a single
  `first_harness_conflict` contract; adding a second proof root requires
  extending it (issue #1147 owns the general multi-root mapping).
- `verus_spec` on a trait method's spec function is rejected; the proof should
  use concrete types rather than trait-spec abstractions.

## Decision log

- Decision: place the shared allocator in the directory
  `crates/rstest-bdd-macros/src/utils/name_allocation/` as a private
  `pub(crate)` module: `kernel.rs` holds `NameAllocator` and
  `NameAllocationError`, and `mod.rs` holds the two policy adapters
  `ScenarioNameAllocator` (initial suffix `1`, stem kept verbatim) and
  `OutlineRowNameAllocator` (initial suffix `2`, stem trims trailing
  underscores). Rationale: `utils` already holds crate-internal helpers
  (`ident`, `errors`), and the allocator is independent of `syn`/`quote`. Reuse
  boundary: only generated scenario identifiers and outline row labels may use
  it; callers must not share one allocator across the two namespaces.
- Decision: represent the allocator state with `vstd::hash_set::StringHashSet`
  and `vstd::hash_map::StringHashMap<usize>` (re-exported through a small type
  alias per toolchain) or equivalent wrappers so the production file can be
  verified directly. Rationale: pinned `vstd` cannot prove
  `obeys_key_model::<String>()` for raw `HashSet<String>`.
- Decision: add an explicit inclusive suffix ceiling `max_suffix` to
  `NameAllocator` (`usize::MAX` in production adapters; smaller bounds in tests
  and bounded harnesses). Rationale: allows exhaustion and cursor overflow to
  be exercised in finite tests and Kani without relying on `usize::MAX` loops,
  while production exhaustion still reports `NameAllocationError::Exhausted` at
  the top of the range rather than wrapping the counter.
- Decision: place the proof in a second root `verus/name_allocation/` and
  extend `scripts/check_verus_kernel_bridge.py` with a small registry
  (`scripts/verus_kernel_bridges.py`) covering both roots; `make verus` now
  passes one `--proof-file` per root and `VERUS_TRUST_ROOTS` covers all roots.
  Rationale: preserves the existing harness-borrow root and contract while
  making the production kernel import and its `allocate` contract verifiable by
  the same bridge check. The registry is data only; the declaration comparator
  is unchanged.
- Decision: candidate-probe measurements live in `measurements.rs` under
  `#[cfg(test)]` and read the `probes` field compiled into `NameAllocator` only
  under test configuration; production builds carry no counters. Rationale: the
  issue asks for measured candidate probes and allocations on realistic
  sequences without adding runtime instrumentation or a public hook.
- Decision: the test-only reference allocator lives in
  `utils/name_allocation/oracle.rs` (`FirstFreeOracle`, `Policy`, `Adapter`,
  `Request`, generators and the ceiling helpers), compiled under `cfg(test)`;
  the property suites under `parsing/examples/name_allocation_properties.rs` and
  `macros/scenarios/tests/name_allocation_properties.rs` each encode their own
  independent oracle for the documented rules (including the scenario
  reservation order). Rationale: the issue requires the reference
  implementation to remain test-only; the entry-point oracles check the real
  call sites rather than only the adapter.
- Decision: the `NameAllocator` `probes` counter and `probe_count` accessors
  are `#[cfg(test)]`; `ScenarioNameAllocator::with_max_suffix` is `pub(crate)`
  for tests and bounded harnesses, while
  `OutlineRowNameAllocator::with_max_suffix` is `#[cfg(test)]` because
  production rows construct the adapter through `Default`; `Default` builds
  `new_allocator(.., usize::MAX)` directly so it cannot recurse into
  `with_max_suffix` (the first mutation run's two
  `with_max_suffix -> Default::default()` mutants timed out for that reason).
- Decision: `reserve_feature_level_names` delegates per-entry reservation to
  a `FeatureReservation` context type (`feature`, `stem`, `tag_filter`) rather
  than a five-argument helper. Rationale: the original migration nested the
  rule-owned check, the extraction fallible call, and the tag-filter branch in
  one function, which Whitaker's `bumpy_road_function` lint rejected; the
  extracted entry helper then exceeded CodeScene's four-argument advisory
  limit, and grouping the per-feature inputs removes the parameter list without
  changing behaviour.
- Decision: simplify the allocator loop for CodeScene rather than suppressing
  its findings. The collision search's loop invariant moved into
  `verus::spec::allocate_loop_invariant`, and the two proof-call clusters into
  `lemma_allocate_success` and `lemma_allocate_exhausted`; the candidate
  spelling and cursor advance live in `candidate_name` and `next_cursor`.
  Rationale: the verified kernel's cyclomatic complexity (11) and length (97
  lines) came from Verus specification text inside the counted range, so hiding
  it behind a CodeScene directive would have hidden the real verified
  procedure; the spec functions remain in the proof tree with unchanged
  obligations. The regenerated negative controls A1–A4 apply the same
  decomposition plus their seeded fault, keeping the controls attributable;
  their Makefile diagnostic regions moved with the new line numbers
  (`a1_kernel.rs:240`, `a2_kernel.rs:202`, `a3_kernel.rs:240`,
  `a4_kernel.rs:257`). The `#[expect(clippy::option_if_let_else)]` moved with
  the `match` into `collision_start`, because Verus rejects `Option::map_or` on
  that lookup and the match must stay.
- Decision: clear the remaining CodeScene test-module findings by refactoring
  rather than scoped overrides: the duplicated `case_names.rs` dedupe tests
  became one `#[rstest]` table over `dedupes_labels`; the scenario property
  test's `expected_owned_cases` extracted `rule_owned_cases` (clearing Bumpy
  Road Ahead) and the module passes `&Path` to `feature_file_key` to bring its
  string-argument share under the advisory threshold. Rationale: the
  repository's CodeScene policy asks for the narrowest real refactor first;
  these changes preserve every assertion.

## Outcomes & retrospective

Implementation, proptest oracle suites, measurements, Verus proof and negative
controls, focused mutation evidence, and documentation are complete.
`make check-fmt`, `make lint`, `make typecheck`, `make spelling`, and
`make markdownlint` pass, as do the targeted `outline_case_names` (35 tests),
scenario fixtures (39 tests), and the full macros library suite (1,005 tests).
`make test` was interrupted by the tool's two-hour background limit during the
nextest preparation pass (`rstest-bdd::trybuild_macros` preparation SIGTERM
after 4,927 s; the three preparations that finished passed), and the trybuild
`step_macros_compile` alone also hit the same limit, so the full `make test`
and the trybuild lane remain to be completed in CI or a longer-running shell.
No failure was observed in any test that ran.

Recorded assumptions and bounds:

- The Verus proof verifies the production allocator kernel body imported with
  `#[path]`, under the `vstd` wrapper collections (`StringHashSet`,
  `StringHashMap`) whose wrapper methods are the trusted interface boundary;
  the proof states freshness, preservation, least-eligible-suffix selection,
  and explicit exhaustion over arbitrary sequences. The bridge checker rejects
  a copied kernel or drifted contract.
- `max_suffix` is inclusive and production adapters use `usize::MAX`; tests
  use a synthetic ceiling for exhaustion. No counter wraps.
- Kani obstacle: this repository has no `tools/kani/VERSION` pin, no
  `#[cfg(kani)]` harness convention, and no Make target; the installed
  toolchain is Kani 0.68.0 / CBMC 6.11.0. Bounded exhaustion and cursor
  overflow are covered by the unit tests at synthetic ceilings and by the
  unbounded Verus exhaustion theorem; a Kani harness is not added here and is
  left as a follow-up for the repository-wide Kani wiring.
- Mutation evidence is reported separately from Verus controls. Scope:
  `cargo mutants --in-place -p rstest-bdd-macros --all-features --file
  crates/rstest-bdd-macros/src/utils/name_allocation/kernel.rs --file
  crates/rstest-bdd-macros/src/utils/name_allocation/mod.rs -- --lib
  name_allocation`.
  Against the initial 35-mutant list (before the `Default` refactor): 30
  caught, 2 missed (`Display::fmt` and `Debug::fmt` formatting), and 3 timeouts
  (both `with_max_suffix -> Default::default()` mutants and the
  `if !self.used.contains` inversion). Tests were added for `Display`, `Debug`,
  requested suffix ceilings, and cursor state at exhaustion; `Default` now
  constructs `new_allocator` directly; measurement ceilings were lowered to
  10,000 so a looping fault fails at the ceiling. A focused re-run of the two
  formatting mutants caught both (2 tested, 2 caught). After those edits the
  generator lists 34 mutants (`cargo mutants --list`); the 31 caught entries
  are the same operator and return-value kinds as the caught set above with
  shifted line numbers, and the one new `OutlineRowNameAllocator` entry is the
  test-only `with_max_suffix`. That final list was not re-run in full because
  each mutant rebuilds the crate behind the shared compile-admission queue; the
  re-run is recorded as an outstanding evidence gap rather than a claim. The
  `with_max_suffix` mutants are now killed deterministically by the
  `scenario_with_ceiling`/`outline_with_ceiling` helpers, which assert the
  requested ceiling is retained. The `if !self.used.contains` inversion cannot
  fail quickly because it loops until the ceiling; its timeout is recorded as
  an unbounded-loop artefact, not a missing test: the exhaustion and first-free
  tests assert the correct behaviour, and the ceiling unit tests fail if the
  loop ends early.

## Context and orientation

The two naming paths live in:

- `crates/rstest-bdd-macros/src/macros/scenarios/naming.rs`:
  `scenario_test_base_name`, `dedupe_name`, `feature_stem`,
  `reserve_feature_level_names`. `dedupe_name` retries from suffix `1`.
- `crates/rstest-bdd-macros/src/macros/scenarios/mod.rs`,
  `test_generation/mod.rs`, `test_generation/signature.rs`: `used_names` is a
  `HashSet<String>` threaded from `generate_tests_from_features` through
  `ScenarioProcessor`, `generate_scenario_test`, and `resolve_test_ident`.
- `crates/rstest-bdd-macros/src/parsing/case_names.rs`: `CaseNamer` with
  `used: HashSet<String>` and `next_suffix: HashMap<String, usize>`,
  `row_label`, `label_from`, `is_reserved_word`.
- `crates/rstest-bdd-macros/src/parsing/examples.rs`: `collect_rows` creates
  `CaseNamer::default()`, skips all-empty rows (`row_has_values`), and stores
  the label in `OutlineRow` before `retain_rows_by_tags` filtering.
- Existing compatibility fixtures:
  `crates/rstest-bdd/tests/outline_case_names.rs` (behavioural child process
  using `--list`/`--exact`), macro unit/property tests in
  `parsing/case_names.rs`, `parsing/examples/tests.rs`,
  `parsing/examples/properties.rs`,
  `macros/scenarios/test_generation/tests/naming.rs`,
  `macros/scenarios/rule_tests.rs`,
  `macros/scenarios/tests/failure_context_case_alignment.rs`, and snapshots
  under `crates/rstest-bdd-macros/src/codegen/scenario/tests/snapshots/`.
- Proof infrastructure: `verus/harness_borrow/`, `Makefile` targets
  `verus`, `verus-negative`, `verus-trust-audit`,
  `scripts/check_verus_kernel_bridge.py`, and their Python tests.

Coordination: PR #1110 ("Support block-local headers in Scenario Outline
Examples (#1012)", head `f9482210a`) changes `ExampleTable`/`collect_rows` and
`macros/scenarios/mod.rs`/`naming.rs`. This plan keeps `collect_rows`
responsible for excluding all-empty rows and storing labels before filtering,
and does not alter the row/block model, so the allocator can be re-applied to
block-local collection without semantic drift. Issue #1141 replaces outline
substitution loops, not label allocation.

## Conformance basis

Upstream requirements are the acceptance criteria and coding plan of issue 1142
(body captured at issue comment
`https://github.com/leynos/rstest-bdd/issues/1142#issuecomment-8237235320`) and
the per-workstream criteria of programme issue 1134:

- `#1142-AC1` shared deterministic first-free allocator with used set and
  monotone per-stem cursor, separate namespaces, adapter rules, retained
  sanitization/keyword/numeric conventions -> EP-M1, EP-M2.
- `#1142-AC2` reservation order and early row labelling preserved; pre-existing
  suffixed names and distinct raw inputs mapping to the same stem covered;
  exhaustion explicit -> EP-M1, EP-M2, differential tests.
- `#1142-AC3` expansion and downstream test-list fixtures for both paths,
  exact names/selectors/snapshots, coordination with #1141/PR #1110 -> Task 1
  baseline and post-change suites.
- `#1142-AC4` measurements of candidate probes and allocations -> EP-M3.
- `#1142-AC5` production owner, migrated callers, superseded code removed,
  test-only oracle -> EP-M1.
- `#1142-V1` proptest differential against slow oracle under both policies ->
  EP-M3.
- `#1142-V2` Verus proof of freshness, preservation, least eligible suffix;
  Kani for exhaustion/overflow where practical; rustc compile tests -> EP-M4.
- `#1142-V3` link results under #1134 and record assumptions, bounds,
  outstanding claims -> Outcomes.
- `#1134-V` focused `cargo-mutants` scope and survivor dispositions, Verus
  zero trusted items, no admissions -> EP-M5.

## Verification plan

Invariants and lemmas:

- `I1` Freshness: after allocation the emitted name is not in the prior used
  set, and all emitted names are pairwise distinct.
- `I2` Preservation: every previously reserved name remains in the used set
  unchanged and is never re-emitted.
- `I3` Least eligible suffix: the emitted suffix is the smallest value `s >=`
  the namespace's initial suffix such that `{stem}_{s}` is free in the used
  set, except the base name itself is returned first when free; the per-stem
  cursor advances to just past the emitted suffix, clamped at `max_suffix`.
- `I4` Determinism: replaying the same sequence of bases yields the same
  sequence of emitted names.
- `I5` Explicit exhaustion: when every suffix from the current cursor through
  `usize::MAX` is used, allocation returns the exhaustion error without
  wrapping.
- `I6` Reservation order: feature-level reservations precede rule-owned
  allocations expansion-wide; row labels are allocated before tag filtering and
  all-empty rows consume none.

Methods:

- Unit and rstest table tests for both policies, pre-existing suffixed names,
  keyword stems, numeric prefixes, non-ASCII inputs, and exhaustion at
  synthetic large cursors.
- `proptest` differential tests: generated sequences of bases (ASCII,
  keywords, non-ASCII, numeric suffixes), reservation orders, and tag filters
  compared against a test-only slow first-free oracle implementing the
  documented rules independently; check uniqueness (I1), determinism (I4),
  surviving-row label stability (I6), and least eligible suffix (I3) for both
  adapters through the actual entry points (`extract_examples`, scenario
  reservation/assignment helpers).
- Verus: production-linked proof root importing the allocator kernel file
  with `#[path]`, proving I1, I2, I3 (and I4 by functional purity) over
  arbitrary sequences; negative controls with seeded faults in each property;
  trust audit requires zero trusted items. The contract uses wrapper hash
  collections (`StringHashSet`, `StringHashMap`) whose wrapper semantics are
  the trusted interface boundary (documented as a vstd external_body
  assumption, not repository admission).
- Kani decision: the repository has no Kani pin, Make target, or
  `#[cfg(kani)]` harness convention, so no Kani harness is added here. I5 is
  covered by the unbounded Verus exhaustion theorem plus unit tests at synthetic
  `max_suffix` ceilings; the Kani wiring is a repository-wide follow-up, with
  the local tool recorded as Kani 0.68.0 / CBMC 6.11.0.
- rustc compile fixtures (`trybuild` / `outline_case_names` child process) for
  identifier acceptance and unchanged test selectors.

Actual evidence recorded on 2026-12-31 (local sandbox Verus
`0.2026.11.02.8bf68ee` via the pinned `prover-tools`):

- `make verus`: `verus/harness_borrow/main.rs` 43 verified, 0 errors;
  `verus/name_allocation/main.rs` 25 verified, 0 errors (after the CodeScene
  refactor extracted `collision_start`, `next_cursor`, `candidate_name`,
  `lemma_allocate_success`, and `lemma_allocate_exhausted`).
- `make verus-negative`: all 11 controls rejected and located at their named
  regions (six harness-borrow N0–N5; five name-allocation A0–A4).
- `make verus-trust-audit`: zero trusted items for both roots and every
  control root.
- Macros library suite: 1,000 passed, 0 failed, including the allocator
  unit/proptest/measurement tests and the entry-point oracle proptests for
  `extract_examples` and `scenarios!` expansion.

Residual gaps: any seam not covered by the production-linked Verus root (for
example a test-only policy adapter or the `format_ident!` conversion) must be
recorded here with compensating tests and follow-up.

## Plan of work

### EP-M1: characterization baseline and shared allocator

Run the existing naming/expansion tests and the `outline_case_names`
behavioural fixture on the unchanged tree; capture logs under `/tmp/issue1142`.
Then add the allocator module with explicit exhaustion error, migrate
`reserve_feature_level_names` and scenario generation to it, migrate
`CaseNamer` to it, delete `dedupe_name` and the old `CaseNamer` state fields,
and update callers and unit tests.

Acceptance: `cargo test -p rstest-bdd-macros --lib` naming tests pass; snapshot
and compile fixtures unchanged.

### EP-M2: differential proptests and documentation

Add a test-only slow oracle and proptest suites for both policies; cover
pre-existing suffixed names, collisions between distinct raw inputs mapping to
the same stem (keyword/numeric/block-name sanitization), reservation order, tag
filters, and non-ASCII. Update `docs/developers-guide.md`.

### EP-M3: measurements

Measure candidate probes and allocations for a large run of identical names,
mixed literal suffixes, and typical features with test-only counters attached
to the shipped allocator; demonstrate each additional collision probes at most
one new suffix rather than restarting at suffix 1.

### EP-M4: proofs and bounded checks

Add the Verus proof root and module files, extend the bridge checker and its
contract tests, add negative controls and Makefile/workflow registrations as
needed, and add Kani harnesses where practical. Run the sandbox Verus and Kani
locally and record exact commands, versions, and outputs.

### EP-M5: mutation evidence, gates, and delivery

Run focused `cargo-mutants` over changed production files with a targeted test
command, record survivors and dispositions separately from Verus controls; run
`make check-fmt`, `make lint`, `make typecheck`, `make test` sequentially;
request `coderabbit review --agent`, address findings, push, open the draft PR,
post results to #1134, and shepherd to merge.

## Revision note

- 2026-12-31: Initial ExecPlan created from the issue 1142 acceptance criteria
  and coding plan, after reconnaissance and Verus feasibility probes.
- 2026-12-31: Progress updated after adding the shared allocator, migrating
  callers, creating the second Verus proof root (local sandbox run: 20
  verified, 0 errors), and extending the bridge checker/Makefile registration.
  The first `cargo check` is still queued under build admission.
- 2026-12-31: Addressed the first CodeRabbit review round: the examples tag
  filtering property now asserts the reported match result independently; the
  scenario entry-point property compares per-feature name associations taken
  from the generated feature-path literal rather than a sorted list; the
  `probes` assertion in `measurements.rs` uses `concat!()`; `allocate_contract`
  now requires the exhaustion payload's stem and last suffix to match the
  request; the ExecPlan cursor wording and the Python helper docstrings were
  corrected. Verus re-verified 43 + 20 functions, the 11 negative controls
  matched, and the trust audit reports zero items.
- 2026-12-31: Progress updated after the focused mutation run, test-only
  oracle extraction, Whitaker extraction of the per-entry reservation helper,
  `make check-fmt`/`make lint`/`make typecheck`/`make spelling`/
  `make markdownlint` passes, the pinned Verus re-run (43 + 20 verified, 11/11
  negative controls, 13 roots audited with 0 trusted items), and the targeted
  nextest runs. `make test` and `trybuild step_macros_compile` were interrupted
  by the tool's two-hour background limit during contention; the outcomes
  record that so a later run can finish the lane.
- 2026-12-31: Cleared all hosted CodeScene findings by refactoring:
  `NameAllocator::allocate` now delegates its cursor, candidate-name, and
  loop-invariant/proof obligations to `collision_start`, `candidate_name`,
  `next_cursor`, `allocate_loop_invariant`, `lemma_allocate_success`, and
  `lemma_allocate_exhausted`, with negative controls A1-A4 regenerated at their
  updated regions; `FeatureReservation` carries the reservation arguments;
  `expected_owned_cases` extracts `rule_owned_cases` and takes a `&Path` key
  helper; and the duplicated `case_names` tests became an `rstest` table. Verus
  re-verified 43 + 25 functions, all 11 negative controls matched, the trust
  audit found zero trusted items, and `make lint`, `make typecheck`,
  `make check-fmt`, `make spelling`, `make markdownlint`, and the macros
  library suite (1,005 tests) passed after the refactor.
- 2026-12-31: Rebased onto `origin/main` (incorporating the documentation
  example gate and `missing_errors_doc` workspace lint), verified those two
  gates on the rebased tree, pushed the refactor, and recorded the push in
  Progress; hosted CI and the PR equilibrium checks remain.
