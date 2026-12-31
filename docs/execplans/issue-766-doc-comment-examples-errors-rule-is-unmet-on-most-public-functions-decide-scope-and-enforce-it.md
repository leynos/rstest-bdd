# Scope and enforce the public API documentation rule

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: COMPLETE (pending review and merge)

Tracking issue: <https://github.com/leynos/rstest-bdd/issues/766>

Approved by the user on 2026-12-08, with the instruction to implement through
to a merged pull request.

## Purpose / big picture

`AGENTS.md` requires function documentation to carry examples, but the rule is
unmet across most of the workspace and nothing enforces it. After this change,
the rule has a precise, documented scope, the error-documentation gap is closed
and denied by Clippy, and a bespoke checker prevents the examples gap from
regrowing on the supported public API.

Observable outcomes:

1. `make lint` fails when a public API function has no fenced code example,
   unless the function is recorded in `scripts/doc-examples-allowlist.txt`.
2. `make lint` fails when the allowlist records an item that no longer lacks an
   example, so the debt list can only shrink.
3. `clippy::missing_errors_doc` is denied workspace-wide; every public
   `Result`-returning function documents its failure conditions.
4. `AGENTS.md`, `docs/developers-guide.md`, and ADR-0042 state the same scope.

## Context and orientation

The audited crates are `crates/rstest-bdd`, `crates/rstest-bdd-macros`,
`crates/rstest-bdd-server`, `crates/rstest-bdd-harness`, and `crates/cargo-bdd`.
`cargo-bdd` is a binary crate with no `lib.rs`; its `pub fn` items are
internal to the binary, so the examples checker does not see them, but their
error contracts are still documented because the issue's audit named them.

The examples checker follows the shape of `scripts/check_rs_file_lengths.py`:
repo-root discovery from `__file__`, a `main()` returning an exit code, and an
allowlist with `#` comments and blank lines ignored. The tests follow
`scripts/tests/test_check_forbidden_async_trait.py`: a fixture imports the
module through `monkeypatch.syspath_prepend`, and trees are written under
`tmp_path`.

## Constraints

- `AGENTS.md` and `CRUSH.md` must stay byte-for-byte identical. `CRUSH.md` is a
  tracked symlink to `AGENTS.md`, so only `AGENTS.md` is edited; `make fmt`
  skips the symlink.
- The checker must not execute Rust or invoke Cargo; it reads source text.
- The checker must not rewrite sources; it reports violations on standard
  error.
- Allowlist entries must be specific to an item and must fail once the item
  gains an example.
- No lint may be silenced crate-wide. Item-scoped `#[expect(...)]` is the only
  suppression form and must carry a reason.
- Rust formatting uses the pinned nightly; Python uses the repository's Ruff,
  Pylint, and interrogate configuration.

## Tolerances (exception triggers)

- A single milestone may not exceed 60 changed non-documentation files. Stop and
  review the decomposition if it would.
- If `make lint` reports more than 20 `missing_errors_doc` sites beyond the
  audit's estimate, stop and re-scope rather than silently expanding the docs
  pass.
- If a public API item cannot be resolved to a defining source file by the
  checker's documented rules, record the item in `Surprises & discoveries`; do
  not add a broad path exemption to hide it.
- If the checker's allowlist would exceed 60 entries, stop and confirm the
  surface definition before seeding it.

## Risks

- Re-export resolution may miss items that modules re-export again. Mitigation:
  resolve recursively through local `pub use` statements and test the
  indirection.
- Doc-block detection may mis-associate a comment with the next item.
  Mitigation: stop at the first non-doc, non-attribute code line and test
  adjacent items.
- The examples checker could become a maintenance liability. Mitigation: a
  narrow surface (crate-root re-exports, `lib.rs` functions, proc-macro entry
  points), an allowlist that must shrink, and an ADR recording the scope.
- Clippy's `missing_errors_doc` and the examples checker use different surfaces:
  the lint covers every exported function, while the checker covers the curated
  crate-root surface. Mitigation: state both boundaries in the policy and ADR,
  and remediate the measured public gap before denying the lint.

## Progress

- [x] 2026-12-08: renamed the branch, set the Lody session title, and linked the
  session from issue #766.
- [x] 2026-12-08: Phase 1, documented the scope in `AGENTS.md`,
  `docs/developers-guide.md`, ADR-0042, and `docs/contents.md`.
