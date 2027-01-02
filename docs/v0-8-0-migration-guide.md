# Migration guide: v0.7.0 to v0.8.0

## Who should read this

Read this guide when you upgrade from `v0.7.0` to `v0.8.0`.

- Callers that configure `cargo-bdd` through OrthoConfig environment keys are
  affected by the configuration-conflict check.
- Embedders that call the removed `ServerState` workspace-lifecycle accessors
  must move to the lifecycle accessors or to `handle_initialise` at startup.
- Embedders that construct `indexing::FeatureFileIndex` literally or match
  `indexing::FeatureIndexError` exhaustively are affected by the feature-index
  API additions.
- Steps that read doc strings carrying a media-type annotation on the
  opening delimiter line must drop any manual stripping of that annotation.
- Projects whose generated `#[scenario]` builds a plan containing no steps are
  affected: in `v0.7.0` the scenario passed, and it now fails its test with the
  empty-plan diagnostic. The plan is the steps in any applicable feature
  `Background`, then the owning rule's `Background`, then the scenario's own
  steps, so a scenario with no steps of its own is unaffected when an applicable
  `Background` supplies at least one step; an empty `Background` adds no steps.
- Users of the `rstest-bdd-lsp` binary need no code changes.

## Impact at a glance

| Priority                                                            | Area                                     | What to do                                                                                                                                                                  |
| ------------------------------------------------------------------- | ---------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Required                                                            | `cargo-bdd` configuration                | Remove a `__`-nested key under a boolean field or remove the scalar.                                                                                                        |
| Required if called                                                  | `ServerState` task access                | Replace `replace_workspace_task` and `take_workspace_task` with the lifecycle accessors.                                                                                    |
| Required if called                                                  | `ServerState` folder access              | Replace `workspace_folders` with `workspace_lifecycle().folders()`.                                                                                                         |
| Required if called                                                  | `ServerState` folder setter              | Supply startup folders through `handle_initialise`, or drop the call.                                                                                                       |
| Required if the step reads doc strings with a media-type annotation | Doc string media types                   | Remove manual annotation stripping; the step now receives only the doc string body.                                                                                         |
| Optional                                                            | New lifecycle surface                    | Use `workspace_lifecycle()` and `workspace_lifecycle_mut()` directly.                                                                                                       |
| Optional                                                            | Tag filters                              | Name tags containing `:` or `.` (for example `@stage:draft`, `@v1.2`) in `tags = "..."`.                                                                                    |
| Optional                                                            | Non-unwinding skips                      | Use `skip_unless` or `rstest_bdd::skipped` where `skip!` cannot unwind.                                                                                                     |
| Required if matched exhaustively                                    | `reporting::ScenarioStatus` matches      | Add a wildcard arm for the new `ScenarioStatus::Failed(FailedScenario)` variant.                                                                                            |
| Required if matched exhaustively                                    | `rstest-bdd-server` feature-index errors | Add a wildcard arm for `FeatureIndexError::SourceTooLarge { len, max }`.                                                                                                    |
| Required if constructed                                             | `rstest-bdd-server` feature indices      | Build `FeatureFileIndex` through `indexing::index_feature_source`, not struct-literal syntax.                                                                               |
| Required if consuming dumps or records                              | `ScenarioRecord` and dump readers        | Read `line()` as `Option<u32>`; upgrade `cargo-bdd` and the library together so a `failed` status or `null` line is understood.                                             |
| Required if a generated plan has no steps                           | Empty generated plans                    | Add at least one step, including in an applicable `Background`, or remove the scenario; a plan with no steps now fails instead of passing.                                  |
| Optional                                                            | New index helpers                        | Use `handlers::util::span_to_lsp_range`, `handlers::util::position_to_byte_offset`, `util::MAX_LINE_INDEX_SOURCE_LEN`, or `ServerState::remove_feature_index` where useful. |
| Optional                                                            | `#[scenario]` callable emission          | Add `attributes = []` only to a `#[scenario]` you want exported as a plain callable function for doctests.                                                                  |

_Table 1: Obligations when moving from v0.7.0 to v0.8.0._

## 1. Remove overlapping `cargo-bdd` environment keys

