# Step candidate resolution decision table

This document records the compatibility contract for resolving a scenario step
to registered step definitions. It covers the complete runtime registry and the
intentionally partial registries visible to procedural macro expansion and the
language server. The production owner of the selection rule is the
`rstest-bdd-patterns` crate; adapters retain eligibility, diagnostics and side
effects.

## Complete-registry contract

A complete registry is the runtime `inventory` registry. Every registered
definition is visible, and `STEP_MAP` rejects two definitions with the same
`(library, keyword, exact pattern text)` key during initialization. For a
complete registry, selection proceeds in this fixed order:

1. **Keyword and scope eligibility first.** Only definitions whose semantic
   keyword matches the scenario step and whose library is in the scenario's
   closed `StepScope` are eligible. An omitted scope selects only
   `rstest_bdd::global`. Library order and registration order never supply
   precedence.
2. **Exact class has priority.** If any eligible definition has raw pattern
   text equal to the scenario step text, only that nonempty exact class is
   ranked. A literal definition beats a regex-only match even when the regex
   match has a higher specificity score. This preserves the documented runtime
   fast path.
3. **Specificity order.** Without an exact candidate, rank eligible matches by
   specificity: more literal characters, then fewer placeholders, then more
   typed placeholders. A typed placeholder beats an untyped one only when
   literal and placeholder counts are equal.
4. **Outcome.** One maximum selects that definition. Multiple maximal
   definitions are a tie: every tied identity is retained and the lookup
   reports ambiguity. No eligible match reports absence, not an error.
5. **Repeated library references.** Selecting the same library more than once
   in a scope is idempotent: the library's definitions are considered once.
   Same-spelling definitions in distinct selected libraries are distinct
   identities and tie when equally ranked. An absent library contributes no
   runtime definitions.

### Error treatment

Pattern syntax errors abort registration in `STEP_MAP` initialization with the
definition's file and line; they are never treated as absence or as a low rank.
A scoring-only failure on an otherwise eligible definition retains the runtime
default score (`SpecificityScore::default`) and preserves the existing warning
at the selection boundary. Compile-time and indexing adapters report pattern
compilation failures on their existing error paths and do not convert them into
missing-step diagnostics.

## Partial-registry contract

Compile-time expansion and language-server indexing cannot prove they have seen
the runtime inventory. Their current gates remain load-bearing:

- **Scoped macro validation** defers the whole check, including strict mode,
  when the current crate is unknown to the macro registry or when any selected
  library is unknown to it. Locally known libraries and out-of-line modules are
  not evidence of completeness. Once the gate permits validation, visible
  definitions are ranked by the same rule; misses keep the strict error versus
  non-strict warning split, ties remain errors, and unselected-library
  suggestions are preserved.
- **Unscoped macro validation** keeps the non-strict empty-registry skip and
  the unknown-crate warning-and-skip. Strict unscoped validation keeps its
  missing-step error behaviour when the crate registry is absent. Once a crate
  has definitions, all visible definitions of the matching keyword are eligible
  and ranked by the same rule; ties are errors for both strict and non-strict
  modes.
- **Language-server diagnostics** use the resolved feature scope (only
  `rstest_bdd::global` when no binding exists). A conflict between scenario
  bindings yields no candidates and blocks the conflict report itself;
  conflicts remain announced at the indexing boundary. For non-conflicting
  bindings, indexed definitions in selected libraries are eligible; this is
  best-effort evidence. Attachment checks run only for a unique winner and
  surface the existing ambiguity code for tied maxima; the unimplemented check
  uses the same exact-or-regex eligibility rule so a raw exact hit is not
  reported missing. All-match `textDocument/implementation` navigation
  deliberately stays unchanged and returns every regex match in keyword and
  scope eligibility.

## Compatibility notes

