# Architectural decision record (ADR) 0044: one runner-to-report conversion and a failure status

## Status

Accepted (2026-12-31): `reporting::conversion::record_from` is the single
production projection from a `runner::ScenarioOutcome` to a reporting
`ScenarioRecord`, `reporting::ScenarioStatus` gains a non-exhaustive
`Failed(FailedScenario)` variant, and generated tests publish through the
conversion rather than building records themselves.

Amended (2026-12-31): roadmap 13.2.1 (issue #1144) moved generated tests onto
the runner drivers; see [Amendments](#amendments).

## Date

2026-12-31.

## Context and problem statement

Roadmap 13.2.1 will move the Gherkin `#[scenario]` and `scenarios!` macros off
their handwritten report guard and skip handler and onto `rstest_bdd::runner`.
Before that migration the reporting pipeline could not represent the runner's
outcomes: `reporting::ScenarioStatus` had only `Passed` and `Skipped`,
`ScenarioMetadata::line` was a non-optional `u32`, and the one conversion from
a runner outcome to a record was compiled only under `#[cfg(test)]` and
returned a `Gap` for every failure. Generated tests classified their own skip
policy and built their own records, so there were two status classifiers and
two skip-policy calculations to keep in agreement.

The runner is deliberately source-neutral: it carries an opaque frontend path,
optional scenario line, step-library scope and terminal coordinates, and holds
no Gherkin, Markdown or reporting types. A conversion between the two models
must keep that one-way dependency — reporting may depend on the runner, never
the reverse — while preserving everything a report needs.

## Decision drivers

- The runner outcome is canonical; reporting is a pure projection of it.
- A failure must never appear as a pass; an empty plan must never appear as a
  pass.
- A report must be independent of ambient process configuration, so a record's
  `allow_skipped` names the scenario's decision rather than `fail_on_skipped`.
- Downstream tools (JSON, JUnit, the `cargo-bdd` registry reader) need stable
  keys and an explicit compatibility boundary.
- The projection is checkable: a pair that cannot come from the runner is
  rejected with a typed error, not silently recorded.
- The runner must not gain a reporting or frontend dependency.

## Requirements

### Functional requirements

- Provide one production conversion from a plan and its outcome to a report
  record, used by the generated-test publication seam and by reporter tests.
- Represent a failed run, a forced skip, a forced precondition skip and an
  empty plan distinctly, with the failed invocation's path, line and optional
  column when known.
- Preserve the scenario's name, path, optional line, tags, scope, skip reason
  and skip policy.
- Represent an unknown scenario line as absent rather than substituting zero.
- Refuse a pair that contradicts itself (mismatched source coordinates,
  scenario name, tags, scope, step count, or recorded step index, keyword,
  text, source, docstring or data table; a failure record naming another
  identity; a forced skip under a permissive plan; a pass carrying a skip or
  failure).
- Record a pass only after an awaited scenario completes, so a cancelled future
  publishes nothing.
- Serialize the new failure and terminal-coordinate fields in JSON, JUnit and
  the diagnostics registry dump, retaining the existing keys.

### Technical requirements

- Keep the dependency direction one-way: reporting depends on the runner, the
  runner depends on neither reporting nor a frontend.
- Keep each changed file within the repository's 400-line limit.
- Keep `reporting::junit::counts` the single count mapping for the suite header
  and the tests.

## Options considered

### Option A: add a `From<ScenarioOutcome>` implementation in the runner

Rejected. It would put reporting types into the runner and invert the
dependency, which is exactly what the parser-neutral runner exists to avoid.

### Option B: let each reporter convert the outcome itself

Rejected. Two reporters converting independently would drift on status, policy
and coordinates; the drift would be invisible until a downstream tool compared
two reports of the same run.

### Option C: one validated conversion in reporting, taking plan and outcome

Accepted. `reporting::conversion::record_from` validates the pair and projects
it to a `ScenarioRecord`. The plan supplies the scenario's name, path, optional
line, tags, scope and its own `allow_skipped` permission; the outcome supplies
the status, the forced-failure consequence, the failure kind and the terminal
coordinates. Validation rejects any pair the runner could not produce, so a
contradiction is an error rather than a false record.

## Decision outcome

### The compatibility boundary

`reporting::ScenarioStatus` gains `Failed(FailedScenario)` and becomes
`#[non_exhaustive]`; a caller that matched it exhaustively must add a wildcard
arm. `ScenarioRecord::line()` returns `Option<u32>` and serializes as `null`
when unknown. The JSON schema keeps the existing `passed` and `skipped` labels
and adds `failed`, whose object carries `kind` (`undefined`, `missing_fixture`,
`assertion`, `panic`, `other`, `empty_plan`) and optional `terminal_path`,
`terminal_line` and `terminal_column`; the skip object gains optional
`terminal_path` and `terminal_column` beside `terminal_line`. The registry dump
gains optional `failure_kind`, `terminal_path`, `terminal_line` and
`terminal_column`, and `line` becomes nullable. JUnit emits one
`<failure type="kind">` element for a returned failure and keeps the
fail-on-skipped `<failure type="fail_on_skipped">` double element for a forced
skip; the suite totals follow one table — pass `(1, 0, 0)`, ordinary skip
`(1, 1, 0)`, forced skip `(1, 1, 1)` (including a precondition skip that policy
forces to fail), and failure or empty plan `(1, 0, 1)`. A forced precondition
skip is a forced `Skipped` record, not a `Failed` record, and its failure total
is the extra element `junit::counts` emits for any forced skip.

Producers and readers of the registry dump must be upgraded together within a
workspace: an older `cargo-bdd` cannot read the new `failed` status or a `null`
line, and a newer `cargo-bdd` reads both old dumps (a missing `line` is absent)
and the new fields. The v0.8.0 migration guide records this boundary.

### Skip permission is the plan's

The runner resolves an *effective* skip permission
(`plan_allows_skipping || !fail_on_skipped`) that its drivers and outcome tests
rely on. The conversion does not copy that effective value into the record: it
records the plan's own `allow_skipped`, which is the `@allow_skipped` decision,
and the outcome's `forced_failure`, which is the suite's policy consequence. It
rejects a pair where the plan permits skipping and the outcome denies it, or
where a forced skip is permitted or the plan permits skipping. This keeps a
report stable across a change to `fail_on_skipped` and makes it match the tag.

### Executed-plan identity and the empty-plan classification

A `ScenarioOutcome` exposes only the source coordinates (document path and
optional line) publicly. To stop a same-location plan from relabelling a run,
`ScenarioIdentity` carries a private bound-plan snapshot of the executed plan's
labels — name, tags, step-library scope, each step's docstring and data table —
and its own `allow_skipped` permission, which conversion compares against the
plan it is handed. The permission is included because a permitted skip's
effective policy cannot distinguish a plan that forbids skipping from one that
permits it when `fail_on_skipped` is off. The permission is stored beside the
shared label heap rather than inside it: the Kani empty-pass harness compiles
under a heap model whose drop-glue path depends on the `Arc` payload's layout,
and an extra field inside the `Arc` made CBMC unwind `memcmp` over a symbolic
length. An empty-plan failure is classified as `FailureKind::EmptyPlan`, which
is distinct from `Other` in the record and in every exporter.

### Publication and precondition skips

Generated tests build the plan once, record each step through the bridge that
applies the runner's `absorb` and `step_outcome`, and publish once through the
conversion. A pass is recorded only at the successful completion boundary (the
drop guard records a pass only when the body completed and
`std::thread::panicking()` is false), and the guard's `recorded` flag prevents
a second record after an explicit failure or skip. For a non-harness awaited
scenario, the generated body reports completion to the guard before the guard
can drop, so dropping the future at a suspension point in a step or in the user
body publishes nothing rather than a partial record or a false pass. A
`skip_unless` precondition rejection is handed to the runner's
`precondition_skip` bridge; the runtime records every planned step as bypassed
in the diagnostics registry with the rejection as the reason. An empty plan is
assembled as an `EmptyPlan` failure before any terminal is interpreted, so a
precondition rejection on an empty plan cannot downgrade it to a skip, and the
bridge panics with the empty-plan diagnostic rather than the `fail_on_skipped`
skip message.

## Consequences

- The macros no longer classify status or compute skip policy themselves; they
  build a plan, call the runner's decision functions through the bridge, and
  publish through the one conversion.
- A failed run now appears in JSON, JUnit and the registry dump with its kind
  and terminal coordinates instead of being silently absent.
- An empty plan is a structured failure in every report, classified as
  `EmptyPlan` rather than `Other`.
- The compatibility boundary is a breaking change for exhaustive
  `ScenarioStatus` matches and for mixed-version workspace dumps, documented in
  the migration guide.

## Amendments

### 2026-12-31: generated tests call the runner drivers (roadmap 13.2.1)

The original decision left the generated step loop in place and had the bridge
apply the runner's `absorb` and `step_outcome` per step. Issue #1144 replaced
that stopgap: generated tests now build the plan once with `macro_plan` and
hand it to `run_plan_sync`, `run_plan_async`, or `run_plan_harness`, which call
`run_scenario` or `run_scenario_async` and publish the outcome through the same
conversion. The "Publication and precondition skips" section remains accurate
about the seam (`publish_outcome`, `PassRecorder`, `finish_precondition`,
`precondition_skip`); the per-step bridge it mentions is gone, and bypassed
steps are recorded by the bridge from the runner's outcome.

## References

- [Design document](../rstest-bdd-design.md#265-runner-to-report-conversion-and-failure-status).
- [ADR 0018](adr-0018-parser-neutral-scenario-execution.md) for the
  parser-neutral runner this conversion projects from.
- [v0.8.0 migration guide](../v0-8-0-migration-guide.md) for the upgrade
  boundary.
