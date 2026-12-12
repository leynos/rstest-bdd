# Architectural decision record (ADR) 0036: non-unwinding skip routes

## Status

Accepted (2026-12-08): add a scenario precondition and a returned
`StepError::Skipped` outcome so that skipping works where panics abort.

## Date

2026-12-08.

## Context and problem statement

`rstest_bdd::skip!` short-circuits a scenario by raising a `SkipRequest` panic
payload. The generated step wrapper catches that payload with `catch_unwind`
and records `StepExecution::Skipped`. The mechanism therefore requires
unwinding.

Two supported builds cannot unwind. A test profile compiled with
`panic = "abort"` aborts on the first panic, and the `rustc-codegen-cranelift`
component shipped by rustup does not implement unwinding. In both, a skipped
scenario aborts the test process instead of recording a skip. A failing step
still reads as a failure there; skipping is the one successful outcome that
depends on unwinding.

`skip!` cannot be reworked to return instead of panic: callers use it inside
closures and match arms such as `backend.unwrap_or_else(|| skip!("…"))`, where
only a divergence type-checks.

## Decision drivers

- Record a skip successfully under `panic = "abort"` and Cranelift.
- Cover a prerequisite decided before any step, and a skip decided partway
  through a step.
- Preserve `fail_on_skipped`, `@allow_skipped`, the reporting schema, and
  bypassed-step diagnostics.
- Keep `skip!` as the ergonomic default where unwinding is available.
- Add no `Any`, `'static`, `Send` or `Error` bound to existing step error
  types.

## Decision outcome

Add two routes that produce `StepExecution::Skipped` without a panic.

`#[scenario(path = "…", skip_unless = predicate)]` accepts a path to a
`fn() -> Result<(), E>` with `E: Display`. The generated test calls it before
the step loop. `Err(error)` stores `error.to_string()` as the skip message and
skips the loop; `Ok(())` proceeds. The existing skip handler records the
report, applies `fail_on_skipped` and `@allow_skipped`, and returns from the
test. With no executed step, the diagnostics bypassed-step list starts at the
first step. When a harness adapter is configured, the predicate is evaluated
before `HarnessAdapter::run`, so a rejected scenario never constructs the
adapter; the skip is still recorded through the same generated handler, which
is emitted in the test body for that branch.

`StepError` gains `Skipped { message: Option<String> }`, and
`rstest_bdd::skipped(reason)` returns `Err(StepError::Skipped { .. })` typed as
`StepResult<T>`. A new hidden `StepSkipProbe` recognizes `Result<T, StepError>`
by type identity through inherent-method precedence, so the wrapper maps the
variant to `StepExecution::Skipped` without matching on `Any` and without a
runtime downcast. The same probe handles the `result` hint and the unhinted
dispatch path, and the mapping lives in the shared wrapper emission, so
`#[scenario]`, `scenarios!` and the parser-neutral runner behave identically.
Generated wrappers classify through the hygienic `__rstest_bdd_skip_payload!`
macro, whose probe methods take `self` by value. The inherent method wins for a
skip even under a caller blanket trait; for non-skip shapes a caller blanket
trait makes method resolution ambiguous at compile time rather than silently
classifying the value.

## Rationale

The type-identity probe extends the method-resolution pattern already recorded
in ADR-0019. Its inherent implementation applies only to the concrete
`Result<T, StepError>` shape, and a blanket trait returns "not a skip" for
every other return type. This distinguishes the marker at compile time and
leaves error types with borrowed data usable, which a `Box<dyn Error>` downcast
would forbid.

Restricting `skipped` to `StepResult<T>` keeps the contract honest. A generic
`E: From<SkipReason>` constructor would compile for custom error enums that the
wrapper cannot recognize, silently turning a requested skip into a failure.
Authoring a custom error type remains possible; such a step simply cannot use
the marker.

The precondition is a separate route rather than a special step because it must
run before any step executes. It is evaluated before the generated fixture
prelude, so a rejected predicate records a skip even when a fixture would
return an error; a passing predicate leaves the fixture error to propagate. An
outer `rstest` attribute may still prepare its own arguments first. A predicate
taking no arguments is enough for the commonest case, an environment or
credentials gate.

## Consequences

- A scenario skipped by either route records `ScenarioStatus::Skipped` with
  the same `allow_skipped` and `forced_failure` semantics as `skip!`.
- `fail_on_skipped` still panics after recording the skip, so it can terminate
  an abort build. That is the intended failure, not a regression.
- `skip!` documentation must state the unwinding requirement and point at the
  two routes.
- Diagnostics report every step of a precondition-skipped scenario as
  bypassed.
- Steps with custom error types cannot return the marker; the users' guide
  documents the `StepResult` requirement.
- An abort-profile test lane is part of the verification, because a
  regression to unwinding would abort rather than fail an assertion.

## Alternatives considered

- **Return an error from `skip!` and change its type to `Result`.** Rejected:
  the macro is used where only a divergent expression type-checks.
- **Reserve a sentinel `Display` prefix and parse it back.** Rejected: it
  makes user text part of the control protocol and breaks on message changes.
- **Downcast `Box<dyn Error + Send + Sync>` to a marker type.** Rejected: it
  adds `'static` and `Send` bounds to step errors and excludes borrowed error
  types.
- **Make `skip_unless` a tag such as `@requires_env(NAME)`.** Rejected for this
  change: tags cannot call arbitrary Rust predicates, and the attribute path
  composes with existing functions and test doubles.
- **Run the whole workspace suite under `panic = "abort"`.** Rejected: the
  suite contains legitimate `#[should_panic]` and `catch_unwind` tests. A
  dedicated test binary proves the guarantee without changing the default.

## References

- Issue #941: skip scenarios without unwinding.[^1]
- ADR-0019: type-directed step-return classification.[^2]
- Cranelift unwinding support.[^3]

[^1]: <https://github.com/leynos/rstest-bdd/issues/941>
[^2]: [ADR-0019](adr-0019-type-directed-step-return-classification.md)
[^3]: <https://github.com/rust-lang/rustc_codegen_cranelift/issues/1567>