- Applying exact text priority in macro validation and language-server
  diagnostics can turn a formerly ambiguous or regex-scored outcome into a
  unique raw-exact winner, and can make a unique regex-only winner ambiguous
  when a raw-exact definition joins the eligible set. This is intentional
  parity with the runtime and is documented in the
  [user guide](users-guide.md#step-libraries).
- A raw exact definition whose compiled regex does not match the same text is
  still selected in the runtime and now in adapters that have the exact text.
  Selection and compile-time validation therefore accept that definition, but
  execution reaches placeholder extraction and fails with a pattern-mismatch
  error; the resolver never substitutes a lower-ranked definition. The runtime
  fixture `crates/rstest-bdd/tests/raw_exact_execution.rs` and the macro test
  `crates/rstest-bdd-macros/src/validation/steps/tests/raw_exact.rs` pin this
  consequence, and the language-server fixture `resolution_parity_fixture.rs`
  includes a raw-exact phrase whose regex rejects its own text.

| Case                                | Runtime complete registry          | Scoped macro (known libraries) | Unscoped macro                 | Language server                              |
| ----------------------------------- | ---------------------------------- | ------------------------------ | ------------------------------ | -------------------------------------------- |
| Exact text plus regex match         | Exact wins                         | Exact wins                     | Exact wins                     | Exact wins                                   |
| Raw exact, regex rejects its text   | Exact selected; execution mismatch | Exact accepted                 | Exact accepted                 | Exact accepted; not a regex navigation match |
| Typed vs generic, equal literals    | Typed wins                         | Typed wins                     | Typed wins                     | Typed wins                                   |
| More literals                       | More literals wins                 | Same                           | Same                           | Same                                         |
| Equal score, distinct identities    | Tie, retain all                    | Tie error                      | Tie error                      | Ambiguous diagnostic                         |
| No eligible match                   | Missing (`Ok(None)`)               | Missing diagnostic             | Missing warning/error          | Unimplemented warning                        |
| Invalid scoring                     | Default score, warn                | Default score, warn            | Default score, warn            | Default score, warn/boundary error           |
| Absent library                      | No entries                         | Defer if unknown               | N/A                            | Not selected, no contribution                |
| Duplicate library name in scope     | Deduplicated                       | Deduplicated                   | N/A                            | Deduplicated by scope                        |
| Same spelling in distinct libraries | Distinct tie                       | Distinct tie                   | Distinct tie                   | Distinct tie                                 |
| Unknown crate/library               | N/A                                | Defer whole check              | Non-strict skip / strict error | Scope-index best effort                      |
| Scope conflict                      | N/A                                | N/A                            | N/A                            | No candidates; conflict reported             |
| Navigation (implementation)         | N/A                                | N/A                            | N/A                            | All regex matches (unchanged)                |

## Evidence scope and fixture limits

A single shared corpus at
`crates/rstest-bdd/tests/fixtures/step-resolution-corpus/` now drives all three
production entry points. The runtime test
`crates/rstest-bdd/tests/shared_resolution_corpus.rs`, the macro validation test
`crates/rstest-bdd-macros/src/validation/steps/tests/shared_corpus.rs` and the
language-server diagnostics test
`handlers/diagnostics/tests/shared_corpus_resolution.rs` read the same
`steps.rs`, `scenarios.feature`, `scenarios_global.feature`, `binding.rs`,
`binding_global.rs` and `outcomes.tsv`, so equivalent definitions and the same
scenario are compared across strict validation, executed handler evidence and
editor diagnostics. The corpus covers overlapping literal, typed and generic
definitions, reversed library order, repeated library references, a tie,
misses, keyword mismatch, global-only vocabulary, raw exact text whose regex
rejects itself and a docstring attachment. The per-layer fixtures in
`crates/rstest-bdd/tests/scoped_resolution_parity.rs` and
`crates/rstest-bdd-server/src/handlers/diagnostics/tests/resolution_parity*.rs`
remain as additional targeted cases for usage tracking, all-match navigation
and raw-exact execution. Strict compile-time validation is exercised through
the macro crate's unit tests rather than a compiled `trybuild` fixture because
of the feature-wiring limitation recorded as D8 in the ExecPlan; the
shared-corpus macro test runs under `--all-features` and asserts the strict
scoped and global diagnostics. The shared fold itself is covered directly by
the property tests and Verus proof in `rstest-bdd-patterns`.

The focused mutation campaign at head `46f0f40d8` covered the fold (43 mutants:
33 caught, 9 unviable, 1 timeout, 0 missed), the macro adapter (44 mutants: 25
caught, 13 unviable, 6 missed), the server adapter (35 mutants: 29 caught, 6
unviable, 0 missed) and the runtime adapter (16 mutants: 11 caught, 5 unviable,
0 missed). All six macro survivors exposed under-specified validation paths: an
empty local registry skipping non-strict validation, the keyword and match
filters on unselected-library hints, and the span-location rendering. Commit
`700ec672d` adds `registry_hints.rs` regressions and splits `format_location`;
a filtered re-run at that head caught all eight selected mutants (0 missed), so
no survivor remains to disposition. Full dispositions are recorded in the
ExecPlan and under #1134.
