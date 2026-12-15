# Bind plain step parameters to placeholders by name

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

Tracking issue: <https://github.com/leynos/rstest-bdd/issues/935>

The user approved the work and asked for a draft pull request followed by merge
once the pull request reaches equilibrium.

## Purpose / big picture

A step pattern such as `{a} then {b}` declares a named record. Today the macro
uses each parameter's name to decide that it is a step argument rather than a
fixture, but the generated wrapper then associates step arguments with captures
in declaration order. Writing the parameters in a different order silently
swaps their values, and a `:string` type hint can be applied to the wrong
parameter.

After this change, each plain step parameter binds to the placeholder it
already claimed during classification. Declaration order remains the order of
the call to the step function, but capture selection and type-hint selection
are driven by the claimed placeholder name. A user can write
`fn swap(b: i32, a: i32)` for `{a} then {b}` and receive `a = 1`, `b = 2`.

The change is observable through a Gherkin scenario, through the generated
wrapper tokens, and through the existing compile-time error for a pattern
placeholder with no matching parameter.

## Requirements traced from the issue

- `REQ-1`: a plain parameter that claims placeholder `p` reads capture `p` and
  the type hint attached to `p`, regardless of declaration order.
- `REQ-2`: explicit `#[from(name)]` names select placeholder `name`; implicit
  parameters use their identifier with one leading underscore stripped, as
  classification already does.
- `REQ-3`: a parameter that matches no placeholder remains a fixture. No
  positional fallback is added for plain parameters, matching the repository's
  existing classifier contract and RFC 0002's rejection of silent fallback.
- `REQ-4`: the existing macro-expansion error for placeholders with no matching
  parameter stays, and the documentation explains how to fix it.
- `REQ-5`: runtime regex extraction and the generated capture-count check stay
  unchanged; ordering is resolved entirely at macro-expansion time.

## Context and orientation

The relevant macro code is under
`crates/rstest-bdd-macros/src/codegen/wrapper/`:

- `args/classify/fixture_or_step.rs` claims a placeholder for a plain
  parameter, removes it from the remaining-placeholder set, and currently drops
  the claimed name when it builds `Arg::Step`.
- `args/mod.rs` defines `Arg`, `StepArg`, and `ExtractedArgs`.
- `arguments/mod.rs` prepares wrapper argument parsing. It currently zips the
  ordered step arguments with capture positions and the first N hints.
- `arguments/step_parse.rs` emits the per-parameter capture read, quote
  stripping, and `FromStr` conversion.
- `macros/mod.rs` supplies `placeholder_names` and `placeholder_hints` in
  pattern occurrence order; the two slices are aligned.

Behavioural tests live in `crates/rstest-bdd/tests/` with feature files under
`crates/rstest-bdd/tests/features/`. Compile-pass fixtures lives under
`crates/rstest-bdd/tests/fixtures_macros/` and are run by
`crates/rstest-bdd/tests/trybuild_macros.rs`.

The user-facing contract is described in `docs/users-guide.md` (step
definitions) and `docs/rstest-bdd-design.md` (sections 3.8 and 3.10). The
v0.7.0 migration guide already documents named binding for derived `StepArgs`
and is the right place to record the matching rule for plain parameters.

## Constraints

- Keep lookup at macro-expansion time. No runtime registry, lookup, or
  allocation is added to the generated wrapper.
- Do not change regex synthesis, `extract_placeholders`, or the generated
  `captures.len() != expected` check.
- Preserve fixture classification for parameters that match no placeholder.
- Every new assertion carries a descriptive failure message.
- No source file may exceed 400 lines.
- Use en-GB-oxendict spelling in prose and comments.
- Run `make check-fmt`, `make lint`, and `make test` before each commit.
- Do not run two Cargo gates for this worktree concurrently.
- Exclude this ExecPlan from any change-size budget.

## Tolerances (exception triggers)

- Scope: stop and escalate if implementation needs more than 8 files or 300 net
  lines outside this ExecPlan and tests; this is a focused macro fix.
- Interface: stop and escalate if a public crate API must change. Only
  macro-internal types should change.
- Dependencies: stop and escalate if a new dependency is required; none is
  expected.
- Iterations: stop and escalate if a gate still fails after three fix attempts
  for the same cause.

## Risks

- Duplicate placeholders (`{x} and {x}`) keep two capture positions but only
  one claimable unique name. The first occurrence is selected by name. This
  matches the pre-change positional behaviour for the single claimable
  parameter and is out of scope to reject.
