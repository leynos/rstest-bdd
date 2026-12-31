# Project the rstest-bdd macro surface into a first-party Rust Glancer bundle

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IN PROGRESS (planning record; implementation not started)

Branch:
`issue-1116-provide-a-first-party-rust-glancer-expander-bundle-with-differential-proc-macro-tests`

Issue: `leynos/rstest-bdd#1116`. Implemented the accepted Coding Plan posted in
the issue comment of 2026-12-30. This is a forward integration on the `0.7.0`
line; it must not make the `0.6.1` maintenance release depend on it.

## Purpose / big picture

Rust Glancer's declarative procedural-macro expanders describe what an editor
can learn from a macro call without running the macro crate.
`rstest-bdd-macros` exports ten procedural macros (`given`, `when`, `then`,
`step_library`, `scenario`, `ScenarioState`, `StepArgs`, `DataTableRow`,
`DataTable`, and `scenarios!`), and the current Rust Glancer release ships a
community bundle covering eight of them with a broad, partly inaccurate
projection: it forwards step functions without the generated declarations, omits
`step_library` and `scenarios!`, and models derive impls with shapes that
differ from the real expansion.

After this change a maintainer owns a versioned Rust Glancer bundle for
`rstest-bdd-macros` under `tools/rust-glancer/registry/`, verified by
differential tests that compare the compiler's real expansion with the bundle's
projection for identical fixtures. A downstream consumer with the bundle
installed gets useful completion, hover and navigation through the macro
surface without Rust Glancer executing the proc macros.

Observable success:

- `make test-rust-glancer` runs the registry check, differential comparison,
  drift mutations and LSP checks offline and exits zero.
- Removing or altering a generated declaration in a temporary copy of a rule
  makes the differential check fail and name the fixture and declaration.
- A downstream workspace with `.rust-glancer/config.toml` pointing at the bundle
  answers completion, hover and Go to Definition for generated derive methods
  and consumed helper attributes, with no proc-macro compilation during
  indexing.

## Constraints

- The bundle is an editor semantic projection, not a second compiler. It must
  not attempt to reproduce step matching, inventory registration side effects,
  Gherkin execution, test bodies or harness runtime behaviour.
- All ten public exports in `crates/rstest-bdd-macros/src/lib.rs` must be
  inventoried. `scenario` and `scenarios!` read Gherkin files and discover
  scenarios; the released DSL has no file-read capability, so file-derived
  scenario/test declarations must remain unsupported with an explicit,
  documented fallback. Never invent scenario or test names or emit a callable
  scenario declaration without verified file-derived facts.
- One canonical ruleset. Do not maintain a second copy of the rules; apply
  licence and attribution where community rules are reused.
- Rust Glancer and the oracle toolchain stay out of the consumer runtime
  dependency graph and must not raise the library MSRV (currently `1.88`).
- Verification fixtures and tooling stay outside the main Cargo dependency
  graph. Any nested Cargo invocation is offline and locked, per ADR-0030, with
  bounded duration and output.
- The real proc macro runs only in the controlled verification build; ordinary
  Rust Glancer indexing must never execute it.
- Repository limits apply: source files under 400 lines, Clippy and Whitaker
  clean, en-GB-oxendict spelling, Markdown prose wrapped at 80 columns.
  ExecPlan files are excluded from change-size tolerances.

## Tolerances (exception triggers)

The comparison base is `1bf8d5eab` (`origin/main` at the start of this work).
Counts are net lines by category with an ExecPlan file excluded.

- Files: stop and escalate above 40 non-ExecPlan files.
- Code: stop and escalate above 2,000 net lines of Python/shell automation,
  `.rge` rules and fixtures.
- Configuration: stop and escalate above 150 net lines of `bundle.toml`,
  index, Makefile, CI and workflow-contract configuration.
- Documentation: stop and escalate above 600 net lines of guides, ADRs and
  design notes.
- Dependencies: stop and escalate before adding any runtime dependency to any
  published crate, or any tool dependency not already present on the host.
- Upstream capability: stop and document if a Rust Glancer capability the
  Coding Plan assumes (for example the released engine API used by the
  differential harness) cannot be reached from a released artefact.
- Iterations: stop and escalate if the same gate failure survives three
  focused repairs with new evidence.
- Time: queueing for compile admission is not a tolerance breach.
- Ambiguity: present options when a requirement admits materially different
  implementations.

## Risks

