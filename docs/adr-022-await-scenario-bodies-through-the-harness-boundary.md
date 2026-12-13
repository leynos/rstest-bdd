# Architectural decision record (ADR) 022: await scenario bodies through the harness boundary

## Status

Accepted (2026-12-04): a scenario runner carries one async scenario body, a
harness chooses between a blocking and an awaited way of driving it, and
`TokioHarness` awaits it, so an `async fn` step that suspends is polled until
it completes.

## Date

2026-12-04.

## Context and problem statement

Native async step execution exists: an `async fn` scenario awaits each step
through `execute_step_async`, and a step that suspends is resumed in the
ordinary way. A harness-driven scenario could not reach that path. The harness
boundary accepted only a synchronous closure, so the generated code called each
async step through its synchronous wrapper. Inside a harness that had already
started a Tokio runtime, that wrapper could not block on the runtime a second
time. It polled the step's future once and reported `Pending` as an error.

The result was that a step succeeded or failed according to whether its future
happened to be ready on the first poll. A step that awaited a timer, a channel,
a socket, or a spawned task failed. Issue 820 records the effect on a
downstream consumer: `runtime = "tokio-current-thread"` had awaited steps to
completion before it became an alias for `TokioHarness`, so upgrading broke
scenarios whose steps performed ordinary socket I/O, and the diagnostic
recommended the very argument that no longer worked.

The question is how a harness that owns an async runtime can drive the native
async step path, without changing what a harness that owns no runtime does, and
without breaking an existing `HarnessAdapter` implementation.

## Decision drivers

- `Pending` is ordinary future protocol. A step must not fail because it
  suspended.
- The native async step path must stay authoritative. A second mechanism for
  completing async steps would have to reproduce its skip, panic, error, and
  fixture behaviour, and would drift from it.
- A harness with no async runtime, such as `StdHarness` or `GpuiHarness`, must
  keep working unchanged, including its per-step Tokio fallback for async steps.
- The change must be additive. The v0.6.1 hardening line forbids removing an
  existing harness surface, and third-party adapters implement
  `HarnessAdapter::run` today.
- The harness must not become responsible for tasks the scenario detached.
  Their lifetime is a separate contract.

## Options considered

### Option A: block on the active runtime from the synchronous wrapper

Make the synchronous wrapper drive the step to completion when a runtime is
already active, for example with `block_in_place` or a nested runtime. Tokio
rejects a nested `block_on` on a current-thread runtime, and `block_in_place`
requires the multi-threaded runtime that `TokioHarness` deliberately does not
use. A handwritten poll loop would spin without ever yielding to the runtime's
drivers, so a timer or socket would never become ready. Rejected.

### Option B: drain the `LocalSet` after the scenario

Keep the synchronous closure and run the runtime to quiescence afterwards. This
does not help a step that awaits its own work, because the step has already
failed by then. It also makes the harness wait for every detached task, which
turns a scenario that legitimately leaves a background task running into a test
that hangs. Rejected.

### Option C: an async variant of the harness trait

Add a second trait, or a second method on `HarnessAdapter`, that receives an
async runner. The macro expands before types are known, so it cannot ask
whether a user-supplied harness implements the async form. Selecting it would
need either path-based recognition, which a third-party async harness could not
opt into, or a new macro argument. Generating both a synchronous and an async
runner would compile the user's scenario block twice. Rejected for now; the v1
trait surface remains the subject of roadmap item 12.2.6.

### Option D: one async body, driven as the harness chooses

Generate the scenario body once, in async form, and let the request offer two
ways to drive it. The harness calls `run` to drive the body on the current
thread, or awaits `run_async` on its own executor. The runner tells the body
which was chosen, and the body dispatches each step accordingly: through the
synchronous handler when driven by `run`, and through the native async handler
when awaited.

| Topic                              | A: block in wrapper | B: drain after | C: async trait   | D: one async body |
| ---------------------------------- | ------------------- | -------------- | ---------------- | ----------------- |
| Awaited step completes             | No                  | No             | Yes              | Yes               |
| Native async path is authoritative | No                  | No             | Yes              | Yes               |
| Detached tasks left alone          | Yes                 | No             | Yes              | Yes               |
| Existing adapters keep compiling   | Yes                 | Yes            | Depends on shape | Yes               |
| Third-party async harness can opt  | Not applicable      | Not applicable | Not by path      | Yes               |

