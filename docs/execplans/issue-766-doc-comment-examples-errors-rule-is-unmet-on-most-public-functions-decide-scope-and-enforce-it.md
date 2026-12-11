# Scope and enforce the public API documentation rule

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS

Tracking issue: <https://github.com/leynos/rstest-bdd/issues/766>

Approved by the user on 2026-12-08, with the instruction to implement through
to a merged pull request.

## Purpose / big picture

`AGENTS.md` requires function documentation to carry examples, but the rule is
unmet across most of the workspace and nothing enforces it. After this change,
the rule has a precise, documented scope, the error-documentation gap is closed
and denied by Clippy, and a bespoke checker prevents the examples gap from
regrowing on the supported public API.

Observable outcomes:

1. `make lint` fails when a public API function has no fenced code example,
   unless the function is recorded in `scripts/doc-examples-allowlist.txt`.
2. `make lint` fails when the allowlist records an item that no longer lacks an
   example, so the debt list can only shrink.
3. `clippy::missing_errors_doc` is denied workspace-wide; every public
   `Result`-returning function documents its failure conditions.
4. `AGENTS.md`, `docs/developers-guide.md`, and ADR-0031 state the same scope.

## Context and orientation

The audited crates are `crates/rstest-bdd`, `crates/rstest-bdd-macros`,
`crates/rstest-bdd-server`, `crates/rstest-bdd-harness`, and `crates/cargo-bdd`.
`cargo-bdd` is a binary crate with no `lib.rs`; its `pub fn` items are
internal to the binary, so the examples checker does not see them, but their
error contracts are still documented because the issue's audit named them.

The examples checker follows the shape of `scripts/check_rs_file_lengths.py`:
repo-root discovery from `__file__`, a `main()` returning an exit code, and an
allowlist with `#` comments and blank lines ignored. The tests follow
`scripts/tests/test_check_forbidden_async_trait.py`: a fixture imports the
module through `monkeypatch.syspath_prepend`, and trees are written under
`tmp_path`.

## Constraints

- `AGENTS.md` and `CRUSH.md` must stay byte-for-byte identical. `CRUSH.md` is a
  tracked symlink to `AGENTS.md`, so only `AGENTS.md` is edited; `make fmt`
  skips the symlink.
- The checker must not execute Rust or invoke Cargo; it reads source text.
- The checker must not rewrite sources; it reports violations on standard
  error.
- Allowlist entries must be specific to an item and must fail once the item
  gains an example.
- No lint may be silenced crate-wide. Item-scoped `#[expect(...)]` is the only
  suppression form and must carry a reason.
- Rust formatting uses the pinned nightly; Python uses the repository's Ruff,
  Pylint, and interrogate configuration.

## Tolerances (exception triggers)

- A single milestone may not exceed 60 changed non-documentation files. Stop and
  review the decomposition if it would.
- If `make lint` reports more than 20 `missing_errors_doc` sites beyond the
  audit's estimate, stop and re-scope rather than silently expanding the docs
  pass.
- If a public API item cannot be resolved to a defining source file by the
  checker's documented rules, record the item in `Surprises & discoveries`; do
  not add a broad path exemption to hide it.
- If the checker's allowlist would exceed 60 entries, stop and confirm the
  surface definition before seeding it.

## Risks

- Re-export resolution may miss items that modules re-export again. Mitigation:
  resolve recursively through local `pub use` statements and test the
  indirection.
- Doc-block detection may mis-associate a comment with the next item.
  Mitigation: stop at the first non-doc, non-attribute code line and test
  adjacent items.
- The examples checker could become a maintenance liability. Mitigation: a
  narrow surface (crate-root re-exports, `lib.rs` functions, proc-macro entry
  points), an allowlist that must shrink, and an ADR recording the scope.
- Clippy's `missing_errors_doc` and the examples checker use different surfaces:
  the lint covers every exported function, while the checker covers the curated
  crate-root surface. Mitigation: state both boundaries in the policy and ADR,
  and remediate the measured public gap before denying the lint.

## Progress

- [x] 2026-12-08: renamed the branch, set the Lody session title, and linked the
  session from issue #766.
- [x] 2026-12-08: Phase 1, documented the scope in `AGENTS.md`,
  `docs/developers-guide.md`, ADR-0031, and `docs/contents.md`.
- [ ] 2026-12-08: Phase 2, add `# Errors` sections to every documented
  `Result`-returning public function.
- [ ] 2026-12-08: Phase 3, deny `clippy::missing_errors_doc` and pass
  `make lint`.
- [x] 2026-12-08: Phase 4, added the examples checker, allowlist, tests, and
  the `make lint` wiring.
- [ ] 2026-12-08: push, open a draft pull request, pass CodeRabbit and CI, and
  merge.

## Surprises & discoveries

- 2026-12-08: `codegraph` MCP failed to connect with a 30-second timeout, so
  all reconnaissance used grep and direct file reads.
- 2026-12-08: `CRUSH.md` is a symlink to `AGENTS.md`; editing one automatically
  satisfies the byte-identical requirement.