`cargo-bdd` now uses OrthoConfig v0.12.0. A configuration field key and a
nested key beneath it are a configuration error instead of being resolved by
enumeration order or silently ignored.

### Before: environment keys

```plaintext
CARGO_BDD_CMDS_STEPS_SKIPPED=true
CARGO_BDD_CMDS_STEPS_SKIPPED__NESTED=true
```

### After: environment keys

```plaintext
CARGO_BDD_CMDS_STEPS_SKIPPED=true
```

The four `cargo-bdd` settings are boolean fields, so they have no nested
schema. Remove the nested key and keep the boolean scalar whenever its value is
intended, whether `true` or `false`. A `false` scalar is a valid override of a
`skipped = true` value from a discovered file. If the scalar was unintended,
remove it as well and set the intended flat boolean field directly, for example
`CARGO_BDD_CMDS_STEPS_JSON=true`; `steps` JSON also requires skipped steps, so
pair it with `CARGO_BDD_CMDS_STEPS_SKIPPED=true` or pass `--skipped`.

## 2. Replace the removed `ServerState` lifecycle accessors

`rstest-bdd-server` now keeps in-flight workspace-lifecycle state in
`WorkspaceLifecycle`, a `#[doc(hidden)]` sub-struct owned by `ServerState`. The
language server's runtime behaviour is unchanged, but four public `ServerState`
methods are removed.

`WorkspaceLifecycle` is reachable only because the server binary is a separate
crate from the library; it is not part of the supported embedding API. Use the
composition-root accessors below rather than constructing or storing the
sub-struct.

### Before: lifecycle accessors

```rust,no_run
use tokio::task::JoinHandle;

use rstest_bdd_server::server::ServerState;

fn folders(state: &ServerState) -> usize {
    state.workspace_folders().len()
}

fn install(state: &mut ServerState, task: JoinHandle<()>) {
    state.replace_workspace_task(task);
}

fn take(state: &mut ServerState) -> Option<JoinHandle<()>> {
    state.take_workspace_task()
}
```

### After: lifecycle accessors

```rust,no_run
use tokio::task::JoinHandle;

use rstest_bdd_server::server::ServerState;

fn folders(state: &ServerState) -> usize {
    state.workspace_lifecycle().folders().len()
}

fn install(state: &mut ServerState, task: JoinHandle<()>) {
    state.workspace_lifecycle_mut().replace_task(task);
}

fn take(state: &mut ServerState) -> Option<JoinHandle<()>> {
    state.workspace_lifecycle_mut().take_task()
}
```

`ServerState::set_workspace_folders` has no direct replacement. Folder
selection is language-server startup state, not an embedding hook. Supply
startup folders through `rstest_bdd_server::handlers::handle_initialise`, whose
`InitializeParams` carries the `workspace_folders` field. `handle_initialise`
returns `ServerError::AlreadyInitialised` when the server has already been
initialized, so call it once during startup and treat a repeat as an error.

## 3. Move skips that must not unwind to the new routes

`skip!` records a skip by raising a panic payload that a generated step wrapper
catches. A test profile compiled with `panic = "abort"`, or the Cranelift
backend shipped by rustup, cannot unwind, so `skip!` aborts the test process
instead of recording a skip. The new routes record the skip without a panic;
`skip!` remains the ergonomic default wherever unwinding is available.

### Before: skipping with a panic

```rust
#[given("credentials are configured")]
fn credentials_configured() {
    if std::env::var_os("SCALEWAY_ACCESS_KEY").is_none() {
        skip!("Scaleway credentials are not configured");
    }
}
```

### After: a precondition or a returned skip

A prerequisite decided before any step runs is a `skip_unless` predicate:

```rust
use rstest_bdd::prelude::*;

fn scaleway_available() -> Result<(), String> {
    if std::env::var_os("SCALEWAY_ACCESS_KEY").is_some_and(|value| !value.is_empty()) {
        Ok(())
    } else {
        Err("Scaleway credentials are not configured".to_owned())
    }
}

#[scenario(
    path = "tests/features/scaleway.feature",
    skip_unless = scaleway_available,
)]
fn scaleway_lifecycle() {}
```

