# Architectural decision record (ADR) 0042: scope documentation examples to the public API

## Status

Accepted (2026-12-08): Scope the examples rule to public API functions, deny
`clippy::missing_errors_doc` for every reachable public `Result`-returning
function, and enforce the examples rule with `scripts/check_doc_examples.py`
and a shrinking allowlist.

## Date

2026-12-08.

## Context and problem statement

The assistant instructions require function documentation to include clear
examples demonstrating usage and outcome. Issue [#766][issue-766] measured the
rule over non-test `pub fn` items and found it unmet almost everywhere: 135 of
190 functions in `rstest-bdd`, 185 of 225 in `rstest-bdd-macros`, 110 of 122 in
`rstest-bdd-server`, 49 of 56 in `rstest-bdd-harness`, and all 12 in
`cargo-bdd` had documentation but no example. The same audit found 57
`Result`-returning functions without an `# Errors` section. Nothing in the
build enforced either expectation, so the gap could only grow.

The counts include functions reachable only through a module path, functions
inside private modules, and binary-crate internals. That breadth matters: a
rule that applies to every `pub fn` is a different commitment from a rule that
applies to the supported surface. The first would require hundreds of new
examples on implementation helpers that consumers cannot name; the second
concentrates the same effort where documentation is read on docs.rs.

## Decision drivers

- Documentation effort must be proportionate to who reads it. Crate-root
  exports and procedural macros are the surface consumers name; internal
  `pub fn` helpers are not.
- Enforcement must be deterministic. Review attention is not a reliable
  substitute, particularly during large refactors.
- The error contract is cheap to state and expensive to omit, and Clippy
  already resolves which functions are publicly reachable.
- An allowlist is acceptable only if it is forced to shrink. A static list of
  exemptions would silently become permanent.
- The scope must be stated identically in the instructions, the developers'
  guide, and the checker, or contributors receive contradictory guidance.

## Decision outcome

Scope the examples rule to **public API functions** and enforce it.

A public API function is one of:

- a non-`#[doc(hidden)]` crate-root re-export that resolves to a function;
- a locally-defined `pub` function in a crate's `lib.rs`, including the
  `examples/*/src/lib.rs` crates declared as workspace members;
- a procedural-macro entry point.

The following remain out of scope for examples: types, constants, and traits;
functions reachable only through a module path; functions in private modules
that are not re-exported at a crate root; and binary-crate internals. They
remain subject to `missing_docs` and, where fallible, to `missing_errors_doc`
when Clippy considers them reachable.

The outcome has four parts:

1. `AGENTS.md` states the scoped examples rule and the `# Errors` and
   `# Panics` expectations. `CRUSH.md` is a tracked symlink, so it follows.
2. `[workspace.lints.clippy]` denies `missing_errors_doc`, matching the
   already-denied `missing_panics_doc` and `missing_docs_in_private_items`.
3. Every reachable public `Result`-returning function gains an `# Errors`
   section before the lint is raised to `deny`.
4. `scripts/check_doc_examples.py` enforces the examples rule for the surface
   above, backed by `scripts/doc-examples-allowlist.txt` and an integrity pass
   that fails on an entry that no longer matches a violation.

### Scope boundary

The checker reads Rust source text. It does not expand macros, execute Cargo,
or inspect generated documentation. It follows a re-export into a sibling
workspace crate (`pub use rstest_bdd_harness::localization;`, then
`pub use localization::{f};`), so in-workspace cross-crate re-exports are part
of the checked surface. A path that resolves neither within the crate nor to a
sibling crate's `src` is treated as external and skipped.

The checker examines functions only. The instructions state the examples rule
for function documentation, and the issue measures `pub fn` counts. A type or
constant is still documented under `missing_docs`, but the checker does not
demand a code block for it.

Documentation is read in all three forms Rust treats as equivalent: `///` lines,
`/** ... */` blocks, and `#[doc = "..."]` attributes, with the escapes and
line continuations a string literal allows. A `///`-looking line inside a
string literal or an ordinary block comment is span content, not documentation,
so it cannot satisfy the example rule for a later item.

It also does not model every Rust name-resolution rule. Inline module contents
are not retained, and two `#[cfg]` variants of the same function share one
allowlist identity. A crate root exports one function per name: a locally
defined name shadows a glob import of the same name, and the checker counts
each name once. Adding a further shape is a deliberate extension with tests,
not an incidental script edit.

## Rationale

The supported surface is the part of the crate a consumer can name without
knowing the implementation layout, and it is the part rendered as the crate
root on docs.rs. Putting examples there has the highest readership per unit of
effort. The wider `pub fn` population is mostly internal plumbing whose
contract is already exercised by unit tests; demanding public-style examples
there would encourage ceremonial code blocks rather than better documentation.

`missing_errors_doc` is a better fit than a bespoke error-section checker
because Clippy already computes public reachability across modules and
features. The examples rule has no equivalent compiler lint, so it needs a
checker; the error rule does not.

The allowlist is seeded with the current debt. A violation not on the list
fails the gate, and a listed item that no longer violates also fails it. The
integrity pass therefore forces the list to shrink as items gain examples; it
does not by itself stop a contributor from adding a new exemption alongside a
new undocumented function, so review must question every added entry. That
keeps the list a burn-down ledger rather than a set of permanent exemptions.

## Options considered

### Option A: keep the rule as written and document every `pub fn`

Add examples to roughly 490 functions and `# Errors` sections to every
`Result`-returning helper, including private-module and binary internals.

Pros:

- The strongest possible documentation coverage.
- No scope judgement is required at the checker.

Cons:

- Hundreds of examples on helpers no consumer can name, with a high risk of
  tautological examples that restate the test logic.
- The change is too large to review for accuracy, so examples would rot
  immediately.
- It treats implementation visibility as part of the public contract.

Rejected: disproportionate, and likely to produce lower-quality examples than
the current targeted documentation.

### Option B: scope to public API and enforce both rules (selected)

Narrow the examples requirement, deny the error lint, and add a checker whose
allowlist must shrink.

Pros:

- Effort lands on the surface consumers read.
- Deterministic enforcement in `make lint`.
- The policy is stated once and repeated consistently in three places.
- The allowlist makes remaining debt visible and finite.

Cons:

- A bespoke Python checker and its tests become part of the maintenance
  surface.
- The re-export resolver handles only the path shapes the repository uses.
- Internal `pub fn` helpers lose the examples expectation.

Accepted, with the checker's limits recorded here and in its module docstring.

### Option C: delete the examples rule

Remove the instruction and rely on `missing_docs` alone.

Pros:

- No checker, allowlist, or scope definition to maintain.
- The build stays simpler.

Cons:

- Removes the only expectation that the supported surface is demonstrated.
- Loses the incentive to add examples as public APIs evolve.
- The issue's underlying concern — that a stated rule is unmet and unenforced —
  would be resolved by lowering the standard rather than meeting it.

Rejected: the public surface benefits from examples, and the rule is achievable
once scoped.

## Consequences

- `scripts/check_doc_examples.py` and its two test modules must be maintained
  alongside changes to the crate-root surface.
- Adding a public API function now requires an example or a justified
  allowlist entry. Removing the function requires deleting a stale entry, or
  the integrity pass fails.
- `missing_errors_doc` may flag a function whose `Result` has no meaningful
  failure mode. The intended response is a specific, item-scoped
  `#[expect(clippy::missing_errors_doc, reason = "...")]`, not a module-level
  allowance.
- The checker's re-export resolver supports the path shapes in use today,
  including local glob re-exports (`pub use module::*`), aliases, and
  explicit-before-glob precedence. A new shape must be added deliberately, with
  tests, rather than silently skipped. The following shapes are knowingly out
  of scope because they need a real parser rather than text scanning, and none
  occurs in the audited crates: a re-export whose path runs through an inline
  module (`mod api { pub fn f() {} } pub use api::f;`), a module declared at a
  non-default `#[path]`, a `use` that aliases a module
  (`pub use inner as api;`) before importing through it, and fences nested in
  Markdown containers such as block quotes or list items.
- The scope can be revisited if the supported surface grows beyond crate-root
  re-exports and `lib.rs` definitions. Such a change updates this ADR, the
  instructions, and the checker together.

## References

- Issue [#766][issue-766]: measure the unmet documentation rule and decide its
  scope.
- `AGENTS.md`, code style and structure: the examples and error-contract
  bullets.
- `docs/developers-guide.md`, canonical documentation standard for public API.
- [ADR-0014](adr-0014-retain-users-guide-link-validator.md): the precedent for
  a narrowly scoped bespoke documentation checker.

[issue-766]: https://github.com/leynos/rstest-bdd/issues/766
