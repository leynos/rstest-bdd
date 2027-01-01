# Changelog

## Unreleased

- DocString source location is now a shared, step-bounded utility in
  `rstest_bdd_patterns::docstring`: both the procedural macros and the language
  server locate the fence, body and legacy annotation inside one AST-derived
  range per owning step, so a missing closing fence is reported rather than
  recovered from a later step. The macro feature loader parses an ordinary
  feature once and rewrites/reparses only when an annotation is removed, and
  cache hits reuse the same source snapshot and AST. The arithmetic kernel is
  verified with Verus. See issue 1139.

- Feature and Rust sources are now size-bounded before parsing. The macro
  feature loader and language server admit at most 1 MiB of raw feature bytes
  (and the server keeps its exclusive `u32::MAX` normalized line-index
  ceiling), and Rust step indexing admits at most 2 MiB; excess, malformed
  UTF-8, and read failures are distinct errors and no truncated prefix is
  parsed. The language server carries one owned source buffer through parsing,
  span scanning, and its cached line index, appending the synthetic terminal
  newline in place, and supplied save text moves into that buffer without a
  second copy. The macro loader shares one `Arc<FeatureEntry>` snapshot and AST
  across canonical and requested path aliases, reuses its first parse when no
  docstring media type needs rewriting, and takes only the read lock for a
  lookup before registering any missing alias key explicitly. Feature sources
  larger than 1 MiB that previously indexed are now rejected with
  `FeatureIndexError::SourceTooLarge` in the language server, and
  `#[scenario]`/`scenarios!` reject such files at compile time with a
  `failed to parse feature file <path>: source is too large` diagnostic; crates
  with previously accepted large feature files must reduce or split them before
  compiling. See issue 1138.

- `rstest-bdd-patterns` now owns a single validated `CompiledPattern` value for
  a step pattern: ordered `PlaceholderOccurrence` values with hints and byte
  spans, the occurrence count, the distinct placeholder names in first-seen
  order, the specificity score and the compiled regular expression. The macro
  crate, the runtime `StepPattern` cache and the language server read this
  projection instead of rescanning or recompiling the pattern. The placeholder
  scan kernel in `pattern::kernel` is verified by a Verus proof tree
  (`verus/step_pattern/`), and `Token::Placeholder` now carries an exclusive
  `end` offset. The recorded `rstest-bdd-patterns` surface under
  `tools/public-api/rstest-bdd-patterns.api` was refreshed with the new items.