A skip decided partway through a step returns `rstest_bdd::skipped` from a
`StepResult`:

```rust
use rstest_bdd::{StepResult, given, skipped};

fn permission_granted() -> bool { true }

#[given("the caller has permission")]
fn caller_has_permission() -> StepResult<()> {
    if permission_granted() {
        Ok(())
    } else {
        return skipped("permissions denied");
    }
}
```

Both routes honour `fail_on_skipped` and `@allow_skipped` exactly as `skip!`
does. A skip without `@allow_skipped` still fails when `fail_on_skipped` is
enabled; under `panic = "abort"` that deliberate failure terminates the build,
which is the retained contract rather than a regression. See the
[users' guide section](users-guide.md#skipping-without-unwinding) for the full
rules.

## 4. Update `rstest-bdd-server` feature-index embedders

The feature index now carries a cached `line_index`, and the indexing entry
points reject sources that the index cannot represent.

### 4.1 Add an arm for `FeatureIndexError::SourceTooLarge`

`indexing::index_feature_source` returns
`FeatureIndexError::SourceTooLarge { len, max }` when the source exceeds the 1
MiB inclusive raw byte cap or reaches the exclusive `u32::MAX` normalized
`line-index` ceiling. `len` is the observed length in the domain named by
`max`: the full raw or normalized length for an in-memory source or a disk
stream rejected at the normalized ceiling, or the first rejected length (the
raw cap plus one) when a disk stream exceeds the raw cap during reading. `max`
is the inclusive raw cap or the exclusive ceiling. Exhaustive `match`
expressions over `FeatureIndexError` must add an arm, or a wildcard, for this
variant. The error is raised before parsing and before the index retains its
source copy.

### 4.2 Stop constructing or destructuring `FeatureFileIndex` directly

`FeatureFileIndex` now keeps its source text and its derived `line_index`
private. Read them through the `source()` and `line_index()` accessors, and
construct the index through `indexing::index_feature_source(path, source)`;
struct literals and direct field reads elsewhere no longer compile. Treat
`line_index()` as a derived cache and rebuild it with the rest of the index
rather than mutating it independently.

### 4.3 Expect the position-clamping changes

`handlers::util::lsp_position_to_byte_offset` and
`handlers::util::gherkin_span_to_lsp_range` now clamp:

- a non-zero column on a final empty line to the end of the text, rather than
  the start of the text;
- a column past a CRLF line's content to before the `\r`, rather than between
  the `\r` and the `\n`.

`handlers::util::span_to_lsp_range` and
`handlers::util::position_to_byte_offset` apply the same rules through a cached
`LineIndex`.

### 4.4 Expect oversized sources and malformed input to be rejected

Feature indexing rejects a source whose raw length exceeds 1 MiB or whose
normalized length reaches `u32::MAX` bytes with
`FeatureIndexError::SourceTooLarge`; malformed UTF-8 and read failures are
reported through `FeatureIndexError::Read` with their `ErrorKind` preserved
(`InvalidData` for malformed UTF-8). The checks run before parsing and before
an oversized source is copied, so a source that the bounds or `line-index`
0.1.2 cannot represent is never indexed. Rust step indexing similarly rejects
sources above 2 MiB raw bytes and malformed UTF-8 as
`RustStepIndexError::Read(InvalidData)` with a typed payload; the
`RustStepIndexError` enum keeps its `Read` and `Parse` variants, so existing
exhaustive matches stay valid.

The macro loaders behind `#[scenario]` and `scenarios!` apply the same
inclusive 1 MiB raw byte cap before parsing, so an oversized `.feature` file
now fails compilation with a diagnostic beginning
`failed to parse feature file <path>` whose message is
`source is too large: <len> bytes exceeds the raw limit 1048576`, instead of
expanding against the whole file. Crates that use the scenario macros with
previously accepted feature files larger than 1 MiB must reduce or split those
files before they can compile again. The cap is not reported through
`FeatureIndexError::SourceTooLarge`, which belongs to the language server.

### 4.5 Optionally adopt the new helpers

The following public items are new and optional:

- `handlers::util::span_to_lsp_range` and
  `handlers::util::position_to_byte_offset` for cached conversions.
- `util::MAX_LINE_INDEX_SOURCE_LEN` for the size boundary.
- `ServerState::remove_feature_index` for dropping a stale feature index.

## 5. Stop stripping doc string media types by hand

Gherkin lets a doc string name its media type after the opening delimiter, as in
`"""json` or a fenced ```` ```application/json ```` block. In `v0.7.0` the
annotation stayed in the text delivered to the step, so a step that parsed or
matched the doc string had to strip the leading token itself.

For the usual `"""json` form the token sat at column zero, so `v0.7.0` left the
body's indentation in place. Padding before the token, as in `""" json`,
changes what the old dedent removed, so compare the values your steps actually
receive before removing indentation handling.

`v0.8.0` removes the annotation before the parser computes the doc string
value. A step now receives exactly the same text as for a bare delimiter,
including whatever leading and trailing newlines the delimiter lines
contribute; a closing delimiter placed directly after the body contributes
none. The removed annotation is a single media-type token (an ASCII letter or
digit followed by ASCII letters and digits, plus `.`, `+`, `-`, `_` and `/`)
with optional `;` parameters, written on the opening delimiter line of a
multiline doc string. Everything after the first `;` is removed whether or not
it forms valid parameters, so do not place content after a semicolon on that
line.

### Before: manual stripping

```rust,no_run
use serde_json::Value;

fn payload(text: String) -> Result<Value, serde_json::Error> {
    let body = text.strip_prefix("json\n").unwrap_or(&text);
    serde_json::from_str(body)
}
```

### After: use the doc string as delivered

```rust,no_run
use serde_json::Value;

fn payload(text: String) -> Result<Value, serde_json::Error> {
    serde_json::from_str(&text)
}
```

Check whether the step reads `text` at all. The annotation is also absent for
doc strings with no body, so a step that merely detects the annotation as data
loses that signal; if the token is meaningful content, move it to its own body
line, where it is preserved. Same-line doc strings such as `"""json"""` are
unaffected because their text is one line of content, not an annotation.

## 6. Expect tag filters to accept `:` and `.`

`v0.7.0` rejected a `tags = "..."` filter whose tag name contained a colon or a
full stop, even though `gherkin` accepts such tags in a feature file. A feature
tagged `@stage:draft` or `@v1.2` therefore could not be selected by a filter,
and the macro emitted a tag-expression parse error at the offending character.

`v0.8.0` accepts `:` and `.` in tag names, so `tags = "@stage:draft"` and
`tags = "@v1.2"` now parse and match the tag exactly. Neither character is an
operator, so existing filters keep their meaning; a tag such as `@not:ready`
remains a tag rather than a keyword. This is additive: a filter that compiled
before still compiles.

## 7. Optionally adopt callable `#[scenario]` emission

`v0.8.0` adds an opt-in form for publishing a `#[scenario]` as an example that
rustdoc doctests can call. `#[scenario(path = "...", attributes = [])]` emits a
plain synchronous function with no generated test attribute, so a doctest can
invoke it by name. Existing declarations that omit `attributes` or name a
policy path are unchanged.

### Before: a scenario emitted as a test

```rust,no_run
use rstest_bdd_macros::scenario;

#[scenario(path = "tests/features/account.feature")]
fn account() {}
```

### After: a callable scenario for a doctest

```rust,no_run
use rstest_bdd_macros::scenario;

#[scenario(path = "tests/features/account.feature", attributes = [])]
fn account() {}
```

Callable emission is deliberately narrow: the function must be synchronous,
take no parameters (so fixtures and harness-supplied parameters are
unavailable), not select an outline with `Examples` rows, and carry no
test-wrapper attribute such as `#[test]`, `#[tokio::test]`, `#[gpui::test]`,
`#[rstest]`, `#[test_case]`, `#[case]`, `#[should_panic]`, or `#[ignore]`.
Ordinary attributes such as `#[cfg]` and `#[doc]` are preserved. The macro
rejects each unsupported shape with a source-spanned diagnostic. Callable
emission still runs through the normal step executor, reporting guard, and
harness adapter; only the test wrapper is omitted. `scenarios!` continues to
reject `attributes = []`.

## 8. Handle the reporting failure status and the upgraded conversion

`v0.8.0` makes the runner outcome the canonical source for reports.
`reporting::ScenarioStatus` gains a `Failed(FailedScenario)` variant and becomes
`#[non_exhaustive]`, `ScenarioRecord::line()` returns `Option<u32>`, and
`reporting::conversion::record_from` is the one production projection from a
plan and its outcome to a record. JSON, JUnit and the diagnostics registry dump
emit the failure kind and terminal coordinates; a `null` line means the
frontend supplied no scenario line.

### Before: exhaustive `ScenarioStatus` matches and a `u32` line

```rust,ignore
match record.status() {
    ScenarioStatus::Passed => {}
    ScenarioStatus::Skipped(details) => {
        let line: u32 = record.line();
        let _ = (details, line);
    }
}
```

### After: a wildcard arm and an optional line

```rust,ignore
match record.status() {
    ScenarioStatus::Passed => {}
    ScenarioStatus::Skipped(details) => {
        let line: Option<u32> = record.line();
        let _ = (details, line);
    }
    ScenarioStatus::Failed(details) => {
        let _ = details.kind();
    }
    _ => {}
}
```

Upgrade `cargo-bdd` and the library together within a workspace: an older
`cargo-bdd` cannot read a dump whose scenario carries the new `failed` status
or a `null` line, and a newer `cargo-bdd` reads both old dumps (a missing line
is absent) and the new fields. The record's `allow_skipped` is the scenario's
own `@allow_skipped` decision, not the ambient `fail_on_skipped` setting;
`forced_failure` still reports whether the policy forced a failure.
`FailureKind` gains an `EmptyPlan` variant with wire label `empty_plan`, so an
empty-plan failure is distinguishable from an `Other` step failure without
terminal coordinates; the enum stays `#[non_exhaustive]`, so a wildcard arm is
unaffected. `record_from` now also rejects a plan paired with an outcome from a
different executed plan at the same location when the scenario name, tags,
step-library scope, or a step's docstring or data table differs.

### Fail empty generated plans

A generated `#[scenario]` whose plan contains no steps now publishes an
`EmptyPlan` failure and fails its test. The plan contains the steps in any
applicable feature `Background`, then the owning rule's `Background`, then the
scenario's own steps. A scenario with no steps of its own therefore has a
non-empty plan when an applicable `Background` supplies at least one step, and
only the steps actually present count: an empty `Background` adds none. Because
the rule is about the plan, a scenario whose `skip_unless` precondition rejects
it can execute no steps while its non-empty plan still produces a precondition
skip rather than an `EmptyPlan` failure. A plan that runs no steps proves
nothing, so a silent pass hid both a malformed feature file and a misconfigured
scenario selection.

In `v0.7.0` the same generated plan passed, because an empty plan assembled as
a pass and the generated test never consulted the harness fold. The generated
test now reports the failure with the empty-plan diagnostic naming the
scenario's feature path and scenario name, and the reporters receive one
`FailureKind::EmptyPlan` record with the scenario's document and no terminal
coordinates.

**Action:** give every generated scenario a plan with at least one step — its
own step, or a step in an applicable feature or rule `Background` — or remove
the scenario from its feature file. If the scenario is intentionally a
placeholder, give it an explicit step that documents the placeholder.

## What does not need to change

- The `rstest-bdd-lsp` command-line flags, help text, precedence, and
  no-configuration output are unchanged.
- The language server's diagnostics, navigation, and deferred-save replay are
  unchanged.
- `.feature` files and step definitions need no changes except for the source
  limits: a feature source above 1 MiB raw bytes or whose normalized text
  reaches `u32::MAX` bytes is rejected with `FeatureIndexError::SourceTooLarge`
  by the language server, and `#[scenario]`/`scenarios!` reject the same 1 MiB
  raw cap at compile time, a Rust step source above 2 MiB raw bytes or
  malformed UTF-8 is rejected as a `RustStepIndexError::Read` carrying a typed
  `InvalidData` payload, and oversized sources must be reduced or split before
  indexing or compilation (see step 4.4). The clamping changes affect only
  embedders that convert LSP positions or spans directly.
- The empty-plan rule above applies as well: a generated scenario whose plan
  has no steps — applicable feature and rule `Background` steps, then the
  scenario's own steps — now fails.
- The four `cargo-bdd` boolean flags keep their names, help text, and
  precedence.
- A relative or drive-less rooted `HOME` or `USERPROFILE` is still resolved
  against the discovery working directory before discovery.
- The dependency floor stays Rust 1.89 for `cargo-bdd`; the library crates stay
  at Rust 1.88.

## Migration checklist

- [ ] Search configuration files and CI for a `CARGO_BDD_CMDS_` boolean key and
      a `__`-nested key under the same path.
- [ ] Remove the nested key. Keep the boolean scalar if its value is intended;
      otherwise remove the scalar and set the intended flat boolean field.
- [ ] Replace `workspace_folders` with `workspace_lifecycle().folders()`.
- [ ] Replace `replace_workspace_task` and `take_workspace_task` with the
      lifecycle accessors.
- [ ] Move startup folder selection to `handlers::handle_initialise`, or remove
      the `set_workspace_folders` call.
- [ ] Add a wildcard arm for `FeatureIndexError::SourceTooLarge` if you match
      `FeatureIndexError` exhaustively.
- [ ] Replace struct-literal `FeatureFileIndex` construction with
      `indexing::index_feature_source`.
- [ ] Check position or span conversions that relied on the previous
      final-empty-line or CRLF clamping.
- [ ] Re-run the command or embedding that previously used the removed API.
- [ ] Move skip sites that run under `panic = "abort"` or Cranelift to
      `skip_unless` or a returned `StepResult`.
- [ ] Optional: add `attributes = []` to a `#[scenario]` only when you want a
      plain callable function that a doctest can invoke; remove any test-wrapper
      attribute from that function.
- [ ] Add a wildcard arm to any exhaustive `ScenarioStatus` match and read
      `ScenarioRecord::line()` as an `Option<u32>`.
- [ ] Upgrade `cargo-bdd` and `rstest-bdd` together so a `failed` status or a
      `null` line is understood.
- [ ] Ensure every generated scenario's plan has at least one step (the
      applicable feature and rule `Background` steps, then the scenario's own
      steps), or remove the scenario; a generated plan with no steps now fails
      instead of passing.

