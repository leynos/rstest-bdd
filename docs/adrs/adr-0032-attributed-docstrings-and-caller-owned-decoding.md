# Architectural decision record (ADR) 0032: Attributed DocStrings and caller-owned decoding

## Status

Accepted. The design and roadmap pull request records the chosen direction;
acceptance changes no released API by itself. Implementation is tracked by
[issue #1017](https://github.com/leynos/rstest-bdd/issues/1017) and lands in a
coordinated breaking release after the current v0.7.0 line, not within v0.7.0
itself. The compatibility boundary ratified with this decision preserves
`docstring: String` step bindings, the body-only `StepInvocation` builders and
accessors, and the existing bare-body whitespace and boundary-newline contract.
It replaces the low-level optional DocString argument with
`Option<DocStringRef>` across `StepFn`, `AsyncStepFn`, `StepDoc`,
`StepExecutionRequest`, the registry handler fields, the `step!` macro's
auto-async wrapper, `sync_to_async`, and generated macro wrappers in one
workspace-wide migration.

## Date

2026-12-08.

## Context and problem statement

Gherkin permits a content-type annotation after a DocString's opening fence.
The current Rust parser exposes only a string and includes that annotation in
the payload before dedenting. `rstest-bdd` consequently lacks a separate
annotation value throughout macro lowering and runtime dispatch.
[PR #931](https://github.com/leynos/rstest-bdd/pull/931) addresses contaminated
body content; retaining metadata and exposing conversion remain separate work.

The parser exposes a byte span for the step directive, so the frontend can
recover the argument from the same retained source. The language server already
locates DocString fences, although its unbounded search needs a stronger
ownership contract before the macros can share it.[^1]

The runtime's parser-neutral plan under ADR-0018 must remain usable without
Gherkin. Existing macro-authored `docstring: String` steps must keep receiving
text. Direct handlers expose `Option<&str>` through public function aliases and
registry fields, so replacing that argument cannot honestly be described as
source-compatible.[^2]

## Decision drivers

- Preserve content, optional annotation, and useful source identity together.
- Let each application choose its Serde version, format crate, target type,
  accepted annotations, and validation policy.
- Keep existing plain-text step definitions valid.
- Use one explicit argument path across macros, sync/async execution, and
  external frontends.
- Recover metadata from source evidence, without guessing from body text.
- Keep the macro-to-runtime dependency cycle prohibited by ADR-0028.

## Options considered

| Option                                           | Benefit                                                                           | Cost or limitation                                                                                                   |
| ------------------------------------------------ | --------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| Core format registry and automatic `Deserialize` | Short bindings for predefined formats.                                            | The framework owns format policy and dependencies; Rust target type does not identify a unique format.               |
| A public `FromDocString` trait                   | A named conversion contract.                                                      | Downstream implementations for foreign target types require newtypes; blanket conversions add coherence constraints. |
| Explicit caller conversion function              | Accepts local or foreign targets and any parser, without new format dependencies. | Applications write a small adapter when a format parser accepts only `&str`.                                         |
| Metadata stored in ambient context               | Leaves old handler signatures intact.                                             | Adds hidden per-invocation state with nesting, unwinding, and async lifetime obligations.                            |
| Separate legacy and enriched registries          | Can retain some existing signatures.                                              | Duplicates resolution and dispatch paths to avoid one explicit migration.                                            |

_Table: alternatives for the conversion and dispatch boundary._

## Proposed direction

Adopt a parser-neutral owned `DocString` plus a borrowed `DocStringRef`, with
private representation and content, annotation, and source accessors. Carry the
view explicitly through all handler signatures. Preserve body-only
`StepInvocation` builders/accessors and the existing `docstring: String`
binding.

Add `#[docstring] value: DocString` for owned access and
`#[docstring(with = decode)] value: T` for fallible caller conversion. The
callable accepts a borrowed view and returns `Result<T, E>` with `E: Display`;
the output cannot borrow from that view. Conversion runs once per executed step
after outline expansion. The initial API adds no Serde or format-crate
dependency or bound. It also adds no `Send` or `Sync` bound beyond existing
execution requirements.

Treat annotations as opaque strings, including custom labels and parameters.
The application owns alias matching, validation, defaults, and format choice.
Recover the annotation and bare-equivalent body from a bounded source range,
using the same snapshot as the AST. Preserve the existing bare-body whitespace
contract and coordinate with #931 so only one normalizer owns that contract.

Place the pure source-range utility in `rstest-bdd-patterns::docstring`, shared
by the two existing consumers. Keep parser-specific traversal in each frontend,
owned runtime values in `rstest-bdd`, and decoding in the consuming
application. No new published helper crate is necessary for this scope.

The detailed contracts live in
[the main design, §2.8](../rstest-bdd-design.md#28-attributed-docstrings-and-caller-provided-decoding).

## Migration plan

1. Ratify this direction and select a release boundary that permits changes
   to public handler signatures. Roadmap 15.1.1 records that gate: the boundary
   is the coordinated breaking release after the current v0.7.0 line; no
   immediate v0.7.0 change or fixed release date follows from this decision.
2. Change the low-level optional argument to `DocStringRef` across the
   registry, adapters, execution requests, and both runtime paths. Provide
   manual-handler examples that use `document.content()` and retain existing
   plain-text macro fixtures unchanged.
3. Deliver source-backed owned metadata access, then the explicit conversion
   marker. Keep the implementation issue open until the public-boundary
   acceptance matrix and migration documentation pass.

The current generated execution path and parser-neutral runner must both carry
the value. Delivery need not wait for roadmap 13.2.1's macro migration; that
migration must preserve the new contract when it lands.

## Known risks and limitations

- Changing `StepFn`, `AsyncStepFn`, `StepDoc`, or direct request fields breaks
  manually registered handlers. Coordinated workspace versions and migration
  fixtures form part of delivery, not optional release notes.
- Source offsets belong to one buffer. Independent rereads or scanning into
  the next scenario can attach plausible but incorrect metadata.
- Rust Gherkin's current whitespace convention differs from Cucumber's
  opening-indent rule. This extension preserves the existing body convention
  instead of silently changing every text consumer.
- Normalization and substitution destroy a simple mapping from decoder
  offsets to source bytes. Report the opening source and clearly distinguish
  body-relative positions; defer exact interior maps.
- Decoders may expose payload values in their own errors. The framework must
  avoid automatic body dumps but cannot redact arbitrary application text.

## Outstanding decisions

No design decision remains open: acceptance approves the explicit low-level
migration and its release boundary, and ratifies the compatibility decision to
retain bare-body whitespace and boundary newlines. Implementation must not
substitute hidden context state or a second registry to evade that decision.

Framework-owned format adapters, borrowed callback outputs, and a general
DocString grammar replacement remain out of scope. They require concrete
consumer evidence and a separate design before entering the roadmap.

[^1]: [Rust Gherkin 0.16 parser](https://github.com/cucumber-rs/gherkin/blob/v0.16.0/src/parser.rs)
    and the
    [existing language-server locator](../../crates/rstest-bdd-server/src/indexing/feature/docstring.rs).

[^2]: [Runtime handler aliases](../../crates/rstest-bdd/src/types/mod.rs),
    [registry fields](../../crates/rstest-bdd/src/registry/mod.rs), and
    [the parser-neutral plan](../../crates/rstest-bdd/src/runner/plan.rs).
