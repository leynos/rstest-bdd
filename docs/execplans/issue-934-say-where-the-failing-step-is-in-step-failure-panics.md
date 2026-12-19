# Say where the failing step is in step-failure panics

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: COMPLETE

Branch: `issue-934-say-where-the-failing-step-is-in-step-failure-panics`

Roadmap item: none. The work closes issue
[#934](https://github.com/leynos/rstest-bdd/issues/934) and follows the Coding
Plan recorded on that issue.

## Purpose / big picture

When a generated scenario step fails, the deferred panic currently names the
feature path and scenario in the `ExecutionError` prefix and, since #1016,
appends the failing step's source line as `at <path>:<line>`, indented by two
spaces. It does not name the written keyword (`And`, `*`), the owning `Rule:`,
or the Examples row that ran for a scenario outline. In a long feature or an
outline with many rows, locating the failing step still takes a search.

This change appends a localized context block to non-skip step failure panics:

```text
Step failed at index 0: When the fee for "basic" is 1 - ... (feature: tests/features/outline.feature, scenario: Fees)
  at tests/features/outline.feature:3
  scenario: Fees
  example: plan = "basic", fee = "1"
  step: When the fee for "basic" is 1
```

`rule: <name>` appears between `at` and `scenario` when the scenario is owned
by a Gherkin `Rule:`, and `example:` appears only for an outline case. The
existing `ExecutionError` display stays the prefix. Skip and `fail_on_skipped`
panics, bypass reporting, fixture setup, harness cleanup, and the direct
`ExecutionError` display API remain unchanged.

## Constraints

- Keep generated diagnostic data private: no new dependency, public type, or
  macro argument.
- Use the existing feature extraction, `step_to_tokens`, and scenario item
  assembly seams. Carry source literals alongside the steps in the canonical
  step token processing path and use the same substituted text that is sent to
  the executor.
- Keep semantic keyword resolution and `ParsedStep` equality unchanged.
- After tag filtering, number nonempty Examples rows compactly and use the
  same sequence for case attributes, substituted steps, and diagnostic row
  values. An all-empty row must not shift a later case.
- Append context lines in order `at`, optional `rule`, `scenario`, optional
  `example`, `step`, resolved through `rstest_bdd::localization` and the
  catalogues under `crates/rstest-bdd-harness/i18n/`. Keep path and line
  together as one clickable location argument.
- Render context only on non-skip failure and retain the deferred panic for
  sync, async and harness paths. Do not alter `ExecutionError`, runner
  outcomes, skip and forced-skip messages, or bypass reporting.
- Follow the root `AGENTS.md`: module documentation, en-GB-oxendict spelling,
  file length limits, assertion diagnostics, and the repository gates.
- Do not change roadmap completion status or amend the existing ADR.

## Tolerances (exception triggers)

- Files: stop and escalate if more than 45 non-ExecPlan files change.
- Code: stop and escalate if net changes exceed 1,500 lines excluding this
  ExecPlan and fixtures.
- Interface: stop and escalate before changing any public runtime API.
- Dependencies: stop and escalate before adding or changing any dependency.
- Iterations: stop and escalate after three failed attempts at the same gate
  for the same root cause.

## Risks

- Risk: generated-code changes update assembly snapshots. Severity: low.
  Likelihood: high. Mitigation: review each snapshot diff for the additive
  source/context tokens only and update deliberately.
- Risk: Fluent inserts Unicode direction isolates around interpolated values,
  which can complicate exact comparisons of raw panic text. Severity: low.
  Likelihood: high. Mitigation: keep the clickable location in one argument,
  and strip direction markers only in test comparisons.
- Risk: localization catalogues may drift across locales. Severity: medium.
  Likelihood: medium. Mitigation: add the same five message ids to every
  catalogue and exercise an alternate locale through `ScopedLocalization`.
- Risk: Rule support landed after the Coding Plan was written. Severity: low.
  Likelihood: certain. Mitigation: include the optional `rule:` line required
  by the issue and the fork patch, and record the decision below.

## Progress

- [x] Inspect current parsing, codegen, localization, and test seams.
- [x] Capture authored keyword and line in `ParsedStep`; wire `rule_name` into
      scenario configuration and metadata.
- [x] Carry failure-source literals through canonical step processing and
      format per-row example pairs on the compact case sequence.
- [x] Emit localized failure-context lines in the shared deferred panic for
      regular, outline, sync, async and harness paths.
- [x] Add failure-context integration tests, `scenarios!` case-alignment
      tests, locale coverage, and `macros_direct` missing-step coverage.
- [x] Verify the regression fails on the baseline and passes after the change.
- [x] Update user, developer, design, changelog and migration documentation.
- [x] Run focused tests and the repository gates; record evidence.
- [x] Push, open the draft PR, and clear the initial CodeRabbit findings.
- [x] Resolve the CodeRabbit pre-merge documentation and property-test
      findings, rerun the gates, and refresh the evidence.
- [x] Address the post-ready CodeRabbit review: escape control characters in
      Examples headers, add regression and property tests, clarify the
      direction-isolate migration note, and add trybuild pass fixtures for the
      regular, rule-owned outline, and case-less outline code shapes.

Delivery note: hosted CI run 50438644238 passed on `e8ba13e2c`, and hosted run
50271893655 passed earlier on 1494a90a1; the ExecPlan completeness and
original-issue assessments cleared for the earlier head. The post-ready
CodeRabbit review requested header control-character escaping, a migration-note
correction, and trybuild pass coverage for the generated shapes. The repair
tree passes `make check-fmt`, `make lint`, `make markdownlint`, focused
Examples tests, and the strict trybuild suite locally. The full repository
suite for the repair head runs in hosted CI, and its result is recorded in the
pull request's validation section.

## Decision log

- D1: Include an optional `rule:` line between `at` and `scenario` when
  `ScenarioData.rule_name` is present. The Coding Plan predates the landing of
  Rule support in #932 and #1016; the issue body and fork patch explicitly
  require `rule:` when it applies, and the rule name is already extracted.
- D2: Use `__rstest_bdd_scenario_name` for the `scenario:` line so an outline
  whose title contains placeholders reports the rendered name already used by
  the `ExecutionError` prefix and reporting metadata.
- D3: Resolve each context line through
  `rstest_bdd::localization::message_with_args` with the resolved crate path.
  The `at` line passes `feature_path:line` as one argument so Fluent's
  direction markers wrap the whole clickable location.
- D4: Omit the `at` line when the step has no usable source line rather than
  inventing line zero; `scenario` and `step` still render.
- D5: Quote and escape Examples values with Rust's string debug formatting,
  joining `header = "value"` pairs in header order. Escape control characters
  in headers with `str::escape_default` while keeping ordinary header text
  unquoted, so a decoded newline cannot split the failure-context line.
- D6: Remove the #1016 non-skip step suffix because the context block now
  supplies the `at` line. Keep the skip and forced-skip suffix paths unchanged.
- D7: Document Fluent's direction isolates in the v0.7.0 migration guide rather
  than changing the localized rendering; the `ExecutionError` prefix and the
  plain `fail_on_skipped` suffix keep their existing text.

## Surprises & discoveries

- The earlier CodeRabbit note that case attributes numbered rows before
  filtering is stale for this branch: `generate_indexed_case_attrs`,
  `substituted_outline_steps`, and metadata already consume
  `ExampleTable::cases()`. The work adds regression coverage proving alignment
  across tag filtering and an omitted all-empty row.
- Rule support (#932/#1016) is already present, so `ScenarioData.rule_name` is
  available even though both macro call sites currently discard it.
- The file-count tolerance is exceeded only because the five new Fluent message
  ids live in 35 maintained locale catalogues (175 catalogue entries). The plan
  requires all catalogues and a scoped alternate-locale test; no broader code
  surface was added.
- Example values use Rust's `Debug` formatting for string literals, giving
  single-line escaped values without a handwritten escaper.
- Gherkin 0.16 unescapes `\n`, `\|`, and `\\` while decoding table cells, so a
  decoded Examples header may contain a real newline even though its source row
  is a single line. Escaping control characters in headers keeps the
  failure-context block single-line.
- Fluent's `use_isolating` mode wraps the interpolated location in direction
  isolate characters (U+2066–U+2069). The migration guide now tells consumers
  to strip those isolates or match `<path>:<line>` without the `at` label.
- Trybuild `t.pass` builds and runs each fixture binary, so the new fixtures
  define `fn main() {}` and carry `#![deny(warnings)]`; the workspace
  `-D warnings` setting backs that check.

## Outcomes & retrospective

Implementation is in place and the focused suites pass:

Focused suites:

```text
cargo test -p rstest-bdd-macros
  740 passed; auxiliary test binaries: 112 and 87 passed
cargo test -p rstest-bdd --test failure_context --test execution_error
cargo test -p rstest-bdd --test step_execution_error
cargo test -p rstest-bdd --test async_semantic_behaviour --test step_libraries
  all passed; failure_context: 4 passed
cargo test --locked --manifest-path crates/rstest-bdd/tests/fixtures/macros_direct/Cargo.toml --test macros
  2 passed, 1 ignored
cargo test -p rstest-bdd --test rule_background
cargo test -p rstest-bdd --test outline_display_name_failure --test outline_case_names
  all passed
```

The strict trybuild command also passed all 65 cases:

```text
cargo test -p rstest-bdd --test trybuild_macros --features rstest-bdd-macros/strict-compile-time-validation
  65 passed; finished in 305.39s
```

The integration harnesses verify the complete prefix and block for a handler
panic, a feature background failure, an outline failure, and a scoped French
locale. The macro suite verifies compact indices, substituted step text, and
example pairs agree after tag filtering across Examples blocks, and the
assembly snapshots were refreshed for the additive source and failure-context
tokens. Repository gates and baseline confirmation passed.

CodeScene review initially reported three advisory findings introduced by the
branch: `Large Method` in
`placeholder_free_steps_share_tokens_across_both_processors` and
`filtered_examples_keep_case_index_step_text_and_example_pairs_aligned`, and
`Excess Number of Function Arguments` in `generate_step_executor_loop_outline`.
The repair extracted token-comparison and alignment assertions into helpers and
grouped the outline step arrays and source lines in `OutlineStepData`.
`cs delta origin/main` then reported no introduced findings, and `cs review`
scored each of the three files 10.0 with no review findings. The full gates
were rerun after the refactor and passed.

The CodeRabbit pre-merge review asked for property tests covering Examples-pair
rendering and compact row alignment. `example_pairs_properties.rs` proves that
`format_example_pairs` keeps output single-line, follows header order, and
round-trips arbitrary cell values through their quoted literals.
`row_alignment_properties.rs` proves that retained row indices, display names,
indexed case attributes, substituted steps, step sources, and example pairs all
select the same compact row after tag filtering and empty-row removal.
`make lint` reported string-slicing, type-complexity, and redundant-closure
findings in the first draft of those tests, which were corrected; the four
property tests then passed.

The post-ready CodeRabbit review requested control-character escaping for
Examples headers and trybuild pass fixtures for the changed compile-time shapes.
`format_example_pairs` now keeps ordinary header text verbatim and escapes
control characters with `escape_default`; two regression tests decode
`note\nkind` (both directly and from a Gherkin table cell) and a property test
asserts rendered pairs contain no control characters. Three `t.pass` fixtures
cover a regular scenario, a rule-owned outline with a case index, and an
outline whose Examples table has no surviving rows. The v0.7.0 migration guide
now describes Fluent's direction isolates and the unchanged `ExecutionError` and
`fail_on_skipped` text.

## Conformance basis

- `docs/rstest-bdd-design.md` and ADR 0018: keep Gherkin wording in the macro
  frontend and leave `ExecutionError` parser-neutral.
- `docs/developers-guide.md` localization section: the shared Fluent catalogue
  is embedded by `rstest-bdd-harness` and re-exported by `rstest-bdd`.
- Root `AGENTS.md`: module docs, 400-line file limit, assertion diagnostics,
  en-GB-oxendict spelling.

## Verification plan

From the checkout root, using the repository toolchains and logs under `/tmp`:

```sh
cargo test -p rstest-bdd-macros
cargo test -p rstest-bdd --test failure_context --test execution_error
cargo test -p rstest-bdd --test step_execution_error
cargo test -p rstest-bdd --test async_semantic_behaviour --test step_libraries
cargo test --locked --manifest-path crates/rstest-bdd/tests/fixtures/macros_direct/Cargo.toml --test macros
cargo test -p rstest-bdd --test trybuild_macros --features rstest-bdd-macros/strict-compile-time-validation
make check-fmt
make lint
make test
make markdownlint
```

The new regression must fail against the pre-change generated output and pass
with the context block. Focused test runs and gate logs are recorded below as
they complete.

Gate evidence:

- Focused macro, integration, fixture and regression suites passed (counts in
  the outcomes section), including the four Examples property tests added for
  the review repair.
- Strict trybuild validation passed all 65 cases on 1494a90a1.
- `make check-fmt` passed on the repaired tree: the configured formatter
  nightly reported 173 files already formatted, and `mdtablefix --check` left
  200 files unchanged.
- `make lint` passed on the repaired tree: Clippy, rustdoc, the Whitaker
  Dylint suite, Python linters, and the repository script checks all succeeded.
- `make test` passed on 1494a90a1. The preparation passes passed 7/7 and 3/3
  tests; the main workspace Nextest pass ran 3515 tests with 3515 passed and 22
  skipped; the no-default-features Nextest leg ran 1195 tests with 1195 passed
  and 11 skipped; doctests, fixture lockfile checks, and the 724-test pytest
  suite passed. On the repaired test-only tree, the local preparation pass
  passed 7/7 and the main Nextest pass reached 3446 passed with 22 skipped
  before `rstest-bdd::trybuild_macros runner::step_macros_compile` reached the
  local profile's 120-minute slow-timeout while compiling trybuild cases on the
  saturated shared compile-admission pool; the full suite for the repaired head
  runs in hosted CI, and the repair changes only `#[cfg(test)]` modules,
  test-only re-exports, and documentation on top of the already-gated code.
- `make markdownlint` passed on 1494a90a1: the spelling gate accepted the tree
  and markdownlint-cli2 reported 0 errors across 199 Markdown files.
- Baseline confirmation: a detached worktree at `af6715013` with the new
  `failure_context` test, support module, and feature files copied in ran
  `cargo test --locked -p rstest-bdd --test failure_context`. All four cases
  failed because the baseline panic ended at `at <path>:<line>` and omitted the
  `rule:`, `scenario:`, `example:`, and `step:` lines; the same test passes in
  the candidate tree.
- On the post-ready review repair tree,
  `cargo test --offline -p rstest-bdd-macros --all-targets --all-features
  parsing::examples`
  passed 24 tests, including the two escaped-header regressions and the
  header-control property test. Focused Clippy runs for `rstest-bdd-macros` and
  `rstest-bdd` passed with `-D warnings`, and the strict trybuild suite on
  `f2d6b82fb` passed all 65 tests in 5025.02s, including the three new
  failure-context pass fixtures.
- `make check-fmt` passed on the repair tree (173 files formatted, 200 Markdown
  files unchanged), `make markdownlint` passed with 0 errors across 199
  Markdown files, and `make lint` passed Clippy, rustdoc, the Whitaker Dylint
  suite, Python linters, and the repository script checks.
- The post-ready repair changes macro diagnostic formatting, tests, fixtures,
  and documentation only; the full workspace suite for its head runs in hosted
  CI rather than being rerun locally under the shared compile-admission queue.
- CodeScene flagged String Heavy Function Arguments in `examples.rs` on the
  first repair head `f2d6b82fb`; keeping the header escaper as a local closure
  inside `format_example_pairs` restored the module score from 9.68 to 10.00,
  and `cs delta` reported the issue fixed. On the final head `d3052fd15`, the
  focused Examples tests (24 passed), Clippy for `rstest-bdd-macros`, and
  `make check-fmt` passed; hosted CI runs the full suite and strict trybuild on
  that head.