- [x] 2026-12-08: Phase 2, added `# Errors` sections to the eight measured
  `pub fn` items.
- [x] 2026-12-08: Phase 3, denied `clippy::missing_errors_doc`.
- [x] 2026-12-08: Phase 4, added the examples checker, allowlist, tests, and
  the `make lint` wiring.
- [x] 2026-12-11: rebased onto `origin/main` (21 commits), renumbered the ADR
  to ADR-0035, and shrank the allowlist for three functions main documented.
- [x] 2026-12-12: rebased onto `origin/main` at `8fa80b9e`, which moved the
  default toolchain to the pinned `nightly-2026-12-03` and added its own
  ADR-0035; this decision record became ADR-0036 and the gates were re-run.
- [x] 2026-12-12: rebased onto `origin/main` at `5e0e93ae`, which added
  ADR-0036 for non-unwinding skip routes; this decision record became ADR-0038
  and the gates were re-run.
- [x] 2026-12-12: all gate legs passed on revision `b8db6013` on the pinned
  `nightly-2026-12-03`: formatting, Markdown, Mermaid, Python linters and
  checkers, Clippy, rustdoc, Whitaker, 2,916 workspace tests, 935
  no-default-features tests, doctests, fixture lockfiles, and 587 Python tests.
- [x] 2026-12-12: opened draft pull request #1060 and began the review and
  merge lifecycle.
- [x] 2026-12-12: rebased onto `origin/main` at `28206df2`, which added
  ADR-0037 for the CLI fixture graph cache; this decision record became
  ADR-0038 and the gates were re-run.
- [x] 2026-12-13: repaired the CodeRabbit findings on `df0578f48`: an item
  after a multi-line attribute is recorded, and an attributed multi-line
  `pub use` collects its targets. Regression tests cover both, plus a bare
  `super` re-export, cyclic globs, a non-UTF-8 source, lifetimes, nested block
  comments, and Hypothesis properties for masking and use-tree parsing. The
  checker suite now holds 59 tests.
- [x] 2026-12-13: acted on the review of `b714005cd`: character-literal
  masking now preserves line breaks inside a malformed literal, with an
  explicit regression case and the existing escaped-character cases unchanged.
  The checker suite holds 60 tests.
- [x] 2026-12-13: confirmed #1043's merge commit `28206df2` is already an
  ancestor of the branch, so no rebase was needed. A local CodeRabbit agent
  review flagged the unpinned Cyclopts requirement; it is now pinned to the
  locked `4.25.3`, matching the other exact pins in the dependency group.
- [x] 2026-12-13: closed three further correctness gaps found by a local
  CodeRabbit agent review. The checker now reads `/** ... */` block docs and
  `#[doc = "..."]` attributes, ignoring `///` lookalikes inside literals and
  block comments; and a crate-root definition shadows a glob import of the same
  name, so each exported name is counted once. New tests and a literal-line
  property test bring the checker suite to 67 tests.
- [x] 2026-12-13: split `_decode` to clear a CodeScene "Bumpy Road Ahead"
  failure on the previous head; all changed Python files score 10.0 under
  `cs review`. CI on `dfb6269ce` is green, including CodeScene. Both Codex
  inline threads were answered and resolved, and `gh pr checks --required`
  passes with `mergeStateStatus` `CLEAN`.
- [x] 2026-12-13: a further local CodeRabbit pass found six verified gaps,
  all fixed: raw doc attributes keep their literal kind, `\xHH` and `\u{...}`
  escapes decode, nested block comments are tracked, `/**` lookalikes inside
  literals are skipped, multiline doc attributes keep their newlines, and each
  crate root keeps its own namespace with root aliases exported under their
  alias. The checker suite holds 72 tests; every changed file scores 10.0.
- [x] 2026-12-13: the CodeRabbit App reviewed `cbcff4f9` and raised seven
  inline findings, all verified and fixed: `/***` and nested `/**` openers are
  not documentation, an item after a block comment's `*/` is scanned, masked
  and original attribute spans stay offset-aligned, the attribute boundary is
  found in masked text, inline attributed depth counts masked braces, and
  explicit re-exports precede globs. The checker suite holds 79 tests and the
  changed files score 10.0.
- [x] 2026-12-16: CI green on the rebased head; awaiting CodeRabbit review and
      merge.

## Surprises & discoveries

