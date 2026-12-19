# Architectural decision record (ADR) 0040: typed harness-context extractors

## Status

Accepted (2026-12-08): `Harness<T>` and `HarnessMut<T>` name the harness
context in a step parameter's type, and a verified kernel rejects
harness-borrow conflicts at compile time.

Amended (2026-12-19): an owned foreign lookalike type ending in `Harness` or
`HarnessMut` is claimed by the extractor stage even with a reserved-key
spelling; the reference forms keep the legacy meaning (D35) and the owned
migration uses a non-extractor-shaped alias (D40). See
[Amendments](#amendments).

## Date

2026-12-08.

## Context and problem statement

ADR-0007 stores the scenario harness's context under the reserved fixture key
`rstest_bdd_harness_context`. Step authors reach it in three spellings: a
parameter named after the key, `#[from(rstest_bdd_harness_context)]`, and the
`#[harness_context]` marker added by roadmap 11.2.1. All three spell a request
that the type system cannot see, and a step that asks for the context twice in
incompatible ways compiles but fails on every run with a misleading "missing
fixture" error.

Roadmap 12.2.1 asks for typed extractors that hide the reserved key, with the
finish line "macro tests cover `Harness<T>`, `HarnessMut<T>`, and the marker
path without user-visible reserved-key spelling".

## Decision drivers

- Make the request visible in the parameter type, as axum handlers and Bevy
  systems do with `Res`/`ResMut`.
- Keep the v0.6.0 spellings working without warnings in this item (ADR-0007's
  wire format is unchanged).
- Step functions must stay directly unit-testable without a scenario.
- Ordinary extractor steps must be lint-clean under `clippy::pedantic` and
  `rust_2018_idioms`, with no suppressions.
- A signature whose harness borrows can never all be held must fail at compile
  time, for every spelling of the request.
- The decision procedure must be small, pure, and machine-checked for every
  finite parameter sequence.

## Decision outcome

The v1 spelling set is `Harness<T>`, `HarnessMut<T>`, and `#[harness_context]`.

`Harness<'a, T>` is a `Copy` view over `&'a T`; `HarnessMut<'a, T>` is a view
over `&'a mut T`. Neither wraps the adapter. The generated wrapper acquires the
same ADR-0012 guard it already acquires for a marker `&T` or `&mut T`,
including the `&'static T` fallback, and then constructs the view through a
sealed `HarnessView` trait. A step that takes `Harness<T>` is therefore called
from a unit test as `Harness::new(&ctx)`, and the guard's lifetime remains the
wrapper's block.

Recognition is syntactic, because a procedural macro sees tokens: a path type
with no qualified self whose final segment is exactly `Harness` or `HarnessMut`
and whose angle-bracketed arguments are one context type and at most one outer
lifetime. Aliases and renamed imports are not recognized. A foreign type that
merely looks like an extractor fails to compile through the sealed trait's
`on_unimplemented` diagnostic, which names the `#[from(..)]` opt-out.

A bare `#[from]` or `#[from(other_name)]` opts out: the parameter stays on the
ordinary pipeline, so it binds a step-pattern placeholder when the requested
name matches one, and is an ordinary fixture otherwise, as `#[from]` means
everywhere else. `#[harness_context]`, `#[step_args]`, `#[datatable]`,
`#[from(rstest_bdd_harness_context)]`, an extractor behind a reference, a
placeholder binding, the reserved parameter names `datatable` and `docstring`,
an explicit `'static` outer lifetime, any non-`'static` lifetime (named or
`'_`) in the context type, and an unsized context are targeted compile errors.
The macro inserts `'_` when the outer lifetime is elided, and rewrites nothing
else in the author's signature; the wrapper always uses `'_` because it cannot
name the author's lifetimes.

For classification precedence, the extractor stage runs before `#[step_args]`
and before the placeholder short-circuit, gated on the extractor shape and the
absence of an opt-out. Every other parameter follows exactly the previous
pipeline. `_` is admitted only for extractor parameters; several are allowed.
The whole argument list is then checked by the borrow-compatibility kernel.

### The borrow-compatibility kernel

`first_harness_conflict(&[Option<HarnessAccess>]) -> Option<BorrowConflict>` is
a single forward scan. It accepts a signature iff it holds at most one
exclusive harness borrow and no shared borrow alongside it. On failure it
reports the earliest incompatible parameter and the first harness request it
conflicts with. `check_harness_borrows` projects classified arguments to that
slice, calls the kernel, and spans the diagnostic at the reported parameter.
The check covers every harness-context spelling and only the reserved key;
generalizing it to every fixture key is a proposed follow-up.

### Verification

The production kernel file is the verified unit. `verus/harness_borrow/main.rs`
imports it with `#[path]`; specifications are attributes gated on
`cfg(verus_keep_ghost)` and erased by ordinary builds. Verus proves, for every
finite sequence of requests:

- T1: the modelled `RefCell` fold succeeds exactly when the counting rule
  accepts the sequence, and its final state reports the counts.
- T2: a failing prefix makes every extension fail, so the earliest failing
  index is unique; the contract's reported request is that index.
- T3: ordinary parameters are neutral. Removing them preserves compatibility,
  and inserting one shifts the reported request by exactly one when the
  insertion precedes it.
- T4: the production decision accepts exactly the compatible sequences.
- T5: the reported conflict is the earliest incompatible parameter, names the
  first harness request as its witness, and the pair is itself incompatible.

Six committed negative controls each replace one item and are rejected: N0 is a
vacuity probe, N1 makes the count rule permissive, N2 compares only adjacent
parameters, N3 accepts a second exclusive request, N4 reports the most recent
witness, and N5 makes an exclusive transition succeed while readers are held.
Each reports exactly one failing function, located by
`prover-tools verus analyse-log --expect-failure`. A trust audit over every
proof root reports zero trusted items; it refuses wildcard imports, so the
proof imports each vstd name explicitly, and the kernel declares its two data
types once per configuration branch rather than using
`external_type_specification`, which the audit treats as trust. A bridge script
compares the branches mechanically.

### Production/model correspondence

| Kernel branch                                             | Model transition             | Evidence                |
| --------------------------------------------------------- | ---------------------------- | ----------------------- |
| `None`                                                    | state unchanged              | T1, T3, kernel contract |
| `Shared` with no writer                                   | readers + 1                  | T1, T4, kernel contract |
| `Shared` with writer or exclusive seen                    | failure                      | T1, T4, T5, N1          |
| `Exclusive` with no readers or writer                     | writer set                   | T1, T4, kernel contract |
| `Exclusive` with readers or writer, or a second exclusive | failure                      | T1, T4, T5, N3, N5      |
| conflict at request `i`                                   | first failing prefix `i + 1` | T2, T5, N2              |
| `earlier = j`                                             | first harness request        | T5, N4                  |

## Rationale

`Copy` views over references satisfy the lint posture without suppressions,
because `clippy::needless_pass_by_value` ignores `Copy` types, and they reuse
the marker's guard code and `&'static T` fallback, so the two spellings are
equivalent by construction. A guard-holding newtype would be linted; an owned
clone would require `Context: Clone`; a fully trait-directed design cannot
choose the fixture key at expansion time.

Reporting the written extractor type (`Harness<'_, Ctx>`) from both the
pre-validation metadata and the wrapper points authors back to their own code.
Run-time `.ftl` wording is deliberately unchanged: changing it touches every
locale and the public `StepError` enum, so a harness-aware wording item is
proposed separately.

The proof is justified because the kernel is pure, consequential, and
tractable. The syntactic classification and code generation that Verus cannot
reach stay covered by tables, snapshots, compile tests, and behavioural tests;
the proof and the tests partition the obligations rather than duplicating them.
Trusted assumptions are named in the ExecPlan (TA1–TA10) and evidenced outside
the proof.

## Consequences

- New steps can write `Harness<T>`/`HarnessMut<T>`; the marker and the two
  legacy spellings keep compiling and keep their meaning.
- A signature with conflicting harness borrows is now a compile error. Such a
  step failed on every run before, so no working scenario changes.
- The prelude gains `Harness` and `HarnessMut`; the crate root exports them
  beside `FixtureRef`.
- `Harness`/`HarnessMut` keep `?Sized` for direct construction, but step macros
  support only sized `T: Any` contexts, because the context is `Box<dyn Any>`.
- Alias and renamed-import spellings are not recognized; the users' guide says
  so and points at `#[from(..)]`.
- Roadmap 12.2.4 may drop the `'static` restriction the same way the runtime
  context storage does. Roadmap 12.2.6 may discuss views held across `.await`.
- Proposed follow-ups: harness-aware run-time diagnostics; deprecating the
  parameter-named and `#[from(rstest_bdd_harness_context)]` spellings;
  generalizing the borrow-conflict check to every fixture key.

## Alternatives considered

- Guard newtypes (`Harness<'a, T>` around `FixtureRef`): rejected because the
  lint posture would require a suppression and the suggested `&Harness<T>` form
  is itself an error.
- Type aliases of `FixtureRef`: leak the guard type into diagnostics and
  cannot be told apart from other guards by a sealed trait.
- Automatic injection by type alone: the macro cannot know which harness a
  step runs under, and a run-time fallback would silently change meaning when a
  same-typed fixture appears.
- A permissive count rule (`X <= 1`): rejected by negative control N1.
- Bounded enumeration instead of a proof: rejected because an arbitrary
  implementation of the decision can fail only on long inputs.

## References

- ADR-0007: harness context injection and the reserved fixture key.
- ADR-0012: guard-based `StepContext` borrowing.
- ADR-0019: syntactic classification backed by a type-checked contract.
- ADR-0029: scenario-level harness and policy diagnostics.
- ExecPlan `docs/execplans/12-2-1-typed-harness-extractor-steps-annotations.md`.
- `docs/rstest-bdd-design.md` §2.7.6.5.

## Amendments

### 2026-12-19: owned lookalike compatibility boundary (D40)

The Consequences section above says the marker and the two legacy spellings
keep compiling and keep their meaning. That promise is preserved for reference
types, where reserved-key spellings defer to the legacy classifiers (D35), and
for ordinary owned types. It has one recorded exception: because recognition is
syntactic, an owned foreign type whose final path segment is `Harness` or
`HarnessMut` is claimed by the extractor stage even when written with
`#[harness_context]`, `#[from(rstest_bdd_harness_context)]`, or the reserved
parameter name. The two attribute spellings report the extractor-combination
diagnostics, and the parameter-named spelling is an extractor request that
fails the sealed `HarnessView` bound for a foreign type. The migration is to
alias the foreign type so its final segment is not `Harness` or `HarnessMut`,
or to use a `Harness`/`HarnessMut` view; a bare `#[from]` or
`#[from(fixture_name)]` opt-out remains available for an ordinary fixture. The
decision is recorded in the ExecPlan as D40 and documented in the v0.7.0
migration guide.