- **Released engine API is unpublished.** The differential Coding Plan names
  `ProcExpanderRegistry` and `ProcExpander` from the Rust Glancer engine crate
  `rg_proc_macro_expander`. That crate is not published on crates.io and is
  only reachable by building a pinned Rust Glancer source checkout with Rust
  `1.100.0`. Building it on a contended host queues behind compile admission,
  and the build needs the workspace's embedded `central/registry.rgpack` and
  internal path crates. Mitigation: prototype the build in a scratch checkout
  first; if it cannot be made reproducible, fall back to a released-binary
  observation path (the registry checker's generated-text diagnostics or LSP
  queries) while recording the gap and proposing upstream publication of the
  engine crate.
- **Path source selectors are resolved relative to the registry root.** In the
  released `registry check`, `source = "path:..."` is resolved by joining it to
  the registry directory (and `workspace_root` only moves that base). A
  workspace `[proc-macros] bundles` entry uses the Cargo workspace root.
  Mitigation: one canonical ruleset with documented selection for workspace
  fixtures and an exact `crates-io` range for published releases; tie path
  verification to the tested checkout revision.
- **Counter-suffixed private declarations are not expressible.** Step macros
  suffix wrapper, pattern and fixture constants with a process-wide counter
  that the DSL cannot compute. Mitigation: omit those private declarations and
  state the exclusion; never emit lookalike names.
- **Scenario declarations depend on Gherkin files.** `#[scenario]` and
  `scenarios!` can drop or invent tests based on file contents, selectors,
  outlines and tags. Mitigation: the Coding Plan's explicit fallbacks (a
  reads-only rule with `remove` for `scenario`, `unknown` for `scenarios!`),
  plus compiler-side assertions that catch extra scenario items.

## Progress

- [x] 2026-12-31: Inventoried the ten exports in
      `crates/rstest-bdd-macros/src/lib.rs` and the public `rstest_bdd`
      re-exports; inspected the real expansions of all ten macros with the
      pinned nightly (`-Zunpretty=expanded` probe).
- [x] 2026-12-31: Established the released Rust Glancer `0.6.0` bundle format,
      `registry check` behaviour, `[proc-macros]` configuration and the
      embedded community `rstest-bdd-macros/0.6.0` bundle. Confirmed
      `rg_proc_macro_expander` is unpublished.
- [x] 2026-12-31: Wrote `tools/rust-glancer/registry/` with `index.toml`, the
      `0.7.0` bundle manifest (ten `[[macros]]` entries covering ten exports,
      `given`/`when`/`then` share `given.rge`), rules for `given`, `when`,
      `then`, `step_library`, `scenario`, `scenarios`, `ScenarioState`,
      `StepArgs`, `DataTableRow` and `DataTable`, and 19 `test_cases.toml`
      cases. `rust-glancer registry check tools/rust-glancer/registry` reports
      `19 expander test cases passed`.
- [x] 2026-12-31: Built the verification-only oracle crate
      `tools/rust-glancer/differential` against the git tag `v0.6.0` of
      `rg_proc_macro_expander` with a committed `Cargo.lock`. It compiles and
      runs all ten exports through the released engine, producing generated
      Rust, reads and notes as JSON. Its crate depends only on the engine's
      git tag, `anyhow`, `cargo_metadata` and `serde_json`.
- [ ] Downstream consumer fixture, differential harness (real compiler
      `-Zunpretty=expanded` oracle), drift mutations, LSP checks and
      `make test-rust-glancer` wiring.
- [ ] Full gates and PR.

## Surprises & discoveries

- The released `registry check` resolves `path:` selectors relative to the
  registry directory, contrary to the Cargo-workspace-relative reading of the
  Coding Plan prompt; the bundle selector and the test-case selector resolve at
  different points in the checker.
- `rust-glancer lsp` exposes generated declarations through `workspace/symbol`,
  hover, definition and completion; it does not dump expansion text, and
  `analyze --format json --profile macros` exposes only aggregate counters.
- The community `0.6.0` bundle is Apache-2.0/MIT and covers eight exports; its
  derive rules omit `StepArgs::from_named_captures`, generated bounds and
  `DataTableRow` field handling.
- In the released DSL, `${package_path("rstest-bdd"::step_args::StepArgs)}`
  emits `::rstest_bdd::...` when the caller does not rename the package;
  `crate_path`/`package_path` do not accept a quoted prefix form with `::`
  inside the string.