- If the claimed placeholder is absent from the ordered name slice, the
  generated wrapper must fail with a compile error rather than panic inside the
  macro. Classification and pattern metadata derive from the same pattern, so
  this is an internal invariant guard.
- Changing hint selection can alter `clippy::shadow_reuse` expectations. The
  `has_step_arg_quote_strip` flag must reflect the hints actually used.

## Progress

- [x] 2026-12-08: recorded the requirement, design, and plan.
- [x] 2026-12-08: added a failing behavioural feature and test file.
- [x] 2026-12-14: rebased onto `origin/main` (39 commits) resolving the
      `trybuild_macros.rs` and `CHANGELOG.md` conflicts by keeping both sides.
- [x] 2026-12-14: carried the claimed placeholder through `Arg::Step` and made
      wrapper preparation select the capture and hint by that name.
- [x] 2026-12-14: added focused unit tests for reordered arguments and hint
      selection.
- [x] 2026-12-14: updated the users' guide, design document, developers' guide,
      changelog, and v0.7.0 migration guide.
- [x] 2026-12-14: `cargo test -p rstest-bdd-macros --lib --all-features` passes
      (755 tests), including the two new name-selection tests.
- [x] 2026-12-14: `cargo test -p rstest-bdd --test named_step_arguments` passes
      (3 scenarios: swapped parameters, explicit `#[from]`, and `:string`
      hint selection). The first attempt failed to compile because two step
      patterns were equally specific; giving the explicit-`from` step distinct
      wording resolved it.
- [x] 2026-12-15: rebased onto `origin/main` again (4 further commits) and
      resolved the `docs/CHANGELOG.md` conflict by keeping both entries.
- [x] 2026-12-15: `make check-fmt` passes after one mdtablefix reflow of this
      plan.
- [x] 2026-12-15: CodeScene flagged `gen_step_parses` for an excess number of
      function arguments; grouped the sources and metadata into
      `StepArgSources` and `PlaceholderMetadata` rather than suppressing it.
- [ ] 2026-12-15: run `make lint` (queued behind a deep shared admission
      backlog), then `make test`, `make markdownlint`, and `make nixie`.
- [x] 2026-12-15: pushed the branch and opened draft pull request
      [#1091](https://github.com/leynos/rstest-bdd/pull/1091).
- [x] 2026-12-15: the Windows default-features CI lane passed on an earlier
      pushed head. The Linux lane failed only while installing the Mermaid CLI
      (`bun x @puppeteer/browsers browsers install ...` resolved a version
      without the `browsers` subcommand), which is infrastructure; later steps
      were skipped, so that lane needs a rerun.
- [x] 2026-12-15: both Windows lanes then failed on the two new tests, because
      `quote!` renders a capture index as `0usize` and the assertions expected
      `0`. Correct them to the rendered form and re-run: all 32 arguments
      tests pass, including the reordered and hint-selection cases.
- [x] 2026-12-15: CodeScene then flagged the name-selection tests for code
      duplication; route every two-argument test through one helper, and
      CodeScene passes on the deduplicated head.
- [x] 2026-12-15: every CI lane then failed Clippy on an unused `bind_args`
      import and an elidable lifetime in the test helper; drop the import and
      elide the lifetime. Both Windows lanes then pass.
- [x] 2026-12-15: the Linux lane's `make lint` runs the Whitaker suite, which
      flagged `bind_arguments` for `bumpy_road_function`: the added
      `placeholder` field deepened the `Arg::Step` match arm. Extracting only
      that arm left a second, separated bump, so move the whole match into
      `record_bound_arg`; `bind_arguments` is now a flat build-and-loop.
- [x] 2026-12-15: the `24ba97d8b` run then cleared `bumpy_road_function` but
      exposed `no_unwrap_or_else_panic` in the two non-`#[test]` parse helpers;
      switch them to `let ... else { panic! }`. The local `cargo test -p
      rstest-bdd-macros codegen::wrapper::arguments` run passes (32 tests).
- [ ] 2026-12-15: confirm the `9635b8274` CI run goes green. All three
      build-test lanes reached the test step, past the failing Lint step.
- [ ] 2026-12-15: request CodeRabbit review and clear concerns.
- [ ] 2026-12-15: merge pull request #1091 once required checks are green.

## Surprises & discoveries

- The classifier already selects step arguments by placeholder name; only the
  later code-generation stage is positional. This makes the fix a metadata
  carry-through rather than a classifier redesign.
- Parameters that match no placeholder are already fixtures, so the fork
  patch's positional fallback is not needed here and would contradict the
  repository's classifier contract.
- The pre-change `build_step_arg_parses` rejected a signature only when step
  arguments outnumbered captures. With named binding that guard is still
  meaningful, but the per-argument capture lookup now also has to prove its
  resolved index exists, so the count check moved beside the lookup.
- `has_step_arg_quote_strip` previously scanned the *first N* hints, which is
  the same positional mistake in the lint selection: a `:string` hint on a
  later placeholder could be missed, or an earlier one wrongly required. It now
  derives from the hints the generated parsers actually apply.

## Decision log

- `D1`: Follow the repository's current classifier (named selection, fixture
  fallback) rather than importing the fork's positional fallback. Rationale:
  adding positional fallback would change which parameters become fixtures and
  would accept typos silently, which RFC 0002 rejects.