_Table 1: How each option meets the decision drivers._

## Decision outcome

Option D is adopted.

`ScenarioRunner` gains a second constructor, `new_async`, which takes a closure
from the harness context and a `RunMode` to a future. `ScenarioRunner` and
`ScenarioRunRequest` each gain `run_async`, an `async fn` that yields the
scenario's value. The existing `new`, `run`, and unit-context helpers are
unchanged, and `HarnessAdapter::run` keeps its signature.

`RunMode` has two values. `Blocking` means that no executor is driving the
body, so it must complete without suspending. `Async` means that the harness
awaits the body, so it may suspend. A harness never constructs a `RunMode`: it
selects one by the method it calls.

The scenario macros generate the body with `new_async` for every harness-driven
scenario. The generated step executor reads the mode. Under `Async` it awaits
`execute_step_async`; under `Blocking` it calls `execute_step`, whose
synchronous handlers never suspend. The scenario function's own block stays
inside a synchronous closure, so a scenario declared without `async` still
cannot use `.await`.

`TokioHarness` awaits `run_async` inside its `LocalSet`. It keeps the single
`yield_now` tick it already performed after the body returns, and adds no drain.
`StdHarness` and `GpuiHarness` keep calling `run`.

`run` polls an async body once. Under `Blocking` the generated body cannot
suspend, so one poll completes it. A handwritten async body that suspends
anyway makes `run` panic with a message naming `run_async`. The alternative is
to park the thread, and nothing would wake it when the wake-up depends on a
runtime that the same thread is supposed to be driving.

## Known risks and limitations

- The synchronous step wrapper keeps its single-poll behaviour for the case it
  cannot avoid: a step called synchronously while a Tokio runtime is already
  active. A third-party harness that starts a runtime and then calls `run`
  still reaches it. The diagnostic now says so and names the remedy, which is
  to await `run_async`.
- `RunMode` is a closed enum. Adding a value later is a breaking change for a
  handwritten body that matches on it exhaustively. `RunMode::is_async` is the
  forward-compatible query, and generated code uses it.
- The scenario body future is not `Send`. It borrows fixtures and the step
  context across suspension points, so a harness must await it on the thread
  that created the request. A current-thread runtime with a `LocalSet` meets
  this; a work-stealing executor that moves the future does not.
- Combining `harness` with an `async fn` scenario function is still rejected.
  The scenario body is asynchronous now, so lifting that rule is possible, but
  it changes which test attributes the macro emits and is left to roadmap item
  12.2.6.
- Cancellation is handled only as far as reporting. A harness that drops the
  future returned by `run_async` before it completes abandons the scenario at a
  suspension point: fixtures are dropped and no later step runs. The generated
  body reports completion as its last act, and the scenario's report guard
  records a pass only after that, so an abandoned scenario is not recorded as
  passed. It is not recorded as failed either, and `HarnessError` has no
  variant for cancellation; both are left to roadmap item 12.2.6.

## Architectural rationale

The harness boundary is a driven port: the generated scenario is the
application core, and a harness is an adapter that supplies an execution
environment. Option D keeps that direction. The core states what it needs,
which is to be driven, and offers two ways to do it; the adapter chooses
according to what it owns. No adapter is recognized by name, and the core gains
no dependency on Tokio.

Writing the body once is what keeps the native async path authoritative. The
harness-driven and native scenarios call the same `execute_step_async`, so
their skip, panic, error, and fixture behaviour agree by construction, and a
parity suite compares the two.

## References

- Issue 820: support multi-poll async steps in harness-driven Tokio scenarios.
- [ADR 007: harness context injection](adr-007-harness-context-injection.md)
- [ADR 005: harness adapter crates][adr-005-harness]
- `docs/rstest-bdd-design.md` §§2.7.3 and 2.7.5.
- `docs/roadmap.md` items 11.2.6 and 12.2.6.

[adr-005-harness]: adr-005-harness-adapter-crates-for-framework-specific-test-integration.md