- 2026-12-08: `codegraph` MCP failed to connect with a 30-second timeout, so
  all reconnaissance used grep and direct file reads.
- 2026-12-08: `CRUSH.md` is a symlink to `AGENTS.md`; editing one automatically
  satisfies the byte-identical requirement.
- 2026-12-08: a corrected text scan found 9 `pub fn` items returning a generic
  `Result<...>` without `# Errors` in library sources (3 macros, 6 harness),
  not the audit's 57. One harness match, `instruments_within`, was a false
  positive: its `Result` appears inside a returned closure type and the
  function itself is infallible. That leaves 8 real items. Requiring the
  generic argument avoids false positives such as `InitializeResult`, a struct.
  The audit counted every nominal `pub fn`, including restricted visibility,
  private modules, test support, and binary-crate internals.
- 2026-12-08: Clippy's `missing_errors_doc` lints only exported functions and
  returns early when any parent item carries `#[doc(hidden)]`
  (`clippy_lints/src/doc/missing_headers.rs`, checked against the master
  source). The 8 real `pub fn` items are therefore not currently lint-flagged:
  three live in private modules and six in `#[doc(hidden)]` modules.
  `missing_errors_doc` is in the `pedantic` group, which the workspace already
  enables, so Phase 3's explicit `deny` hardens the policy rather than closing
  a live failure.
- 2026-12-08: a scan that included `pub(crate)` and `pub(super)` roles found
  108 items without `# Errors` in the five audit crates. That exceeds the
  plan's estimate by more than the 20-item tolerance, so Phase 2 is re-scoped
  to the 8 exact `pub fn` items; internal helpers remain documented by
  `missing_docs` and are outside the error-contract policy.
- 2026-12-11: `origin/main` advanced by 21 commits while this branch was in
  progress, including nested-preparation, fixture-cache, and nextest changes.
  The branch was rebased rather than merged so every gate could be re-run
  against the final base. Main already used ADR-0031 through ADR-0036, so the
  decision record was renumbered to ADR-0038.
- 2026-12-11: the rebase made three allowlist entries stale because main added
  fenced examples to `current_languages`, `install_localization_loader`, and
  `select_localizations`. Removing them exercised the checker's integrity pass
  on real drift.
- 2026-12-11: the nested fixture preparations repeatedly hit the harness's
  1,500-second per-command bound on this heavily queued host. This is the
  environmental timeout recorded in the repository memory, not an assertion
  failure. Each retry reused prepared stamps until all seven preparation tests
  passed.
- 2026-12-12: the combined `make test` command exceeds the tool's two-hour
  background limit during nested preparation, so its legs were run to
  completion as resumable stages: preparation, 2,860 workspace tests, doctests,
  preparation for the no-default-features graph, 880 tests for that graph,
  fixture lockfiles, and the Python suite. Every leg passed on the same
  revision.
- 2026-12-12: a further three commits landed on main and moved the default
  toolchain to `nightly-2026-12-03`. That invalidates the stable-toolchain
  build caches and requires the gates to be re-run; it also took ADR-0035 and
  ADR-0036, so this change's record moved to ADR-0038.

## Decision log

- 2026-12-08: The examples rule is scoped to public API functions, where
  "public API" means non-`#[doc(hidden)]` crate-root re-exports, locally-defined
  `pub` functions in `lib.rs`, and procedural-macro entry points. Types,
  constants, and functions reachable only through a module path are out of
  scope for examples; they remain covered by `missing_docs` and, where
  fallible, by `missing_errors_doc`.
- 2026-12-08: The checker checks functions rather than every item because
  `AGENTS.md` states the rule for function documentation and the issue measures
  `pub fn` counts.
- 2026-12-08: Phase 2 re-scoped from the audit's approximate 57 to the 8 exact
  `pub fn` items. The tolerance was triggered by the 108-item
  restricted-visibility count; the policy states `# Errors` for public
  functions, and Clippy flags none of the current reachable functions. Fixing
  the 8 closes the nominal public gap without adding ceremonial sections to
  private helpers.
- 2026-12-08: Error documentation uses Clippy's `missing_errors_doc` rather than
  a bespoke checker because the compiler already resolves reachability.
