# v0.7.0 migration guide

This guide covers user-facing changes made after the `v0.6.0` tag and before
`v0.7.0`. It groups the changes by the amount of migration work they require:
breaking changes and deprecations that need action, followed by a checklist.
Read the [users' guide](users-guide.md) for routine use and the linked RFCs for
design rationale.

## Breaking changes

### GPUI harness adopts GPUI 0.3

`rstest-bdd-harness-gpui` 0.7.0 requires `gpui ^0.3.0` instead of
`gpui ^0.2.2`. GPUI 0.3.0 makes `stacksafe` optional behind its non-default
`stacker` feature, so a consumer that enables only `test-support` no longer
resolves the `stacksafe` 0.1 line, `stacksafe-macro`, or the unmaintained
`proc-macro-error2` crate and its future-incompatibility warning. Projects that
also use `gpui-component` 1.0.0 can now share one crates.io `gpui` node with
the harness instead of being held on GPUI 0.2.2.

Use the matching 0.7.0 crates together and declare GPUI with `test-support`:

```toml
[dependencies]
gpui = { version = "0.3.0", default-features = false, features = ["test-support"] }
rstest-bdd = "0.7.0"
rstest-bdd-harness = "0.7.0"
rstest-bdd-harness-gpui = "0.7.0"
rstest-bdd-macros = "0.7.0"
```

Leave the `stacker` feature off unless the application needs it: enabling it
brings `stacksafe` 1.x back into the graph. A consumer that also depends on
`gpui-component` 1.0.0 gets its default `gpui-pre` feature, which selects
`gpui =0.3.0`; the harness's caret requirement unifies with that pin.

The generated scenario tests keep the same `#[rstest::rstest]` followed by
`#[gpui::test]` attribute order, and `GpuiHarness` keeps its single-iteration,
zero-retry execution with `TestAppContext` built before the runner and a drain,
forbid-parking, quit, drain cleanup. The workspace still develops the ordinary
suite against the `vendor/gpui` shim aligned to the GPUI 0.3.0 test surface, so
the vendored-to-published mapping table in the users' guide remains accurate
for the window and entity helpers. See
[ADR-0044](adrs/adr-0044-retain-vendored-gpui-test-shims.md).

GPUI 0.3.0 declares no `rust-version`, but its dependencies and source set a
higher stable floor than the rest of the workspace. A clean library consumer
with the staged 0.7.0 artefacts and registry GPUI fails on Rust 1.88 because
`smol_str` and `uuid` require 1.89, and fails on Rust 1.89 through 1.99 because
`gpui-macros` uses the unstable `trim_prefix_suffix` and `gpui_util` uses the
unstable `slice_as_array`. Rust 1.100.0 compiles the consumer, so
`rstest-bdd-harness-gpui` declares `rust-version = "1.100"`; the other library
crates retain Rust 1.88 and `cargo-bdd` retains Rust 1.89. Use Rust 1.100 or
newer for any consumer that depends on the GPUI adapter.

### Registry lookups are fallible

Every public lookup returns `Result<Option<_>, StepLookupError>`.
`StepLookupError` reports equally specific definitions matching the same step,
which the scoped-vocabulary model treats as a configuration error rather than
silently picking one. Handle the error before the optional result:

```rust,no_run
use rstest_bdd::{StepKeyword, StepText, find_step_with_metadata};

let resolved = find_step_with_metadata(StepKeyword::When, StepText::from("the balance is 10"))
    .expect("the selected vocabulary is unambiguous")
    .expect("a matching step exists");
let synchronous_handler = resolved.run;
```

Once the ambiguity is resolved, `find_step_with_metadata` yields an
`Option<ResolvedStep>` rather than an `Option<&'static Step>`. `ResolvedStep`
dereferences to `Step`, so existing field access keeps compiling; call
`.as_step()` where a `&'static Step` is required explicitly.

`ResolvedStep` records the step as used when it is constructed, so a successful
metadata lookup has the same usage-tracking effect as executing the step: a
resolved step no longer appears in `unused_steps()`.
`find_step_with_metadata_in_scope` is the exception. It is the pure query that
scenario execution uses, so it marks nothing; execution marks a step only after
it resolves successfully.

### Bind step arguments by placeholder name

`StepArgs` derives bind captures by placeholder name. Fields whose Rust names
differ from placeholders must add
`#[step_args(placeholder = "placeholder_name")]`; positional coincidence is no
longer accepted by derived bindings.

Plain step parameters follow the same rule. Each parameter reads the capture
and type hint of the placeholder matched by its implicit name (ignoring one
leading underscore) or by an explicit `#[from(name)]`. Declaration order no
longer selects a capture, so reordering parameters keeps their meaning. A
parameter that matches no placeholder remains a fixture, while a placeholder
with no matching parameter remains a compile error. See
[RFC 0002](rfcs/rfc-0002-named-step-argument-binding.md).

### `StepExecutionRequest` carries a scope

`StepExecutionRequest` now requires a `scope` field. Manual request
construction should use `StepScope::global()` for the previous unscoped
behaviour, or the selected scope for a named-library scenario:

```rust,no_run
use rstest_bdd::{StepKeyword, StepScope};
use rstest_bdd::execution::StepExecutionRequest;

let request = StepExecutionRequest {
    index: 0,
    keyword: StepKeyword::Given,
    text: "the service is running",
    docstring: None,
    table: None,
    feature_path: "tests/features/service.feature",
    scenario_name: "Running service",
    scope: StepScope::global(),
};
```

### Scenario Outline test names change

A `Scenario Outline` row no longer reports as `case_<n>`. Both macros now emit
rstest's named case form, so the generated test is `case_<n>_<label>`, where
the label is the sanitized first cell of the row, prefixed by the `Examples`
block name when present. List the generated names with `cargo test -- --list`
and update exact filters, such as `cargo test outline::case_1`, to the new
name. JUnit or other runner history that groups by Rust test name may split an
outline into new entries after the upgrade.

Labels are allocated before tag filtering, so pruning rows with `tags = ...`
does not rename the survivors, although rstest may renumber the `case_<n>`
prefix. An all-empty row still generates no case. The full naming rule is in the
[users' guide](users-guide.md#scenario-outline-case-names).

### Replace `encode_skip_message` and `decode_skip_message`

> This subsection records a v0.7.0 removal. The
> [crate changelog](../crates/rstest-bdd/CHANGELOG.md) is the authoritative
> record; no ADR covers this removal.

The deprecated `encode_skip_message` and `decode_skip_message` helpers are
removed, together with their `SKIP_NONE_PREFIX` and `SKIP_SOME_PREFIX`
constants. The prefix-byte protocol they implemented is superseded by the
structured `ExecutionError::Skip` variant, which carries the optional message
directly.

A step handler signals a skip by returning
`Ok(StepExecution::Skipped { message })`; its signature stays
`Result<StepExecution, StepError>`. The runtime converts that outcome into
`ExecutionError::Skip { message }` when it handles the step result, so produce
the skip through `StepExecution::Skipped`, not by constructing the error in a
handler. Consumers that hold the resulting `ExecutionError` extract the message
with `ExecutionError::skip_message()`:

```rust
use rstest_bdd::ExecutionError;

let error = ExecutionError::Skip {
    message: Some("fixture forced skip".to_owned()),
};
assert_eq!(error.skip_message(), Some("fixture forced skip"));
```

Replace `encode_skip_message(Some(message))` with
`StepExecution::Skipped { message: Some(message) }` in the producer, and replace
`decode_skip_message(encoded)` with `error.skip_message()` in the consumer.
The replacement is not a drop-in decoder: `decode_skip_message` accepted an
encoded `String`, while `skip_message()` reads an `ExecutionError` and returns
`Option<&str>`. Change both ends to carry the structured error, and call
`.map(str::to_owned)` when the consumer needs an owned message. Use `is_skip()`
to tell a skip apart from a non-skip error; `skip_message()` returns `None` for
a skip that carries no message.

### Scenarios under `Rule:` now run

`#[scenario]` and `scenarios!` previously read only `Feature::scenarios`, so an
unbound scenario declared under a Gherkin `Rule:` generated no test and passed
silently. A selector that named one could instead fail with a missing-title or
out-of-range error. Both macros now resolve rule-owned cases. A rule-owned case
runs the feature background, then its rule background, then its own steps, and
inherits feature, rule, and scenario tags in that order. `scenarios!` names
rule-owned tests `{feature_stem}_{rule}_{scenario}`; names of feature-level
cases are unchanged, and rule-owned cases follow feature-level cases in
`index =` order.

`scenarios!` now discovers rule-owned cases, so a suite using it will report
failing or undefined rule scenarios that never ran before. Fix those scenarios,
or filter them out with `tags =` until they are ready. `#[scenario]` does not
add tests by itself: an existing binding still selects only its scenario, and
each rule-owned case you want to run needs its own binding.

Adding rule-owned cases can also make a title ambiguous. If a feature-level
scenario and a rule-owned scenario share a title, an existing
`#[scenario(name = "...")]` binding for that title now fails to compile and
reports the matching indexes and source lines instead of selecting the
feature-level scenario. Replace the `name` selector with the matching `index`:
the feature-level case keeps its existing index, and rule-owned cases use the
indices after it.

Each selected case composes its backgrounds independently, and every
`Scenario Outline` row starts again from the feature and rule backgrounds with
its own per-test fixtures; a `#[once]` fixture keeps one shared value. If a
step in either background fails or requests a skip, the remaining steps do not
run. The failure reported by the generated step loop keeps its `ExecutionError`
prefix and ends with a localized context block containing
`at <feature path>:<line>`, an optional `rule:` line, `scenario:`, an optional
`example:` line for an outline row, and `step:` with the authored keyword and
executed text. Fluent wraps the interpolated location in Unicode direction
isolate characters (U+2066–U+2069), so a raw substring assertion that includes
the `at` label followed immediately by the path no longer matches; strip those
isolates first, or match the `<feature path>:<line>` text without the leading
`at` label. Assertions on the `ExecutionError` prefix keep working. The
`fail_on_skipped` panic remains a plain `at <feature path>:<line>` suffix
without Fluent isolates, naming the step that terminated the case, so skip and
`fail_on_skipped` assertions keep working. A permitted skip records the
skipping step's line in the scenario record and JSON report. A test that
asserts a complete step-failure panic message should expect the new context
block.

### Wildcard steps follow the previous keyword

A `*` step now continues the previous primary keyword. A `*` after `When` or
`Then` looks up a `#[when]` or `#[then]` definition; previously `gherkin` typed
every `*` as `Given`, so the same bullet looked up a `#[given]` definition. A
bullet before any primary keyword still resolves to `Given`. Audit feature
files that use `*` after `When` or `Then`: a suite may now execute a different
definition or fail with a missing-step diagnostic.

Continuation recognizes English `And` and `But`. A localized conjunction is not
exposed as a conjunction by the pinned parser, so a bullet after one continues
the parser's reset type (usually `Given`) rather than the keyword before the
conjunction. Restate the primary keyword in such a feature, or place the bullet
before the localized conjunction.

### Step-return ambiguity warnings move to `insert_step_return`

`StepContext::insert_value` is now a pure command for the ambiguity decision:
it still returns `InsertOutcome` and records or drops the value as before, but
it no longer emits the ambiguity warning. The new
`StepContext::insert_step_return` wrapper performs the same insert and emits
the warning for `InsertOutcome::AmbiguousIgnored`:

```rust
use rstest_bdd::StepContext;

let fixture = 1_u32;
let mut ctx = StepContext::default();
ctx.insert("number", &fixture);
let _ = ctx.insert_step_return(Box::new(5_u32));
```

The generated scenario runner and the parser-neutral runner already call the
wrapper; only direct callers that relied on the warning need to switch. A
rejected value's destructor panic is still logged.

### Poisoned localization state renders fixed fallback text

`message`, `message_with_args`, and the `StepError` and `ExecutionError`
`Display` output previously recovered a poisoned global localization lock and
rendered the localized string. They now render the fixed text
`localization state is poisoned`. `select_localizations` and
`current_languages` continue to report `LocalizationError::Poisoned`, and a
thread-local `ScopedLocalization` override still takes precedence. See the
[developer guide](developers-guide.md#canonical-localization-loader-access).

`localization::with_loader` is removed. It was a hidden implementation
interface rather than documented API, but `rstest_bdd::localization`
re-exported it, so downstream code could call it. Callers whose callback returns
`String` should use the hidden `render_or_fallback` interface. Callers that
needed any other return type have no public replacement; they must restructure
around `message`/`message_with_args` or a `String`-returning render closure.

### Examples-level `@allow_skipped` now applies

An `@allow_skipped` tag on an `Examples:` block now permits the rows it
produces to skip when `RSTEST_BDD_FAIL_ON_SKIPPED=1` is set. Previously the tag
had no effect: with fail-on-skipped enabled, those rows were reported as
skipped and forced the run to fail.

To keep such rows failing, remove `@allow_skipped` from that `Examples:` block.
A tag on the feature, the owning `Rule:`, or the scenario still permits the
rows, so removing the block tag restores failure only when none of those
carries the tag.

## New scoped-vocabulary model

Unannotated definitions and scenarios remain compatible through the built-in
`rstest_bdd::global` library. A scenario that supplies `libraries = [...]`
selects exactly those libraries; it does not add global definitions implicitly.
Add `rstest_bdd::global` explicitly when a scoped scenario needs compatibility
steps. See [RFC 0001](rfcs/rfc-0001-explicit-step-library-scopes.md).

### Projection helpers are fallible too

The seven field-projection helpers keep their names and remain supported API,
but each now returns `Result<Option<_>, StepLookupError>` instead of
`Option<_>`. Each delegates to a metadata lookup and projects a single field,
so the behaviour and the projected type are unchanged; only the outer shape
differs. In the mapping, `keyword` is a `StepKeyword`, `pattern` is a
`PatternStr`, and `text` is a `StepText`:

```text
lookup_step(keyword, pattern)
    -> lookup_step_with_metadata(keyword, pattern)
        .map(|step| step.map(|found| found.run))
lookup_step_async(keyword, pattern)
    -> lookup_step_with_metadata(keyword, pattern)
        .map(|step| step.map(|found| found.run_async))
lookup_step_async_with_mode(keyword, pattern)
    -> lookup_step_with_metadata(keyword, pattern)
        .map(|step| step.map(|found| (found.run_async, found.execution_mode)))
find_step(keyword, text)
    -> find_step_with_metadata(keyword, text)
        .map(|step| step.map(|found| found.run))
find_step_async(keyword, text)
    -> find_step_with_metadata(keyword, text)
        .map(|step| step.map(|found| found.run_async))
find_step_async_with_mode(keyword, text)
    -> find_step_with_metadata(keyword, text)
        .map(|step| step.map(|found| (found.run_async, found.execution_mode)))
find_step_with_mode(keyword, text)
    -> find_step_with_metadata(keyword, text)
        .map(|step| step.map(|found| found.as_step()))
```

The outer `map` handles the ambiguity error, and the inner one handles the
optional match. A synchronous lookup that previously used the projection helper
gained one more `?`-able step:

```rust,no_run
use rstest_bdd::{StepKeyword, StepText, find_step};

let handler = find_step(StepKeyword::When, StepText::from("the balance is 10"));
```

Its fallible replacement:

```rust,no_run
use rstest_bdd::{StepKeyword, StepText, find_step_with_metadata};

let handler = find_step_with_metadata(StepKeyword::When, StepText::from("the balance is 10"))
    .expect("the selected vocabulary is unambiguous")
    .map(|step| step.run);
```

Choose the exact lookup, `lookup_step_with_metadata`, when the call already
holds a registered pattern. Choose the fuzzy lookup, `find_step_with_metadata`,
when the call holds step text and placeholder matching is wanted.

## Nested fixture preparation is a separate pass

`rstest_bdd_harness::nested_cargo` gained a preparation gate for suites that
shell out to a nested `cargo`. The gate is opt-in: a suite that does not call
it keeps its old behaviour, and nothing is built that was not built before. Two
changes are nonetheless source-breaking for existing callers. Seven functions
return `io::Result` where they returned a value directly, so an existing call
site needs `?` or an unwrap. And the bounded runners cap their captured output,
so code that treated `Output::stderr` as the child's complete text must read it
as a prefix. Both are described below.

### Timed tests no longer prepare their own nested builds

`ensure_prepared_building` reports `PreparationOutcome::Reused` when the
family's stamp matches and every directory in `Preparation::artefacts` still
holds its outputs; `PreparationOutcome::Prepared` means a build ran. Otherwise
it behaves differently per runner:

- under `cargo nextest`, whose every test runs in its own process, it returns
  `io::ErrorKind::NotFound` naming the command that prepares the family;
- under plain `cargo test` it runs the closure lazily behind a process-wide
  lock.

A suite that used to build its fixture inside a timed test therefore needs a
named preparation test — run before the timed suite, and matched by
`.config/nextest.toml` so it gets the longer `slow-timeout` — plus a
`make prepare-nested-fixtures`-style target. `prepare_now` is the unconditional
entry point that target reaches; it is idempotent, so a warm target directory
costs the toolchain probes and the stamp and artefact checks, and no build.

A family whose preparation closure *creates* the directory its nested builds
run in needs the staged entry points instead: `prepare_now_staged` for the
named preparation test and `ensure_prepared_building_staged` for the gate. Both
take a `stage` closure and run it before the toolchain is identified, so a
relative `RUSTC` beneath that directory, or a `rust-toolchain.toml` copied into
it, is in place when the cold identity is taken. `stage` must be idempotent and
must not build. `prepare_now_staged` always runs it. The staged gate runs it
only where it may build: under `cargo nextest` it does not stage, and a family
whose working directory is absent is refused with the preparation command.

No assertion deadline needs to change. The point of the split is that the cold
work leaves the timed test rather than that the timed test waits longer.

### `CARGO_TARGET_DIR` is resolved once, before the child sees it

Both constructors resolve a relative `CARGO_TARGET_DIR` to an absolute path
against the current directory, because a nested build does not run in this
process's directory and Cargo would otherwise resolve the same value somewhere
else. They differ in what they do with an inherited value:

- `env_from_vars` **preserves** an inherited `CARGO_TARGET_DIR`, so nested
  builds keep reusing the outer build cache, and falls back to the directory
  the caller supplies only when the parent named none.
- `env_for_directory` **drops** the inherited value and uses its own
  `directory` instead, because that directory is the one being stamped and a
  stale inherited value would point the build somewhere the stamp does not
  describe. It is **internal**: it exists for `Preparation::for_fixture`, and a
  nested build that should keep the outer cache wants `build_child_env`.

This resolution is fallible. `build_child_env`, `env_from_vars`,
`absolute_target_directory`, `NestedCargoEnv::target_directory`,
`Preparation::new`, `Preparation::for_fixture` and `env_for_directory` now
return `io::Result` where they previously returned the value directly. The
error is the one case that used to be silent: a *relative* `CARGO_TARGET_DIR`
whose working directory cannot be read. The previous behaviour was to return
the value unresolved, which handed the child a path naming the fixture
directory rather than the caller's — a stamp guarding a tree the build never
writes. Absolute values never consult the working directory and never fail. Add
`?` at each call site; no other signature changed.

A caller that previously passed a relative `CARGO_TARGET_DIR` through its own
environment now has an absolute path in the child. `Preparation::new` derives
its `artefacts` list from the target directory resolved in the child
environment rather than from the stamp directory, so the stamp and the compiled
units it vouches for stay in step when the target directory moves.

### A bounded run's captured output stops at a deadline

`run_bounded` and `run_bounded_with_timeout` cap output collection a short
grace period after the direct child exits. Without the cap, a successful child
that leaves a descendant holding the inherited pipe write ends would block the
call for that descendant's whole lifetime; with it, the call returns promptly.

The cap bounds when collection *stops*, not where within the stream it stops,
so what is captured is neither exactly the direct child's text nor the whole
tree's. Collection continues until the deadline, so a descendant that writes
during the grace period **is** captured. But the deadline can also fall while
the direct child's own output is still arriving, so the captured text may end
mid-stream even for the direct child. Treat `Output::stdout` and
`Output::stderr` as a prefix of what the writes produced by the deadline, and
do not rely on a complete final line or a trailing terminator. The exit status
is unaffected.

If a nested build hands its diagnostics to a helper that outlives it, or the
captured text is truncated, do not rely on waiting longer: the cap applies to
the drainers' *own* reading, so the direct child's text can still be cut short
after the child exits. Where complete output is required — a parser that needs
the final line, an exit summary, a `.stderr` comparison — capture with a
mechanism that drains the pipes to completion instead, such as reading them to
EOF on threads you join, or letting the child inherit the parent's streams and
collecting them outside this helper.

## Test-support binary lookup

`rstest_bdd_harness::binary_test_support` is `#[doc(hidden)]` test support and
is not part of the supported public API.

The module, and its sibling `macrotest_support`, now compile only when the
harness's `test-support` feature is enabled. `cargo_metadata` is an optional
dependency behind that feature, so a default graph no longer builds it. Test
code that uses either hidden module must enable the feature:

```toml
[dev-dependencies]
rstest-bdd-harness = { version = "0.7.0", features = ["test-support"] }
```

No supported API changed. The following additions need no action from a caller
of the supported crates.

- `binary_test_support::target_directory_of` is new. It takes a `&Path` to a
  test executable and returns `Option<PathBuf>`: the nearest ancestor that
  holds Cargo's `CACHEDIR.TAG`, or `None` when there is none.
  `locate_or_build_binary` does not call it.
- The fallback that `locate_or_build_binary` uses when `CARGO_BIN_EXE_<name>` is
  unset probes the test executable's profile directory, not the target root.
  The lookup is private, so there is no public signature to update.

## `cargo bdd` configuration and Cargo invocation

`cargo bdd <subcommand>` now works from inside a Cargo workspace. The existing
flat `cargo-bdd <subcommand>` spelling is unchanged: it keeps its original
parser, so help, usage and parse failures print exactly as they did in v0.6.0.

The `steps` and `skipped` options can also come from a TOML configuration file
or from `CARGO_BDD_` environment variables. Values merge in the order defaults,
configuration files, environment, then explicitly supplied command-line flags,
so a flag the user typed always wins. For example,
`CARGO_BDD_CMDS_STEPS_SKIPPED=true` supplies `steps --skipped`, and
`cmds.skipped.json = true` supplies `skipped --json`. Discovery reads
`~/.cargo_bdd.toml`, the XDG `cargo_bdd/config.toml`, and `./.cargo_bdd.toml`;
the [users' guide](users-guide.md#configuration-files-and-environment) names
every location, variable and precedence rule.

`steps --json` now follows the merged setting rather than the flag alone. In
v0.6.0 the pairing was enforced by the argument parser, so the run failed unless
`--skipped` was typed on the same command line; a later invocation now
succeeds when a configuration file or `CARGO_BDD_CMDS_STEPS_SKIPPED=true`
supplies `cmds.steps.skipped = true`. The reverse mistake is reported while the
settings load: `cmds.steps.json = true` without `cmds.steps.skipped = true`
stops `steps` before it runs. The
[users' guide](users-guide.md#diagnostic-tooling) states the merged rule.

Building `cargo-bdd` now requires Rust 1.89 because its configuration
dependency raises the floor. `rstest-bdd-harness-gpui` requires Rust 1.100
because GPUI 0.3.0's resolved dependencies and source set that stable floor.
The other reusable library crates keep the 1.88 minimum, so a workspace build
needs 1.89 only when it builds the binary and 1.100 only when it builds the
GPUI adapter. A default build of `rstest-bdd-harness` no longer reaches
`cargo-platform`: the harness's `cargo_metadata` dependency is optional behind
its `test-support` feature. A workspace that enables that feature reaches
`cargo-platform` through `cargo_metadata`; this repository's lockfile pins
v0.3.2, which satisfies 1.88, while an independent consumer lockfile may
instead resolve a newer release whose higher floor applies to that consumer.
The published `rstest-bdd-harness` and `cargo-bdd` manifests carry a
never-active target requirement of `cargo-platform >=0.3.0, <0.3.3`, and
`rstest-bdd-harness-gpui` carries `uuid >=1.1.2, <1.27`, so a fresh resolver-2
consumer selects a release that builds at the declared floor; this repository's
lockfile pins v0.3.2, which satisfies 1.88. See
[ADR 0026](adrs/adr-0026-adopt-ortho-config-for-the-cargo-bdd-cli.md).

Those never-active requirements constrain a *fresh* resolution; an existing
`Cargo.lock` that already selects `cargo-platform 0.3.3` or newer, or
`uuid 1.27` or newer, is not revised by the bound. At Rust 1.88 that build then
fails in the selected transitive crate. Downgrade the lockfile entry to the
last release that builds at the floor, for example:

```sh
cargo update -p cargo-platform --precise 0.3.2
cargo update -p uuid --precise 1.26.0
```

If your own manifest requires the newer release directly, that requirement
cannot be satisfied at Rust 1.88: either raise your declared floor or relax
your direct requirement. The bounds are attached to a target that is never
active so they affect resolution without adding a dependency; they do not
change what Cargo compiles.

## A public prelude for integration tests

`rstest_bdd::prelude` is new, and it is additive: every name it exports is also
available at the `rstest_bdd` crate root, and no existing path changed. It
re-exports the step attributes, the scenario macros, the state and capture
types, the runtime context, and the typed data table set, so an integration
test reaches the whole surface through one import:

```rust
use rstest_bdd::prelude::*;
```

Two things stay outside it. `rstest` remains a direct dependency, because
generated code names it in the consuming crate and its version has to stay
under the consuming crate's control. `#[step_library]` is reached at
`rstest_bdd::step_library`: the facade re-exports it, but only a consumer
declaring a scoped vocabulary needs it, so it is not a prelude item. The
specialized datatable helpers (`RowSpec`, `HeaderSpec`, `truthy_bool`,
`CachedTable`) remain in `rstest_bdd::datatable`. Everything else is in the
prelude: `given`, `when`, `then`, `scenario`, `scenarios`, `ScenarioState`,
`StepArgs`, `Slot`, `StepContext`, `StepResult`, `StepError`, and the typed
data table set `DataTable`, `DataTableRow`, `Rows` and `DataTableError`. See
[the users' guide](users-guide.md#importing-rstest-bdd).

## Policy diagnostics

The scenario macros now report six conditions. Five previously changed the
generated test silently; the sixth names a missing dependency. Every message
begins with a stable code: `rstest-bdd[W001]` for a non-canonical first-party
path, `rstest-bdd[W002]` for a first-party harness with no attribute policy,
`rstest-bdd[W003]` for a harness and an explicit policy naming different
frameworks, `rstest-bdd[E001]` for an `async fn` scenario with no executor,
`rstest-bdd[E002]` for the runtime alias combined with a harness, and
`rstest-bdd[E003]` for a consuming manifest that does not declare `rstest`. The
[users' guide](users-guide.md#harness-and-attribute-policy-diagnostics)
gives each trigger, message, and fix.

`E003` complements a behavioural fix: generated scenario tests now resolve the
`rstest` attribute path from the consuming manifest, so a renamed `rstest`
dependency works instead of failing with `unresolved import rstest`. Keep
`rstest` as a direct dependency and choose its version there; the alias, if
any, is now honoured.

The change is additive: no program that compiled before stops compiling unless
its build denies warnings. On stable Rust that denial can come from
`-D warnings` or from a crate-level `#![deny(deprecated)]`; a native nightly
warning is not a lint and is not escalated by either. `E001`, `E002`, and
`E003` are decided per generated test, so they fire only on configurations that
already failed to compile; an invocation that generates no test is not rejected
by any of them, because nothing could have failed per scenario before the
diagnostics existed. That exemption describes these diagnostics' own ordering,
not a promise about unrelated rejections: an invocation whose `tags` expression
matches no scenario still fails with `no scenarios matched tag expression`. The
warnings are new, so a crate whose stable build denies them with `-D warnings`
or `#![deny(deprecated)]` sees a build failure until it resolves the finding.
On stable Rust a warning arrives through the `deprecated` lint; on nightly it
is a native warning. The documented stable opt-out is a module-level
`#[allow(deprecated)]`, because the marker is a sibling item of the generated
test that a function-level allow cannot reach. Nightly native warnings cannot
be suppressed. `E001` and `E002` are `compile_error!`s on both channels and
cannot be suppressed.

## Tokio harness scenarios await async steps

`TokioHarness` now awaits each `async fn` step until it completes. In v0.6.0 a
step under the harness was polled once, and a step that suspended failed with
`async step yielded Pending inside a harness-provided runtime`. Because
`runtime = "tokio-current-thread"` resolves to `TokioHarness`, that affected a
suite whose only change was upgrading. Both spellings now run a step that
awaits a timer, a channel, a socket, or a spawned task:

```rust,no_run
# use rstest_bdd::prelude::*;
# struct Queue;
# impl Queue {
#     async fn flush(&self) {}
# }
#[when("the messages have been flushed")]
async fn flush(queue: &Queue) {
    queue.flush().await;
}
```

The change is additive, and no existing scenario needs editing. A suite that
worked around the limitation can be simplified:

- A scenario bound individually with `#[scenario]` over a
  `#[tokio::test(flavor = "current_thread")] async fn`, only so that its async
  steps would complete, can return to `scenarios!` with
  `harness = rstest_bdd_harness_tokio::TokioHarness`.
- A synchronous step that spawned a task and left a later assertion to observe
  it can become an `async fn` step that awaits the task.

The harness guarantees completion only of the work a step awaits. A task that
was spawned and never awaited may finish, because the harness runs one
scheduler tick after the scenario, but nothing waits for it; await the task's
`JoinHandle` in a step when its completion is part of the scenario.

A custom harness adapter keeps compiling. `ScenarioRunner::new`,
`ScenarioRunRequest::run`, and `HarnessAdapter::run` are unchanged. An adapter
that owns an async runtime can opt in by awaiting the new
`ScenarioRunRequest::run_async` on that runtime; see
[defining a harness adapter](users-guide.md#defining-a-harness-adapter) and
[ADR 0033](adrs/adr-0033-await-scenario-bodies-through-the-harness-boundary.md).
An adapter that starts a Tokio runtime and keeps calling `run` still cannot
resume a suspended step, and the error such a step reports now says that it was
run synchronously while a runtime was active.

## Typed harness-context extractors

Roadmap 12.2.1 adds `Harness<T>` and `HarnessMut<T>`, two views over the
scenario's harness context. A step parameter typed `Harness<'_, Ctx>` requests
a shared borrow; `HarnessMut<'_, Ctx>` requests an exclusive one. The request
is now visible in the parameter's type instead of an attribute or a reserved
name. This is optional for existing code: the `#[harness_context]` marker, the
parameter named `rstest_bdd_harness_context`, and
`#[from(rstest_bdd_harness_context)]` keep compiling and keep their meaning on
references and ordinary types, with one boundary for owned lookalike types
described below.

| Before                                             | After                         | Borrow    |
| -------------------------------------------------- | ----------------------------- | --------- |
| `#[harness_context] cx: &Ctx`                      | `cx: Harness<'_, Ctx>`        | shared    |
| `#[harness_context] cx: &mut Ctx`                  | `mut cx: HarnessMut<'_, Ctx>` | exclusive |
| `rstest_bdd_harness_context: &Ctx`                 | `cx: Harness<'_, Ctx>`        | shared    |
| `#[from(rstest_bdd_harness_context)] cx: &Ctx`     | `cx: Harness<'_, Ctx>`        | shared    |
| `#[from(rstest_bdd_harness_context)] cx: &mut Ctx` | `mut cx: HarnessMut<'_, Ctx>` | exclusive |

*Table: Harness-context spellings before and after roadmap 12.2.1.*

The parameter name is otherwise free: the extractor binds the reserved fixture
key, so `ctx`, `cx`, or `context` all work, though `datatable` and `docstring`
stay reserved for those arguments. Recognition is syntactic, because the macro
sees tokens rather than resolved types. An alias such as
`type Cx<'a> = Harness<'a, Ctx>` and a renamed import such as
`use rstest_bdd::Harness as Cx` are not recognized; write the extractor's own
path. To keep an ordinary fixture whose type is genuinely named `Harness` or
`HarnessMut`, opt out with a bare `#[from]` or `#[from(fixture_name)]`.

The boundary concerns owned parameters whose type has an extractor-shaped final
segment. Because recognition is syntactic, an owned `app::Harness<u32>` (and
similarly `app::HarnessMut<u32>`) is handled as an extractor even when it
carries `#[harness_context]` or `#[from(rstest_bdd_harness_context)]`, or is
named `rstest_bdd_harness_context`. Those attribute spellings report the
extractor-combination diagnostics, and the parameter-named spelling is an
extractor request that fails the sealed `HarnessView` bound for a foreign type.
A reference form, such as `#[harness_context] cx: &app::Harness<u32>`, still
defers to the legacy classifier. To migrate an owned lookalike, alias the type
so its final segment is not `Harness` or `HarnessMut` (for example
`type AppHarness = app::Harness<u32>;`), or use
`rstest_bdd::Harness<'_, app::Harness<u32>>` for a shared view. If the type is
an ordinary fixture rather than the harness context, a bare `#[from]` or
`#[from(fixture_name)]` opt-out still works.

Write the elided form `Harness<Ctx>` and let the macro insert `'_`; an explicit
named outer lifetime is kept as written. The context type must be sized and
`'static`, so `Harness<str>`, `Harness<[u8]>`, trait-object contexts, an
explicit `'static` outer lifetime, and any lifetime other than `'static` inside
the context type (including an elided `'_`) are rejected. A step that takes an
extractor remains an ordinary function, so a unit test can call it with
`Harness::new(&ctx)` or `HarnessMut::new(&mut ctx)`.

One compile-time rule is new behaviour rather than a new spelling: a step may
hold at most one exclusive harness borrow and no shared borrow alongside it.
Such a signature could never run successfully, because every guard is held
until the step returns, so it is now a compile error. The diagnostic is spanned
at the earliest incompatible parameter and names both it and the first harness
request. Split the step so it takes a single view, or move the other borrow
into a distinct fixture.

## Parser-neutral runner outcomes

The parser-neutral runner now carries the frontend's source identity through
every failed or skipped outcome. `run_scenario` and `run_scenario_async` return
a `ScenarioOutcome`; `into_harness_result` folds a failure into an opaque
`ScenarioFailure` instead of a public enum. Branch on `failure.site()`
(`FailureSite::Step`, `FailureSite::ForcedSkip`, or `FailureSite::EmptyPlan`)
rather than destructuring the failure, and read the identity through
`step_source()`, `skip()`, `scenario_path()`, and `scenario_line()`. The
outcome exposes the same identity, with `terminal_source()` reporting the
step-level location the fold will carry.

Rendered messages carry the step's or scenario's path but not the line or
column; an ambiguous-step message, a forced skip, and an empty plan carry no
plan path. Read the accessors for coordinates. The
[users' guide](users-guide.md#reading-a-failures-source-identity) documents the
scalar-value column convention and the join key this change introduces, and the
source-neutral message format is scheduled for roadmap item 13.3.1.

## Migration checklist

- [ ] Replace `use rstest_bdd_macros::{...}` in tests and examples with
      `use rstest_bdd::prelude::*;`, add `use rstest_bdd::step_library;` where
      a module declares a library, take the typed data table set (`DataTable`,
      `DataTableRow`, `Rows`, `DataTableError`) from the prelude, import
      `RowSpec` or another specialized helper from `rstest_bdd::datatable`
      where needed, and drop `rstest-bdd-macros` from the manifest.
- [ ] Add ambiguity handling wherever a lookup result is consumed:
      `Result<Option<_>, StepLookupError>` replaced `Option<_>`.
- [ ] Replace a `&'static Step` result with `ResolvedStep::as_step()` where the
      explicit type is required.
- [ ] Review metadata lookups that were expected to leave usage tracking
      unchanged; a resolving `lookup_step_with_metadata` or
      `find_step_with_metadata` records usage. `find_step_with_metadata_in_scope`
      remains a pure query.
- [ ] Move reusable domain steps into `#[step_library]` modules.
- [ ] Add every required library to each scoped `#[scenario]` or `scenarios!`
  binding, including `rstest_bdd::global` where needed.
- [ ] Resolve scoped ambiguity by making the selected vocabulary unambiguous;
  do not rely on library-list order.
- [ ] Audit every derived `StepArgs` struct. Add `placeholder = "..."` to a
  field whose Rust name does not equal its pattern placeholder.
- [ ] Audit plain step signatures whose parameter order differs from the
  pattern. They now bind by name; a step whose Rust name is not the placeholder
  must rename the parameter or add `#[from(placeholder)]`. Correct any
  assertion that encoded the previous swapped values.
- [ ] Use `trim` and `parse_with` only for capture-specific normalization and
  conversion; retain `#[datatable(...)]` policies for table fields.
- [ ] If a suite shells out to a nested `cargo`, move the cold build into a
      named preparation test reached by `prepare_now` and gate the timed tests
      on `ensure_prepared_building`, passing `running_under_nextest()` from the
      test boundary; use `admit` where the suite only needs to know whether the
      tree is reusable. Run that preparation pass under Nextest before the
      timed suite.
- [ ] If that preparation creates the directory its nested builds run in,
      use `prepare_now_staged` and `ensure_prepared_building_staged` and move
      the copy into an idempotent `stage` closure that does not build.
- [ ] Add `?` to every `nested_cargo` environment, target-directory and
      `Preparation` constructor call that now returns `io::Result`.
- [ ] Re-check any code that parses a bounded run's captured output: it holds
      what was read by the drain deadline, which may include descendant output
      written during the grace period and may stop before the direct child's
      output ended. A parser that requires a complete final line or terminator
      needs to handle a truncated capture.
- [ ] Install Rust 1.89 or newer to build `cargo-bdd`; the library crates other
  than the GPUI adapter still build with Rust 1.88 under a resolution that
  honours their own floors.
- [ ] If the suite uses `rstest-bdd-harness-gpui`, move to GPUI 0.3.x with
  `default-features = false, features = ["test-support"]` and keep `stacker`
  disabled, so the graph drops the `stacksafe` and `proc-macro-error2` chain.
  Building that adapter needs Rust 1.100 or newer.
  [Details](#gpui-harness-adopts-gpui-03).
- [ ] Review the `cargo_bdd` configuration files and `CARGO_BDD_` variables on
  any machine that runs `cargo bdd`, then remove local wrappers that emulated
  the Cargo-dispatched form.
- [ ] Check that every invocation with `steps --json` enabled ends up with a
  merged `skipped` value of true. The pairing is decided after the layers
  merge, so one layer may supply `json` and another `skipped`; what matters is
  the effective result, not that each file repeats both. A merged `json` of
  true with a merged `skipped` of false stops `steps` before it runs. A merged
  `skipped` of true is not free either: plain `steps` then lists the steps
  bypassed by skipped scenarios rather than every registered step, so set it
  only where that listing is what you want.
- [ ] Replace `encode_skip_message` and `decode_skip_message` calls with
  `StepExecution::Skipped` in the producer and `ExecutionError::skip_message()`
  in the consumer.
  [Details](#replace-encode_skip_message-and-decode_skip_message).
- [ ] Remove workarounds for async steps under `TokioHarness` or
  `runtime = "tokio-current-thread"`: per-scenario `async fn` bindings and
  synchronous steps that only spawned work can become `async fn` steps under
  `scenarios!`. In a custom harness that owns an async runtime, await
  `request.run_async(context)` instead of calling `request.run(context)`.
  [Details](#tokio-harness-scenarios-await-async-steps).
- [ ] Run suites that use `Rule:` blocks once. `scenarios!` now generates tests
  for unbound rule-owned cases, while `#[scenario]` needs an explicit binding
  for each case you want to run; feature-level names and indices are unchanged.
  [Details](#scenarios-under-rule-now-run).
- [ ] Audit `*` steps that follow `When` or `Then`: they now resolve to the
  matching `#[when]` or `#[then]` definition instead of `#[given]`.
  [Details](#wildcard-steps-follow-the-previous-keyword).
- [ ] Replace direct `StepContext::insert_value` calls that relied on the
  ambiguity warning with `StepContext::insert_step_return`.
  [Details](#step-return-ambiguity-warnings-move-to-insert_step_return).
- [ ] Harness adapters that render panic diagnostics: enable the opt-in
  `localization` feature on `rstest-bdd-harness` and call
  `rstest_bdd_harness::panic_message` (or use the
  `rstest_bdd_harness::localization` module) instead of adding `rstest-bdd` as
  a normal dependency. The runtime paths and localized output are unchanged.
- [ ] Update exact test filters and runner history for Scenario Outline rows,
  which now report as `case_<n>_<label>` instead of `case_<n>`.
  [Details](#scenario-outline-test-names-change).
- [ ] Migrate step parameters to `Harness<T>` or `HarnessMut<T>` where the
  extractor reads better; leave the marker and legacy spellings in place where
  they do not require `mut` or a type annotation.
- [ ] Opt out with `#[from]` or `#[from(name)]` for an ordinary fixture whose
  type is genuinely named `Harness` or `HarnessMut`.
- [ ] If an owned harness-context parameter's foreign type ends in `Harness` or
  `HarnessMut`, alias the type to a non-extractor-shaped final segment or
  migrate to a `Harness`/`HarnessMut` view; reference legacy spellings keep
  working.
- [ ] Replace an alias or renamed import of `Harness`/`HarnessMut` with the
  extractor's own type path, or opt the parameter out.
- [ ] Split any step that asked for two exclusive harness borrows, or an
  exclusive and a shared borrow, so the signature can hold its guards.
- [ ] Update unit tests that call extractor steps directly to construct the
  view with `Harness::new(&ctx)` or `HarnessMut::new(&mut ctx)`.
- [ ] Remove explicit `'static` outer lifetimes and named context lifetimes,
  and make every harness context sized and `'static`.

## Common errors

- **Error:** a scoped scenario has no matching definition.
  - **Fix:** select the library that owns the definition, or add
    `rstest_bdd::global` explicitly for an unannotated definition.
- **Error:** selected libraries have equally specific matching definitions.
  - **Fix:** remove one library from the scenario scope or make the patterns
    semantically distinct. Reordering the list cannot resolve the ambiguity.
- **Error:** a derived `StepArgs` field requires a placeholder.
  - **Fix:** align the field and placeholder names or add
    `#[step_args(placeholder = "...")]`.
- **Error:** `missing step arguments for placeholders: ...`.
  - **Fix:** rename a parameter to the placeholder name (one leading underscore
    is ignored) or annotate the parameter that should receive it with
    `#[from(placeholder)]`.
- **Error:** `steps` will not start, reporting "invalid configuration
  `cmds.steps.json = true`: set `cmds.steps.skipped = true` or pass
  `--skipped`".
  - **Fix:** enable `skipped` in the layer that enables `json`, or add
    `--skipped` on the command line. Only the merged settings decide it, so
    whichever layer enables `json` must be joined by a layer that enables
    `skipped` — the same file, or `CARGO_BDD_CMDS_STEPS_SKIPPED=true`. The
    environment outranks the file, so a `CARGO_BDD_CMDS_STEPS_SKIPPED=false`
    in the environment also beats `cmds.steps.skipped = true` in a file:
    remove or change that variable, or pass `--skipped` to override both.
- **Error:** `steps --json` reports
  `the following required arguments were not provided: --skipped`.
  - **Fix:** the merged `skipped` value is false, so no layer enables
    skipped-step reporting. Pass `--skipped`, or set
    `cmds.steps.skipped = true` in the settings file, or
    `CARGO_BDD_CMDS_STEPS_SKIPPED=true` in the environment. The environment
    outranks every file, so a `CARGO_BDD_CMDS_STEPS_SKIPPED=false` set there
    overrides a file that enables it: remove or change that variable, or pass
    `--skipped` to override both.
- **Error:** under Nextest a timed test reports that a nested fixture family is
  not prepared and names `make prepare-nested-fixtures`.
  - **Fix:** run the preparation pass first. The stamp also covers `RUSTFLAGS`
    and the feature selection, so prepare under the same environment as the run
    that reads it.
- **Error:** `#[step_args]` cannot be combined with a harness extractor
  parameter.
  - **Fix:** remove `#[step_args]`, or remove the extractor type and inject the
    step struct as before.
- **Error:** `#[harness_context]` cannot be combined with a harness extractor
  parameter; the extractor type already requests the harness context.
  - **Fix:** keep either the marker or the extractor type, not both. If the
    type is an unrelated owned `Harness` or `HarnessMut`, alias it to a
    non-extractor-shaped final segment or use a reference form.
- **Error:** `#[datatable]` cannot be combined with a harness extractor
  parameter.
  - **Fix:** remove `#[datatable]`; an extractor parameter cannot also be the
    data table.
- **Error:** `#[from(rstest_bdd_harness_context)]` cannot be combined with a
  harness extractor parameter.
  - **Fix:** keep one spelling. The extractor already binds the reserved key.
    For an unrelated owned `Harness` or `HarnessMut`, alias the type or opt an
    ordinary fixture out with `#[from]` or `#[from(name)]`.
- **Error:** a harness extractor is taken by reference; write `Harness<T>`
  rather than `&Harness<T>` (`Harness` is `Copy`) or `HarnessMut<T>` rather than
  `&mut HarnessMut<T>`.
  - **Fix:** remove the reference from the parameter type.
- **Error:** a harness extractor parameter cannot bind a step-argument
  placeholder: `value`.
  - **Fix:** rename the parameter, or stop using an extractor for that
    parameter; placeholders bind step arguments only.
- **Error:** parameter name `datatable` is reserved for the data-table
  argument; rename the harness extractor. The same message names `docstring`
  for the doc-string argument.
  - **Fix:** rename the parameter; the extractor does not depend on its name.
- **Error:** a harness extractor cannot use the `'static` borrow lifetime.
  - **Fix:** write `Harness<Ctx>` or `Harness<'_, Ctx>`; the wrapper borrows the
    context for the step's own scope.
- **Error:** a harness extractor's context type must be `'static`; remove the
  lifetime `'a` or `'_`.
  - **Fix:** make the context type own its data, or use separate `'static`
    fixtures. An ordinary fixture cannot hold a non-`'static` borrow.
- **Error:** a harness extractor's context type must be sized and `'static`;
  this type is unsized.
  - **Fix:** name a sized context type. `Harness<str>`, `Harness<[u8]>`, and
    trait-object contexts are not supported by the step macros.
- **Error:** conflicting harness-context borrows: `cx` borrows the harness
  context exclusively (`HarnessMut < '_ , Ctx >`) while `context` already
  borrows it shared (`Harness < '_ , Ctx >`); a step may hold one exclusive
  borrow or any number of shared borrows.
  - **Fix:** reduce the step to one harness view, or move the other borrow to a
    distinct fixture. The diagnostic names the earliest incompatible parameter
    and the first harness request it conflicts with.

## Further reading

- [Users' guide: registry lookups][users-guide-lookups]
- [Users' guide: configuration files and environment][users-guide-configuration]
- [RFC 0001: explicit step library scopes](rfcs/rfc-0001-explicit-step-library-scopes.md)
- [RFC 0002: named step argument binding](rfcs/rfc-0002-named-step-argument-binding.md)
- [Developer's guide](developers-guide.md)
- [rstest-bdd design](rstest-bdd-design.md)
- [ADR 0024: structural usage tracking in registry lookups][adr-0024]

[users-guide-lookups]: users-guide.md#registry-lookups
[users-guide-configuration]: users-guide.md#configuration-files-and-environment
[adr-0024]: adrs/adr-0024-structural-usage-tracking-in-registry-lookups.md
