# ExecPlan issue 760: key the step registry by monotonic identity

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

Branch:
`issue-760-rstest-bdd-server-stepdefinitionregistry-keys-entries-by-arc-pointer-address-across-four-mirrored-maps`

Rebased onto `origin/main` at `4449638c3` (includes #1079 and #1074).

Roadmap item: none. The work closes
[issue 760](https://github.com/leynos/rstest-bdd/issues/760), raised from the
2026-09-13 refactoring audit.

## Purpose / big picture

`StepDefinitionRegistry` in `crates/rstest-bdd-server/src/indexing/registry.rs`
indexes compiled Rust step definitions for the language server. It maintains
four maps: compiled steps by source file, compiled steps by Gherkin keyword, a
reverse index from file to keyword entries, and a position map from an entry
key to its index inside the keyword vector. Today the key shared by the reverse
index and the position map is `Arc::as_ptr(step) as usize`, the address of the
compiled step's allocation.

That key is only stable while the allocation is live. Once a file is
invalidated, the registry relies on an undocumented invariant that the
allocator cannot hand the same address to a newly compiled step while a stale
entry is still reachable. Nothing enforces that invariant, so the design is
sound only by accident.

After this change, the registry allocates a monotonic `StepId(u64)` for every
compiled step and uses it as the cross-map key. Identities are unique by
construction and never reused for the lifetime of a registry, on the
realistic-lifetime assumption stated in `Decision log`. A caller can continue
to ask for the compiled steps of a keyword or a file, invalidate one file on
save, and observe the same incremental behaviour: only the saved file's entries
are removed and re-indexed.

The stale pointer-key description in
`docs/rstest-bdd-language-server-design.md` is corrected, and the chosen
pattern, its ownership boundary, permitted call-sites, and composition rules
are recorded in `docs/developers-guide.md`, as the repository abstraction
policy requires.

## Conformance basis

- Issue 760, including its coding plan, is the governing requirements source.
- `AGENTS.md` abstraction/port/helper policy and Rust testing guidance apply.
- `docs/rstest-bdd-language-server-design.md`, section
  `### Overall architecture`, is the affected design document.
- No Terms of Reference or technical-design revision exists for this
  repository beyond the issue and design document.

## Constraints

- Do not change the borrowed-slice query contract: `steps_for_keyword` and
  `steps_for_file` keep returning `&[Arc<CompiledStepDefinition>]`, and
  `steps_for_keyword_in_scope` keeps returning
  `Vec<&Arc<CompiledStepDefinition>>`.
- Keep the four maps and the per-file incremental invalidation behaviour.
- Remove every `Arc::as_ptr(step) as usize` cast; do not add a new pointer
  key or a safety comment that preserves the unsound design.
- Do not add a dependency. Reject `slotmap` and the volatile
  `(PathBuf, keyword, index)` composite key.
- Do not change HTTP, process, or filesystem boundaries; this is an in-memory
  index change.
- Keep `crates/rstest-bdd-server/src/indexing/registry.rs` under the 400-line
  limit enforced by `scripts/check_rs_file_lengths.py`.
- Complete the change only after `make check-fmt`, `make lint`, and `make test`
  pass, and after the Markdown gates pass for the documentation change.
- The user's instruction to implement the supplied coding plan and deliver a
  draft pull request is the approval for this plan; no separate approval gate
  applies.

## Tolerances (exception triggers)

- Code: if the change exceeds 250 net lines across non-ExecPlan Rust files,
  stop and re-check scope.
- Documentation: if the change exceeds 200 net lines across non-ExecPlan
  Markdown files, stop and re-check scope.
- Files: if more than 8 non-ExecPlan files change, stop and escalate.
- Dependencies: any new dependency stops the work and escalates.
- Interfaces: any public signature change beyond the keying internals stops
  the work and escalates.
- Iterations: if the focused registry tests still fail after three fix
  attempts, stop and record the failure in `Decision log`.
- Ambiguity: if the design document and the coding plan conflict on the
  registry structure, stop and present both readings.

## Risks

- Risk: the parallel identifier record could drift out of step with the
  compiled-step vector during `swap_remove`. Severity: medium Likelihood: low
  Mitigation: encapsulate both vectors in one private struct whose only
  mutation methods are `push` and `swap_remove`, and pin the displaced-element
  case with the existing incremental-invalidation test plus a new monotonicity
  test.
- Risk: the developer-guide section could restate implementation details that
  drift from the code. Severity: low Likelihood: medium Mitigation: describe
  the ownership and call boundaries, cite the module and the tests that pin
  them, and avoid listing field-by-field implementation trivia beyond the four
  map roles.
- Risk: the design document may already describe four maps in places, so a
  careless edit could duplicate or contradict the existing text. Severity: low
  Likelihood: medium Mitigation: rewrite the registry bullet as one coherent
  description and cross-link the developer-guide section exactly once.

## Progress

- [x] (2026-12-07T17:20Z) Renamed the session branch, set the Lody session
  title, and linked the session from issue 760.
- [x] (2026-12-07T17:22Z) Surveyed the registry, its callers, the design
  document, and the developer-guide canonical-pattern sections.
- [x] (2026-12-07T18:05Z) Milestone 1 implemented: `StepId` allocation, the
  four-map keying, the paired keyword bucket, and the uniqueness test.
- [x] (2026-12-07T18:05Z) Focused tests pass:
  `cargo test -p rstest-bdd-server --lib indexing::registry` reports 5 passed.
- [x] (2026-12-07T18:58Z) `make check-fmt` passes (exit 0).
- [x] (2026-12-07T21:05Z) `make lint` passes (exit 0): Clippy over all targets
  and features, rustdoc, the Whitaker Dylint suite, Python linters, and the
  repository script checks.
- [x] (2026-12-08T14:23Z) All seven nested-fixture preparations pass
  (`make prepare-nested-fixtures`, exit 0) after warming their Cargo graphs
  unbounded. The warm-up commands are recorded in `Surprises & discoveries`.
- [x] (2026-12-08T15:28Z) `make test` preparation stage passes 7/7 and the
  main suite runs 2488/2679 tests: 2487 pass and one fails on the
  environment-bound `cargo metadata` query in
  `cargo-bdd::cli::preparation::ownership` while the shared package-cache lock
  is saturated. No failure is attributable to this change.
- [x] (2026-12-08T18:55Z) Milestone 1 committed as `7dcf472f`, and milestone 2
  plus this plan committed as `a2bdb670`.
- [x] (2026-12-08T19:36Z)
      `coderabbit review --agent --committed --base-commit d170154d` completed
      with 0 findings.
- [x] (2026-12-08T19:48Z) Pushed the branch and opened draft PR #1024 with
  `Closes #760` and the Lody session link.
- [x] (2026-12-08T20:22Z) The first hosted head `a2bdb670` failed only
  `make check-fmt` because this plan needed `mdtablefix` after its progress
  update; fixed in `11a7d2ab`.
- [x] (2026-12-08T21:31Z) Hosted CI is green for head `11a7d2ab`: Linux and
  both Windows lanes, both MSRV jobs, CodeScene, and Gecko Security all pass.
  The Linux lane ran the full all-features/all-targets suite with doctests.
- [x] (2026-12-08T21:37Z) Posted the ExecPlan and original-issue assessments.
  The ExecPlan assessment replied with four findings: complete `make test`,
  strengthen the displaced-entry keyword assertions, update this plan's
  progress, and correct the identity-overflow rationale. Findings 2-4 are
  repaired in the follow-up commit; finding 1 remains open on the local host.
- [x] (2026-12-12T20:33Z) Rebased onto `origin/main` at `28206df23`, which
  includes #1043 (`test: cache the CLI fixture graph for timed tests (#1039)`),
  the merged fix for local issue #1039. The rebase applied cleanly with no
  conflicts; the five task commits are now `f0cf36f5b`, `157e8e176`,
  `1da09e3c9`, `2771e11e6` and `706ba8056`.
- [x] (2026-12-12T20:39Z) `make check-fmt` passes on the rebased head.
- [x] (2026-12-13T00:13Z) `make lint` passes on the rebased head (Clippy,
  rustdoc, the Whitaker suite, Python linters, and scripts).
- [x] (2026-12-13T14:36Z) `make prepare-nested-fixtures` passes 7/7 in a
  dedicated isolated worktree (`/tmp/issue760-live-nx2tzC`, 14,786 s). The
  earlier preparation timeouts are lock contention from other agents' work and
  from this worktree's cold trees, not defects.
- [x] (2026-12-14T04:50Z) Rebased again onto `origin/main` at `a9b9ae455`
  (including `#1041` and `#1035`) with no conflicts, replaying the eight task
  commits as `bf248f750`..`5c994faa5`. Recovery refs are
  `recovery/issue-760-old-head`, `-old-base`, and `-target`.
- [x] (2026-12-14T04:50Z) The rebased head passes `make check-fmt`,
  `make lint`, and `make typecheck`.
- [x] (2026-12-14T04:48Z) The literal `make test` completed in an isolated
  clone: the seven preparation families passed, and the 3,235-test suite ran
  3,102 tests with one failure, `feature_addition_triggers_rebuild`, whose
  nested `cargo test` was killed at its documented 300 s wall-clock bound with
  531 compilations queued. That is the same environment-bound class as issue
  #1072, not a registry defect; the changed crate's tests pass.
- [x] (2026-12-14T06:07Z) Rebased onto `origin/main` at `4449638c3` (#1079,
  #1074) with no conflicts, replaying all eleven commits as
  `084b7e002`..`d4ab7d16f`. The new commits only remove redundant `homepage`
  keys and add the outline-case-names work, so no branch file overlapped.
  Recovery refs are `recovery/issue-760-old-head-2`, `-old-base-2`, and
  `-target-2`.
- [ ] (2026-12-14) Run this head's gates, obtain clear reassessments, then mark
  the PR ready and merge.

## Surprises & discoveries

- The design document no longer describes a two-map registry. Current `main`
  already lists the four `HashMap` fields, but describes the reverse index as
  pointer-keyed and cites `Arc::as_ptr(step) as usize`. The correction is
  therefore narrower than the issue text implies: describe the new keying
  scheme and remove the pointer claim.
- `docs/developers-guide.md` has no section literally named
  `## Registry lookup usage-marking invariant`; the nearest canonical section is
  `## Registry lookup and usage-marking invariants`.
- Host contention is extreme: the shared compile-admission pool held between
  400 and 490 waiting requests for hours, and the nested `cargo bdd steps`
  child in `make test` was killed at its documented 1500-second bound. That is
  an environment bound, not an assertion failure in this change; the remedy is
  a warm fixture build and an unchanged gate re-run.
- A historical environmental failure was
  `cargo-bdd::cli::preparation::ownership::the_declaration_covers_the_fixtures_workspace_dependencies`.
  Its `cargo metadata` and closure queries take the shared package-cache lock
  and are bounded at 119 and 17 seconds respectively; other agents held that
  lock continuously, so the queries were killed before they ran. That failure
  was resolved by #1043's graph cache and no longer occurs on this branch. The
  current failure is different and is the #1072 class:
  `feature_addition_triggers_rebuild` runs a nested `cargo test` bounded at 300
  seconds, and on a contended host the compile exceeds that bound. It is not a
  registry or documentation defect.
- Fixture graphs warmed unbounded with `cargo` run outside the test, so the
  bounded preparation children become cache hits: `cargo-bdd steps` in
  `crates/cargo-bdd/tests/fixtures/minimal`;
  `cargo test --no-run --locked --offline` in
  `target/tests/rebuild-invalidation/fixture`;
  `cargo clippy --locked --offline --manifest-path tests/ui_lints/Cargo.toml
  --bin step_return_dispatch_lint_clean`
  in `crates/rstest-bdd`; and trybuild's exact `cargo check --bins` command
  for the `target/tests/trybuild/rstest-bdd-server` project.
- After the rebase, a different environment-bound test became the last
  failure:
  `cargo-bdd::cli::nested_target::an_absent_target_falls_back_to_the_workspace_target`.
  It deliberately removes `CARGO_TARGET_DIR`, so its nested build resolves the
  workspace `target/` and writes into the *default* target tree — not the
  `CARGO_TARGET_DIR` tree every other gate uses. Under nextest's 180 s
  `cargo-bdd::cli` period that cold build is killed unless the default tree is
  already warm; the same command takes 2.7 s when warm. This is a distinct
  environment condition from the #1043 graph cache, which only covers the
  fixture's resolution evidence. A longer, isolated `make test` run in a
  standalone clone with its own target tree, where no other suite's
  `cargo clean -p` can evict that tree, is the accurate way to complete the
  literal gate.
- The first hosted head failed `make check-fmt` only because edits to this plan
  were made after the last `mdtablefix` check. Markdown lint alone does not
  reflow prose, so both `mdtablefix --check` and `markdownlint` must run after
  any plan edit.
- The ExecPlan assessment flagged that the identity counter is cumulative
  rather than bounded by live memory. The documented guarantee now states that
  conditional assumption explicitly instead of claiming memory bounds alone
  prevent overflow.

## Decision log

- Decision: key the reverse index and keyword positions with a private
  `StepId(u64)` allocated monotonically by the registry. Rationale: identical
  maps and invalidation behaviour, no dependency, and uniqueness by
  construction. The alternatives (`slotmap`, composite key) add either a
  dependency or an index that changes on unrelated invalidations.
- Decision: keep `steps_by_keyword` as a map to a private bucket holding the
  `Vec<Arc<CompiledStepDefinition>>` and a parallel `Vec<StepId>`. Rationale:
  the public borrowed-slice contract is preserved exactly, and the parallel
  record is confined to one private type instead of becoming a fifth top-level
  map.
- Decision: assign identities only at insertion, not during compilation.
  Rationale: compilation is a pure transformation of one file index; registry
  membership is what the identifier names.
- Decision: keep the `u64` counter unchecked, as the coding plan permits, and
  state the guarantee conditionally in its documentation. Rationale: the
  counter is cumulative, so exhaustion requires more than `u64::MAX` insertions
  over a registry lifetime; enforcing it would add a fallible path that no
  caller can act on. Debug builds trap the overflow.

## Outcomes & retrospective

The pointer key is gone: the registry now allocates a monotonic `StepId` at
insertion, keys `reverse_index` and `keyword_positions` by it, and pairs each
keyword bucket with a parallel identity vector so `swap_remove` re-keying reads
the identifier directly. The public borrowed-slice queries are unchanged.

The new uniqueness test and the strengthened displaced-entry test pin the
invariant, and the canonical-pattern documentation covers ownership,
call-sites, and composition rules. Hosted CI run 49141731362 is green at head
`fceb5efc2`: its Linux lane ran `Test and Measure Coverage (Linux)` (the
all-features/all-targets suite with doctests) and the separate
`Test without default features (Linux)` D4 leg, both successfully. The Linux
lane did not run a prepared-fixture workflow step, and the local recipe's
`make fmt` check was not part of the hosted run. The exact local `make test`
recipe therefore remains the one open acceptance item, blocked by the
environment condition recorded in `Surprises & discoveries` and tracked as
issue #1072.

## Verification plan

Obligations introduced or preserved by this change:

1. Every live compiled step has exactly one `StepId`, and no two live steps
   share one. Method: unit test that inserts two steps and reads the
   per-keyword position map. Artefact: `registry/tests.rs`. Evidence: the map
   contains two distinct keys. Non-vacuity: the test fails if allocation is
   removed or returns a constant.
2. A removed identity is never reissued. Method: insert a file, capture its
   identities, invalidate it, reinsert the same file, and assert that every new
   identity is greater than every old identity. Artefact: new test
   `step_ids_are_unique_and_are_not_reused`. Evidence: strict ordering holds.
   Non-vacuity: with the old pointer key the test cannot make this claim, and a
   constant or wrapping allocator makes the assertion fail.
3. Displaced keyword entries remain addressable after `swap_remove`. Method:
   existing test
   `invalidates_swapped_keyword_entries_by_their_updated_position`, which
   removes the middle of three entries and then removes the displaced final
   entry by its identifier. Evidence: the final file's entries are gone and the
   first file's entry remains. Non-vacuity: a stale position would remove the
   wrong entry or panic on the out-of-range index.
4. Per-file invalidation still removes exactly that file's entries and leaves
   other files intact. Method: existing
   `invalidates_entries_for_a_single_file_incrementally` plus the
   `step_registry_on_save` integration suite. Evidence: keyword and file
   lookups return the expected counts.
5. The public borrowed-slice contract is unchanged. Method: compilation of all
   existing callers plus the integration suite that consumes
   `steps_for_keyword`. Evidence: `make lint` and `make test` pass without
   call-site signature changes.

Axioms: `u64` addition of one is exact for every realistic registry lifetime;
the allocator no longer participates in registry identity; `gherkin::StepType`
is a valid `HashMap` key (already relied upon by the current code).

No formal proof is proposed: the invariant is bookkeeping over a finite
in-memory index, and the named tests exercise every mutation path.

## Milestones

Milestone 1 (code): `StepId` allocation, four-map keying, and the new test.
Acceptance: `cargo test -p rstest-bdd-server indexing::registry` passes, then
`make check-fmt`, `make lint`, and `make test` pass. Commit.

Milestone 2 (documentation): developer-guide canonical-pattern section and
design-document correction. Acceptance: `make fmt`, `make markdownlint`,
`make spelling`, and `make nixie` pass. Commit.

Delivery: push the branch over SSH, open a draft pull request titled with
`(#760)`, include `Closes #760` and the Lody session link, then babysit to
equilibrium and merge.

## Revision note

Initial draft, 2026-12-07. Created from the issue's coding plan after the
branch rename and issue linkage.