- The `rstest-bdd-macros` step attributes now validate step patterns with the
  shared `rstest-bdd-patterns` compiler, so the macro, runtime and language
  server accept the same grammar. In the default build, empty type hints
  (`{n:}`) and hints containing ASCII whitespace (`{n: u32}`, `{n:u32 }`) are
  now rejected at compile time instead of failing at run time. Hint-free
  patterns with nested braces (`{outer {inner}}`), stray balanced braces
  (`{ literal }`), non-name-start brace literals (`{1x}`, `{ 1x}`), and text
  after a placeholder name (`{name extra}`) now compile and match as they
  already did at run time. Invalid-brace diagnostics adopt the shared message
  and byte positions. See the
  [v0.8.0 migration guide](v0-8-0-migration-guide.md#8-align-step-patterns-with-the-shared-grammar)
  for the before-and-after table.

- Generated scenario tests now append a localized source block to deferred
  non-skip step-failure panics. After the existing `ExecutionError` prefix, the
  panic names the failing step's `at <feature path>:<line>`, the owning `rule:`
  when present, the `scenario:`, the `example:` header and value pairs for an
  outline row, and the `step:` keyword as written and executed text. The block
  is rendered only on failure, through the shared Fluent catalogue, and is
  available for handler panics, returned errors, missing steps, backgrounds and
  outlines. Skip and `fail_on_skipped` panics keep their existing suffix, and
  `ExecutionError` is unchanged. See issue 934.

- Tag expressions in `tags = "..."` filters now accept `:` and `.` in tag
  names, as `gherkin` does in feature files, so filters such as `@stage:draft`
  and `@v1.2` parse instead of failing to compile.

- Plain step-function parameters now bind to the placeholder they name rather
  than to the capture position. Reordering parameters relative to the pattern
  no longer swaps their values, and a type hint such as `:string` applies to
  the placeholder it annotates. A parameter that matches no placeholder remains
  a fixture, and a placeholder with no matching parameter remains a compile
  error. See the v0.7.0 migration guide and RFC 0002.

- Added `make public-api`, a recorded public-API surface gate for
  `rstest-bdd`, `rstest-bdd-harness`, and `rstest-bdd-patterns`. It fails a
  pull request whose surface changes without updating the matching
  `tools/public-api/*.api` recording, and reports the delta against the last
  published release. This guards the prelude's additive re-exports, which
  `cargo-semver-checks` treats as minor even though they can break glob
  importers; the definitions the facade re-exports with `#[doc(inline)]`, which
  its own recording would otherwise hide; and the re-exported `StepKeyword`
  variants. See ADR-0040.

- The recorded `rstest-bdd` surface under `tools/public-api/rstest-bdd.api` was
  refreshed after the typed data table set entered the prelude. The recording
  now carries the four datatable items and their members under
  `rstest_bdd::prelude`, and `DataTableError` is recorded at its crate-root
  path. The addition is the one issue #955 already announced; refreshing the
  recording is what the gate requires of it, and the prelude-addition reminder
  names each item so the glob-import caveat above stays visible.

- Scenario Outline substitution now replaces only `<name>` tokens whose
  interior exactly matches a declared Examples header. Other angle-bracket
  text, including XML/HTML tags, attributes, and generic-type-like text, is
  passed to the step unchanged in step text, DocStrings, and data-table cells,
  so payloads require no escaping. Each value is inserted once and never
  rescanned, so an Examples value that itself looks like a placeholder, such as
  `<second>`, reaches the step verbatim. An undeclared reference is now literal
  text rather than a compile error, so the `example-column-missing` editor
  warning is removed; the `example-column-surplus` warning remains. See
  ADR-0038.

- `StepError` gained a `Skipped` variant. `StepError` was already exported from
  the prelude, so `use rstest_bdd::prelude::*;` still imports the enum; the new
  variant is reached as `StepError::Skipped` through that enum, and a crate
  that writes `use ...::StepError::*;` now also gains `Skipped`. The recorded
  surface under `tools/public-api/rstest-bdd.api` was refreshed with this
  release's delta.

- Doc strings annotated with a media type after the opening delimiter
  (`"""json`, ```` ```application/json ````) now reach steps without the
  annotation, byte-identical to the same doc string with a bare delimiter.
  `gherkin` 0.16 kept the token as the first content line and, because it sat
  at column zero, left the body undedented. A doc string whose opening
  delimiter line carries a single media-type-like token, optionally with
  parameters such as `; charset=utf-8`, now loses that text. A token on its own
  body line remains content.

- Fixed Scenario Outlines whose steps (or whose feature's Background steps)
  carry a data table failing to compile on stable Rust. The generated table
  literals now use unsizing coercions instead of range indexing, which is not
  allowed in the constant that holds every Examples row's steps.

- `TokioHarness` now awaits `async fn` steps until they complete. A step that
  suspends, for example on a timer, a channel, a socket, or a spawned task's
  `JoinHandle`, is resumed by the harness runtime instead of failing with
  `async step yielded Pending inside a harness-provided runtime`. The same
  applies to `scenarios!` with `runtime = "tokio-current-thread"`, which
  resolves to `TokioHarness`. The harness guarantees completion only of the
  work a step awaits; it does not wait for detached tasks. See ADR-0033 and
  issue 820.

- `rstest-bdd-harness` gained `ScenarioRunner::new_async`,
  `ScenarioRunner::run_async`, `ScenarioRunRequest::run_async`, and `RunMode`,
  which the first-party adapter crates re-export. A harness that owns an async
  runtime awaits `run_async` to run the scenario body, and with it each async
  step, on that runtime. The addition is backwards compatible:
  `ScenarioRunner::new`, `ScenarioRunRequest::run`, and `HarnessAdapter::run`
  are unchanged, and a harness that calls `run` behaves as before. A scenario
  whose future a harness drops before it completes is not recorded as passed.

- The error an `async fn` step reports when it suspends while being run
  synchronously inside an active Tokio runtime now says so, and names the
  remedy: a harness that awaits the scenario body. The previous wording
  recommended `runtime = "tokio-current-thread"`, which was the configuration
  that produced it.

- `#[scenario(skip_unless = predicate)]` and `rstest_bdd::skipped(reason)`
  record a skipped scenario without unwinding, so skips work under
  `panic = "abort"` and the Cranelift backend. Both honour `fail_on_skipped` and
  `@allow_skipped`; `skip!` still requires unwinding. See the
  [migration section](v0-8-0-migration-guide.md#3-move-skips-that-must-not-unwind-to-the-new-routes).

- `rstest-bdd-harness::macrotest_support::snapshot_refresh_is_enabled`, a
  `#[doc(hidden)]` test-support function, now returns `io::Result<bool>`. A
  failure to spawn `cargo expand --version` is returned as an error instead of
  being reported as an unavailable command; a completed non-zero exit and a
  disabled route both remain `Ok(false)`, and a successful probe is `Ok(true)`.
  The Tokio and GPUI `macro_compile` suites handle the result with a contextual
  `expect` that names `cargo expand --version`. An internal probe seam lets
  unit tests cover each outcome without spawning a process or changing the
  environment. No supported API changed.
- `rstest-bdd-harness` gained an opt-in `localization` feature that owns the
  shared Fluent catalogue, the `panic_message` renderer, and the `localization`
  module (with the embedded `Localizations` assets and the `language_loader`
  constructor). `rstest-bdd` re-exports both items at their existing paths, so
  localized runtime diagnostics are unchanged. `rstest-bdd-harness-gpui` now
  keeps `rstest-bdd` only as a development dependency; its normal and build
  graphs no longer contain the facade or its procedural-macro edge.

- Generated scenario tests now resolve the `rstest` attribute path from the
  consuming manifest through `proc_macro_crate`, so a renamed `rstest`
  dependency is addressed by its alias instead of failing with
  `unresolved import rstest` in code the consumer never wrote. A consumer that
  omits `rstest` now receives `rstest-bdd[E003]`, which names the missing
  direct dependency and shows the manifest fix. `AttributePolicy`,
  `TestAttribute`, and their canonical values are unchanged: adapters still
  describe `rstest::rstest`, and the macro substitutes the consumer's resolved
  root when it emits the attribute. See ADR-0031.
- Added typed harness-context extractors (roadmap 12.2.1, ADR-0041).
  `Harness<'a, T>` and `HarnessMut<'a, T>` are shared and exclusive views over
  the scenario harness context, re-exported from the crate root and from
  `rstest_bdd::prelude`. A step parameter typed `Harness<T>` or `HarnessMut<T>`
  requests the harness context without spelling the reserved fixture key; a bare
  `#[from]` or `#[from(other_name)]` opts out. The marker and the two legacy
  spellings keep compiling unchanged, except that an owned foreign lookalike
  type ending in `Harness` or `HarnessMut` is claimed by the extractor stage;
  the v0.7.0 migration guide gives the alias migration. `Harness::new` lets a
  unit test call an extractor step directly. The extractor classifier runs
  before `#[step_args]` and the placeholder short-circuit, admits `_` only for
  extractor parameters, and inserts `'_` for an elided outer lifetime. Aliases
  and renamed imports are not recognized; targeted diagnostics cover every
  rejected attribute, reference, placeholder, reserved name, unsized context,
  and lifetime combination. A crate that glob-imports `rstest_bdd::prelude`
  alongside another module exporting `Harness` or `HarnessMut` can now need to
  disambiguate the name.
- A step whose harness borrows can never all be held is now a compile error
  rather than a run-time missing-fixture failure: at most one exclusive harness
  borrow, and no shared borrow alongside it. The diagnostic is spanned at the
  earliest incompatible parameter and names both it and the first harness
  request. The decision kernel is verified with Verus (T1–T5), its six
  committed negative controls are each rejected, and the trust audit reports
  zero trusted items. The proof lane runs in `.github/workflows/proofs.yml`
  through the pinned tooling in `tools/verus/` and `tools/rust-prover-tools/`,
  and `make lint` runs `scripts/check_verus_kernel_bridge.py` to keep the proof
  and the shipped kernel in step. The run-time missing-harness wording still
  names the reserved key; that residual is tracked in `docs/known-issues.md`.

- `cargo-bdd` now uses OrthoConfig v0.12.0. The four settings keep their file,
  environment and command-line spellings and precedence. A field key overlapped
  by a nested environment key, for example
  `CARGO_BDD_CMDS_STEPS_SKIPPED__NESTED`, now fails with a conflict diagnostic
  instead of being silently ignored, and the typed subcommand loader derives
  `RequiredConfigSchema`. The imported v0.11.0 and v0.12.0 guides and their
  provenance are recorded in `docs/ortho-config-v0-12-0-provenance.md`; the
  [v0.8.0 migration guide](v0-8-0-migration-guide.md) covers the conflict and
  its fix.
- Added callable scenario emission for doctests (ADR-0039).
  `#[scenario(path = "...", attributes = [])]` now emits a plain synchronous
  function with no generated test attribute, so a rustdoc doctest can call the
  annotated function by name while it still runs the selected Gherkin scenario
  through the existing runner, harness delegation, and reporting guard. The
  opt-in supports synchronous, parameterless, row-free scenarios only; async
  signatures, parameters (including fixtures), scenario outlines with
  `Examples`, and test-wrapper attributes are rejected with source-spanned
  errors. Omitted and policy-path `attributes` arguments, and every
  `scenarios!` declaration, keep their existing test behaviour.

- Scenario Outline rows now produce readable test names. Both `#[scenario]`
  and `scenarios!` emit rstest's named case form (`#[case::<label>(...)]`),
  using the sanitized first Examples cell prefixed by the Examples block name;
  rstest reports `case_<n>_<label>`. Labels are fixed before tag filtering, so
  a filtered row keeps its suffix, and all-empty rows still generate no case.
  This changes every outline test's Rust name, so exact test filters and runner
  history keyed by that name need updating. See the v0.7.0 migration guide.

- Fixed `Scenario Outline` reporting and harness metadata to carry each
  Examples row's effective tags, and derive the `@allow_skipped` skip policy
  from that same row-specific tag set. Previously an `@allow_skipped` tag on an
  `Examples:` block had no effect, and recorded tags omitted the Examples
  block's tags. Feature- and scenario-level tag behaviour is unchanged.

- `Scenario Outline` display names now render each retained `Examples` row's
  placeholders, matching Gherkin's per-row scenario-name semantics. Reports,
  harness metadata, and step-failure messages show the rendered name; the
  declaration title remains the selection key for `#[scenario(name = ...)]` and
  the basis for generated Rust test identifiers.

- `rstest-bdd-harness`'s hidden `binary_test_support` and `macrotest_support`
  modules now compile only with its `test-support` feature. `cargo_metadata` is
  optional behind that feature, so a default build of the harness, and of every
  crate that depends on it, no longer compiles `cargo_metadata` on the
  harness's behalf. Test code that uses either module enables the feature on
  its dev-dependency; no supported API changed.

- Added `rstest-bdd[W001]`: a `harness` or `attributes` path that carries
  first-party evidence but is not the canonical spelling now reports that base
  harness API types were used, and names the canonical path. On stable it is a
  `deprecated` warning, so `-D warnings` or `#![deny(deprecated)]` makes it a
  build failure; the documented opt-out is a module-level
  `#[allow(deprecated)]`. The warning is additive: a program that compiled
  before keeps compiling unless its build denies warnings, and a crate-level
  `#![deny(deprecated)]` counts as such a denial on stable. See ADR-0029.

- Added `rstest-bdd[W002]`: a first-party harness with no `attributes = ...`
  whose canonical spelling would emit an attribute the expansion omits now
  reports the attribute that was not applied. In practice this is the GPUI
  harness's `#[gpui::test]`. The fixes are the canonical harness path or the
  matching attribute policy; the policy alone removes W002 but leaves W001 for
  the non-canonical harness path, so a build that denies warnings needs the
  canonical path as well. The same `-D warnings` consequence and module-level
  `#[allow(deprecated)]` opt-out apply, and the same caveat holds: only a build
  that denies warnings can fail.

- Added `rstest-bdd[W003]`: a harness selection and an explicit `attributes`
  policy that name different frameworks now report the conflict and that the
  explicit policy takes precedence. Remove `attributes = ...` or name the
  matching policy. The same `-D warnings` consequence and module-level
  `#[allow(deprecated)]` opt-out apply, and the same caveat holds: only a build
  that denies warnings can fail.

- Added `rstest-bdd[E001]`: an `async fn` scenario with no executor now reports
  that `attributes = ...` adds none and no `harness` provides one. It is a
  `compile_error!`, so `-D warnings` and `#[allow(deprecated)]` do not change
  it; it fires only where compilation already failed, so no program that
  compiled before stops compiling.

- Added `rstest-bdd[E002]`: `scenarios!` combining
  `runtime = "tokio-current-thread"` with `harness = ...` now reports that the
  harness already selects the runtime. It is a `compile_error!`, so
  `-D warnings` and `#[allow(deprecated)]` do not change it; it fires only
  where compilation already failed, so no program that compiled before stops
  compiling. An invocation that generates no test is not rejected, because no
  per-scenario rejection could have run before this diagnostic existed. An
  invocation whose `tags` filter matches no scenario still fails with the
  existing no-match error, which predates this change.

- `#[scenario]` and `scenarios!` now support scenarios declared under a
  Gherkin `Rule:`. Rule-owned cases are appended after feature-level cases, so
  existing `index = N` selections and feature-level generated names are
  unchanged. A rule-owned case runs the feature background, then its rule
  background, then its own steps, and its effective tags are the feature, rule,
  and scenario tags in that order. `scenarios!` names rule-owned tests
  `{feature_stem}_{rule}_{scenario}`. This is a behaviour change for suites
  that use rules: scenarios that previously never ran now generate tests and
  may fail. See the users' guide's "Rules, backgrounds, and tags" section.

- Generated step-loop failure panics and `fail_on_skipped` panics now append
  `at <feature path>:<line>` naming the failing or skipping step, including
  when that step belongs to a feature or rule `Background`. Permitted skips
  record the skipping step's line in the scenario record and JSON report. Rule
  background composition gained behavioural regression coverage for per-case
  execution, outline freshness, sibling isolation, and empty or absent
  backgrounds. See the users' guide's "Rules, backgrounds, and tags" section.

- `*` steps now continue the previous primary keyword, as the Cucumber
  specification requires and as `And` and `But` do when a primary keyword
  precedes them. A `*` after `When` or `Then` finds the corresponding `#[when]`
  or `#[then]` definition instead of a `#[given]` one; a leading `*` resolves to
  `Given` and, unlike a leading `And` or `But`, never looks ahead.
  Continuation recognizes English `And` and `But`; a bullet after a localized
  conjunction keeps the parser's reset type. The language server also reports
  the continued step type. Suites that previously avoided `*` steps because
  lookup failed can now use them.

- `rstest-bdd-harness::binary_test_support`, a `#[doc(hidden)]` test-support
  module, gained `target_directory_of`. It returns the target root of a test
  executable by finding Cargo's `CACHEDIR.TAG`, or `None` when no ancestor
  carries it. The `CARGO_BIN_EXE_<name>` fallback in `locate_or_build_binary`
  probes the executable's profile directory, including Cargo's
  `build/<package>/<hash>/out` layout, and does not use the target root. No
  supported API changed.

- `rstest-bdd-harness::nested_cargo` gained the preparation API that keeps a
  nested Cargo build out of a timed assertion's deadline. A caller describes a
  `Preparation` (family, variant, artefact directories and input hash), and
  `ensure_prepared_building` gates a test on a stamp recording the
  build-relevant environment, the toolchain identity and the fixture inputs.
  Under `nextest` the gate fails fast and names the command that prepares the
  family, because a test in its own process cannot prepare without paying the
  cost it is meant to avoid; under `cargo test` it prepares lazily. Its return
  value states whether a build ran, and the runner decision is passed in by the
  caller rather than read inside the gate. `admit` is the read-only form: it
  answers whether the tree is reusable without building, writing a stamp or
  taking the lock. `env_from_vars` resolves a relative `CARGO_TARGET_DIR` to an
  absolute path once, before the child inherits it, and `cargo_config_inputs`
  folds the workspace Cargo configuration into the input hash.
  `prepare_now_staged` and `ensure_prepared_building_staged` run a caller's
  staging step before the toolchain is identified, for a family whose
  preparation creates the directory its nested builds run in.
  `Preparation::owned_if_built` names packages whose units a stamp speaks for
  when the build produced them, beside `owned_packages`, which requires each
  name to have been built. This is additive: the existing `ProfileDestination`
  API is unchanged.

- `rstest-bdd-harness::nested_cargo` now requires every artefact name a
  preparation stamp records to be present exactly. It no longer reads a unit
  built under a different metadata hash as the recorded unit's rebuild: the
  hash identifies the compilation request, so a different hash names a
  different request. An unchanged request reproduces its hash, which the
  nested-Cargo suites rely on after `cargo clean -p`. No API changed.

- `rstest-bdd-harness::nested_cargo` now identifies the compiler Cargo
  actually selects, rather than only the one `RUSTC` names. Three aspects
  changed:

  - **Selection.** The probe consults `RUSTC`, then `CARGO_BUILD_RUSTC`, then
    `build.rustc` in the Cargo configuration the nested build reads, in
    Cargo's precedence order and with its relative-path anchors. Previously
    only `RUSTC` was consulted, so a compiler selected another way could be
    replaced in place without changing the preparation stamp, and a timed
    assertion would reuse artefacts built by a toolchain it never identified.
    Every applicable file is parsed even when a selector wins, and only the
    winning `build.rustc` is type-checked, as Cargo does. A selector value
    that is not valid UTF-8 is ignored, matching Cargo's UTF-8-only snapshot.
  - **Identity.** The probe runs with exactly the nested environment, so a
    variable this process holds but the build will not see cannot decide the
    identity. The recorded identity is the compiler's complete `-vV` output,
    which is what Cargo hashes; a replacement reporting identical complete
    output is outside the guarantee.
  - **`[env]`.** The probe applies the effective `[env]` configuration,
    honouring `force` and `relative`, as Cargo does for its own `rustc -vV`
    invocation. Tables merge field by field, a relative value is anchored at
    the nearest file that defines the entry, and a nearer `value` keeps an
    ancestor's option fields. A `CARGO_ENV_<key>` variable replaces an entry
    before its shape is examined; a field the table defines can be overridden
    through `CARGO_ENV_<key>_<field>` with the field's lowercase spelling,
    while a field the table omits keeps its default. Unreadable or malformed
    configuration, a table/scalar pair Cargo refuses to merge, and an override
    Cargo cannot read as an `[env]` value are all preparation errors.

- Deprecated `lookup_step`, `find_step`, `lookup_step_async`, `find_step_async`,
  `lookup_step_async_with_mode`, `find_step_async_with_mode`, and
  `find_step_with_mode` in favour of `lookup_step_with_metadata` and
  `find_step_with_metadata`; callers should project the needed `Step` field.
  `find_step_with_metadata` now returns `Option<ResolvedStep>`.

- Raised the nextest compile budget for the trybuild-based tests from ten to
  twenty minutes, and the default profile's global timeout from twenty to forty
  minutes so the larger per-test budget can be spent. A CI run with a cold
  compiler cache exceeded the old budget while healthily compiling the fixture
  dependency tree; the same test takes about three minutes once the cache is
  warm. A passing test never spends the budget.

- Scenarios that previously passed may now correctly fail: unhinted steps that
  return a local alias of `Result<T, E>` now propagate `Err` rather than boxing
  it as a payload. `Ok(T)` injects `T`, and `E` must implement `Display`.

- Feature paths in diagnostics and reports are now **manifest-relative**
  (`ScenarioMetadata::feature_path`, the JSON reporter, the JUnit `classname`
  attribute and `cargo bdd --dump-steps`): a feature file within the crate's
  manifest directory is reported as `tests/features/login.feature` instead of
  an absolute build-machine path. Files outside the manifest stay absolute.
  JUnit consumers key test history on `classname` + `name`; expect a one-time
  discontinuity, after which the value is stable everywhere. See the v0.6.0
  migration guide's breaking-change section.
- `#[scenario]` and `scenarios!` now register every bound `.feature` file as a
  Cargo rebuild dependency, so editing only a `.feature` file recompiles the
  scenario binary and the tests reflect the new text immediately (ADR-0010). A
  feature-file path sharing no filesystem root with the manifest directory (for
  example a different Windows drive) is a compile error naming the file; use a
  manifest-relative path or a path on the same root. Adds a tested `build.rs`
  recipe closing the file-addition gap: a single `cargo::rerun-if-changed`
  directory line, carried as executed living documentation in the users' guide.
- `StepContext::insert_value` now returns an `InsertOutcome` enum instead of
  `Option<Box<dyn Any>>`, distinguishing a recorded override (carrying any
  displaced previous override) from values dropped because no fixture matches
  the type (`NoMatch`) or because multiple fixtures match (`AmbiguousIgnored`).
  The previous `None` conflated all three cases. Use `into_previous()` where
  the old `Option` behaviour is needed.
- `StepContext::insert_value` is now a pure command for the ambiguity decision:
  it reports ambiguity only as `InsertOutcome::AmbiguousIgnored` and emits no
  ambiguity diagnostic. The new `StepContext::insert_step_return` wrapper
  performs the same insert and emits the localized ambiguity warning. The
  generated scenario runner and the parser-neutral runner call the wrapper, so
  runtime behaviour is unchanged; direct callers that want the warning can call
  the wrapper, and those that want the outcome alone can keep calling
  `insert_value`.
- Redesigned `StepContext` borrowing to be guard-based (ADR-0012): borrow
  methods take `&self`, so one step can hold mutable guards for distinct
  fixtures concurrently — including mutable harness context plus mutable world
  state — without `E0499`/`E0502`. New `try_borrow` and `try_borrow_mut`
  methods return a typed `FixtureBorrowError` (`NotFound`, `TypeMismatch`,
  `AlreadyBorrowed`, `NotMutable`) instead of panicking on conflicting borrows;
  the `Option`-based borrow methods remain as conveniences. `FixtureRef`/
  `FixtureRefMut` are now opaque structs with `Deref`/`DerefMut` (their enum
  variants are no longer public), and `StepContext::get` serves shared fixtures
  only — read step-returned overrides through `try_borrow`/`borrow_ref`. The
  v0.6 thread-local GPUI workaround is superseded.
- Fixed fallible `#[scenario]` functions generated with `#[gpui::test]` so the
  scenario result is consumed instead of triggering `unused_must_use` under
  `-D warnings`.
- Mandated `cap-std` and `camino` for cross-platform file system access.
- Documented `E0499`/`E0502` troubleshooting for two mutable `StepContext`
  fixtures in the v0.6.0 migration guide, with workarounds and a cross-link to
  the stateful GPUI playbook.
- Added `ExecutionError` enum for structured step execution failures, replacing
  string-encoded skip messages with proper error variants: `Skip`,
  `StepNotFound`, `MissingFixtures`, and `HandlerFailed`. The `ExecutionError`
  type and `MissingFixturesDetails` struct are now public re-exports from
  `rstest_bdd`.
- Removed the deprecated `encode_skip_message` and `decode_skip_message`
  functions and their `SKIP_NONE_PREFIX` and `SKIP_SOME_PREFIX` constants. Use
  the `ExecutionError::Skip` variant to signal a skip and
  `ExecutionError::skip_message()` to extract its optional message. See
  [Replace `encode_skip_message` and `decode_skip_message` (v0.7.0)](v0-7-0-migration-guide.md#replace-encode_skip_message-and-decode_skip_message)
  in the v0.7.0 migration guide.

- Deprecated `From<&str>` for `StepKeyword`; use `StepKeyword::try_from` or
  `StepKeyword::from_str` instead.
- Helper macros `assert_step_ok!` and `assert_step_err!` to streamline tests for
  `Result`-returning steps.
- Added `assert_step_skipped!` and `assert_scenario_skipped!` to assert skipped
  outcomes in unit and behaviour tests without manual pattern matching.
- Steps can now request `&mut Fixture` when the fixture is provided by value in
  a `#[scenario]` test, eliminating the need for `Cell`/`RefCell` wrappers when
  modelling a mutable “world” object.
- Documented the v0.6 interim playbook for stateful GPUI scenarios in the
  user's guide and the v0.6.0 migration guide, covering durable `Entity<T>`/
  `AnyWindowHandle` storage, `VisualTestContext` reconstruction, and the
  two-sided thread-local reset protocol.
- Added the public `rstest_bdd::prelude` for integration imports (ADR-0028).
  `rstest-bdd` now depends on `rstest-bdd-macros` and re-exports `given`,
  `when`, `then`, `scenario`, `scenarios`, `ScenarioState`, and `StepArgs` at
  its crate root, alongside `Slot`, `StepContext`, `StepError`, and
  `StepResult`. The prelude is a strict subset of that root, so
  `use rstest_bdd::prelude::*;` and the spelled `use rstest_bdd::{…};` reach
  the same items, and an integration test no longer names `rstest-bdd-macros`.
  The crate root also re-exports `step_library`, so declaring a scoped
  vocabulary no longer means naming the macro crate; it stays out of the
  prelude, which only carries what a step signature or attribute needs. This is
  additive: no existing path changed. A crate that glob-imports the prelude and
  defines a name from this list itself may need to disambiguate it, and items
  added to the prelude later carry the same hazard.
- `rstest_bdd::prelude` now re-exports the typed data table set: the
  `DataTable` and `DataTableRow` derive macros, the `DataTableRow` trait,
  `Rows<T>`, and `DataTableError`. The crate root re-exports the trait, `Rows`,
  and `DataTableError` alongside the existing derive re-exports, so the prelude
  remains a strict subset. The four items are admitted as a recorded exception
  to the prelude's example-based entry rule (issue #955), because a step that
  receives a table names them across its signature and row parser. This is
  additive, but a crate that glob-imports the prelude and defines one of these
  names itself may need to disambiguate it. See ADR-0028.