## Common errors and fixes

- **Error:** ``failed to load configuration for `steps`: environment key
  `skipped` conflicts: found object and string``
  - **Fix:** Remove the `CARGO_BDD_CMDS_STEPS_SKIPPED__NESTED` key, or remove
    the scalar as described in step 1.
- **Error:** `cannot construct FeatureFileIndex with struct literal syntax`
  or `missing field line_index in initializer of FeatureFileIndex`
  - **Fix:** Build the index through `indexing::index_feature_source` as
    described in step 4.2.
- **Error:** `field line_index of struct FeatureFileIndex is private`
  - **Fix:** Read the cached index through `FeatureFileIndex::line_index()`,
    and the source through `FeatureFileIndex::source()`, as described in step
    4.2.
- **Error:** `non-exhaustive patterns: FeatureIndexError::SourceTooLarge { .. }
  not covered`
  - **Fix:** Add the missing arm or a wildcard as described in step 4.1.
- **Error:** `server already initialised`
  - **Fix:** Call `handlers::handle_initialise` once during startup. If startup
    folders change, restart the server instead of calling it again.

## References

- [Users' guide](users-guide.md) for routine use and the
  [cargo-bdd configuration rules](users-guide.md#diagnostic-tooling).
- [Skipping without unwinding](users-guide.md#skipping-without-unwinding) for
  the precondition and returned-skip forms.
- [Developers' guide](developers-guide.md) for the internal ownership model and
  the `WorkspaceLifecycle` composition rules.
- [Design document](rstest-bdd-design.md#36a-cargo-bdd-configuration-boundary-adr-0026)
  for the `cargo-bdd` configuration boundary rationale.
- [Users' guide](users-guide.md#callable-scenarios-for-doctests) for the
  callable `#[scenario]` contract and the canonical doctest example.
