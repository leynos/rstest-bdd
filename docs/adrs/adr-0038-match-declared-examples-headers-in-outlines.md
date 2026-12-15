# Architectural decision record (ADR) 0038: match only declared Examples headers in Scenario Outline substitution

Renumbered from 0031 on 2026-12-13 (duplicate number): `main` allocated
ADR-0031 to the generated `rstest` attribute path before this record was
rebased onto it.

## Status

Accepted (2026-12-08): substitute a Scenario Outline token only when its
interior exactly equals a declared Examples header, leave every other
angle-bracket sequence as literal text, and retire the default
`example-column-missing` diagnostic.

## Date

2026-12-08.

## Context and problem statement

Scenario Outlines substitute `<name>` tokens from an Examples table. Until this
decision, the macro and language server treated every non-whitespace-leading
`<...>` sequence as a required Examples column. That rule is wider than
Gherkin's: the pinned Cucumber pickle compiler[^1] interpolates only tokens
whose interior exactly matches the current block's declared headers, and leaves
unrelated angle-bracket text intact.

[^1]: Cucumber pickle compiler, commit `d79a93ed`,
    <https://github.com/cucumber/gherkin/blob/d79a93edacb4d595df1484fd8ea14c26cf2cd1aa/javascript/src/pickles/compile.ts>.
    That compiler applies replacements sequentially, so an inserted value that
    looks like another token is itself rescanned; this record's single-pass rule
    deliberately differs there (see "Decision outcome").

Consequently, a valid outline carrying XML or HTML such as
`<message><item><label></item></message>` failed validation because `message`
and `item` were read as undefined Examples columns, even when every actual
reference such as `<label>` was declared. Disabling one check would only expose
the same failure during code generation or in the editor.

A typo in an Examples reference and intentional markup have identical spelling.
No syntax distinguishes them, and the issue requires that no escaping extension
to standard Gherkin be introduced.

## Decision drivers

- Conform to Gherkin's declared-header interpolation rule.
- Preserve literal XML, HTML, attributes, and generic-type-like text without
  escaping.
- Keep compile-time generation and editor diagnostics consistent.
- Copy each Examples value once; never rescan inserted values.
- Keep structural Examples validation: missing tables, duplicate headers,
  inconsistent headers, and malformed rows remain errors.
- Accept that an undeclared reference can no longer be diagnosed
  unconditionally, because it may be deliberate literal text.

## Options considered

### Option A: keep the generic regex and reject undeclared names

This is the pre-change behaviour. It satisfies typo detection but rejects valid
Gherkin payloads and contradicts the Cucumber reference.

### Option B: keep the generic regex and preserve undeclared names

This accepts payloads but still treats an unrelated outer fragment as a
candidate reference. It cannot distinguish a token nested in an attribute or
generic-like expression from a real reference without additional rules, and the
editor and macro could drift.

### Option C: match exact declared header tokens

Scan each opening `<`, match a literal `<header>` for a declared header, choose
the longest token when candidates overlap, and advance past a match. Everything
else is copied verbatim. This matches Cucumber's token-selection rule (only
declared headers are references), handles spaces and punctuation without regex
interpretation, and lets one shared helper drive both the macro and the server.
It differs from Cucumber in rescanning: Cucumber replaces headers sequentially,
so an inserted value that looks like another token is substituted again, while
this rule copies each value once and never rescans it.

### Option D: add XML-aware exceptions or a Gherkin escape

This special-cases one payload family and adds syntax outside standard Gherkin.
It does not generalize to other literal angle-bracket text.

| Topic                    | Option A | Option B | Option C | Option D |
| ------------------------ | -------- | -------- | -------- | -------- |
| Valid XML/HTML payloads  | Rejected | Accepted | Accepted | Accepted |
| Typo detection           | Always   | Partial  | None     | Partial  |
| Gherkin compatibility    | Low      | Medium   | High     | Low      |
| Macro/server consistency | Yes      | Possible | Yes      | Possible |
| New syntax or escaping   | No       | No       | No       | Yes      |

_Table 1: Trade-offs between substitution rules._

## Decision outcome

Option C is accepted. A shared matcher in `rstest-bdd-patterns` finds
references to declared headers. The macro renderer copies source spans and
Examples values verbatim; the language server uses the same matcher to decide
which Examples headers are genuinely surplus.

The default `example-column-missing` diagnostic is retired. A typo now reaches
the step as literal text, which is the same behaviour as intentional markup. If
a strict diagnostic proves useful, it must be an explicit opt-in policy that
does not block valid Gherkin; this change does not add one.

The `example-column-surplus` warning remains. It reports a declared header that
no step content references, which is still actionable.

## Consequences

- Scenario Outlines accept XML, HTML, attributes, generic-like text, and other
  literal angle-bracket content in step text, DocStrings, and data-table cells.
- An undeclared reference is silently literal. Users who expected a diagnostic
  must check Examples spelling when they observe unexpected literal text.
- A declared header wins over markup. If a header is named `item`, a literal
  `<item>` tag spells the same token and is substituted; header names that
  collide with payload tags must be avoided.
- Examples structure and parameter binding guarantees are unchanged.
- The editor no longer reports missing columns; the users' guide, language
  server design, design document, and changelog record the trade-off.

## Architectural rationale

The matching rule is domain policy shared by two adapters: the proc-macro
expansion and the language server. Placing it in the existing shared
`rstest-bdd-patterns` crate keeps those adapters from duplicating Gherkin
semantics and follows the repository's dependency direction. Rendering remains
with the macro that owns code generation, and diagnostics remain with the
server that owns editor presentation.