- 2026-12-31: recorded the disposition of the audit's proposed documentation
  pass over the 34 `rstest-bdd-macros` error paths, as the original-issue
  assessment requested. The audit counted every nominal `pub fn`; the pass in
  Phase 2 covered the exact public items instead (8 across the workspace, 3 in
  this crate). The remaining matches are `pub(crate)` and `pub(super)` helpers
  inside the macro crate, which is not part of the examples checker's surface
  and is not a library API. They are covered by `missing_docs` and, where
  Clippy deems them reachable, by `missing_errors_doc`; this plan does not
  schedule documentation work for them, and the deferred pass is tracked in
  issue [#1154]. The one gap the assessment found in a public item, the omitted
  harness-borrow conflict condition of `extract_args`, is now recorded in its
  `# Errors` section.
- 2026-12-08: Allowlist identity is `<repository-relative path>:<item name>`,
  which survives line moves and does not depend on public aliases.
- 2026-12-11: the rebase targets `origin/main` at `94d22dbb`, not the original
  `d170154d`, so the delivered change is evaluated against the current base.
  The decision record was ADR-0038 when this note was written; it is now
  ADR-0042 after later rebases renumbered it past main's own ADR-0039 through
  ADR-0041, so current references name ADR-0042.
- 2026-12-11: `DEEP_QUEUE_PREPARE=1` was used for the standalone preparation
  runs, matching main's documented opt-in for deeply queued hosts. The
  Makefile's default `local` profile is unchanged.

## Milestones

1. `EP-M1` (Phase 1): policy documents and ADR updated; `make markdownlint`
   passes. Commit separately from code.
2. `EP-M2` (Phase 2): every reachable public `Result`-returning function has an
   `# Errors` section, or a justified item-scoped expectation.
3. `EP-M3` (Phase 3): `missing_errors_doc = "deny"` in
   `[workspace.lints.clippy]`; `make lint` passes.
4. `EP-M4` (Phase 4): checker, allowlist, unit and CLI tests, and Makefile
   wiring; `make lint` fails on a fresh violation and passes on the seeded
   repository.

## Conformance basis

- Issue #766 and its coding plan (authoritative requirements).
- `AGENTS.md` code style, documentation maintenance, and Rust guidance.
- ADR-0014 (structure of a bespoke-validator decision).
- `docs/developers-guide.md` canonical-pattern template (`Ownership`,
  `Permitted call-sites`, `Composition rules`).

## Verification plan

Every obligation was discharged on revision `b8db6013`, after the final rebase
onto `origin/main` at `5e0e93ae` and its pinned nightly toolchain.

- Documentation scope (`EP-M1`): `make check-fmt`, `make markdownlint`, and
  `make nixie` pass. `CRUSH.md` remains a symlink to `AGENTS.md`.
- Error contracts (`EP-M2`): Clippy with `-D warnings` passes with
  `missing_errors_doc = "deny"`; the eight measured public functions carry
  `# Errors`, and the one explicitly panicking function carries `# Panics`.
- Lint hardening (`EP-M3`): the workspace Clippy run passes, and the explicit
  deny is visible in `Cargo.toml`.
- Examples checker (`EP-M4`): the checker and its 39 unit, resolution, and CLI
  tests pass; the integrity pass rejected the three stale localization entries
  after the rebase, and removing them restored a green run. The synthetic-crate
  tests cover an undocumented public function, a stale entry, and the clean
  case.
- Workspace tests: the main Nextest pass ran 2,916 tests with 2,916 passed and
  22 skipped; the no-default-features pass ran 935 tests with 935 passed and 11
  skipped; all doctests passed; 9 fixture lockfiles were up to date; and 587
  Python tests passed.
- Non-vacuity: the checker fails on a new undocumented public API function and
  on a stale allowlist entry, both covered by tests; the lint is denied, not
  merely warned.
- Error-lint negative control (`EP-M3`): on 2026-12-31 the `# Errors` section
  of `install_localization_loader` in
  `crates/rstest-bdd-harness/src/localization.rs` was removed and `make lint`
  failed at its Clippy step with
  `error: docs for function returning Result missing # Errors section`
  (`missing_errors_doc`, `make` exit 2). Restoring the section restored the
  source. A package-scoped run,
  `cargo clippy -p rstest-bdd-harness --all-targets --all-features -- -D warnings`,
  had reported the same diagnostic (exit 101). This discharges the approved
  plan's throwaway-removal `make lint` control that had not been recorded on
  the 2026-12-08 revision.

## Outcomes & retrospective

The issue asked for a decided scope and deterministic enforcement. The
delivered change does both. The examples rule is now defined for the curated
public surface, the error-contract rule is denied by Clippy, and a bespoke
checker with a shrinking allowlist enforces examples. The allowlist records 17
remaining public functions that predate the rule. The integrity pass rejects
stale entries so the list is forced to shrink when a gap closes; it does not
reject a new exemption, so reviewers must refuse to accept new entries, as
ADR-0042 states.

The audit's headline counts were broader than the lint's reachable surface.
Measuring the exact `pub fn` population changed the remediation from roughly 57
sections to 8, and the ExecPlan records that re-scope rather than hiding it.
The rebase also showed the integrity pass working in the other direction: three
entries became stale when main documented those functions, and the gate
required their removal.

The combined `make test` command cannot finish within the tool's two-hour
background limit on this host because nested preparation alone exceeds it.
Running its legs as resumable stages produced the same coverage on one
revision. This is an operational limitation, not a gap in the test plan.

Lessons for the next contributor: keep the checker's public-surface definition
in step with `AGENTS.md`, delete allowlist entries in the same change that adds
an example, and audit `docs/contents.md` and the ADR numbering immediately
after any rebase.

## Revision note

2026-12-08: initial revision, created before implementation.

2026-12-11: recorded the rebase onto `origin/main`, the ADR renumbering to
ADR-0038, the stale allowlist entries removed after main documented those
functions, and the environmental fixture-preparation timeouts.

2026-12-12: recorded the completed gate evidence, the staged test runs, the
outcomes, and the completion status.

2026-12-13: recorded the post-review parser repairs and the added regression
and property tests. The `b8db6013` evidence stands for that revision; the
review repairs were validated by `make lint-python`, the 59-test checker suite,
and the checker itself on the repair revision.

2026-12-13: rebased the branch onto `origin/main` (`a9b9ae455`) after the
automatic-conflict-style rebase landed clean, then restacked it onto PR #1071's
branch `jm5-gpui-hosted` per the maintainer's request. The stack is `main`,
then PR #1071 (`jm5-gpui-hosted`), then this PR, so #1041's docstring
media-type work is intentionally outside this layer's tree until #1071 is
itself rebased onto current `main`. The stack's lower layer therefore carries
the `main` history it was cut from; this layer's own diff is unchanged in scope
(29 files, same as the pre-stack intent).

2026-12-16: rebased onto current `origin/main` after #1071 landed. Main's #1049
deleted `parsing/placeholder.rs` and `validation/placeholder.rs` and replaced
their exported helpers with a single-pass substitution, so the
`# Errors`/`# Panics` sections this plan added to `substitute_placeholders` and
`validate_step_placeholders` no longer have a subject. Those two edits are
retired with the modules; the surviving `# Errors` additions (the harness
environment helpers and `extract.rs`) are kept. Main also introduced its own
ADR-0038 (outline Examples headers), so this plan's decision record is
renumbered ADR-0039.

2026-12-16: rebased to the then-current `main` and fixed four paused-review
findings in the checker: a quoted run inside a doc-attribute comment is no
longer read as documentation, a second attribute on the same line is collected,
an inner `]` in `stringify!([...])` no longer truncates the attribute, and an
alias re-export is keyed by its imported binding. The checker suite holds 83
tests. The branch was then rebased again onto `main` (`7eebd8dce`) and CI
passed on every required check.

2026-12-30: rebased onto `origin/main` `1bf8d5eab`, which took ADR-0039 through
ADR-0041, so this plan's decision record is renumbered ADR-0042. The App review
also found that `crate_root_of` matched nested module files against the wrong
ancestor; it now checks the candidate `src` directory's grandparent, covered by
a nested-module regression test, and the ADR qualifies its private-module
exclusion to functions not re-exported at a crate root.

2026-12-31: answered the original-issue assessment's follow-up findings: the
`extract_args` error contract now names the harness-borrow conflict conditions,
the checker discovers `examples/` crate roots and resolves workspace crates
across both crate directories, and the decision log records the macro
documentation pass as deferred to issue [#1154]. Property tests now cover
re-export precedence under statement permutations, multi-line attribute span
alignment, and brace depth after a balanced attributed inline item, answering
the pre-merge warning. The checker suite holds 112 tests.

[#1154]: https://github.com/leynos/rstest-bdd/issues/1154
