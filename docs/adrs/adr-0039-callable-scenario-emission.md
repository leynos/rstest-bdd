# Architectural decision record (ADR) 0039: callable scenario emission for doctests

## Status

Accepted (2026-12-08): let `#[scenario(..., attributes = [])]` emit a plain
synchronous function that reuses the scenario runner, so a rustdoc doctest can
call the generated binding. Every other declaration keeps its test attributes.

## Date

2026-12-08.

## Context and problem statement

ADR-0008 makes `attributes = ...` the explicit selector for generated test
attributes. Every resolved policy includes `#[rstest::rstest]`, and the
generator falls back to that attribute when the resolved list is empty.
`rstest` then emits `#[test]`.

Rustdoc removes `#[test]` items from a doctest crate. A crate that publishes a
`#[scenario]` example in Markdown therefore cannot execute the example through
its generated binding. Calling the annotated function is a compile error
because the function is compiled only in test builds. Documentation style
guides that require examples to be loaded from published text and executed by
the suite are unsatisfiable for `#[scenario]`.

The decision is whether to change the public attribute-policy surface, emit a
companion function, or add an explicit opt-in that selects callable emission.

## Decision drivers

- Keep the generated binding in the example: the point of publishing a
  `#[scenario]` example is that the macro-generated function runs.
- Preserve every existing declaration's test behaviour, including the
  ADR-0008 precedence chain and the `TestAttributeHint` enum.
- Reuse the existing runner, step executor, harness delegation, fixture
  context, reporting guard, and return contract rather than document a second
  execution mechanism.
- Keep the callable contract honest about what it can support.
- Diagnose unsupported configurations before fixture extraction and before any
  native warning, following ADR-0029's single-channel rule.

## Decision outcome

`attributes = []` is a third parser state, distinct from omission and from a
policy path. It selects callable emission only on `#[scenario]`. Callable
emission:

- emits no generated test attribute and no `#[rstest::rstest]`;
- applies no GPUI return adaptation, because a direct caller can consume a
  `Result`;
- keeps feature tracking, selector and tag handling, step scope and
  validation, harness API resolution and trait assertions, runtime reporting,
  and the unit or fallible return contract.

Callable scenarios are synchronous, parameterless, and row-free. The macro
rejects an `async fn`, any function parameter (including an `rstest` fixture),
a selected `Examples` table, and attributes that need a test wrapper (`test`,
`test_case`, `tokio::test`, `gpui::test`, `rstest`, `rstest::rstest`,
`test_attr`, `case`, `should_panic`, and `ignore`). Ordinary source attributes
such as `cfg` and `doc` are preserved. A conditional attribute that expands to
a test attribute cannot be evaluated by a procedural macro; the users' guide
asks callers to avoid that shape.

Policy diagnostics keep reporting unreadable manifests and non-canonical
harness paths for callable expansions. Findings that reason about an inferred
or required test attribute are suppressed: the empty list is an explicit
decision to emit none, so the claim would be false.

`scenarios!` keeps its existing test path and does not accept the empty list.

A canonical Markdown example inside the `rstest-bdd` crate is included under
`cfg(doctest)`. It defines a local harness and steps, calls the generated
function by name, and asserts an externally observable effect. The example also
proves that harness context is shared between steps.

## Rationale

An explicit empty list is visible to the macro, keeps the annotated name
callable, and follows ADR-0008's rule that explicit attribute selection
overrides inferred defaults. It avoids changing the public `TestAttributeHint`
enum or asking a procedural macro to evaluate caller trait code.

A companion entry point would also work, but it adds a second name to every
scenario and leaves the documented name as a test item. The opt-in keeps the
published binding itself in the loop.

Supporting only synchronous, parameterless, row-free scenarios covers the
reported doctest without inventing calling conventions for executors, fixture
supply, or outline row selection. Those remain with the existing test
machinery, and the diagnostics say so.

## Options considered

### Extend `TestAttributeHint` with a `None` variant

Rejected. That enum is a shared policy type re-exported by the runtime crate,
and the macro cannot evaluate a caller's `AttributePolicy` return value. A new
variant would widen a public enum for a macro-selection concern without
removing the impossibility of evaluating third-party policy code.

### Emit a companion entry point

Rejected as the primary mechanism. It would keep the generated body callable,
but every scenario would grow a second emitted item, and the published
`#[scenario]` name would still be compiled out of the doctest. The explicit
empty list is smaller and keeps the documented name meaningful.

### Document an integration-test workaround

Rejected. The issue records that the workaround duplicates macro internals in
documentation and still does not exercise the generated binding. It does not
satisfy the requirement that the published example itself runs.

## Consequences

- The users' guide and `#[scenario]` API documentation must state the callable
  restrictions and the conditional-attribute limitation.
- The language-server scenario-binding parser must accept and discard the empty
  list for `#[scenario]`; otherwise indexing reports a spurious malformed
  binding.
- A doctest regression must fail if the call is removed or the generated
  function becomes a test item.
- `scenarios!` and every omitted or policy-path `#[scenario]` keep their
  current behaviour, so no migration is required.

## Related records

- ADR-0008: harness-led attribute-policy defaults.
- ADR-0010: feature-file change detection, retained by callable emission.
- ADR-0029: evidence-based harness and policy diagnostics, whose channel and
  ownership rules this change preserves.