- DSL quirks found by probing `registry check`:
  - A literal string that is *captured* from the invocation and printed into
    generated Rust loses internal whitespace (`"a table"` becomes `"atable"`).
    Rules therefore never print captured literals; the `StepArgs`
    `FIELD_NAMES` placeholder cannot be rendered from `placeholder = "..."`.
  - `match` with a guard inside a `where_clause(...)` template must be the
    direct block body (not nested inside `${for ... { match ... }}` with extra
    tokens) and must not capture a value from the guard arm.
  - `when none { let (String) = field.ty.last_segment }` works inside the
    `where_clause(...)` template to skip `String` fields from `FromStr`
    bounds.
  - `args.entries` patterns for the `libraries = [...]` array cannot be
    container-patterned; the rule notes the `libraries` keyword only, and
    `attributes = []` is suppressed from expression reads by matching the empty
    list.
  - The `step_library` attribute can be applied to inline or out-of-line
    modules and to modules with outer attributes; the rule keeps the module and
    emits the `#[doc(hidden)] $vis const __RSTEST_BDD_STEP_LIBRARY_<ident>`.
- `rg_proc_macro_expander` builds from the git tag `v0.6.0`
  (`208e17ca3b6d1924b42f2cefe3c49ab73fdf0b6f`) when Cargo fetches with its own
  git client (`CARGO_NET_GIT_FETCH_WITH_CLI=true`); it is not on crates.io. Its
  engine crate reads the bundle text straight from the registry directory; the
  oracle binary therefore selects one export from a chosen bundle directory and
  expands a single written invocation, which is the same path the language
  server takes.
- The engine's `ProcMacroPackage` borrows its `version` and `CfgOptions`, so
  the oracle builds those two values beside the package identity and keeps them
  alive across selection.
- `step_library` keeps the module in its generated sibling const's type path
  as `::rstest_bdd::StepLibraryId`; a renamed runtime dependency renders the
  renamed crate path through `package_path`, confirmed for `ScenarioState` and
  `DataTableRow` in the bundle's test cases.
- The oracle prints `generated` text with syntax-node spacing (tokens
  separated by spaces); the real compiler prints normal formatting. The
  differential comparator must compare parsed declarations, not text, and strip
  spans and bodies the same way on both sides.

## Decision log

- 2026-12-31: Bundle location `tools/rust-glancer/registry/` with the active
  bundle at `expanders/rs/rstest-bdd-macros/0.7.0/`, per the Coding Plan's
  Design Choice 1 and Task 2.
- 2026-12-31: Follow the Coding Plan's scenario fallbacks: `scenario` becomes a
  reads-only rule with an explicit `remove` result; `scenarios!` returns
  `unknown` in item position. Do not emit file-derived test declarations.
- 2026-12-31: Add explicit projectable declarations (`ScenarioState`, the
  `StepArgs` and `DataTable` `TryFrom` impls, `DataTableRow`) from the real
  expansion shapes, with inert bodies and exact signatures/bounds.
- 2026-12-31: The oracle crate is a standalone `[workspace]` package with its
  own committed `Cargo.lock`, so it stays out of the consumer dependency graph
  and its engine dependencies stay pinned to the Rust Glancer `v0.6.0` tag. Its
  binary is built offline against the locked dependencies.
- 2026-12-31: The bundle selector is `crates-io` with `>=0.7.0, <0.8.0` for
  the release line; the workspace fixture staging for `path:` verification is
  still to be added, generated from the same canonical rule files.

## Outcomes & retrospective

Not yet complete.

## Conformance basis

- Issue `leynos/rstest-bdd#1116` and its accepted Coding Plan comment
  (2026-12-30).
- Repository guides: `AGENTS.md`, `docs/developers-guide.md`,
  `docs/releasing-crates.md`, ADR-0030 (offline nested Cargo).
- Rust Glancer `0.6.0` release (`208e17ca3b6d1924b42f2cefe3c49ab73fdf0b6f`)
  procedural-macro documentation and registry language reference.

## Verification plan

- Invariant: every bundle export matches the real expansion for its fixture
  cases, except the recorded exclusions. Method: differential comparison of
  parsed declaration sets; each exclusion must exist on the compiler side and
  never filters the Glancer side. Negative control: deliberately remove the
  library marker, alter a derive signature and add a fabricated method; each
  must fail.
- Invariant: LSP queries depend on the installed bundle. Method: downstream
  LSP cases with a disabled-rule control and an audit that no proc macro is
  compiled for indexing.
- Axiom: Rust Glancer `0.6.0` implements the documented DSL; the real compiler
  and pinned nightly are authoritative for expansion.

## Plan of work

EP-M1: bundle, index and registry-check cases for every export. EP-M2:
differential harness with real-expansion oracle and mutations. EP-M3: LSP
checks, `make test-rust-glancer`, CI/release wiring. EP-M4: documentation, ADR,
full gates and PR.

## Revision note

2026-12-31: Initial living record created while establishing the bundle and
verification design.
