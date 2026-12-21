# Architectural decision record (ADR) 0007: harness context injection mechanism

## Status

Accepted (2026-03-03): Adopt an associated `Context` type on `HarnessAdapter`
and thread it through `ScenarioRunRequest` and `ScenarioRunner`.

Amended by [ADR-0041](adr-0041-typed-harness-context-extractors.md)
(2026-12-08).

## Date

2026-03-03.

## Context and problem statement

At the time of this ADR, `HarnessAdapter::run` received
`ScenarioRunRequest<'_, T>` where the runner was `FnOnce() -> T`. That closure
was opaque to the harness. A harness could observe metadata, but it could not
provide framework-owned resources to scenario execution in a typed way.

This blocks framework integrations that need to supply runtime resources at the
harness boundary, such as GPUI's `TestAppContext` or Bevy's `bevy::ecs::World`.

## Decision drivers

- Enable typed context handoff from harness to scenario runner.
- Keep framework-specific crates opt-in (ADR-0027).
- Avoid hidden global state and improve deterministic behaviour.
- Keep migration cost manageable for existing `StdHarness` and `TokioHarness`.
- Preserve a small, stable core trait surface for third-party harnesses.

## Options considered

### Option A: thread-local convention

Use a thread-local slot for harness context. Harnesses would set TLS before
calling `request.run()` and clear it after.

Pros:

- Minimal API changes.
- Works with existing closure signatures.

Cons:

- Hidden coupling and implicit global state.
- Fragile in nested harness calls and harder to reason about in tests.
- Poor fit for deterministic, explicit fixture injection design.

### Option B: associated `Context` type on `HarnessAdapter` (selected)

Add an associated `Context` type and make runner/request generic over context:

```rust,no_run
pub trait HarnessAdapter {
    type Context;

    fn run<T>(
        &self,
        request: ScenarioRunRequest<'_, Self::Context, T>,
    ) -> HarnessResult<T>;
}
```

Pros:

- Explicit, typed contract between harness and runner.
- No thread-local state.
- Fits GPUI and Bevy equally: each harness chooses its own context type.
- Keeps framework dependencies out of core crates.

Cons:

- Breaking trait API change.
- Requires migration across harness implementations and macro code generation.

### Option C: `StepContext` extension trait

Define an extension trait over runtime `StepContext` for harness injection.

Pros:

- Injection-oriented API at the runtime boundary.

Cons:

- Couples harness abstraction to runtime storage internals.
- Complicates crate boundaries introduced by ADR-0027.
- Reduces flexibility for harnesses that do not map 1:1 to `StepContext`
  semantics.

| Topic                     | Option A      | Option B | Option C       |
| ------------------------- | ------------- | -------- | -------------- |
| Type safety               | Low           | High     | Medium         |
| Hidden global state       | High          | None     | None           |
| ADR-0027 layering fit     | Medium        | High     | Low            |
| GPUI + Bevy portability   | Medium        | High     | Medium         |
| Migration complexity      | Low           | Medium   | Medium to high |
| Long-term maintainability | Low to medium | High     | Medium         |

_Table 1: Trade-offs between fixture-injection approaches._

## Decision outcome / proposed direction

Adopt Option B.

The harness contract is now:

- `HarnessAdapter` defines `type Context`.
- `ScenarioRunner<'a, C, T>` wraps `FnOnce(C) -> T`.
- `ScenarioRunRequest<'a, C, T>` threads `C` through request execution.
- `StdHarness` and `TokioHarness` use `Context = ()` with
  `StdScenarioRunRequest<'a, T>` and call `request.run_without_context()`,
  returning `Ok(...)` on success and reserving `HarnessError` for harness-level
  infrastructure failures.

Macro-generated harness delegation now builds a runner closure that accepts the
harness context type:

```rust,no_run
# use rstest_bdd_harness::{HarnessAdapter, ScenarioRunRequest, ScenarioRunner};
# fn demo<H: HarnessAdapter>(request: ScenarioRunRequest<'_, H::Context, ()>) {
let _runner = ScenarioRunner::new(
    move |_harness_context: <H as HarnessAdapter>::Context| {
        // scenario runtime body
    },
);
# let _ = request;
# }
```

This establishes the typed handoff point required by GPUI and Bevy adapters,
while keeping framework-specific conventions in opt-in harness crates.

## Migration plan

1. Phase 1: core trait and runtime threading.
   Goal: establish an explicit typed context contract at the harness boundary.
   Deliverables:
   - Add `type Context` to `HarnessAdapter`.
   - Thread context generics through `ScenarioRunner` and
     `ScenarioRunRequest`.
   - Update core harness tests to cover context propagation and metadata
     invariants.

2. Phase 2: harness and macro migration.
   Goal: migrate built-in adapters and generated code to the new contract.
   Deliverables:
   - Update `StdHarness` and `TokioHarness` to set `Context = ()` and call
     unit-context helpers.
   - Update macro code generation to emit runner closures that accept the
     harness context argument.
   - Validate trybuild coverage for generated harness wrappers.

3. Phase 3: downstream adoption and documentation.
   Goal: make migration requirements explicit for third-party harness authors.
   Deliverables:
   - Document migration guidance for custom harness crates (`type Context`,
     runner constructor, and request execution updates).
   - Record the decision and rollout details in roadmap and user-facing docs.

## Phase 2 convention: StepContext mapping

Harness-backed scenario generation maps `HarnessAdapter::Context` into
`StepContext` using the reserved fixture key `rstest_bdd_harness_context`.

- Step functions consume harness context with
  `#[from(rstest_bdd_harness_context)]`.
