# Roadmap

This roadmap outlines the development plan for the `rstest-bdd` framework,
summarizes the provided design proposal and explains how work is staged into
phases. Phasing keeps implementation incremental and testing rigorous.

## 1. Core mechanics and proof of concept

The primary goal of this phase is to validate the core architectural decision:
using `inventory` for link-time collection of step definitions, which are then
discovered and executed by a procedural macro at runtime.

### 1.1. Project scaffolding

- [x] 1.1.1. Create a new Cargo workspace.
- [x] 1.1.2. Add the `rstest-bdd` library crate.
- [x] 1.1.3. Add the `rstest-bdd-macros` procedural macro crate.

### 1.2. Step registry implementation

- [x] 1.2.1. Define the `Step` struct within `rstest-bdd` to hold metadata
  (keyword, pattern, type-erased run function, source location).
- [x] 1.2.2. Use `inventory::collect!(Step)` to establish the global collection.

### 1.3. Step definition macros

- [x] 1.3.1. Implement the `#[given("...")]` attribute macro in
  `rstest-bdd-macros`.
- [x] 1.3.2. Implement the `#[when("...")]` attribute macro.
- [x] 1.3.3. Implement the `#[then("...")]` attribute macro.
- [x] 1.3.4. Ensure each macro generates an `inventory::submit!` block that
  constructs and registers a `Step` instance.

### 1.4. Scenario orchestrator macro (initial version)

- [x] 1.4.1. Implement a basic `#[scenario(path = "...")]` attribute macro.
- [x] 1.4.2. The macro must, at compile-time, read and parse the specified
  `.feature` file using the `gherkin` crate.
- [x] 1.4.3. The macro must generate a new test function annotated with
  `#[rstest]`.
- [x] 1.4.4. The body of the generated function must, at runtime, iterate
  through the scenario's Gherkin steps and find matching `Step` definitions
  from the `inventory::iter`.
- [x] 1.4.5. For this phase, only support exact, case-sensitive string matching
  with no argument parsing.

### 1.5. Validation

- [x] 1.5.1. Create a simple `web_search.feature` file.
- [x] 1.5.2. Create a `test_web_search.rs` file with corresponding step
  definitions.
- [x] 1.5.3. Create a test function annotated with `#[scenario]` that
  successfully runs the steps via `cargo test`.

## 2. Fixtures and parameterization

This phase focuses on integrating with `rstest`'s core features to manage state
and run data-driven tests, making the framework genuinely useful.

### 2.1. Fixture integration

- [x] 2.1.1. Enhance the step definition macros to inspect the signature of the
  attached function to identify requested fixtures.
- [x] 2.1.2. Modify the `#[scenario]` macro's code generation to correctly
  manage and pass fixtures to the step functions during execution.

### 2.2. Scenario outline support

- [x] 2.2.1. Extend the `#[scenario]` macro to detect `Scenario Outline` and its
  `Examples:` table in the parsed Gherkin Abstract Syntax Tree (AST).
- [x] 2.2.2. The macro generates a single, parameterized `#[rstest]` function.
- [x] 2.2.3. For each row in the `Examples:` table, the macro generates a
  corresponding `#[case(...)]` attribute.

### 2.3. Step argument parsing

- [x] 2.3.1. Implement a parser for `format!`-style placeholders (e.g.,
  `{count:u32}`).
- [x] 2.3.2. The runtime step-matching logic must extract values from the
  Gherkin step text based on these placeholders.
- [x] 2.3.3. Use the `FromStr` trait to convert the extracted string values into
  the types specified in the function signature.

## 3. Advanced Gherkin features and ergonomics

This phase aims for feature-parity with other mature Behaviour-Driven
Development (BDD) frameworks and improves the developer experience.

### 3.1. Advanced Gherkin constructs

- [x] 3.1.1. Implement support for `Background` sections, so their steps run
  before each `Scenario` in a feature file.
- [x] 3.1.2. Implement support for `Data Tables`, initially making the data
  available to the step function as a `Vec<Vec<String>>` (legacy baseline;
  typed support is planned below).
- [x] 3.1.3. Implement support for `Docstring`, making the content available as
  a `String` argument named `docstring`.

### 3.2. Robust error handling

- [x] 3.2.1. The `#[scenario]` macro must emit a `compile_error!` if the
  specified `.feature` file cannot be found or parsed.
- [x] 3.2.2. The `#[scenario]` macro must perform a compile-time check to ensure
  a matching step definition exists for every Gherkin step in the target
  scenario, emitting a `compile_error!` if any are missing.

### 3.3. Typed data table support

- [x] 3.3.1. Add a `datatable` runtime module exposing `DataTableError`,
  `HeaderSpec`, `RowSpec`, `Rows<T>`, and convenience parsers such as
  `truthy_bool` and `trimmed<T: FromStr>`.
- [x] 3.3.2. Implement `TryFrom<Vec<Vec<String>>> for Rows<T>` (with
  `T: DataTableRow`) to split optional headers, build index maps, and surface
  row and column context on errors.
- [x] 3.3.3. Provide `#[derive(DataTableRow)]` and `#[derive(DataTable)]` macros
  with field- and struct-level attributes for column mapping, optional or
  default cells, trimming, tolerant booleans, custom parsers, and row
  aggregation hooks.
- [x] 3.3.4. Update generated wrappers to forward conversion failures by
  formatting the `DataTableError` into the emitted `StepError`, ensuring
  diagnostics reach recorders.
- [x] 3.3.5. Extend documentation (user guide, design document) and add
  integration tests covering headered tables and tolerant boolean parsing.
- [x] 3.3.6. Add compile-fail fixtures covering optional columns and invalid
  attribute combinations.

### 3.4. Tag filtering

- [x] 3.4.1. Allow the `#[scenario]` macro to select scenarios by tag expression
  at macro-expansion time.