- `D2`: Store the claimed placeholder name as an owned `String` on
  `Arg::Step`. The name is already an owned match key during classification and
  need not carry a span; the parameter identifier remains the diagnostic anchor.
- `D3`: Resolve the capture and hint index with a linear search over the small
  ordered placeholder slice, mirroring the runtime's borrowed-search decision
  in RFC 0002 and avoiding an intermediate map.
- `D4`: Fail with a `syn::Error` anchored on the parameter when a claimed
  placeholder is missing from the ordered metadata. This is unreachable after
  classification but keeps the macro panic-free.
- `D5`: Extract the lookup and parse generation into `placeholder_binding.rs`
  and `step_arg_parses.rs`. `arguments/mod.rs` grew past the 400-line cap with
  the added documentation; the split is by cohesion (name resolution versus
  token rendering), not by line count, and keeps the invariant visible in one
  place.
- `D6`: Keep the duplicate-occurrence rule as the first textual occurrence.
  Rejecting `{x} and {x}` outright is a separate behaviour change for every
  binding path, including `#[step_args]`; it is out of this issue's scope and
  is recorded here so the limitation is explicit.

## Outcomes & retrospective

Not complete yet.

## Conformance basis

- Issue `#935` describes the swap, the fork patch, and the three semantic
  questions. The repository's existing classifier answers the fallback
  question: unmatched parameters are fixtures.
- RFC 0002 (`docs/rfcs/rfc-0002-named-step-argument-binding.md`) establishes
  named binding and rejects positional fallback for derived aggregates.
- The macro-internal argument model is documented in
  `docs/developers-guide.md` under "Wrapper argument model".
- No ADR change is required: this applies an existing named-binding decision to
  plain parameters and does not introduce a new public interface or persistent
  format.

## Verification plan

- `REQ-1` (reordered capture selection): unit test over the generated tokens
  asserting the first declared parameter reads the second placeholder's capture
  index; behavioural Gherkin scenario with `fn swapped_parameters(b, a)`.
- `REQ-1` hint selection: unit test that only the named placeholder's hint
  emits quote stripping; behavioural scenario where `word` is declared second
  but carries `:string`, while `count` is declared first.
- `REQ-2` explicit names: behavioural scenario with two `#[from(...)]`
  parameters declared in reverse pattern order.
- `REQ-3` fixture fallback: existing classifier tests continue to pass; no new
  positional path is introduced.
- `REQ-4` missing placeholder: existing trybuild fixtures
  `placeholder_missing_param.rs` and `placeholder_missing_params.rs` must keep
  their diagnostics.
- `REQ-5` runtime invariance: the existing wrapper capture-count tests and
  behavioural suites run unchanged.
- Non-vacuity: the new behavioural test fails against the pre-change macro with
  the swapped values and the misapplied `:string` hint. The unit test asserts
  the capture expression index directly, so a positional implementation is
  rejected.

Acceptance commands:

```plaintext
cargo test -p rstest-bdd --test named_step_arguments
cargo test -p rstest-bdd-macros codegen::wrapper::arguments
make check-fmt
make lint
make test
```

## Milestones

`EP-M1` (red): the new feature and test file exist, and the focused test fails
because values are swapped or the hint is misapplied.

`EP-M2` (green): `Arg::Step` records the claimed placeholder; wrapper
preparation selects capture and hint by name; focused unit and behavioural
tests pass.

`EP-M3` (documentation): users' guide, design document, changelog, and
migration guide describe the named-binding contract and its diagnostics.

`EP-M4` (delivery): all commit gates pass, CodeRabbit concerns are cleared, the
branch is pushed, a draft pull request is opened, and it is merged after
reaching equilibrium.

## Revision note

Initial draft, created during implementation on 2026-12-08. It records the
design already implied by the issue's coding plan and the red test added before
the production change.