- Type-safe extraction is preserved by reusing fixture borrowing and runtime
  downcasting already used for scenario fixtures.

We considered introducing a dedicated `StepContext` extension trait for this
mapping. We chose explicit helper methods on `StepContext` instead
(`insert_harness_context` and `insert_owned_harness_context`) because they keep
the integration path local to existing context APIs and reduce codegen
indirection.

### Harness-context wrapper contract

`StepContext` exposes a fixed set of thin wrappers that hard-code the reserved
`RSTEST_BDD_HARNESS_CONTEXT_FIXTURE` key over the generic fixture API. They are
deliberate API surface, not dead code, and divide into two roles:

| Wrapper                                                 | Role                                                                                                                                                                                                  |
| ------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `insert_owned_harness_context`                          | **Required by codegen.** Emitted by macro-generated harness scenarios (`codegen/scenario/runtime/harness.rs`), which wrap `HarnessAdapter::Context` in an owned cell, so steps can borrow it mutably. |
| `insert_harness_context`                                | Insert-side counterpart for adapters that keep ownership of their context and share it by reference.                                                                                                  |
| `borrow_harness_context` / `borrow_harness_context_mut` | The supported typed read/write accessors for context stored by the owned insert path.                                                                                                                 |
| `harness_context`                                       | Typed accessor for the shared-reference insert path (returns `None` for owned entries).                                                                                                               |

Collapsing these onto the generic API
(`ctx.get(RSTEST_BDD_HARNESS_CONTEXT_FIXTURE)` and friends) was considered and
rejected: the reserved key would then be repeated at every call-site, including
inside generated code, and the typed pairing between the insert and borrow
sides would no longer be discoverable from the API surface.

The wrapper set is intentionally closed. New generic fixture-access patterns on
`StepContext` must **not** gain a matching `*_harness_context` wrapper by
default; add one only when macro-generated code or the documented
step-authoring path needs it, and record the addition here.

## Goals and non-goals

### Goals

- Provide an explicit, typed fixture-injection mechanism at the harness
  boundary.
- Keep the core harness crate framework-agnostic and dependency-light.
- Support both GPUI and Bevy adapter designs.

### Non-goals

- Define framework-specific fixture-name mappings beyond the reserved harness
  context fixture key.
- Implement GPUI or Bevy adapters in this phase.
- Replace `StepContext` internals.

## Known risks and limitations

- This is a source-breaking API for custom harnesses.
- Harness crates still need framework-specific conventions for mapping context
  values to step-facing fixtures.

## Architectural rationale

Associated context keeps the contract explicit and local, avoids global state,
and preserves ADR-0027's crate boundary strategy. It provides a minimal core
API that can host multiple framework integrations without hard-coding framework
semantics into the runtime or macro crates.

## Addendum (2026-08-17): `#[harness_context]` marker and shared key definition

The reserved fixture key gained a readable marker spelling, delivered under
roadmap 11.2.1. A step may now request the harness context with
`#[harness_context] ctx: &T` instead of spelling `rstest_bdd_harness_context`
by hand:

```rust,no_run
#[when("the app spawns one entity")]
fn app_spawns_one_entity(#[harness_context] world: &mut bevy::ecs::world::World) {
    world.spawn_empty();
}
```

The key itself is unchanged and remains the wire format between generated
scenario code and generated step wrappers. `#[harness_context]` desugars to a
fixture bound under the same reserved key, so the two spellings produce
byte-identical generated wrapper code and can coexist. The legacy
`#[from(rstest_bdd_harness_context)]` form is retained without deprecation; it
is the standing back-compatibility evidence that the old contract still works.

The canonical definition moved to `rstest-bdd-policy` as
`HARNESS_CONTEXT_FIXTURE` to break the proc-macro dependency cycle: the macro
crate must synthesize the key when expanding `#[harness_context]`, and it may
not depend on the runtime crate. `rstest-bdd` re-exports the constant as the
pre-existing `RSTEST_BDD_HARNESS_CONTEXT_FIXTURE`, so no public item changed
name, type, or value.

The marker takes no arguments, may appear once per parameter, and cannot be
combined with `#[from]`, `#[datatable]`, or `#[step_args]`; those combinations
produce targeted compile-time diagnostics rather than a bare
`cannot find attribute` error.

## Amendments

### 2026-12-08: typed extractors over the same key (ADR-0041)

The reserved key, its storage, and its re-export are unchanged. Steps may now
request the context through `Harness<T>` or `HarnessMut<T>`, whose generated
wrappers acquire the same ADR-0012 guard as a marker `&T` or `&mut T` and then
construct the view through a sealed trait. The `#[harness_context]` marker and
the two legacy spellings keep compiling and keep their meaning for references
and ordinary types, with the owned lookalike boundary dated 2026-12-19 below;
the v1 spelling set is `Harness<T>`, `HarnessMut<T>`, and the marker, and the
other two spellings are proposed for deprecation in roadmap 12.2.9.

A step whose harness borrows can never all be held at once is now a compile
error for every spelling, decided by a kernel verified with Verus (ADR-0041).
The check covers only the reserved key. Run-time missing-harness wording still
names the key; roadmap 12.2.8 tracks harness-aware wording.

### 2026-12-19: owned lookalike compatibility boundary (ADR-0041)

The marker and the two legacy spellings keep their legacy meaning on references
and ordinary types. An owned foreign type whose final path segment is `Harness`
or `HarnessMut` is claimed by the extractor stage even with a reserved-key
spelling; references keep deferring, and the owned migration uses a
non-extractor-shaped alias. See ADR-0041's 2026-12-19 amendment and ExecPlan
D40.