- [x] 3.4.2. Extend the `scenarios!` macro to filter scenarios using the same
  tag syntax at macro-expansion time. See
  [design §1.3.4](./rstest-bdd-design.md#134-filtering-scenarios-with-tags).
- [x] 3.4.3. Document tag-expression grammar and precedence (§1.3.4).
- [x] 3.4.4. Filter at macro-expansion time and emit `compile_error!`
      diagnostics
  for invalid tag expressions (explicit empty string `""`, empty parentheses
  `()`, dangling operators). Omitting the `tags` argument applies no filter
  (`error: missing tag (allowed)`). Diagnostics include the byte offset and a
  short reason, e.g.: `error: empty tag string is not allowed (byte offset 42)`
  or `error: invalid tag expression at byte 7: expected tag or '(' after 'and'`.
- [x] 3.4.5. Define tag scope and inheritance:
  - Scenarios inherit `Feature:` tags.
  - `Scenario Outline` cases inherit tags from the outline and their originating
    `Examples:` block.
- [x] 3.4.6. Specify associativity (`and`/`or` left-associative; `not`
  unary-prefix) and reject unknown tokens (`&&`, `||`, `!`) at compile time.
- [x] 3.4.7. Specify case rules and identifier grammar:
  - Tag identifiers are case-sensitive and match `[A-Za-z0-9_.:-]+`.
  - Operator keywords (`and`, `or`, `not`) are case-insensitive and reserved;
    they cannot be used as identifiers.
- [x] 3.4.8. Implement a single shared parser used by both macros to guarantee
  identical semantics.
- [x] 3.4.9. Support an `@allow_skipped` tag and add a `fail_on_skipped`
  configuration option. With this option, skipped scenarios only fail when the
  flag is set and the tag is absent.
- [x] 3.4.10. Add conformance tests for precedence, associativity, and scope:
  - Valid: `@a and not (@b or @c)`
  - Invalid: `@a && @b`, `""`, `()`, `@a and`, `(@a or @b`, `@a or and @b`

### 3.5. Rust 1.85 / Edition 2024 and skipping support

- [x] 3.5.1. Raise the minimum supported Rust version to 1.85 and remove the
  `async_trait` dependency from `World` and writer traits.
  - [x] Set `rust-version = "1.85"` in all Cargo manifests.
  - [x] Record that stable tooling supports Rust 2024 and that contributors
    should use the pinned toolchain for consistent formatting and linting.
  - [x] Remove `async-trait` from dependencies and code imports.
  - [x] Add a Continuous Integration (CI) check that fails if `async-trait`
    reappears.
- [x] 3.5.2. Provide a `skip!` macro that records a `Skipped` outcome and
  short-circuits remaining steps.
- [x] 3.5.3. Expose skipped status through `cargo-bdd` and the JSON and JUnit
  writers. Emit a `<skipped>` child on each `<testcase>` element in JUnit
  output with an optional `message` attribute, and use lowercase `skipped`
  status strings in JSON and the CLI while preserving long messages and
  consistent casing.
- [x] 3.5.4. Document the `skip!` macro, the `@allow_skipped` tag and migration
  guidance for adopting Rust 1.85 / edition 2024.

### 3.6. Boilerplate reduction

- [x] 3.6.1. Implement the `scenarios!("path/to/features/")` macro to
  automatically discover all `.feature` files in a directory and generate a
  test module containing a test function for every `Scenario` found.
- [x] 3.6.2. Harden the `#[scenario]` macro's existing `name` selector with
  compile-time diagnostics: emit an error when the requested title is absent so
  bindings stay robust to feature reordering, and fall back to the index only
  when duplicate titles exist.

## 4. Internationalization and localization

This phase introduces full internationalization (i18n) and localization (l10n)
support, enabling the use of non-English Gherkin, and providing translated
diagnostic messages.

### 4.1. Foundational Gherkin internationalization

- [x] 4.1.1. Implement language detection in the feature file parser by
  recognizing and respecting the `# language: <lang>` declaration.
- [x] 4.1.2. Refactor keyword parsing to be language-aware, relying on the
  `gherkin` crate's `StepType` rather than hardcoded English strings.
- [x] 4.1.3. Add a comprehensive test suite with `.feature` files in multiple
  languages (e.g., French, German, Spanish) to validate correct parsing and
  execution. These tests run in CI to maintain coverage as languages are added.

### 4.2. Localization of library messages with Fluent

- [x] 4.2.1. Integrate the `i18n-embed`, `rust-embed`, and `fluent` crates.
- [x] 4.2.2. Enable required features:
  `i18n-embed = { features = ["fluent-system", "desktop-requester"] }`.
- [x] 4.2.3. Pin minimum supported versions in `Cargo.toml`.
- [x] 4.2.4. Add a minimal `Cargo.toml` example to the docs.
- [x] 4.2.5. Create `.ftl` resource files under an `i18n/` directory for all
  user-facing diagnostic messages. If the macros crate also emits messages,
  maintain a separate `i18n/` in `rstest-bdd-macros` or introduce a shared
  `rstest-bdd-i18n` crate to host common assets.
- [x] 4.2.6. Use `rust-embed` to bundle the localization resources directly into
  the library binary.
- [x] 4.2.7. Missing translation keys or unsupported locales fall back to
  English.
- [x] 4.2.8. Implement the `I18nAssets` trait on a dedicated struct to make
  Fluent resources discoverable.
- [x] 4.2.9. Keep procedural macro diagnostics in English for deterministic
  builds. Localize user-facing runtime messages using a `FluentLanguageLoader`
  at runtime.

### 4.3. Documentation and user guidance

- [x] 4.3.1. Update `README.md` and `docs/users-guide.md` with a new section
  detailing how to use the internationalization features.
- [x] 4.3.2. Add a new example crate to demonstrate writing and running a BDD
  test suite using a non-English language.
- [x] 4.3.3. Update `CONTRIBUTING.md` with guidelines for adding and maintaining
  translations for new diagnostic messages.

## 5. Ergonomics and developer experience

This phase focuses on reducing boilerplate and improving the developer
experience by introducing more powerful and intuitive APIs.

### 5.1. Ergonomic improvements

- [x] 5.1.1. Implicit fixture injection: Automatically inject fixtures when a
  step function's parameter name matches a fixture name, removing the need for
  `#[from(...)]` in most cases. See the
  [user guide](users-guide.md#implicit-fixture-injection) and
  [trybuild](../crates/rstest-bdd/tests/ui_macros/implicit_fixture_missing.rs)
  coverage.
- [x] 5.1.2. Inferred step patterns: Allow step definition macros (`#[given]`,
  etc.) to be used without an explicit pattern string. The pattern will be
  inferred from the function's name (e.g., `fn user_logs_in()` becomes "user
  logs in"). [user guide](users-guide.md#inferred-step-patterns)
- [x] 5.1.3. Streamlined `Result` assertions: Introduce helper macros like
  `assert_step_ok!` and `assert_step_err!` to reduce boilerplate when testing
  `Result`-returning steps.
- [x] 5.1.4. Refined `skip!` macro: Polish the macro's syntax and surface clear
  diagnostics when misused. Coverage: disallow usage outside a step or hook
  (panic with a descriptive message), reject calls from non-test threads,
  verify short-circuit behaviour, and preserve the message in writer outputs.
- [x] 5.1.5. Skipped-step assertions: Provide helper macros for verifying that
  steps or scenarios were skipped as expected.
- [x] 5.1.6. Fallible scenario bodies: Allow `#[scenario]` functions to return
  `Result<(), E>` or `StepResult<(), E>`, returning `Ok(())` for skipped
  scenarios and ensuring `Err` outcomes do not record a pass.
- [x] 5.1.7. Normalize a single leading underscore consistently for implicit
  fixture keys derived from parameter names across `#[scenario]` fixture
  registration and step wrapper extraction, while keeping `#[from(...)]`
  authoritative. Reuse the existing `normalize_param_name()` helper so `_world`
  behaves like `world`, `__world` continues to mean `_world`, and the runtime
  missing-fixture diagnostics no longer diverge between scenario and step macro
  layers. Finish line: implicit fixture lookup follows one rule in both
  directions, coverage proves the scenario and step paths agree, and the user
  guide documents the rule and its `#[from(...)]` escape hatch. Design Doc:
  `docs/adrs/adr-0009-consistent-implicit-fixture-name-normalization.md`.
  Prerequisite: ADR-0009 accepted. (Telefono, Pandalump)

### 5.2. State management and data flow

- [x] 5.2.1. Step return values: Allow `#[when]` steps to return values, which
  can then be automatically injected into subsequent `#[then]` steps, enabling
  a more functional style of testing. Returned values override fixtures of the
  same type.
- [x] 5.2.2. Scenario state management: Introduce a `#[derive(ScenarioState)]`
  macro and a `Slot<T>` type to simplify the management of shared state across
  steps, reducing the need for manual `RefCell<Option<T>>` boilerplate.

### 5.3. Advanced ergonomics

- [x] 5.3.1. Struct-based step arguments: Introduce a `#[step_args]` derive
  macro to allow multiple placeholders from a step pattern to be parsed
  directly into the fields of a struct, simplifying step function signatures.

## 6. Extensions and tooling

These tasks can be addressed after the core framework is stable and are aimed
at improving maintainability and IDE integration.

### 6.1. Diagnostic tooling

- [x] 6.1.1. Create a helper binary or `cargo` subcommand (`cargo bdd`).
- [x] 6.1.2. Implement a `list-steps` command to print the entire registered
  step registry.
- [x] 6.1.3. Implement a `list-unused` command to report definitions never
  executed.
- [x] 6.1.4. Implement a `list-duplicates` command to group duplicate
  definitions.
- [x] 6.1.5. Report skipped scenarios and their reasons.
  - Provide a `cargo bdd skipped --reasons` subcommand that lists each skipped
    scenario with its file, line, and message.
  - Allow `cargo bdd steps --skipped` to filter the step registry for
    definitions bypassed at runtime.
  - Both commands accept `--json` and emit objects with fields `feature`
    (path), `scenario` (title), `line` (number), `tags` (list of strings, such as
    `@allow_skipped`) and `reason` (text, omitted when there is none).

- [x] 6.1.6. Layer the diagnostic tool's settings with OrthoConfig v0.10.0.
  - Take `ortho_config` with default features in `crates/cargo-bdd` only, and
    raise that crate's `rust-version` to 1.89 while the libraries stay at 1.88.
  - Let `--skipped`, `--reasons`, and both `--json` flags be set from a
    `[cmds.<subcommand>]` table in the default-discovered TOML files, including
    `.cargo_bdd.toml` and XDG `cargo_bdd/config.toml`, or from
    `CARGO_BDD_CMDS_<SUBCOMMAND>_<FIELD>`, with defaults below files, files
    below environment, and environment below the command line.
  - Accept both `cargo bdd <subcommand>` and `cargo-bdd <subcommand>`, and
    leave the flat form's help, output, exit statuses and streams unchanged
    when nothing is configured.

  The decision and its boundary are recorded in
  [ADR 0026](adrs/adr-0026-adopt-ortho-config-for-the-cargo-bdd-cli.md) and
  [design §3.6a](rstest-bdd-design.md#36a-cargo-bdd-configuration-boundary-adr-0026).

### 6.2. IDE integration

- [ ] 6.2.1. Investigate creating a `rust-analyzer` procedural macro server to
  provide autocompletion and "Go to Definition" from `.feature` files.
- [ ] 6.2.2. Alternatively, develop a dedicated VS Code extension to provide
  this functionality.
- [ ] 6.2.3. Surface skipped scenario information in IDE plug-ins using the JSON
  fields `feature`, `scenario`, `line`, `tags` and `reason`.

### 6.3. Advanced hooks

- [ ] 6.3.1. Explore adding explicit teardown hooks that are guaranteed to run
  after a scenario, even in the case of a panic (e.g., `#[after_scenario]`).

### 6.4. Performance optimization

- [ ] 6.4.1. Implement caching for parsed Gherkin ASTs in the `OUT_DIR` to
  reduce compile-time overhead, only reparsing files on modification.

## 7. Language server foundations

This phase delivers the first `rstest-bdd-server` release, focused on
navigation between Rust step definitions and Gherkin features, plus on-save
consistency diagnostics. Real-time analysis and autocomplete remain out of
scope until the core workflow is stable.

### 7.1. Server scaffolding

- [x] 7.1.1. Add a new `rstest-bdd-server` crate (binary `rstest-bdd-lsp`) that
  depends on `async-lsp`, `gherkin`, and the shared pattern parser to align
  semantics with the macros.
- [x] 7.1.2. Implement Language Server Protocol (LSP) initialize/shutdown
  handlers, crate-root discovery via `cargo metadata`, and structured logging
  configurable through environment variables.

### 7.2. Indexing pipeline

- [x] 7.2.1. Parse `.feature` files with `gherkin` on save to capture steps, doc
  strings, tables, example columns, and byte offsets.
- [x] 7.2.2. Parse Rust files with `syn` to collect `#[given]`, `#[when]`, and
  `#[then]` functions, including pattern strings, keyword, parameter list, and
  expectations for tables or doc strings.
- [x] 7.2.3. Compile step patterns with `rstest-bdd-patterns` and populate an
  in-memory registry keyed by keyword, invalidated incrementally on file change
  notifications.

### 7.3. Navigation handlers

- [x] 7.3.1. Implement `textDocument/definition` to jump from a Rust step
  function to every matching feature step using keyword-aware regex matching.
- [x] 7.3.2. Implement `textDocument/implementation` to jump from a feature step
  to all matching Rust implementations, returning multiple locations when
  duplicates exist.

### 7.4. Diagnostics (on save)

- [x] 7.4.1. Emit diagnostics for unimplemented feature steps and unused step
  definitions by cross-referencing the registry.
- [x] 7.4.2. Validate placeholder counts, typed placeholders, and data table or
  docstring expectations against function signatures, emitting precise byte
  offsets in the source.
- [x] 7.4.3. Check scenario outline example columns against referenced
  parameters, flagging missing or surplus columns in either the feature or test
  binding.

### 7.5. Packaging and editor enablement

- [x] 7.5.1. Ship CLI options for log level, workspace root, and debounce
  interval; document VS Code, Zed, and Neovim launch examples in
  `docs/rstest-bdd-language-server-design.md` and the user guide. Finish line:
  `rstest-bdd-lsp --help` lists all three flags, and the user guide contains
  working editor snippets for VS Code, Neovim, and Zed. See
  `rstest-bdd-language-server-design.md` §7.5 "Packaging and editor enablement".
- [x] 7.5.2. Add smoke tests that start the server, answer a definition
  request, and emit diagnostics for one feature file; gate them in CI. Finish
  line: three smoke tests pass in `make test` (initialize/shutdown, definition
  navigation, diagnostic publication). See
  `rstest-bdd-language-server-design.md` §7.5 "Smoke tests".

## 8. Async step execution

This phase introduces Tokio-based asynchronous scenario execution, enabling
async test functions with proper fixture integration under the Tokio runtime.
Multi-thread mode remains out of scope until the fixture storage model is
redesigned. For the full architectural decision record, see
[ADR-0001](adrs/adr-0001-async-fixtures-and-test.md).

**Note:** This phase includes native async step bodies. Async scenarios await
`AsyncStepFn` step handlers sequentially, while synchronous steps run through
the sync handler directly for minimal overhead. Async-only steps can still be
executed from synchronous scenarios via a blocking fallback (with safeguards
against nested Tokio runtimes).

### 8.1. Async step registry

- [x] 8.1.1. Define `StepFuture<'a>` type alias for the step wrapper return
  type.
- [x] 8.1.2. Implement `AsyncStepFn` wrapper type that returns `StepFuture`.
- [x] 8.1.3. Update `Step` struct to store async step wrappers alongside sync.
- [x] 8.1.4. Generate wrapper code that normalizes sync step definitions into
  the async interface, wrapping results in immediately ready futures.

### 8.2. Tokio current-thread integration

- [x] 8.2.1. Add `runtime` argument to `scenarios!` macro accepting
  `"tokio-current-thread"`.
- [x] 8.2.2. Generate `#[tokio::test(flavor = "current_thread")]` attribute for
  async scenario tests.
- [x] 8.2.3. Preserve `RefCell`-backed fixture model for mutable borrows across
  `.await` points.
- [x] 8.2.4. Support `#[scenario]` macro with explicit `#[tokio::test]`
  annotation for manual async scenario tests.

### 8.3. Unwind and skip handling

- [x] 8.3.1. Reuse sync unwind/skip handling by calling sync handler directly.
- [x] 8.3.2. Preserve `skip!` interception (sync path remains unchanged).
- [x] 8.3.3. Maintain panic context (step index, keyword, text,
  feature/scenario metadata) in async error reports.
- [x] 8.3.4. Support `async fn` step definitions by generating async wrappers
  that await the user step future.
- [x] 8.3.5. Update the async scenario executor to await `execute_step_async`
  for each step.
- [x] 8.3.6. Provide a blocking sync fallback for async-only steps in
  synchronous scenarios, with safeguards against nested Tokio runtimes.
- [x] 8.3.7. Record skips without unwinding so skipping works under
  `panic = "abort"` and the Cranelift backend. Add a
  `#[scenario(skip_unless = …)]` precondition and a `StepResult`-returned skip
  marker, preserve `fail_on_skipped` and `@allow_skipped` semantics, and prove
  both routes in a `panic = "abort"` test lane.

### 8.4. Documentation and migration

- [x] 8.4.1. Document async scenario execution in the user guide (see
  [users-guide.md §Async scenario execution](users-guide.md#async-scenario-execution)).
- [x] 8.4.2. Document Tokio current-thread limitations (blocking operations,
  nested runtimes, `spawn_local` patterns) in the design document §2.5.
- [x] 8.4.3. Update design document §2.5 with implementation status.

## 9. Harness adapters and attribute plugins

This phase implements ADR-0027 by introducing a harness adapter layer and an
attribute policy plugin interface, so Tokio and GPUI integrations live in
opt-in crates rather than the core runtime or macros.

### 9.1. Harness adapter core

- [x] 9.1.1. Add `rstest-bdd-harness` with the harness adapter trait and shared
  runner types.
- [x] 9.1.2. Provide `StdHarness` as the default synchronous implementation.
- [x] 9.1.3. Define the attribute policy plugin interface and a default policy
  that emits only `#[rstest::rstest]`.

### 9.2. Macro integration

- [x] 9.2.1. Extend `#[scenario]` and `scenarios!` with
  `harness = path::ToHarness` and optional `attributes = path::ToPolicy`.
- [x] 9.2.2. Delegate scenario execution to the selected harness adapter.
- [x] 9.2.3. Treat `runtime = "tokio-current-thread"` as a compatibility alias
  for the Tokio harness adapter.
- [x] 9.2.4. Activate the `runtime = "tokio-current-thread"` compatibility
  alias so that `resolve_harness_path` resolves it to
  `rstest_bdd_harness_tokio::TokioHarness`. Update the doc comment on
  `resolve_harness_path` and the test
  `resolve_harness_path_runtime_alias_resolves_to_tokio_harness` to reflect the
  new resolved behaviour. Emit a deprecation warning, recommending
  `harness = rstest_bdd_harness_tokio::TokioHarness` as the canonical form.
  Delivered 2026-03-16. The alias now resolves to `TokioHarness` path and
  generates synchronous scenario test functions; the deprecated comment is
  updated; deprecation warning emitted via `emit_warning!`; behavioural tests
  (`runtime_compat_alias.rs`, `async_scenario.rs`) and documentation updated.
  Prerequisite: 9.3.2 delivered. Design Doc: §2.5.5, §2.7.3. (Doggylump,
  DevBoxer)

### 9.3. Tokio harness plugin crate

- [x] 9.3.1. Create `rstest-bdd-harness-tokio`. Finish line: crate exists as a
  workspace member, exports `TokioHarness` and `TokioAttributePolicy`, and all
  quality gates pass. Prerequisite: 9.2 complete. Design Doc: §2.7.4.
- [x] 9.3.2. Move Tokio runtime wiring and async entry points into the adapter.
  Finish line: `TokioHarness` implements `HarnessAdapter` using a
  current-thread runtime with `LocalSet`; unit and behavioural tests pass.
  Prerequisite: 9.3.1 scaffold. Design Doc: §2.7.4.
- [x] 9.3.3. Provide a Tokio attribute policy plugin (current-thread flavour).
  Finish line: `TokioAttributePolicy` emits `#[rstest::rstest]` and
  `#[tokio::test(flavor = "current_thread")]`; unit and behavioural tests pass.
  Prerequisite: 9.3.1 scaffold. Design Doc: §2.7.4.
- [x] 9.3.4. Wire `AttributePolicy::test_attributes()` into macro codegen. The
  macro currently ignores the attribute policy and always emits only
  `#[rstest::rstest]`. Update `assemble_test_tokens_with_harness` (and the
  non-harness path) to call `test_attributes()` on the resolved policy and emit
  the returned attributes on the generated test function. Finish line: a
  scenario using `attributes = TokioAttributePolicy` emits
  `#[tokio::test(flavor = "current_thread")]` in expanded output; existing
  tests continue to pass. Prerequisite: 9.3.3 delivered. Design Doc: §2.7.2,
  §2.7.3. (Pandalump)
- [x] 9.3.5. Document the `yield_now` single-tick drain limitation in
  `TokioHarness::run`. The current implementation yields once after
  `request.run()`, which is sufficient for single-poll `spawn_local` tasks but
  may not drive multi-poll futures to completion. Either strengthen the drain
  logic (e.g. loop until the `LocalSet` is idle) or add a doc comment and
  user-guide note explaining the constraint and recommending `.await`-based
  patterns inside steps for reliable completion. Finish line: limitation is
  documented or drain logic is hardened; behavioural test validates the chosen
  approach. Prerequisite: 9.3.2 delivered. Design Doc: §2.7.4. (Buzzy Bee)
- [x] 9.3.6. Add `StdHarness` behavioural tests for parity with `TokioHarness`
  coverage. `StdHarness` currently has no dedicated behavioural tests beyond
  being the implicit default. Add tests exercising metadata forwarding, closure
  execution, and panic propagation. Finish line: at least three behavioural
  tests for `StdHarness` pass in `make test`. Prerequisite: 9.1.2 delivered.
  Design Doc: §2.7.1. (Dinolump)
- [x] 9.3.7. Add a negative integration test for `async fn` step definitions
  combined with `harness = TokioHarness`. Verify that this combination produces
  the expected compile-time error via a `trybuild` compile-fail fixture. Finish
  line: `trybuild` test asserts the diagnostic message; `make test` passes.
  Prerequisite: 9.3.2 delivered. Design Doc: §2.7.3, §2.7.4. (Doggylump)
- [x] 9.3.8. Add a simple Tokio async demonstration application and BDD test
  suite under `examples/`, similar in scope to the existing demonstration
  applications. The example should exercise `TokioHarness` and
  `TokioAttributePolicy` in an end-to-end crate with asynchronous application
  behaviour and feature scenarios. Finish line: a new example crate and its BDD
  suite run successfully via `make test`, and the user guide links to it as the
  canonical Tokio harness example. Delivered via `examples/tokio-reminders`.
  Prerequisite: 9.3.4 delivered. Design Doc: §2.7.4. (Dinolump)

### 9.4. GPUI harness plugin crate

- [x] 9.4.1. Design the fixture injection mechanism for framework harnesses.
  The original `HarnessAdapter::run` signature wrapped a `FnOnce() -> T`
  closure that was opaque to the harness — the harness could not inject
  framework-specific resources (e.g. `TestAppContext`, `bevy::ecs::World`) into
  step functions. Produce an ADR evaluating approaches (thread-local
  convention, associated `Context` type on `HarnessAdapter`, or a `StepContext`
  extension trait) and select one that works for both GPUI and Bevy. Finish
  line: ADR is merged and the chosen approach is reflected in the
  `HarnessAdapter` trait (or documented as a convention). Delivered via
  `docs/adrs/adr-0007-harness-context-injection.md`. Prerequisite: 9.3.4
  delivered (attribute wiring unblocks full policy integration). (Telefono)
- [x] 9.4.2. Create `rstest-bdd-harness-gpui`.
- [x] 9.4.3. Execute scenarios inside the GPUI test harness and inject fixtures
  such as `TestAppContext`.
- [x] 9.4.4. Provide the matching GPUI test attribute policy plugin.
- [x] 9.4.5. Add a simple GPUI demonstration application and BDD test suite
  under `examples/`, similar in scope to the existing demonstration
  applications. The example should exercise `GpuiHarness` and
  `GpuiAttributePolicy` end-to-end and demonstrate step access to injected
  `TestAppContext`. Finish line: a new example crate and its BDD suite run
  successfully via `make test`, with any required native-library setup clearly
  documented in the user guide. Prerequisite: 9.4.4 delivered. Design Doc:
  §2.7.4. Delivered via `examples/gpui-counter`. (Dinolump)

### 9.5. Context injection mechanism

- [x] 9.5.1. Write ADR-0007: Harness context injection. Evaluate three
  approaches — (a) thread-local convention, (b) associated `Context` type on
  `HarnessAdapter`, and (c) `StepContext` extension trait — and select one. The
  recommended direction is an associated `Context: 'static` type on
  `HarnessAdapter`; the harness passes a value of that type to
  `request.run(context)`, and `ScenarioRunRequest` fixes the type it accepts;
  the sketch is
  `pub trait HarnessAdapter { type Context: 'static; fn run<T>(&self,
  request: ScenarioRunRequest<'_, Self::Context, T>) -> T; }`.
  This is a breaking change to the `HarnessAdapter` trait but provides
  type-safe, per-harness fixture injection without thread-local indirection.
  The ADR must address migration of `StdHarness` (where `Context = ()`),
  `TokioHarness`, and the impact on macro codegen. Finish line: ADR-0007 is
  merged. Delivered via `docs/adrs/adr-0007-harness-context-injection.md`.
  Prerequisite: 9.4.1 design task complete. (Telefono, Pandalump)
- [x] 9.5.2. Implement `HarnessAdapter::Context` in `rstest-bdd-harness`.
  Update the trait, `StdHarness` (`Context = ()`), `ScenarioRunRequest`, and
  macro codegen to thread the context type through. Finish line: existing tests
  pass with `StdHarness` and `TokioHarness` updated; `Context` is available
  inside the runner closure. Delivered via `HarnessAdapter::Context`,
  `ScenarioRunRequest<'_, C, T>`, and macro harness codegen updates.
  Prerequisite: ADR-0007 merged. (Pandalump)
- [x] 9.5.3. Update `TokioHarness` to use `Context` (e.g.
  `Context = tokio::runtime::Handle` or `()`) and validate that `spawn_local`
  patterns still work. Finish line: Tokio harness tests pass with the new trait
  surface. Delivered with `TokioHarness` implementing
  `HarnessAdapter<Context = ()>` and updated behavioural coverage.
  Prerequisite: 9.5.2. (Buzzy Bee)
- [x] 9.5.4. Make `HarnessAdapter::run` return
  `Result<T, HarnessError>` so harness initialization failures are propagated
  rather than panicked. Finish line: `HarnessError` type in
  `rstest-bdd-harness`, `HarnessResult` alias re-exported from crate root, all
  first-party harnesses and macro-generated delegation updated,
  `FailingHarness` integration test added, ADR-0007 and user/developer guides
  updated. Closes `#443`. (Pandalump)

### 9.6. Documentation and validation

- [x] 9.6.1. Update the harness adapter chapter in the user guide and design
  docs to reflect delivered 9.3 outcomes, the attribute policy wiring (9.3.4),
  and the context injection mechanism (9.5). Finish line: `docs/users-guide.md`
  now leads with explicit harness and attribute-policy configuration, documents
  the Tokio compatibility alias as deprecated legacy syntax, records
  `rstest_bdd_harness_context`-based context injection, and clarifies the
  current first-party policy-resolution trust model for Tokio and GPUI.
  `docs/rstest-bdd-design.md` records the delivered architecture and validation
  surface, and `make check-fmt`, `make lint`, and `make test` pass.
  Prerequisite: 9.5.3. Delivered 2026-03-22. (Pandalump)
- [x] 9.6.2. Add integration tests covering attribute policy resolution for
  GPUI once 9.4 is delivered. Prerequisite: 9.4.3. (Pandalump)
- [x] 9.6.3. Add a third-party harness cookbook documenting how to write a
  custom `HarnessAdapter` (for example, `rstest-bdd-harness-bevy`), including
  the `Context` type, attribute policy, and `Cargo.toml` configuration. Finish
  line: cookbook section in the user guide with a working example. Delivered
  2026-05-08. (Dinolump)

### 9.7. Harness-led attribute-policy defaults

These items were gated on ADR-0008 being accepted. They shipped under
maintainer authorization before ADR-0008 was accepted on 2026-09-14; the
prerequisite is now satisfied.

- [x] 9.7.1. Extend first-party policy hint resolution so known harness paths
  can imply default test-attribute hints when `attributes = ...` is omitted.
  Add canonical mappings for `StdHarness`, `TokioHarness`, and `GpuiHarness`,
  and implement the precedence rules defined in ADR-0008. Finish line: shared
  helpers resolve the same hint from either the first-party harness path or the
  first-party attribute-policy path, with unit tests for unknown third-party
  paths and precedence edge cases. Prerequisite: ADR-0008 accepted; 9.3.4 and
  9.4.4 delivered. Design Doc:
  `docs/adrs/adr-0008-harness-led-attribute-policy-defaults.md`,
  `docs/rstest-bdd-design.md` §2.7.3. Delivered 2026-05-08. The shared policy
  resolver now has regression coverage proving first-party harness paths and
  their matching attribute-policy paths resolve to the same hints. This shipped
  under maintainer authorization before ADR-0008 was accepted on 2026-09-14;
  the prerequisite is now satisfied. (Pandalump)
- [x] 9.7.2. Update `#[scenario]` and `scenarios!` code generation so
  first-party harnesses imply their default attribute policies when
  `attributes = ...` is omitted, while explicit `attributes = ...` remains
  authoritative. Preserve `attributes`-only configuration, harness-only
  configuration, current attribute de-duplication rules, and the ADR-0008
  precedence order. Finish line: generated test attributes for `StdHarness`,
  `TokioHarness`, and `GpuiHarness` match their first-party defaults without
  requiring paired `attributes = ...`, and explicit override scenarios still
  expand correctly. Prerequisite: 9.7.1. Design Doc:
  `docs/adrs/adr-0008-harness-led-attribute-policy-defaults.md`,
  `docs/rstest-bdd-design.md` §2.7.3. Delivered 2026-05-14. The codegen path
  already routed both `#[scenario]` and `scenarios!` through the ADR-0008
  resolver; this item adds regression coverage for synchronous Tokio harness
  omission, first-party de-duplication, and harness-only Tokio `scenarios!`
  expansion with an async step. This shipped under maintainer authorization
  before ADR-0008 was accepted on 2026-09-14; the prerequisite is now
  satisfied. (Pandalump, Doggylump)
- [x] 9.7.3. Add unit, trybuild, and behavioural coverage for harness-led
  defaults and explicit overrides across the first-party harnesses. Cover
  harness-only scenarios, explicit override scenarios, attributes-only
  scenarios, and unknown third-party harness paths where relevant. Finish line:
  tests prove that harness-only Tokio and GPUI scenarios receive their
  first-party test attributes when the generated signature permits it, explicit
  overrides win, `attributes`-only behaviour remains unchanged, harness
  initialization errors propagate before step execution, and harness-dependent
  steps fail loudly when only an attribute policy is supplied. Prerequisite:
  9.7.2. Design Doc:
  `docs/adrs/adr-0008-harness-led-attribute-policy-defaults.md`. Delivered
  2026-05-21 with unit coverage for precedence and unknown-path negatives,
  trybuild fixtures for first-party override and attributes-only expansion,
  behavioural Tokio and GPUI scenario coverage, and runtime error-path and
  mismatch coverage added for issue #498. (Buzzy Bee)
- [x] 9.7.4. Update the user guide, design document, and first-party example
  prose to lead with harness-only configuration once the default-inference
  behaviour lands. Retain `attributes = ...` as an override pattern and keep
  the current third-party caveats explicit. Finish line: `docs/users-guide.md`
  and `docs/rstest-bdd-design.md` recommend harness-led defaults for the
  first-party integrations, examples no longer require both parameters by
  default, and `make markdownlint` passes. Prerequisite: 9.7.3. Design Doc:
  `docs/adrs/adr-0008-harness-led-attribute-policy-defaults.md`. Delivered
  2026-05-26 with harness-only Tokio and GPUI example code, updated guide,
  design, and migration prose, focused example tests, full repository gates,
  and CodeRabbit review. (Dinolump)

## 10. First-cut beta feedback: v0.6.0-beta2 quick wins

The first downstream beta migration showed that the harness architecture is
usable, but that stateful GPUI adoption needs clearer defaults, diagnostics,
and examples before the final v0.6.0 release. This phase prioritizes small,
non-breaking changes that make the current model easier to adopt without
changing the public trait contracts.

### 10.1. Remove avoidable harness adoption friction

- [x] 10.1.1. Users of first-party adapters can depend only on the adapter
  crate in `Cargo.toml`; `rstest-bdd-harness` is required only for custom
  harness implementations or explicit use of the base harness API. Finish line:
  `docs/v0-6-0-migration-guide.md` contains the plain BDD, Tokio, GPUI, and
  custom harness dependency matrix, and fixture-generation tests or docs prove
  first-party adapters compile without a direct base-harness dependency. Design
  Doc: `docs/rstest-bdd-design.md` §2.7.6.3. (Dinolump)
- [x] 10.1.2. Provide detailed missing-fixture diagnostics that include the
  requested fixture name and type, the list of inserted fixtures from
  `StepContext::available_fixtures()`, and, when `rstest_bdd_harness_context`
  is absent, a suggested harness to select. Finish line: a regression test
  reproduces the missing-fixture failure and asserts the diagnostic contains
  the requested fixture name, requested type, inserted fixture list, and
  harness suggestion. Design Doc: `docs/rstest-bdd-design.md` §2.7.6.3.
  (Telefono)
- [x] 10.1.3. The feature-gated GPUI test suite provides realistic harness
  regression coverage beyond the counter example: it creates a window, persists
  durable entity/window handles, reconstructs visual context per step, resets
  scenario state before assignment, and documents the reset protocol in
  comments. Finish line: the automated GPUI suite passes in CI with a scenario
  that creates a window, carries handles across steps, reconstructs visual
  context, and includes reset-protocol comments. Prerequisite: 9.4.5. Design
  Doc: `docs/rstest-bdd-design.md` §2.7.6.2. (Doggylump)
- [x] 10.1.4. Failing GPUI scenarios include the scenario name in logs where
  `GpuiHarness` and `gpui::TestAppContext` permit it, or the harness docs
  document the upstream limitation, so developers can quickly orientate failing
  scenarios. Finish line: a failing-harness regression asserts the scenario
  name appears in emitted diagnostics, or the GPUI harness docs state the
  upstream limitation and link the skipped test. Prerequisite: 9.4.3. Design
  Doc: `docs/rstest-bdd-design.md` §2.7.5. (Buzzy Bee) Delivered (affirmative
  branch): the scenario name is embedded in the augmented panic message and
  tracing events by `augmented_panic_message` in
  `crates/rstest-bdd-harness-gpui/src/gpui_harness.rs`. Regression coverage:
  `crates/rstest-bdd-harness-gpui/tests/scenario_name_in_logs.rs` and the
  `augmented_panic_message_includes_scenario_name_for_payload_type` test.

### 10.2. Update adoption documentation before v0.6.0 final

- [x] 10.2.1. Users can migrate a stateful GPUI test without reading macro
  expansion or GPUI harness source. The user guide and migration guide cover
  `GpuiHarness`, the reserved harness-context fixture key, durable
  entity/window handles, `VisualTestContext` reconstruction, and the explicit
  world-reset protocol. Finish line: `make markdownlint` passes and the user
  guide plus migration guide each include a GPUI playbook covering all listed
  topics. Design Doc: `docs/rstest-bdd-design.md` §2.7.6.2. (Dinolump)
  Delivered 2026-06-04: the user guide carries a complete "Stateful GPUI
  scenarios with durable handles" playbook that mirrors the regression suite
  identifier-for-identifier, and the v0.6.0 migration guide carries a matching
  "Migrate a stateful GPUI test" subsection inside "Adopt GPUI harness
  configuration", with the design-document schematic at §2.7.6.2 realigned to
  the regression-suite shape in the same commit set. See
  `docs/execplans/10-2-1-migration-guide-for-gpui-stateful-tests.md`.
- [x] 10.2.2. The migration guide provides a troubleshooting entry explaining
  the `E0499`/`E0502` symptoms for two mutable `StepContext` fixtures, why the
  pattern fails, and recommended workarounds before downstream users reach
  compiler-error archaeology. Finish line: `docs/v0-6-0-migration-guide.md`
  contains the troubleshooting entry and links to the borrow-constraint design
  subsection. Design Doc: `docs/rstest-bdd-design.md` §2.7.6.1. (Telefono)
  Delivered 2026-06-06: the v0.6.0 migration guide now includes "Two mutable
  fixtures trigger `E0499` or `E0502`" inside "Common errors and fixes", with
  failing GPUI and non-GPUI shapes, the generated-wrapper rationale, and the
  three v0.6-compatible escape hatches. See
  `docs/execplans/10-2-2-e0499-e0502-troubleshooting-guide.md`.
- [x] 10.2.3. The v0.6.0 migration guide warns users to run downstream tests
  through the repository's CI-equivalent gate and to run feature-gated tests,
  such as `cargo test --all-features` or a project `make test`, before API
  diagnosis. Finish line: the migration checklist names both command shapes and
  `make markdownlint` passes. Design Doc: `docs/rstest-bdd-design.md` §2.7.6.3.
  (Doggylump) Delivered 2026-06-07: the v0.6.0 migration checklist now tells
  downstream users to run `cargo test --workspace --all-features` or their
  Continuous Integration (CI)-equivalent gate, such as `make test`, before
  assuming v0.6.0 broke their API. See
  `docs/execplans/10-2-3-migration-guide-downstream-test-advice.md`.
- [x] 10.2.4. The GPUI playbook and design snippets state which gpui version
  they target and carry a vendored-to-published `gpui 0.2.2` mapping table
  documenting the four API shape differences, so downstream adopters using the
  published crate do not encounter a silent compile-error mismatch. Finish
  line: a which-gpui banner and the mapping table appear in both
  `docs/users-guide.md` and `docs/rstest-bdd-design.md`; `make markdownlint`
  passes. Design Doc: `docs/rstest-bdd-design.md` §2.7.6.2. Delivered
  2026-06-13: corrected the published-column window-handle row in the
  vendored-to-published `gpui 0.2.2` mapping table in both
  `docs/users-guide.md` and `docs/rstest-bdd-design.md` (published
  `VisualTestContext` exposes `window_handle()` via the `VisualContext` trait),
  reconciled the two tables, and added a drift gate. See
  `docs/execplans/10-2-4-gpui-version-banner-and-mapping-table.md`. Follow-up
  2026-06-16: extended the Python lint, format, and type-check targets to
  include `scripts/tests/`, fixed the mapping-table test lint debt, and
  revalidated the branch-wide `make lint` gate.
- [x] 10.2.5. A lint-clean playbook variant compiles under a pedantic lint
  profile, including `clippy::shadow_reuse`, `clippy::expect_used`, and the
  in-house `no_unwrap_or_else_panic` lint. Finish line: the playbook in
  `docs/users-guide.md` offers a no-shadowing, no-`unwrap_or_else`-panic
  accessor variant using `let … else { panic!(…) }`. Design Doc:
  `docs/rstest-bdd-design.md` §2.7.6.2. Delivered 2026-06-21: converted the
  GPUI playbook and executable regression suite to the
  `let … else { panic!(…) }` accessor form, removed the repository's panicking
  `unwrap_or_else` escape hatch, and wired Whitaker `no_unwrap_or_else_panic`
  into `make lint`. See
  `docs/execplans/10-2-5-playbook-variant-compiles-under-pedantic-lint-profile.md`
  and `docs/adrs/adr-0013-adopt-whitaker-no-unwrap-or-else-panic.md`.
  Follow-up 2026-06-24: extracted private helpers for repeated trybuild
  fixture-file writing and std, Tokio, and GPUI harness execution boilerplate,
  then restricted root-level pytest collection to `scripts/tests` so Dylint's
  generated Whitaker source under `target/whitaker` is not collected by
  coverage jobs. Validation: root `uv run pytest -v` collected 33
  `scripts/tests` items and no `target/...` files; `make check-fmt`,
  `make lint`, and `make test` passed. Follow-up 2026-06-27: added
  deterministic pytest coverage for the `lint-whitaker` Makefile target using
  clean and failing fixture crates, added Rust regression tests proving
  `write_fixture_file` preserves its original panic labels, and changed
  `make test` to run every test under `scripts/tests` so new Python integration
  tests enter the normal gate. Validation: `make check-fmt`,
  `mbake validate Makefile`, `make markdownlint`, `make lint`, `make test`,
  `make nixie`, and root `uv run pytest -v` passed; root pytest collected 35
  `scripts/tests` items and no `target/...` files. CodeRabbit `review --agent`
  completed after the requested rate-limit backoff with zero findings.
  Follow-up 2026-06-27: fixed the Linux CI cache-hit path by giving the
  Whitaker cache step an id and skipping `Install Dylint tools` when the cache
  already restores `cargo-dylint` and `dylint-link`, preserving the cache
  optimization without using `cargo install --force`. Validation:
  `actionlint .github/workflows/ci.yml`, `make markdownlint`, `make lint`, and
  `make nixie` passed; CodeRabbit `review --agent` completed with zero
  findings. Follow-up 2026-06-28: review findings were verified against current
  code. The CI cache and behavioural Tokio helper findings were already
  addressed; remaining valid localization, Tokio unit-test, ADR/prose,
  users-guide, and Whitaker Python test comments were fixed. Validation:
  `make check-fmt`, `make lint`, `make typecheck`, `make test`, and
  `make markdownlint` passed; CodeRabbit `review --agent` completed with zero
  findings. Follow-up 2026-06-28: fixed developer-guide punctuation, replaced
  the migration guide's deprecated `.unwrap_or_else(|| panic!(...))`
  suggestion, and corrected a non-preferred spelling of `optimization`.
  Validation: `make fmt`, `make markdownlint`, `make nixie`, and
  `git diff --check` passed; CodeRabbit `review --agent` completed with zero
  findings. Follow-up 2026-06-28: fixed the Whitaker Dylint library path so
  Dylint sees `nightly-2025-09-18`, not a host-suffixed rustup channel.
  Validation passed with `mbake validate Makefile`, `make check-fmt`,
  `make lint-whitaker`,
  `uv run pytest -v scripts/tests/test_whitaker_lint_gate.py`, `make lint`, and
  `make test`; CodeRabbit `review --agent` completed with zero findings.
- [x] 10.2.6. The playbook documents how cargo-nextest's process-per-test
  scheduling interacts with `#[serial]` and per-process thread-local scenario
  state. Finish line: the playbook in `docs/users-guide.md` states that
  `#[serial]` is required for `cargo test`, redundant-but-harmless under
  nextest (process-per-test already isolates per-process state), and that
  cross-process exclusivity requires `#[file_serial]` or a nextest test-group.
  Design Doc: `docs/rstest-bdd-design.md` §2.7.6.7. Delivered 2026-06-27:
  promoted the guidance to a runner-agnostic user-guide subsection, corrected
  the `#[file_serial]` `file_locks` caveat and the nextest redundancy wording,
  added worked `#[file_serial]` and nextest test-group examples, and added
  `scripts/check_serial_nextest_matrix.py` to keep the user-guide and design
  matrices in step. See
  `docs/execplans/10-2-6-documents-nextest-process-per-test-scheduling-and-serial-interaction.md`.
- [x] 10.2.7. A bulk-migration cookbook in the user guide shows how to share
  one durable-handle step library across many GPUI scenarios in a single
  consuming crate, so teams migrating large test suites do not copy the helper
  code per-scenario. Finish line: a cookbook subsection is present in
  `docs/users-guide.md`. Design Doc: `docs/rstest-bdd-design.md` §2.7.6.2.
  Delivered 2026-07-06: expanded the user-guide "Bulk-migration cookbook" to
  share the whole step library (given/when/then plus the state scaffolding) in
  one `#[path]`-included module per crate, framed as the beta shape that v0.6.0
  final (10.3.1/10.3.2) shrinks, with inventory-per-binary and `pub`/
  subdirectory rationale, the module-qualified `#[from(...)]` form, and the
  GPUI specialization bridged to published `gpui 0.2.2` via the mapping table
  and cross-linked to `stateful_window.rs`. Backed by a harness-agnostic
  runtime reference suite
  (`crates/rstest-bdd/tests/common/bulk_migration_steps.rs` shared by
  `bulk_migration_cookbook_a`/`_b` across two feature files, with zero steps in
  the bindings) and a required trybuild compile-pass mirror
  (`scenario_bulk_migration_cookbook.rs`). Design §2.7.6.2 and the developer
  guide record the convention. A six-lens Logisphere design review moved the
  validation vehicle from a feature-gated GPUI suite to the harness-agnostic
  proof. See `docs/execplans/10-2-7-gpui-bulk-migration-cookbook.md`.
  Validation: `make check-fmt`, `make lint`, `make test`, `make markdownlint`,
  `make nixie`, and
  `cargo test -p rstest-bdd --test trybuild_macros step_macros_compile` passed;
  CodeRabbit `review --agent` completed with zero findings.
- [x] 10.2.8. The stateful GPUI playbook includes compile-checked
  published-`gpui 0.2.2` `given` and `when` variants, so adopters do not have
  to translate the vendored-only worked example from the mapping table alone.
  The guide also states that step functions and their helpers are ordinary
  functions for Clippy's `allow-expect-in-tests` policy, and recommends the
  lint-clean `let ... else { panic!(...) }` invariant form. Finish line: the
  published snippets compile against crates.io `gpui 0.2.2`, the vendored and
  published variants are visibly paired, and a drift gate covers both. Design
  Doc: `docs/rstest-bdd-design.md` §2.7.6.2. Origin: `leynos/rstest-bdd#575`
  and the gauss v0.6.0-beta3 adoption report. Delivered 2026-08-12: the user
  guide pairs a `Published gpui 0.2.2 stateful step variants` subsection with
  the vendored playbook, cross-linked in both directions, covering `given`,
  `when`, and `then`; the v0.6.0 migration guide carries the compact downstream
  translation. The snippets are proved by a nested-workspace fixture
  (`tests/fixtures/published-gpui-0-2-2/`) that resolves `gpui 0.2.2` from
  crates.io rather than the workspace's vendored path dependency, and whose
  bindings force the published return shapes (`update_entity`/`read_entity`
  yield `R` directly, not `Result<R, _>`). Drift is gated on two sides:
  `scripts/check_gpui_mapping_table.py` under `make lint` covers the
  vendored-to-published mapping table, and `make check-published-gpui` compiles
  the fixture with `--locked` under `-D warnings`, wired into CI. The fixture
  is also under `make fmt` and `make check-fmt`, which do not otherwise reach a
  nested workspace. Delivered 2026-08-28: `tests/fixtures/published-gpui-e2e/`
  now packages and extracts first-party artefacts, allowing its patched harness
  to resolve crates.io `gpui 0.2.2` without the workspace's vendored path. Its
  local `nightly-2026-08-07` toolchain runs both stateful Given/When/Then
  scenarios through `GpuiHarness`, including the published constructor, direct
  entity read/update return values, and durable-handle identity. The explicit
  `make e2e-published-gpui` CI/release gate leaves the stable workspace matrix
  unchanged. This closes the executable verification caveat from
  leynos/rstest-bdd#575 and leynos/rstest-bdd#610 while following the packaged
  dependency-isolation approach from leynos/rstest-bdd#482. Validation: run
  `make e2e-published-gpui` alongside the existing stable quality gates.
  Follow-up 2027-01-02 (issue #1094): the fixture is now
  `tests/fixtures/published-gpui-api/`, the published snippets and both
  fixtures target `gpui 0.3.0`, and the component graph regression plus the
  `stacker`-free contract cover the upgrade path recorded in the v0.7.0
  migration guide.

**Note (dual-track maintenance):** items 10.2.4 and 10.2.5 introduce a
vendored-to-published mapping table that must be kept in sync with any future
gpui bump touching the test API. Every such bump must update both branches of
the table. To make staleness a CI failure rather than a silent drift, consider
compile-testing the playbook snippets via a doc-test or a small example crate
that the gate builds. The larger alternative — retargeting the regression suite
and docs onto the published `gpui` so the mapping table can eventually be
retired — is recorded as an open architectural decision in
`docs/execplans/adopt-v0-6-0-beta2-feedback.md` and is out of scope for this
phase.

### 10.3. v0.6.0 final requirements

This step collects the remaining non-breaking work approved as release
requirements after downstream beta adoption. The proposed state helpers were
superseded by ADR-0012 before implementation, so the release is ready when
feature-file edits cannot leave users running stale scenarios.

- [x] 10.3.1. **Superseded by 12.1.3 before implementation.** ADR-0011 proposed
  a generic `ScenarioStore<T>` core (in `rstest-bdd`) to replace per-scenario
  thread-local `RefCell` boilerplate; it would expose `set`, `with`, `with_mut`,
  `take`, and `reset` operations and wrap the two-sided reset protocol,
  alongside a GPUI-specific `GpuiScenarioStore` re-export in
  `rstest-bdd-harness-gpui`. These helpers did not ship; ADR-0012 instead
  landed framework-managed scenario storage and cleanup, so the v0.6.x
  thread-local interim pattern is retired by the v0.7.0 lifecycle contract
  rather than by a first-party store. ADR:
  `docs/adrs/adr-0011-first-party-scenario-state-and-cleanup.md`. Design Doc:
  `docs/rstest-bdd-design.md` §2.7.6.4. (Dinolump)
- [x] 10.3.2. **Superseded by 12.1.3 before implementation.** ADR-0011 proposed
  a cleanup-guard fixture-generating macro in `rstest-bdd-harness-gpui` to
  produce the `ScenarioStateCleanup` `Drop` guard and the
  `#[fixture] fn scenario_state_cleanup()` function, so GPUI scenarios could
  adopt the two-sided reset protocol with a single macro call. The macro did
  not ship; ADR-0012 instead made cleanup of framework-owned scenario storage
  part of the v0.7.0 lifecycle contract, which the existing cleanup-probe suite
  pins across success, assertion failure, and skip. ADR:
  `docs/adrs/adr-0011-first-party-scenario-state-and-cleanup.md`. Design Doc:
  `docs/rstest-bdd-design.md` §2.7.6.4. (Doggylump)
- [x] 10.3.3. Editing only a `.feature` file triggers a rebuild of the scenario
  binary. The `#[scenario]`/`scenarios!` expansion registers each bound feature
  file as a Cargo rebuild dependency without embedding an absolute path into
  the compiled artefact, and a portability-aware regression test proves a
  `.feature`-only edit forces recompilation and a fresh test failure. The
  change is non-breaking for existing macro call sites: no existing macro
  call-site changes are required. Finish line: the regression test fails
  against the current `std::fs`-read macro and passes after the fix; required
  `trybuild` compile-pass and compile-fail fixtures pin the emitted binding and
  the missing-`.feature` diagnostic; a redacted `insta` snapshot with semantic
  assertions pins any touched diagnostic wording; no absolute
  `CARGO_MANIFEST_DIR` path appears in the artefact; `make test` is green. ADR:
  `docs/adrs/adr-0010-feature-file-change-detection.md` (see its *Testing
  strategy*). Design Doc: `docs/rstest-bdd-design.md` §2.7.6.6. Before this
  requirement landed, a caveat in `docs/v0-6-0-migration-guide.md` alerted
  adopters that `.feature`-only edits did not trigger a rebuild. The
  [feature-path output and migration guidance](v0-6-0-migration-guide.md#feature-paths-in-diagnostics-and-reports-are-now-manifest-relative)
  documents the related metadata contract. The gauss v0.6.0-beta3 migration
  independently reproduced this failure mode and had to falsify a scenario by
  editing its Rust step file instead.
- [ ] 10.3.4. Extend tested-example enforcement from the bounded region to the
  whole users' guide. Roadmap 10.3.3 (ExecPlan Decision D2) introduced the
  `<!-- tested-example: id -->` marker and regional enforcement; the guide's 69
  fenced blocks have only one enforced section. Sweep the remaining fences and
  make enforcement document-wide so the documentation cannot quietly acquire
  untested examples.
- [ ] 10.3.5. Replace the latent no-op `emit_runtime_deprecation_warning`
  (in `crates/rstest-bdd-macros/src/macros/scenarios/mod.rs`). The crate's
  warning macro is nightly-only and silently ignored on stable (the finding
  behind ExecPlan Decision D4), so the deprecation notice for
  `runtime = "tokio-current-thread"` never reaches users. Emit the warning
  through the platform mechanism that actually works on stable.
- [ ] 10.3.6. Migrate the existing suite's assertions to `googletest` and
  `pretty_assertions` now that ExecPlan Decision D1 established the precedent.
  The 10.3.3 tests are the first adopters; the house style is recorded in
  `docs/developers-guide.md`.

## 11. Early life support: v0.6.1 additive hardening

The v0.6.1 line should stay semver-compatible. It can add helper APIs,
diagnostics, examples, and generated-wrapper improvements, but it must not
remove the existing `StepContext`, harness, or macro surfaces.

### 11.1. Add borrow and state helpers without breaking callers

- [x] 11.1.1. **Superseded by 12.1.1.** `FixtureBorrowError` provides a
  structured error surface for generated and manual fixture extraction, with
  variants for missing fixture, type mismatch, immutable fixture requested
  mutably, and already-borrowed fixture cases, so generated wrappers produce
  targeted diagnostics instead of collapsing every extraction failure into
  `MissingFixture`. Finish line: unit tests cover every variant, and
  generated-wrapper tests assert each variant maps to the expected diagnostic.
  Design Doc: `docs/rstest-bdd-design.md` §2.7.6.4. (Telefono)
- [x] 11.1.2. **Superseded by 12.1.1 and 12.1.2.** Generated code has an
  additive mutable-borrow helper that reduces unnecessary `&mut StepContext`
  contention where possible while preserving the existing
  `borrow_mut(&mut self, ...)` API. Regression tests cover mutable harness
  context plus scenario state, or docs explain precisely why the full fix must
  wait for v0.7.0. Finish line: generated-code tests pass for the helper
  without breaking the existing `borrow_mut` API, or the documented deferral
  includes a failing-shape test. Design Doc: `docs/rstest-bdd-design.md`
  §2.7.6.4. (Pandalump)

### 11.2. Smooth integration ergonomics

- [x] 11.2.1. Developers can annotate parameters with `#[harness_context]`,
  with backwards-compatible support for `#[from(rstest_bdd_harness_context)]`.
  Examples use the readable marker, and generated code keeps the reserved
  fixture key internally. Finish line: macro tests cover both marker forms and
  examples compile using `#[harness_context]`. Design Doc:
  `docs/rstest-bdd-design.md` §2.7.6.4. (Dinolump). Completed 2026-08-17: the
  marker desugars to the shared `rstest_bdd_policy::HARNESS_CONTEXT_FIXTURE`
  key (runtime re-export unchanged), all three spellings produce byte-identical
  generated wrapper code (unit, property, and wrapper-equivalence tests),
  misuse yields targeted diagnostics via six trybuild fixtures, and the
  `examples/tokio-reminders` and `examples/gpui-counter` crates compile and
  pass using the marker while crate-level tests keep proving the legacy
  spelling still works. See ExecPlan
  `docs/execplans/11-2-1-annotate-parameters-with-harness-context.md` and the
  ADR-0007 addendum.
- [x] 11.2.2. The public prelude exposes `StepResult`, `Slot`, `ScenarioState`,
  and `StepContext` with its harness-context helpers, so examples can import
  one predictable module without hiding the underlying crates. The
  `#[harness_context]` marker from 11.2.1 is inert parameter syntax with no
  importable item behind it, so documentation covers it rather than an export.
  Finish line: every example reaches its `rstest-bdd` surface through
  `rstest_bdd::prelude` alone, with `rstest-bdd-macros` absent from every
  example manifest and every example source file, enforced in both directions
  by the compiler and by a repository gate; a fixture crate naming only
  `rstest-bdd` and `rstest` compiles and runs a scenario; and
  `docs/users-guide.md` lists the exported items under a gate that fails when
  the list and the code disagree. Examples continue to name `rstest`, their
  harness crate, and the test-only scaffolding crate directly: those are not
  re-exported and are meant to stay visible. Prerequisite: 11.2.1. Design Doc:
  `docs/rstest-bdd-design.md` §2.7.6.4. (Dinolump). Completed 2026-11-16:
  `rstest_bdd::prelude` re-exports eleven names — `given`, `when`, `then`,
  `scenario`, `scenarios`, `ScenarioState`, `StepArgs`, `Slot`, `StepContext`,
  `StepError`, and `StepResult` — and thirteen items in all, because
  `ScenarioState` and `StepArgs` each name a derive macro *and* a trait. The
  crate root mirrors every one of them, so the prelude stays a strict subset
  with no names of its own. The crate root also re-exports `step_library`, so a
  consumer declaring a scoped vocabulary never names the macro crate either; it
  stays outside the prelude because no example declares a library, and ADR-0028
  records the completion as an amendment. Every example reaches its
  `rstest-bdd` surface through the prelude, no example manifest declares
  `rstest-bdd-macros`, and the compiler and `scripts/check_example_imports.py`
  hold that in both directions. The fixture crate
  `crates/rstest-bdd/tests/fixtures/prelude_only` names only `rstest-bdd` and
  `rstest` in its manifest and compiles and runs a scenario, and
  `scripts/check_prelude_exports.py` fails when the `docs/users-guide.md` item
  table, the spelled-out import example, or the README imports disagree with
  the code. Deliberately not exported at completion: the datatable items
  (`DataTable`, `DataTableRow`, `datatable::Rows`, `DataTableError`), the
  harness traits, `rstest::fixture` and `rstest::rstest`, `panic_message`, and
  the reserved harness-context fixture key. Follow-up 4 (issue #955) revisited
  the datatable boundary: the typed data table set now ships in the prelude and
  the crate root, admitted as a recorded exception to the entry rule (ADR-0028
  amendment, 2026-12-13), which brings the prelude to fifteen names and
  eighteen items. The public-API gate is `make public-api`, which records the
  surface and fails an unrecorded change (issue #952); the remaining follow-up
  items this entry surfaced are filed as issues #953-#959. The prelude and the
  root `step_library` re-export are signposted in
  `docs/v0-7-0-migration-guide.md`. See ExecPlan
  `docs/execplans/11-2-2-prelude-exposes-step-result-and-context-helpers.md` and
  `docs/adrs/adr-0028-publish-a-facade-prelude.md`.
- [x] 11.2.3. Diagnostics detect non-canonical harness paths and missing or
  ambiguous attribute-policy annotations, with actionable guidance such as
  adding `attributes = ...` explicitly or using the canonical path. Finish
  line: trybuild tests cover non-canonical, missing, and ambiguous policy cases
  and assert the suggested fix text. Design Doc: `docs/rstest-bdd-design.md`
  §§2.7.3-2.7.6.4. (Telefono) Completed 2026-11-27: five code-prefixed
  diagnostics (W001 to W003, E001 and E002) are emitted by
  `codegen::policy_diagnostics`, each with the consequence that occurred and a
  fix that removes it; `trybuild` fixtures on both channels pin every code's
  text and span, an `insta` snapshot pins every wording variant, and the finite
  state space is enumerated in the unit suite. See
  `docs/execplans/11-2-3-diagnostics-detect-non-canonical-harness-paths.md` and
  `docs/adrs/adr-0029-evidence-based-harness-and-policy-diagnostics.md`.
- [ ] 11.2.4. The test suite demonstrates v0.6.x compatibility for mutable
  world, fallible fixture, Tokio harness, GPUI harness with shared context,
  GPUI harness with mutable context and scenario state, and scenario outline
  shapes. Finish line: CI runs and passes one compatibility test for each
  listed shape. Design Doc: `docs/rstest-bdd-design.md` §2.7.6.4. (Buzzy Bee)
- [x] 11.2.5. The full Whitaker lint suite is evaluated and, where feasible,
  adopted behind a pinned gate. Scope includes the remaining Whitaker lints
  `bumpy_road_function`, `conditional_max_n_branches`,
  `function_attrs_follow_docs`, `module_max_lines`,
  `module_must_have_inner_docs`, `no_expect_outside_tests`,
  `no_std_fs_operations`, and `test_must_not_have_example`. Finish line: an
  ExecPlan records whether full-suite adoption requires a repository-wide
  nightly migration, the accepted subset is enforced in CI, and any deferred
  lints have explicit rationale. Precedent:
  `docs/adrs/adr-0013-adopt-whitaker-no-unwrap-or-else-panic.md`. Completed
  2026-07-09: the full suite (installer `0.2.5` as pinned at that date, rolling
  suite) was wired into `make lint` and CI via the `whitaker` wrapper; per-crate
  `no_std_fs_operations` exclusions with rationale live in `dylint.toml`. CI
  has since bumped the pin; the current `WHITAKER_INSTALLER_VERSION` is
  recorded in the follow-up below and in ADR-0013. Follow-up 2026-07-20:
  reconciled the Whitaker integration documentation with the current published
  suite after leynos/whitaker#238 advanced the bundled toolchain to
  `nightly-2026-05-28` and Dylint `6.0.1` (`dylint_linting = 6`). Amended
  `docs/adrs/adr-0013-adopt-whitaker-no-unwrap-or-else-panic.md` with a
  validated current compatibility contract, labelled the obsolete
  `nightly-2025-09-18` / Dylint 5 mechanism in ADR-0013 and
  `docs/execplans/10-2-5-playbook-variant-compiles-under-pedantic-lint-profile.md`
  as historical, and confirmed the repository consumes the
  `whitaker-installer` flow (CI pins `WHITAKER_INSTALLER_VERSION` at `0.2.7`)
  rather than building a pinned Whitaker tag. See leynos/rstest-bdd#597.
- [x] 11.2.6. A harness-driven Tokio scenario runs an `async fn` step that
  yields `Pending` to completion, through the native async step path, under both
  `harness = TokioHarness` and `runtime = "tokio-current-thread"`. Finish
  line: behavioural tests cover a timer, a channel receive, an awaited spawned
  task, and local socket I/O; a parity suite compares skip, panic, step-error,
  and fixture behaviour with a native `async fn` scenario; the harness does not
  drain detached tasks; and the guides no longer describe a one-poll
  limitation. Design Doc: `docs/rstest-bdd-design.md` §§2.7.3, 2.7.5. Completed
  2026-12-04 for leynos/rstest-bdd#820: the decision is recorded in
  `docs/adrs/adr-0033-await-scenario-bodies-through-the-harness-boundary.md`.
  The v1 shape of the harness trait, including cancellation and `async fn`
  scenario functions under a harness, remains with 12.2.6.

### 11.3. Prevent beta3 false greens and generated-result warnings

This hardening step closes two failure modes found by the gauss beta trial. It
asks whether every fallible step and scenario result is observably consumed, so
an assertion cannot disappear behind macro classification or generated code.

- [x] 11.3.1. A step returning a local alias of `Result<T, E>` cannot silently
  pass when it returns `Err`. The v0.6.0 type-directed classification contract
  dispatches unhinted non-unit step returns by concrete type, while explicit
  `result`/`value` hints retain their override role. Preserve ordinary
  value-returning steps without guessing that every alias is fallible. Finish
  line: compile and runtime regressions cover an alias that returns `Err`,
  spelled `Result`, `StepResult`, an alias explicitly marked `result`, and a
  genuine value alias; no `Err` case is boxed and discarded as an opaque
  payload. ADRs: `docs/adrs/adr-0002-stable-step-return-classification.md` and
  `docs/adrs/adr-0019-type-directed-step-return-classification.md`. Design Doc:
  `docs/rstest-bdd-design.md` §3.8. Landed in v0.6.0 despite this item's
  physical placement under the v0.7.0 heading. Origin: `leynos/rstest-bdd#573`
  and the gauss v0.6.0-beta3 validation matrix.
- [x] 11.3.2. Harness-generated tests consume the result of fallible scenario
  functions, including under `GpuiHarness`, without triggering
  `unused_must_use` under `-D warnings`. Unit-returning scenarios continue to
  propagate fallible step errors, and the guide makes clear that a fallible
  scenario signature is only needed when the scenario body itself uses `?`.
  Finish line: compile-pass tests exercise standard, Tokio, and GPUI harnesses
  with `Result<(), E>` scenario bodies under denied warnings; runtime tests
  prove scenario-body and step errors both fail the test. ADR:
  `docs/adrs/adr-0006-fallible-scenario-functions.md`. Design Doc:
  `docs/rstest-bdd-design.md` §§2.7.2-2.7.4. Origin: `leynos/rstest-bdd#574`
  and the gauss v0.6.0-beta3 validation matrix.

**Note (ADR-0008 follow-up):** Roadmap items 9.7.1–9.7.4 shipped under
maintainer authorization before ADR-0008 was accepted on 2026-09-14. The
prerequisite is now satisfied, and ADR-0008 records the accepted harness-led
attribute-defaults decision.

## 12. Pre-1.0.0 API consolidation: landed v0.7.0 implementation

The v0.7.0 line landed the final migration-guide-worthy API cleanup planned
before v1.0.0. This phase collects changes that were too disruptive for v0.6.x
but make the v1 surface smaller and more predictable. Following the first
downstream adopter migration report, the guard-based `StepContext` borrow
redesign was accepted and implemented through ADR-0012.

### 12.1. Redesign state and context borrowing

- [x] 12.1.1. `StepContext` supports guard-based interior borrowing, so callers
  can concurrently borrow distinct mutable fixtures, including mutable harness
  context and mutable world state when fixture keys differ. `Result`-returning
  `try_borrow`/`try_borrow_mut` APIs carry `FixtureBorrowError`; the
  `Option`-based borrow methods remain as conveniences delegating to them
  (recorded in ADR-0012), with generated-wrapper regression coverage. The
  v0.6.0 migration guide includes the v0.6-to-v0.7 mapping from thread-local
  durable-handle patterns to framework-managed scenario-boundary cleanup.
  Finish line: runtime unit tests prove concurrent distinct mutable borrows
  succeed, same-fixture conflicts fail, generated-wrapper tests cover harness
  context plus world state, and the migration guide carries the mapping table.
  ADR: `docs/adrs/adr-0012-guard-based-stepcontext-borrowing.md`. Design Doc:
  `docs/rstest-bdd-design.md` §2.7.6.5. (Pandalump, Telefono)
- [x] 12.1.2. `FixtureRefMut` exposes a stable, opaque public API that preserves
  value-accessor methods while hiding internal enum and representation details.
  Public callers retain value access methods, and internal variants are no
  longer part of the public surface. Prerequisite: 12.1.1. Design Doc:
  `docs/rstest-bdd-design.md` §2.7.6.5. Finish line: public API tests compile
  against accessor methods, and no downstream test can match internal variants.
  (Telefono)
- [x] 12.1.3. A stable world lifecycle contract guarantees fresh
  framework-owned scenario storage, after-scenario cleanup, and cleanup on
  failure or skip, so users can model scenario state without thread-local reset
  conventions: the framework automatically constructs the `StepContext` and
  drops framework-owned fixture cells at the scenario boundary (success,
  failure, and skip), with no caller-managed reset. The migration guide
  explains how v0.6 workarounds map to the v0.7 lifecycle. Prerequisite:
  12.1.1. Design Doc: `docs/rstest-bdd-design.md` §2.7.6.5. Finish line:
  lifecycle tests pass for success, assertion failure, and skip, and the
  migration guide includes the v0.6-to-v0.7 mapping. (Doggylump)

### 12.2. Simplify harness and generated-test APIs

- [x] 12.2.1. Users can annotate steps with typed harness extractors such as
  `Harness<T>` or `HarnessMut<T>`, or with a stable attribute marker, so
  ordinary harness-backed steps receive harness fixtures automatically without
  spelling `rstest_bdd_harness_context`. Requires 11.2.1 or equivalent design
  validation. Design Doc: `docs/rstest-bdd-design.md` §2.7.6.5. Finish line:
  macro tests cover `Harness<T>`, `HarnessMut<T>`, and the marker path without
  user-visible reserved-key spelling. (Dinolump, Telefono) Completed 2026-12-09:
  `Harness`/`HarnessMut` are exported from the crate root and the prelude; the
  classifier recognizes both views and the marker while keeping the legacy
  spellings working; targeted diagnostics cover every rejected combination; and
  conflicting harness borrows are a compile error decided by a pure kernel
  verified in Verus (`verus/harness_borrow/`, T1–T5, six seeded negative
  controls, zero-trust audit) and checked against the shipped file by
  `scripts/check_verus_kernel_bridge.py`. Behavioural, property, signature,
  snapshot, trybuild, Clippy-lane, Tokio, and GPUI coverage accompanies the
  change. See [ADR-0041](adrs/adr-0041-typed-harness-context-extractors.md) and
  ExecPlan `docs/execplans/12-2-1-typed-harness-extractor-steps-annotations.md`.
- [ ] 12.2.2. Harnesses can supply a factory expression or equivalent
  configuration contract to instantiate configurable harnesses, so they no
  longer require zero-sized wrapper types solely for macro instantiation.
  Finish line: compile tests instantiate a configured harness through the new
  contract and reject an invalid factory with a targeted diagnostic. Design Doc:
  `docs/rstest-bdd-design.md` §§2.7.3, 2.7.6.5. (Pandalump)
- [ ] 12.2.3. A declarative extension model lets first-party and third-party
  harness crates participate through one explicit metadata mechanism instead of
  macro-local path tables. Before implementation, an ADR chooses between this
  proc-macro-readable model and an explicitly closed first-party inference
  facility in which custom harnesses supply test attributes directly. The ADR
  must make the public `AttributePolicy` contract match the selected scope and
  reject runtime plug-in discovery as unnecessary for compile-time attribute
  generation. Finish line: the ADR records the decision and migration impact;
  if the declarative model is selected, one first-party and one example
  third-party harness use it in compile and runtime tests; if closed inference
  is selected, unknown policy paths produce an actionable diagnostic rather
  than silently falling back to plain `#[rstest::rstest]`. Documentation must
  describe the selected extension contract without presenting marker policies
  as executable when the macro cannot read them. Design Doc:
  `docs/rstest-bdd-design.md` §§2.7.3-2.7.6.5. (Telefono)
- [ ] 12.2.4. Ratify `HarnessAdapter::Context: Any` as an explicit owned
  `'static` context invariant, or replace it deliberately before v1 if borrowed
  harness contexts are required. The decision records the supported lifecycle,
  ownership, and downcasting model; explains that process handles,
  `Rc<RefCell<App>>`, and owned client contexts fit the boundary; and states
  whether contexts may borrow from a harness or surrounding fixtures. Finish
  line: an ADR updates the harness contract and migration guidance; compile
  tests accept representative owned contexts and either reject a borrowed
  context with a documented diagnostic or prove the selected borrowing design.
  Input: [ADR-0041](adrs/adr-0041-typed-harness-context-extractors.md) records
  that `Harness`/`HarnessMut` keep `?Sized` for direct construction while step
  macros support only sized `T: Any` contexts, and that dropping the `'static`
  restriction is deferred to this decision. ADR:
  `docs/adrs/adr-0007-harness-context-injection.md`. Design Doc:
  `docs/rstest-bdd-design.md` §§2.7.2-2.7.6.5. (Pandalump, Telefono)
- [ ] 12.2.5. The generated-test model gives each `#[scenario]`, `scenarios!`,
  scenario, and outline row a readable Rust test name, isolated lifecycle, and
  failure reports that no longer depend on hidden loops over unrelated
  scenarios. Finish line: integration tests assert generated names, lifecycle
  isolation, and per-row failure reporting for `#[scenario]` and `scenarios!`.
  Design Doc: `docs/rstest-bdd-design.md` §2.7.6.5. (Doggylump)
- [ ] 12.2.6. The recorded async harness trait surface gives Tokio and future
  async adapters coherent migration, multi-poll, cancellation, and runtime
  ownership semantics, whether the v1 contract remains synchronous or moves to
  an async harness trait. Input:
  [ADR-0041](adrs/adr-0041-typed-harness-context-extractors.md) records that a
  `Harness`/`HarnessMut` view is held for a whole step, so an async step holds
  it across `.await`. Finish line: an ADR records the decision, Tokio tests
  cover the selected semantics, and migration docs explain the rejected path.
  Design Doc: `docs/rstest-bdd-design.md` §§2.5, 2.7.6.5. (Buzzy Bee)
- [ ] 12.2.7. The v1 packaging model records whether first-party integrations
  are feature-gated on `rstest-bdd` or remain explicit adapter crates, and the
  choice is captured in an ADR and migration guidance. Finish line: the ADR,
  migration guide, and publish/package tests all reflect the same packaging
  model. Design Doc: `docs/rstest-bdd-design.md` §2.7.6.5. (Pandalump)
- [ ] 12.2.8. Harness-aware run-time diagnostics replace the generic
  missing-fixture wording for a missing harness context, so a step that asked
  through `Harness<T>`, `HarnessMut<T>`, the marker, or a legacy spelling is
  told which harness was expected and which scenario failed to provide it,
  without requiring the reserved key in the message. Finish line: a dedicated
  diagnostic names the extractor request and the scenario, every maintained
  locale carries the new wording, and behavioural tests cover the extractor and
  legacy spellings. This is the residual recorded in
  [known issues](known-issues.md#missing-harness-diagnostics-still-name-the-reserved-fixture-key).
  Design Doc: `docs/rstest-bdd-design.md` §2.7.6.5. (Dinolump)
- [ ] 12.2.9. Deprecate the parameter-named and
  `#[from(rstest_bdd_harness_context)]` harness-context spellings before 1.0,
  or record a deliberate decision to keep them, so the v1 surface has one
  recommended spelling set (`Harness<T>`/`HarnessMut<T>` and
  `#[harness_context]`) and compatibility is explicit. Finish line: both
  spellings emit a documented deprecation warning or an ADR records why they do
  not; the migration guide maps every spelling to its replacement; a build that
  denies warnings still compiles every example. Requires 12.2.1. See
  [ADR-0041](adrs/adr-0041-typed-harness-context-extractors.md). Design Doc:
  `docs/rstest-bdd-design.md` §2.7.6.5. (Telefono)
- [ ] 12.2.10. Generalize the compile-time borrow-conflict check from the
  harness-context key to every fixture key, reusing the verified kernel, so a
  step that asks for two exclusive borrows of the same fixture is rejected at
  compile time rather than at run time. Finish line: the kernel takes a fixture
  identity alongside the access mode (or an equivalent generalization), the
  same spanned diagnostic reports conflicts on any fixture key, and the Verus
  proofs cover the generalized model with negative controls. Requires 12.2.1.
  See [ADR-0041](adrs/adr-0041-typed-harness-context-extractors.md). Design Doc:
  `docs/rstest-bdd-design.md` §2.7.6.5. (Dinolump, Telefono)

### 12.3. Make step vocabularies and captures explicit

This step tests whether reusable domain language can remain deterministic when
scenarios own an explicit vocabulary and capture aggregates own explicit field
names. Its results inform the v1 registry and typed-text extension boundaries.
See [RFC 0001](rfcs/rfc-0001-explicit-step-library-scopes.md) and
[RFC 0002](rfcs/rfc-0002-named-step-argument-binding.md).

- [x] 12.3.1. Add closed, lexical step-library selection to `#[scenario]` and
  `scenarios!`, with `#[step_library]` module declarations, a global-library
  compatibility default, per-library registry indexes, and scope-aware runtime,
  preflight, introspection, reporting, and language-server lookup.
  - Success: identical keyword-pattern pairs work in disjoint libraries;
    selected equal-specific candidates fail with every library and source
    location; library-list and previous-step order cannot redirect a match.
  - See RFC 0001 §§Proposed design and Verification.
- [x] 12.3.2. Bind derived `StepArgs` aggregates by placeholder name and share
  named-field metadata, rename rules, and scalar conversion generation with
  named `DataTableRow` derives, without changing tuple-table semantics.
  - Requires 12.3.1 only for combined feature coverage; the binding contract is
    independently usable.
  - Success: reordered fields, explicit placeholder mappings, renaming,
    trimming, custom parsers, missing and unconsumed captures, and every
    capture-order permutation have deterministic diagnostics; table row and
    column diagnostics remain unchanged.
  - See RFC 0002 §§Proposed design and Verification.

## 13. Parser-neutral scenario execution

Idea: if the runtime owns a parser-neutral plan and structured terminal
outcome, Gherkin macros and linked external frontends can share one scenario
policy without duplicating lifecycle, skip, failure, or returned-value
semantics.

This phase delivers the accepted runner boundary before it connects an external
frontend. The first step makes the runtime contract directly testable; the
second transfers the existing Gherkin frontend to that contract; and the final
step proves that a non-Gherkin caller can preserve its own source information
and process policy.

### 13.1. Establish the source-neutral runtime contract

This step answers whether one additive runtime API can represent both static
Gherkin-generated scenarios and dynamically parsed input without admitting
frontend concepts. Its result defines the contract that macro migration and
external-frontends rely on. See
`docs/adrs/adr-0018-parser-neutral-scenario-execution.md` (Decision outcome and
proposed direction).

- [x] 13.1.1. Add parser-neutral `ScenarioPlan`, `StepInvocation`, source, and
  structured terminal-outcome types plus synchronous and asynchronous runners in
  `rstest-bdd`.
  - Requires 12.1.1 and 12.1.3.
  - Keep `gherkin`, Markdown, Trymark, process, snapshot, and reporter types
    out of the public plan and outcome surface.
  - Make the runner own ordered resolution, fixture validation, returned-value
    propagation, terminal skip and failure handling, and after-scenario
    cleanup — cleanup meaning the unconditional synchronous scope drop; the
    before/after hooks once listed here were struck under D2 option (ii) and
    are **not** part of this item.
  - Success: direct unit and bounded property tests prove synchronous and
    asynchronous equivalent plans stop after terminal events and produce a
    deterministic, complete `ScenarioOutcome.steps` sequence, with every
    later invocation recorded as `Bypassed`. Returned values are visible only
    to later steps.
  - Success: deterministic assertions cover source accessors for passed,
    failed, skipped, and bypassed steps plus terminal sources; all four
    `allow_skipped`/`fail_on_skipped` combinations and the exact
    `forced_failure` rule; and programmatic, environment, and default
    `fail_on_skipped` resolution parity across synchronous, asynchronous,
    macro-generated, and external-frontend paths.
  - Success: lifecycle tests prove exactly-once cleanup; dropping async runs
    during a step — and, once the hooks are restored, during before/after hooks
    — verifies no outcome, synchronous scope-drop cleanup, and no
    awaited-after guarantee after cancellation. The hook-drop clause and the
    failure-precedence clause it paired with are **not** discharged: both need
    the hooks, which D2 option (ii) struck rather than deferred.
  - See `docs/adrs/adr-0018-parser-neutral-scenario-execution.md` (Requirements
    and
    Verification strategy).

  Shipped: `rstest_bdd::runner` — `SourcePath`/`SourceLocation`;
    `ScenarioPlan`/`StepInvocation`/`ScenarioPlanBuilder`; `ScenarioOutcome`
    with `ScenarioStatus`, `StepOutcome`, `StepStatus`, `ScenarioSkip`,
    `ScenarioFailure`, `FailureSite`, `FailureKind`, and `ValueFate`;
    `ScenarioScope`; and `run_scenario`/`run_scenario_async`, both thin
    adapters over `engine::drive_sync`/`engine::drive_async` with every
    decision in `engine::policy`. The synchronous and asynchronous runners are
    proved to produce **equal outcomes** (INV-5), not merely similar ones. A
    step failure is *returned* in the outcome rather than unwound, so a
    panicking step cannot take a caller's harness down; and
    `ScenarioOutcome::into_harness_result` is the one canonical place the
    `fail_on_skipped` policy is folded. The behavioural suite
    (`crates/rstest-bdd/tests/parser_neutral_runner.rs`) runs with the
    *unmigrated* macro path deliberately, so a green result cannot mean the
    runner merely agrees with itself.

  **Partial discharge of ADR-0018's lifecycle matrix, recorded rather than
    assumed.** The after/cleanup column is discharged exclusively through the
    unconditional synchronous scope drop. The before-hook column, the
    hook-failure rows, and the hook cases of INV-8's precedence matrix are
    *not* discharged: the plan struck them (D2 option (ii)) rather than
    deferring them, so `Lifecycle`, `NoHooks`' impl,
    `ScenarioScope::with_hooks`,
    `split`, and the `Before`/`After` `ScenarioFailure` variants do not exist.
    `LifecycleError` and `ScenarioOutcome::cleanup_error()` are consequently not
    shipped either. Restoring any of it needs an ADR amending ADR-0018 first, and
    a replacement roadmap item — there is none today.

  **Reconciliation of the tick with the criteria above.** The item is checked
    because everything it names as *in scope* shipped and is proved; it is not
    a claim that ADR-0018 was delivered whole. Three of the criteria in the
    original wording assumed the hooks — the `Make the runner own …` line's
    hook ownership, the lifecycle-tests line's failure precedence and
    hook-drop clause, and the whole of the struck matrix — and those are marked
    undelivered in place rather than silently dropped from the list. A reader
    checking this box should read the three annotations above with it: this
    item's scope is the parser-neutral plan, outcome, and runner contract, and
    that contract is complete, gated, and green. Lifecycle hooks are out of
    scope for 13.1.1, carried by a replacement item that does not yet exist.

  Deviation: the plan's `Scope` tolerance was breached and the breach went
    unescalated until it was found at close. See
    `docs/execplans/13-1-1-add-parser-neutral-types.md` D27 for the measured
    figures and the process lesson.

- [x] 13.1.2. Preserve frontend-supplied source identity in every failed or
  skipped outcome without extending runtime errors with frontend metadata.
  - Requires 13.1.1.
  - Success: runtime tests execute plans whose sources are not `.feature`
    files and assert that supplied path, line, and column information remains
    available to the caller.
  - See `docs/adrs/adr-0018-parser-neutral-scenario-execution.md`
    (Source-neutral
    diagnostics).
  - Shipped: `ScenarioFailure` is opaque and carries the failing or skipping
    invocation's location, `ScenarioOutcome` and `ScenarioFailure` carry the
    scenario identity, `execution/error/shape_tests.rs` pins the released error
    shapes, and the executed-run tables and property suite assert every
    supplied coordinate on both runners.

### 13.2. Make the Gherkin macros a thin runner frontend

This step answers whether the public Gherkin surface can delegate entirely to
the new runtime while preserving existing test-harness behaviour. Its outcome
removes the duplicate execution loop and establishes the macro compatibility
baseline that a non-Gherkin frontend must match.

- [ ] 13.2.1. Change generated `#[scenario]` and `scenarios!` tests to
  construct plans and call the synchronous or asynchronous runtime runner.
  - Requires 13.1.1 and 13.1.2.
  - Retain generated fixture setup, harness integration, outline values, and
    translation of failed outcomes to Rust test-harness failures.
  - Success: the existing macro compile-pass and compile-fail fixtures remain
    unchanged, and conformance coverage compares step order, fixture errors,
    return propagation, skips, bypassed steps, and failures from both paths.
  - See `docs/adrs/adr-0018-parser-neutral-scenario-execution.md` (Gherkin macro
    integration and Compatibility and migration).
  - Carried in from 13.1.2: the macro path should populate each invocation's
    `SourceLocation`, and the promoted conversion must forward the failure's
    step location while treating the plan as the canonical scenario identity.

  Carried in from 13.1.1, because 13.1.1 wrote the conversion and could not
    finish it. Issue #1143 has since resolved the obligations below and
    promoted the conversion; they are kept here as the 13.1.1 handover
    record. `runner` is the canonical outcome model and does not depend on
    `reporting`; the one-way conversion lives in
    `crates/rstest-bdd/src/reporting/conversion.rs` behind `#[cfg(test)]`,
    which an integration test cannot reach, so it is a
    signature-level assertion rather than a gate. Three obligations followed,
    and the first was a blocker:

  - `reporting::ScenarioStatus` cannot express failure at all, which is why the
    conversion routes a runner failure to a `Gap::Failure` error rather than to
    a status. It needs a failure case before 13.2.1 can report a runner failure
    through the existing reporter.
  - `reporting::BypassedScenario` needs tags and a reason that
    `ScenarioOutcome` does not carry. `ScenarioRecord` already takes the plan's
    tags, so the tags are reachable; the *reason* has to come from somewhere
    rather than be invented.
  - The report guard's `thread::panicking()` suppression must be revisited. It
    exists to suppress a report for a scenario that panicked, which cannot
    happen to a runner that returns its failures instead.

  The conversion's residual hole is worth knowing about before 13.2.1 depends
    on it: the signature assertion pins the outer types but does not reach
    inside them, so a frontend type nested in a field would still coerce. That
    is the same hole `runner/tests/surface.rs` documents for its token scan, and
    closing it needs a compiler pass over the crate's public API.

  - Progress (issue #1143): the reporting prerequisite is delivered. The
    one-way conversion is promoted out of `#[cfg(test)]` as
    `reporting::conversion::record_from` (see ADR-0044);
    `reporting::ScenarioStatus` gains a failure case with failure kind and
    terminal coordinates; a rejected `skip_unless` is a runner-issued
    precondition skip; an empty plan is a structured `EmptyPlan` failure; and
    generated tests publish returned failures and skips once through the
    conversion. Replacing the generated step loop with the runtime runner and
    calling it from both macro frontends remains open under this step
    ([#1144](https://github.com/leynos/rstest-bdd/issues/1144)).

### 13.3. Prove the external-frontend boundary end to end

This step answers whether a parser that is not Gherkin can execute linked steps
without reconstructing the scenario loop. Its result validates the accepted
boundary without importing Trymark's syntax or reporting model into
`rstest-bdd`.

- [ ] 13.3.1. Execute a small conformance frontend, or Trymark when available,
  against standard linked steps using the parser-neutral runtime API.
  - Requires 13.2.1.
  - Preserve the frontend's own source map and aggregate exit-code policy.
  - Success: an end-to-end suite executes pass, skip, failure, missing-step,
    and missing-fixture scenarios outside `.feature` files, reports their
    supplied locations, and proves no Rust test crate is generated or compiled.
  - See `docs/adrs/adr-0018-parser-neutral-scenario-execution.md` (Extension
    boundary and Compatibility and migration).
  - Carried in from 13.1.2: a frontend that converts a byte offset to a column
    must count Unicode scalar values; the runtime stores the column it is
    given and cannot detect a byte-based one. Rendered `line:column` arrives
    with the source-neutral Fluent message, not before.

  Two carried-in obstacles, both of which this milestone is the first to hit.

  The conformance frontend will report its supplied locations through a
    message that calls them **features**.
    `crates/rstest-bdd-harness/i18n/en/rstest-bdd.ftl` renders
    `(feature: …, scenario: …)` for the `feature_path` field, so a
    Markdown or TOML frontend's user reads a label that names the wrong
    document kind. A source-neutral Fluent message variant is the fix; it is
    recorded here rather than done in 13.1.1 because the string is
    user-visible and translating it is a separate concern from proving the
    boundary (D15).

  **`run_scenario_async`'s future is not `Send`.** `StepScopeGuard` carries a
    deliberate `PhantomData<Rc<()>>` marker, because it registers itself in a
    **thread-local** scope stack and asserts on drop that it is being dropped on
    the thread that entered it. The marker is not incidental and cannot simply
    be removed: a guard that crossed threads would either corrupt the stack or
    fire its assertion. So the future cannot be `tokio::spawn`ed, and a frontend
    must use a current-thread runtime or a thread-per-scenario runtime. This is
    a real ceiling on suite concurrency observed at 13.1.1 and recorded here
    rather than left to be discovered empirically. Lifting it is a change to the
    scope-stack model — thread-local to per-future — not a bound; documenting
    thread-per-scenario as the supported shape is the cheaper answer.

## 14. Engineering hygiene

This phase tracks repository-level hardening and tooling work that does not
belong to a feature phase.

### 14.1. Harden repository automation

This step removes findings from the repository's own workflows.

- [x] 14.1.1. Clear the actionlint script-injection finding on the
  Dependabot lockfile refresh workflow. Finish line:
  `.github/workflows/refresh-derived-fixture-lockfiles.yml` no longer
  interpolates `github.event.pull_request.head.ref` in an inline shell script;
  the push step binds the expression to a `HEAD_REF` environment variable and
  expands it quoted, preserving the existing dispatch semantics. Delivered
  2026-09-07: the push step now reads `git push origin "HEAD:$HEAD_REF"` and
  the workflow contract test locks in both the env mapping and the command.
  Validation:
  `actionlint -config-file .github/actionlint.yaml
  .github/workflows/refresh-derived-fixture-lockfiles.yml`
  and `make test-workflow-contracts` passed.

## 15. Attributed DocStrings with application-owned decoding

Idea: if the framework preserves DocString content, annotation, and source as
one explicit argument, applications can decode typed payloads with their own
Serde format crates or other parsers while existing plain-text steps retain
their behaviour.

This phase first delivers usable metadata access, then caller-owned conversion,
and finally evidence across the interacting public surfaces. It tracks
[#1017](https://github.com/leynos/rstest-bdd/issues/1017). The design is
proposed under
[ADR-0032](adrs/adr-0032-attributed-docstrings-and-caller-owned-decoding.md);
implementation tasks remain unchecked until their criteria pass. The phase does
not promise a release date or place this change in the imminent release.

### 15.1. Expose faithful metadata without changing plain-text steps

This step answers whether source-backed attribution can reach a step through
one explicit argument while retaining the existing body contract. Its outcome
settles the representation and compatibility boundary for typed conversion. See
`docs/rstest-bdd-design.md` §§2.8.1-2.8.3 and 2.8.5.

- [ ] 15.1.1. Ratify ADR-0032 and record the breaking-release boundary for
  metadata-bearing low-level handler signatures.
  - Requires 13.1.1.
  - Success: the accepted ADR identifies the preserved macro and plan
    conveniences, affected direct-handler APIs, workspace release coordination,
    and the retained bare-body whitespace contract.
  - See `docs/adrs/adr-0032-attributed-docstrings-and-caller-owned-decoding.md`
    and `docs/rstest-bdd-design.md` §§2.8.2 and 2.8.5.
- [ ] 15.1.2. Deliver the owned DocString binding and metadata-bearing runtime
  argument to directly constructed plans and existing macro steps.
  - Requires 15.1.1.
  - Include the synchronous/asynchronous handler migration and preserve
    body-only plan conveniences and `docstring: String` bindings.
  - Success: manual plans deliver content, annotation, and source to
    `#[docstring] value: DocString` steps in both execution modes; existing
    plain-text macro fixtures compile and execute unchanged. Low-level
    migration fixtures compile against the new argument signatures.
  - See `docs/rstest-bdd-design.md` §§2.8.2, 2.8.4-2.8.5, and 2.8.7.
- [ ] 15.1.3. Deliver source-backed Gherkin annotations to the owned binding
  through both macro entry points.
  - Requires 15.1.2.
  - Include the shared bounded source utility, source/AST cache ownership,
    both fences, opaque annotations, and body/annotation outline expansion.
    Coordinate normalization with
    [#931](https://github.com/leynos/rstest-bdd/pull/931).
  - Success: generated cases and equivalent direct plans expose equal
    content, annotations, and source. Bare/attributed fixtures have equal
    bodies; bounded properties reject cross-step recovery, and snapshot
    ownership checks reject stale-buffer offsets.
  - Progress (issue #1139): the reusable source-location portion is delivered
    — `rstest_bdd_patterns::docstring` owns the step-bounded scan, annotation
    range and splice for the macros and the language server, and the macro
    loader parses an ordinary feature once. The owned `DocString` binding and
    attributed arguments remain open under this step.
  - See `docs/rstest-bdd-design.md` §§2.8.2-2.8.3 and 2.8.7.

### 15.2. Decode application types through an explicit callable

This step answers whether typed conversion can remain independent of the
framework's dependencies and media-type policy. Its result defines the API and
error contract exercised by the adoption suite. See `docs/rstest-bdd-design.md`
§§2.8.4 and 2.8.6.

- [ ] 15.2.1. Add `#[docstring(with = decode)]` with caller-owned fallible
  conversion and source-aware diagnostics.
  - Requires 15.1.3.
  - Success: a Serde JSON consumer and a non-Serde consumer compile and execute
    with owned output types, foreign targets, and renamed dependencies. The
    callback runs once per executed step after expansion; failed conversion
    prevents the body and subsequent steps, and bypassed steps never decode.
  - Success: compile diagnostics reject conflicting markers and invalid
    callable signatures; runtime diagnostics distinguish absence from an
    empty body, identify conversion failures, and retain distinct invocation,
    argument, and diagnostic source accessors
    without adding format-specific runtime dependencies or automatic body
    dumps. Maintained Fluent translations cover the new diagnostic.
  - See `docs/rstest-bdd-design.md` §§2.8.4-2.8.7.

### 15.3. Establish the combined authoring and migration contract

This step answers whether the feature survives real combinations of macros,
outlines, backgrounds, runtime modes, and editor analysis. Its evidence gates
the advertised support and keeps later runner migration honest. See
`docs/rstest-bdd-design.md` §§2.8.5-2.8.8.

- [ ] 15.3.1. Extend language-server indexing and parameter classification for
  explicit DocString bindings using the shared bounded source utility.
  - Requires 15.1.3 and 15.2.1.
  - Success: owned and decoded parameters are not mistaken for fixtures;
    feature/Rule backgrounds retain unique source identities; non-ASCII and
    CRLF fixtures yield correct protocol ranges.
  - Handoff (issue #1139): the language server now indexes DocString blocks
    through the shared bounded utility (`rstest_bdd_patterns::docstring::locate`
    with `step_search_in_sequence`), reporting original-source block spans and
    preserving the raw `gherkin` value. Classification of explicit DocString
    bindings remains open under this step.
  - See `docs/rstest-bdd-design.md` §§2.8.3-2.8.4 and 2.8.7.
- [ ] 15.3.2. Deliver the cross-surface conformance suite and documented
  migration for attributed DocStrings.
  - Requires 15.2.1 and 15.3.1. External prerequisite:
    [#1016](https://github.com/leynos/rstest-bdd/issues/1016) must provide
    Rule-background execution before this task and phase can complete.
    Coordinate outline substitution with
    [#1015](https://github.com/leynos/rstest-bdd/issues/1015).
  - Success: the matrix in §2.8.7 compares both macro entry points and direct
    plans across sync/async execution, both fences, independently varying
    outline content/annotations, selected Examples rows, and background
    ownership. Missing Rule execution remains an explicit acceptance blocker
    for that matrix, not a passing test that skips those cases.
  - Success: the users' guide, migration guide, changelog, public API examples,
    and maintained translations distinguish preserved plain-text bindings from
    low-level signature changes and show application-owned format dependencies.
  - See `docs/rstest-bdd-design.md` §§2.8.4-2.8.8. Roadmap 13.2.1 must preserve
    this contract when it transfers macro execution to the runner.

Deferred boundaries: automatic format registries, framework-owned Serde
adapters, borrowed decoder outputs, exact transformed-body source maps, and
changes to the Gherkin parser or bare-body whitespace require separate design
decisions and do not form acceptance criteria for this phase.
