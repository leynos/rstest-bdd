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
- Callers with step patterns using empty or whitespace-containing type hints,
  escaped braces in hints, or assertions on the old macro brace diagnostics
  must align them with the shared pattern grammar (see step 8).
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
| Required if matched exhaustively                                    | `rstest-bdd-server` feature-index errors | Add a wildcard arm for `FeatureIndexError::SourceTooLarge { len, max }`.                                                                                                    |
| Required if constructed                                             | `rstest-bdd-server` feature indices      | Build `FeatureFileIndex` through `indexing::index_feature_source`, not struct-literal syntax.                                                                               |
| Required for callers whose patterns use rejected forms              | Step-pattern grammar                     | Rewrite empty, whitespace-containing, or escaped-brace hints; update tests that assert the old brace diagnostic text (see step 8).                                          |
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

## 8. Align step patterns with the shared grammar

`v0.8.0` replaces the private byte scanner in `rstest-bdd-macros` with the
shared `rstest-bdd-patterns` lexer and compiler that runtime lookup and the
language server already used. A pattern that compiles now matches the same way
at run time. Some shapes the old macro accepted are rejected at compile time,
some shapes it rejected are accepted, and the diagnostic text for invalid
braces changes.

With the `compile-time-validation` feature enabled, the validation pass already
used the shared compiler in `v0.7.0`, so the newly rejected shapes below apply
to the default build. The diagnostic text for braces rejected by both grammars
changes in that default build; with `compile-time-validation` enabled, the
shared message and its anchor are unchanged.

### 8.1 Move rejected patterns to the shared grammar

The shared compiler rejects these shapes at compile time:

- an empty type hint, such as `{n:}`;
- a type hint containing ASCII whitespace, such as `{n: u32}`, `{n:u32 }`, or
  `{n:u32 extra}`;
- a type hint containing a backslash-escaped brace, such as `{n:\}`;
- whitespace before a placeholder's `:` or `}`, such as `{n :u32}` or `{n }`;
- a brace or escaped brace inside a type hint, such as `{n:{u32}}`;
- an unmatched closing brace, an unbalanced opening brace, or a placeholder
  with no closing brace.

In the default build, the hint shapes in the first three bullets compiled
before; the shared runtime compiler already rejected them, so they failed when
the step was matched. The remaining shapes were already rejected with the old
messages listed in step 8.3. Write compact hints and double or escape literal
braces in step text.

### Before: a hint with leading whitespace

```rust,no_run
use rstest_bdd_macros::given;

#[given("a count {n: u32}")]
fn a_count(n: u32) {
    let _ = n;
}
```

### After: a compact hint

```rust,no_run
use rstest_bdd_macros::given;

#[given("a count {n:u32}")]
fn a_count(n: u32) {
    let _ = n;
}
```

### 8.2 Expect formerly rejected shapes to compile

The shared grammar accepts shapes the old macro scanner rejected:

- nested braces in a hint-free placeholder close at the matching brace and use
  the first name: `{outer {inner}}` is placeholder `outer`;
- balanced braces that do not start a placeholder remain literal text, for
  example `{ literal }`, `{}`, `{1x}`, and `{ 1x}`;
- text after a hint-free placeholder's name is ignored rather than rejected:
  `{name extra}` and `{name-extra}` are placeholder `name`.

These shapes already matched this way at run time and in the language server in
`v0.7.0`; they now also compile.

### 8.3 Expect the shared diagnostic text

For patterns both grammars reject, the message and its byte position now come
from the shared compiler. Byte positions are zero-based; the
invalid-placeholder message reports the opening `{`, and the unbalanced-opening
message reports the pattern length.

- `{n :u32}` or `{n }` at byte 0 (previously
  `unbalanced braces in step pattern`):
  ``invalid placeholder in step pattern for placeholder `n` at byte 0 (zero-based)``
- `{n:{u32}}` or `{n:Vec<{u32}>}` (previously `unmatched '{' in type hint`):
  ``invalid placeholder in step pattern for placeholder `n` at byte 0 (zero-based)``
- `broken } step` (previously `unmatched '}' in step pattern`):
  `unmatched closing brace '}' in step pattern at byte 7 (zero-based)`
- `broken {` (previously `unmatched '{' in step pattern`):
  `unbalanced braces in step pattern at byte 8 (zero-based)`
- `{value` (previously `unbalanced braces in step pattern`):
  ``missing closing '}' for placeholder for placeholder `value` at byte 0 (zero-based)``

With `compile-time-validation` or `strict-compile-time-validation`, the message
is wrapped as ``rstest-bdd-macros: invalid step pattern `...`: ...``. Without
that feature, the shared message is emitted at the macro invocation and a second
`in this step pattern` note is anchored on the pattern literal.

## What does not need to change

- The `rstest-bdd-lsp` command-line flags, help text, precedence, and
  no-configuration output are unchanged.
- The language server's diagnostics, navigation, and deferred-save replay are
  unchanged.
- `.feature` files and step definitions need no changes except for the source
  limits and step patterns using forms the shared grammar rejects: a feature
  source above 1 MiB raw bytes or whose normalized text reaches `u32::MAX`
  bytes is rejected with `FeatureIndexError::SourceTooLarge` by the language
  server, and `#[scenario]`/`scenarios!` reject the same 1 MiB raw cap at
  compile time, a Rust step source above 2 MiB raw bytes or malformed UTF-8 is
  rejected as a `RustStepIndexError::Read` carrying a typed `InvalidData`
  payload, and oversized sources must be reduced or split before indexing or
  compilation (see step 4.4). The clamping changes affect only embedders that
  convert LSP positions or spans directly. Step-pattern rules are in step 8.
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
- [ ] Search step attributes for empty hints (`{n:}`), whitespace inside or
      before a hint (`{n: u32}`, `{n :u32}`, `{n }`), and escaped braces in
      hints; rewrite them using the compact shared grammar (step 8.1).
- [ ] Review step patterns that relied on nested braces, stray balanced
      braces, or text after a placeholder name; confirm they match the same
      step text as before (step 8.2).
- [ ] Update tests or tooling that match the old macro brace diagnostic text
      or byte positions (step 8.3).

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
- **Error:**
  ``invalid placeholder in step pattern for placeholder `n` at byte 6 (zero-based)``
  at a `#[given]` or other step attribute
  - **Fix:** Replace the empty hint, whitespace-containing hint, or whitespace
    before `:`/`}` with a compact `{n:u32}` or `{n}` form, as described in
    step 8.1.
- **Error:** `unmatched closing brace '}' in step pattern at byte ...` or
  `unbalanced braces in step pattern at byte ...`
  - **Fix:** Escape literal braces as `{{`/`}}` or remove the stray brace. The
    byte position may differ from the `v0.7.0` message; update any tests that
    assert it (step 8.3).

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
- [Users' guide](users-guide.md#running-and-maintaining-tests) for the shared
  step-pattern grammar and placeholder rules.
