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
starting at suffix `2`, trimmed keyword underscores from the stem, and
advanced the cursor with an unchecked `suffix += 1` that would wrap.

After this change one deterministic first-free allocator owns the used-name
set and the monotone per-stem cursor. Scenario names and outline row labels
use separate allocator instances (separate namespaces) and express their
different initial-suffix and stem rules through thin adapters. Every emitted
name, reservation order, snapshot, and test selector stays exactly as it is,
and exhaustion of the suffix space becomes an explicit error instead of a
wrapped counter.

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
   Kani checks explicit exhaustion and cursor overflow in a stated bound
   where practical; focused `cargo-mutants` results are recorded separately.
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
Verus proof tree and negative controls (~500 lines), Python bridge-checker
and contract-test updates (~150 lines), and developer-guide updates (~80
lines). No historical ExecPlan raised budgets in this area.

## Risks

- Risk: a difference between the old `dedupe_name` and `CaseNamer` semantics
  changes an emitted name. Severity: high. Likelihood: medium. Mitigation:
  run the characterisation suites before editing, keep snapshots and
  `--list`/`--exact` fixtures as independent evidence, and add a differential
  proptest against a slow oracle that encodes the documented rules.
- Risk: the Verus bridge proves only a model and not the shipped function.
  Severity: high. Likelihood: medium. Mitigation: import the production
  allocator kernel with `#[path]` exactly as the harness-borrow root does,
  extend `scripts/check_verus_kernel_bridge.py` to cover the second root, and
  record any residual unverified seam (hash-collection semantics) explicitly.
- Risk: local `prover-tools` is older than the pin and cannot run `--z3
  pinned` or `analyse-log` against the sandbox binary. Severity: medium.
  Likelihood: high. Mitigation: run the pinned-version Verus binary directly
  for development evidence, record the exact binary and version, and leave the
  authoritative `make verus`/`make verus-negative`/`make verus-trust-audit`
  to CI's pinned runner; report the local limitation in the outcomes.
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
- [ ] Task 1: run characterisation fixtures against the original
  implementation and record baseline results.
- [ ] Task 2: implement the shared allocator and adapters, migrate callers,
  remove superseded implementations.
- [ ] Task 3: add and run differential proptests, measurements, Verus proof
  and negative controls, Kani harnesses where practical, compile fixtures, and
  focused `cargo-mutants`.
- [ ] Update `docs/developers-guide.md` and run local gates.
- [ ] Request `coderabbit review --agent`, clear concerns, push, open draft
  PR, link results in #1134, seek equilibrium, merge.

## Surprises & discoveries

- The pinned Verus `vstd` provides `StringHashSet` and `StringHashMap<Value>`
  wrappers whose `View` is `Set<Seq<char>>` / `Map<Seq<char>, Value>` and
  whose methods are `external_body` trusted wrappers, so a production allocator
  using them can be imported directly into a proof root without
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

- Decision: place the shared allocator in
  `crates/rstest-bdd-macros/src/utils/name_allocation.rs` as a private
  `pub(crate)` module, with two policy adapters (`ScenarioNamePolicy` and
  `RowLabelPolicy` or constructor functions) in the owning modules that
  supply `initial_suffix` and `stem`. Rationale: `utils` already holds
  crate-internal helpers (`ident`, `errors`), and the allocator is
  independent of `syn`/`quote`; the adapters stay next to the domain rules
  (`row_label`, scenario base naming). Reuse boundary: only generated
  scenario identifiers and outline row labels may use it; callers must not
  share one allocator across the two namespaces.
- Decision: represent the allocator state with `vstd::hash_set::StringHashSet`
  and `vstd::hash_map::StringHashMap<usize>` (re-exported through a small
  type alias per toolchain) or equivalent wrappers so the production file can
  be verified directly. Rationale: pinned `vstd` cannot prove
  `obeys_key_model::<String>()` for raw `HashSet<String>`.

## Outcomes & retrospective

Pending implementation.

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
  `crates/rstest-bdd/tests/outline_case_names.rs`
  (behavioural child process using `--list`/`--exact`), macro unit/property
  tests in `parsing/case_names.rs`, `parsing/examples/tests.rs`,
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
and does not alter the row/block model, so the allocator can be re-applied
to block-local collection without semantic drift. Issue #1141 replaces
outline substitution loops, not label allocation.

## Conformance basis

Upstream requirements are the acceptance criteria and coding plan of issue
1142 (body captured at issue comment
`https://github.com/leynos/rstest-bdd/issues/1142#issuecomment-8237235320`)
and the per-workstream criteria of programme issue 1134:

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
  Kani for exhaustion/overflow where practical; rustc compile tests ->
  EP-M4.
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
  cursor never exceeds that suffix.
- `I4` Determinism: replaying the same sequence of bases yields the same
  sequence of emitted names.
- `I5` Explicit exhaustion: when every suffix from the current cursor through
  `usize::MAX` is used, allocation returns the exhaustion error without
  wrapping.
- `I6` Reservation order: feature-level reservations precede rule-owned
  allocations expansion-wide; row labels are allocated before tag filtering
  and all-empty rows consume none.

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
- Kani: bounded harnesses over the allocator kernel with symbolic suffix
  cursors near the integer bound and a bounded used set to check I5 (no wrap)
  and the exhaustion error; harness claims are bounded and separate from the
  Verus theorem.
- rustc compile fixtures (`trybuild` / `outline_case_names` child process) for
  identifier acceptance and unchanged test selectors.

Residual gaps: any seam not covered by the production-linked Verus root
(for example a test-only policy adapter or the `format_ident!` conversion)
must be recorded here with compensating tests and follow-up.

## Plan of work

### EP-M1: characterisation baseline and shared allocator

Run the existing naming/expansion tests and the `outline_case_names`
behavioural fixture on the unchanged tree; capture logs under
`/tmp/issue1142`. Then add the allocator module with explicit exhaustion
error, migrate `reserve_feature_level_names` and scenario generation to it,
migrate `CaseNamer` to it, delete `dedupe_name` and the old `CaseNamer` state
fields, and update callers and unit tests.

Acceptance: `cargo test -p rstest-bdd-macros --lib` naming tests pass;
snapshot and compile fixtures unchanged.

### EP-M2: differential proptests and documentation

Add a test-only slow oracle and proptest suites for both policies; cover
pre-existing suffixed names, collisions between distinct raw inputs mapping to
the same stem (keyword/numeric/block-name sanitization), reservation order,
tag filters, and non-ASCII. Update `docs/developers-guide.md`.

### EP-M3: measurements

Measure candidate probes and allocations for a large run of identical names,
mixed literal suffixes, and typical features with test-only counters attached
to the shipped allocator; demonstrate each additional collision probes at
most one new suffix rather than restarting at suffix 1.

### EP-M4: proofs and bounded checks

Add the Verus proof root and module files, extend the bridge checker and its
contract tests, add negative controls and Makefile/workflow registrations as
needed, and add Kani harnesses where practical. Run the sandbox Verus and
Kani locally and record exact commands, versions, and outputs.

### EP-M5: mutation evidence, gates, and delivery

Run focused `cargo-mutants` over changed production files with a targeted
test command, record survivors and dispositions separately from Verus
controls; run `make check-fmt`, `make lint`, `make typecheck`, `make test`
sequentially; request `coderabbit review --agent`, address findings, push,
open the draft PR, post results to #1134, and shepherd to merge.

## Revision note

- 2026-12-31: Initial ExecPlan created from the issue 1142 acceptance criteria
  and coding plan, after reconnaissance and Verus feasibility probes.