- 2026-12-08: a corrected text scan found 9 `pub fn` items returning a generic
  `Result<...>` without `# Errors` in library sources (3 macros, 6 harness),
  not the audit's 57. One harness match, `instruments_within`, was a false
  positive: its `Result` appears inside a returned closure type and the
  function itself is infallible. That leaves 8 real items. Requiring the
  generic argument avoids false positives such as `InitializeResult`, a
  struct. The audit counted every nominal
  `pub fn`, including restricted visibility, private modules, test support, and
  binary-crate internals.
- 2026-12-08: Clippy's `missing_errors_doc` lints only exported functions and
  returns early when any parent item carries `#[doc(hidden)]`
  (`clippy_lints/src/doc/missing_headers.rs`, checked against the master
  source). The 8 real `pub fn` items are therefore not currently
  lint-flagged: three live in private modules and six in `#[doc(hidden)]`
  modules. `missing_errors_doc` is in the `pedantic` group, which the workspace
  already enables, so Phase 3's explicit `deny` hardens the policy rather than
  closing a live failure.
- 2026-12-08: a scan that included `pub(crate)` and `pub(super)` roles found
  108 items without `# Errors` in the five audit crates. That exceeds the
  plan's estimate by more than the 20-item tolerance, so Phase 2 is re-scoped
  to the 8 exact `pub fn` items; internal helpers remain documented by
  `missing_docs` and are outside the error-contract policy.

## Decision log

- 2026-12-08: The examples rule is scoped to public API functions, where
  "public API" means non-`#[doc(hidden)]` crate-root re-exports, locally-defined
  `pub` functions in `lib.rs`, and procedural-macro entry points. Types,
  constants, and functions reachable only through a module path are out of
  scope for examples; they remain covered by `missing_docs` and, where
  fallible, by `missing_errors_doc`.
- 2026-12-08: The checker checks functions rather than every item because
  `AGENTS.md` states the rule for function documentation and the issue measures
  `pub fn` counts.
- 2026-12-08: Phase 2 re-scoped from the audit's approximate 57 to the 8 exact
  `pub fn` items. The tolerance was triggered by the 108-item
  restricted-visibility count; the policy states `# Errors` for public
  functions, and Clippy flags none of the current reachable functions. Fixing
  the 8 closes the nominal public gap without adding ceremonial sections to
  private helpers.
- 2026-12-08: Error documentation uses Clippy's `missing_errors_doc` rather than
  a bespoke checker because the compiler already resolves reachability.
- 2026-12-08: Allowlist identity is `<repository-relative path>:<item name>`,
  which survives line moves and does not depend on public aliases.

## Milestones

1. `EP-M1` (Phase 1): policy documents and ADR updated; `make markdownlint`
   passes. Commit separately from code.
2. `EP-M2` (Phase 2): every reachable public `Result`-returning function has an
   `# Errors` section, or a justified item-scoped expectation.
3. `EP-M3` (Phase 3): `missing_errors_doc = "deny"` in
   `[workspace.lints.clippy]`; `make lint` passes.
4. `EP-M4` (Phase 4): checker, allowlist, unit and CLI tests, and Makefile
   wiring; `make lint` fails on a fresh violation and passes on the seeded
   repository.

## Conformance basis

- Issue #766 and its coding plan (authoritative requirements).
- `AGENTS.md` code style, documentation maintenance, and Rust guidance.
- ADR-0014 (structure of a bespoke-validator decision).
- `docs/developers-guide.md` canonical-pattern template (`Ownership`,
  `Permitted call-sites`, `Composition rules`).

## Verification plan

- `EP-M1`: `make markdownlint` (includes spelling), `make check-fmt`, and a
  `diff` proving `CRUSH.md` still matches `AGENTS.md`.
- `EP-M2`: targeted
  `cargo clippy --workspace --all-targets --all-features -- -W clippy::missing_errors_doc`
  reports no diagnostics.
- `EP-M3`: `make lint` passes; then a throwaway removal of one `# Errors`
  section makes it fail, proving non-vacuity. Restore immediately.
- `EP-M4`:
  `pytest scripts/tests/test_check_doc_examples.py scripts/tests/test_check_doc_examples_cli.py`
  passes; `make lint` passes; adding an undocumented public API function makes
  the checker fail; a stale allowlist entry makes it fail.
- Full gate: `make check-fmt`, `make lint`, `make test`, `make markdownlint`,
  and `make nixie` on the final revision.

## Revision note

2026-12-08: initial revision, created before implementation.

2026-12-16: rebased onto current `origin/main` after #1071 landed. Main's #1049
deleted `parsing/placeholder.rs` and `validation/placeholder.rs` and replaced
their exported helpers with a single-pass substitution, so the
`# Errors`/`# Panics` sections this plan added to `substitute_placeholders` and
`validate_step_placeholders` no longer have a subject. Those two edits are
retired with the modules; the surviving `# Errors` additions (the harness
environment helpers and `extract.rs`) are kept. Main also introduced its own
ADR-0038 (outline Examples headers), so this plan's decision record is
renumbered ADR-0039.
