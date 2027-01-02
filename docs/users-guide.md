# `rstest-bdd` user's guide

## Introduction

Behaviour‑Driven Development (BDD) is a collaborative practice that emphasizes
a shared understanding of software behaviour across roles. The design of
`rstest‑bdd` integrates BDD concepts with the Rust testing ecosystem. BDD
encourages collaboration between developers, quality-assurance specialists, and
non-technical business participants by describing system behaviour in a
natural, domain‑specific language. `rstest‑bdd` achieves this without
introducing a bespoke test runner; instead, it builds on the `rstest` crate so
that unit tests and high‑level behaviour tests can co‑exist and run under
`cargo test`. The framework reuses `rstest` fixtures for dependency injection
and uses a procedural macro to bind tests to Gherkin scenarios, ensuring that
functional tests live alongside unit tests and benefit from the same tooling.

This guide explains how to consume `rstest‑bdd` at the current stage of
development. It relies on the implemented code rather than on aspirational
features described in the design documents. Where the design proposes advanced
behaviour, the implementation status is noted. Examples and explanations are
organized by the so‑called *three amigos* of BDD: the business analyst/product
owner, the developer, and the tester.

## Toolchain requirements

The reusable `rstest-bdd` library crates target Rust 1.88 or newer. Building the
`cargo-bdd` binary needs Rust 1.89, because its configuration dependency
raises the floor. `rstest-bdd-harness-gpui` needs Rust 1.100 or newer: GPUI
0.3.0 declares no `rust-version`, but its resolved dependencies require 1.89
and its macros and utilities use unstable standard-library APIs until 1.100.
Each `Cargo.toml` declares its own `rust-version`, so `cargo` will refuse to
compile a crate on a compiler older than that crate requires. The workspace
uses the Rust 2024 edition.

The 1.88 floor describes the libraries' own requirements; a consuming lockfile
must also resolve their dependencies to releases that keep it satisfied. A
default build of `rstest-bdd-harness` no longer reaches `cargo_metadata`, so its
`cargo-platform` requirement does not apply unless the harness's test support
is enabled. Enabling `rstest-bdd-harness`'s `test-support` feature brings
`cargo_metadata` back into the graph: it accepts any `cargo-platform` from
v0.3.0 onwards, and v0.3.3 of that crate requires Rust 1.91. A resolution that
selects it raises the floor of a workspace that enables the feature while
asking for nothing newer itself. This repository's `Cargo.lock` pins v0.3.2,
which builds with 1.88. The [v0.7.0 migration guide][v0-7-0-migration-guide]
repeats the caveat for downstream consumers.

`rstest-bdd` builds on stable Rust from its declared minimum (the `msrv` CI job
checks it). The repository's own builds, tests, and lints use the dated nightly
pinned in `rust-toolchain.toml`, with the parallel `rustc` frontend and, on
Linux, the `mold` linker, so ordinary `cargo` and Clippy commands inside a
checkout use that nightly.

### Formatting toolchain

The workspace's `.rustfmt.toml` uses unstable formatting options. `make fmt` and
`make check-fmt` therefore select the dated nightly formatter named by
`FMT_TOOLCHAIN` in the Makefile, an earlier date than the build pin so that
moving the pin cannot reformat the tree. Install the matching formatter:

```sh
rustup toolchain install nightly-2026-08-07 --profile minimal --component rustfmt
```

Use `make fmt` rather than stable `cargo fmt`. Configure editor format-on-save
to invoke `rustup run nightly-2026-08-07 rustfmt`, with any editor-specific
arguments needed to pass the current file on standard input and read the
formatted output from standard output. For rust-analyzer clients, set
`rust-analyzer.rustfmt.overrideCommand` to that command array. This keeps local
edits aligned with `make check-fmt` and CI.

Step definitions may be synchronous functions (`fn`) or asynchronous functions (
`async fn`). The framework no longer depends on the `async-trait` crate to
express async methods in traits. Projects that previously relied on
`#[async_trait]` in helper traits should replace those methods with ordinary
functions, and use async steps or async fixtures where appropriate. Step
wrappers normalize results into `StepExecution`.

## The three amigos

| Role ("amigo")                     | Primary concerns                                                                                                                  | Features provided by `rstest‑bdd`                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| ---------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Business analyst/product owner** | Writing and reviewing business-readable specifications; ensuring that acceptance criteria are expressed clearly.                  | Gherkin `.feature` files are plain text and start with a `Feature` declaration; each `Scenario` describes a single behaviour. Steps are written using keywords `Given`, `When`, and `Then` ([syntax][gherkin-syntax]), producing living documentation that can be read by non-technical stakeholders.                                                                                                                                                                                     |
| **Developer**                      | Implementing step definitions in Rust and wiring them to the business specifications; using existing fixtures for setup/teardown. | Attribute macros `#[given]`, `#[when]` and `#[then]` register step functions and their pattern strings in a global step registry. A `#[scenario]` macro reads a feature file at compile time and generates a test that drives the registered steps. Fixtures are injected implicitly by parameter name after stripping one leading underscore, so `_world` requests the `world` fixture. `#[from(name)]` selects the exact fixture name and cannot be overridden by underscore stripping. |
| **Tester/QA**                      | Executing behaviour tests, ensuring correct sequencing of steps and verifying outcomes observable by the user.                    | Scenarios are executed via the standard `cargo test` runner; test functions annotated with `#[scenario]` run each step in order and panic if a step is missing. Assertions belong in `Then` steps; guidelines discourage inspecting internal state and encourage verifying observable outcomes. Testers can use `cargo test` filters and parallelism because the generated tests are ordinary Rust tests.                                                                                 |

The following sections expand on these responsibilities and show how to use the
current API effectively.

## Gherkin feature files

Gherkin files describe behaviour in a structured, plain‑text format that can be
read by both technical and non‑technical stakeholders. Each `.feature` file
begins with a `Feature` declaration that provides a high‑level description of
the functionality. A feature contains one or more `Scenario` sections, each of
which documents a single example of system behaviour. Inside a scenario, the
behaviour is expressed through a sequence of steps starting with `Given`
(context), followed by `When` (action) and ending with `Then` (expected
outcome). Secondary keywords `And` and `But` may chain additional steps of the
same type for readability.

Scenarios follow the simple `Given‑When‑Then` pattern. Support for **Scenario
Outline** is available, enabling a single scenario to run with multiple sets of
data from an `Examples` table. Within an outline, only a `<name>` token whose
interior exactly matches a declared Examples header is substituted. Other
angle-bracket text—XML or HTML markup, attributes, and generic-type-like
text—reaches the step unchanged, so payloads do not need escaping. A
`Background` section defines steps that run before each `Scenario` in a feature
file, enabling shared setup across scenarios. A `Rule` groups related scenarios
under one business rule and may declare its own `Background` and tags. Advanced
constructs such as data tables and doc strings provide structured or free‑form
arguments to steps.

In a Scenario Outline, each declared `<placeholder>` in step text, doc strings,
and data table cells is replaced by the value in the matching `Examples`
column. Values are inserted once and never rescanned, so a value that itself
looks like a placeholder, such as `<none>`, reaches the step verbatim.

The `*` keyword is also accepted as a wildcard step keyword. After a primary
keyword, a `*` step continues that keyword exactly as `And` and `But` do, so a
bullet after `Then` resolves to the same step definition as a `Then` step.
Unlike `And` and `But`, a leading `*` never looks ahead: a bullet before any
primary keyword in the executed step sequence resolves to `Given`.

Wildcard continuation recognizes the raw `*` keyword and the English
conjunctions `And` and `But`. The pinned `gherkin` parser does not expose
localized conjunctions as conjunctions: after a bullet it types a localized
conjunction such as French `Et` as `Given`, and the resolver treats that
keyword as a primary keyword. A later `*` therefore continues `Given` rather
than the keyword before the localized conjunction. Where the distinction
matters, restate the primary keyword after the conjunction or place a bullet
before that conjunction.

### Rules, backgrounds, and tags

Scenarios declared under a `Rule` are selectable by `#[scenario]` and are
generated by `scenarios!` in the same way as feature-level scenarios. The
macros present them in a stable flattened order: every feature-level scenario
first, in source order, then each rule's scenarios in rule and source order.
Existing `index = N` selections therefore keep addressing the same
feature-level scenarios, and rule-owned cases use the indices after them.

A rule-owned case executes the feature `Background`, then its rule's
`Background`, then its own steps. Its effective tags are the feature tags, the
rule tags, and the scenario tags, in that order, with duplicates removed. Rule
tags therefore participate in `tags = "..."` filters and in `@allow_skipped`.
For a Scenario Outline, each Examples block's tags are merged with these
inherited tags when rows are filtered. The feature-level control scenarios do
not inherit a rule's background steps or tags.

The `gherkin` parser treats a `Rule:` line that immediately follows a
feature-level scenario with no steps as part of that scenario's description. It
treats `Rule:` and the rule's `Background:` header as part of the feature
background's description when the feature background is empty. In both cases
the rule's scenarios run as feature-level cases, and the rule's background
steps are attributed to the preceding scenario or the feature background
instead of the rule. Give the scenario at least one step, place a feature-level
scenario with at least one step between an empty feature background and the
rule, or keep the rule in its own feature file.

Background composition happens independently for each selected case. Every
`Scenario Outline` row is a separate case, so it starts again from the feature
and rule backgrounds with a fresh per-test fixture instance; a fixture declared
with `#[once]` keeps one value shared across rows. State that a step stores
outside those fixtures, such as in a database or a static, can still be visible
to later rows. Rule backgrounds are scoped to the rule that declares them: they
do not run for feature-level cases or for cases in another rule, but every case
in the owning rule runs that rule's background again.

If a step in either background fails or requests a skip, the remaining steps do
not run. A failure reported by the generated step loop (an unresolved step, a
missing fixture, or a handler that returns an error or panics) keeps the
`ExecutionError` message as its prefix and appends a localized context block.
The block names the failing step with `at <feature path>:<line>`, followed by
`rule:` when the scenario belongs to a `Rule:`, `scenario:`, `example:` for a
`Scenario Outline` row, and `step:` with the keyword as written and the
executed text. For example, an outline row that panics in its `When` step
prints:

```text
Step failed at index 0: When the fee for "basic" is 1 - ... (feature: tests/features/outline.feature, scenario: Fees)
  at tests/features/outline.feature:3
  scenario: Fees
  example: plan = "basic", fee = "1"
  step: When the fee for "basic" is 1
```

The `rule:` line appears only for a rule-owned scenario and `example:` only for
an outline row. `And` and `*` keep their authored spelling in the `step:` line,
whilst the `ExecutionError` prefix continues to use the resolved keyword. A
step failure in a feature or rule background reports that background step's own
line.

The `fail_on_skipped` panic appends only `at <feature path>:<line>` naming the
skipping step, including when it belongs to a background. A permitted skip
records the skipping step's line in the scenario record and JSON report without
a panic.

Missing-step reporting depends on the validation feature. Without
`compile-time-validation` or `strict-compile-time-validation`, an unresolved
step is found at runtime and panics with `Step not found at index ...` followed
by the same source-context block. With `compile-time-validation`, missing steps
are reported as compile-time warnings and are still checked at runtime. With
`strict-compile-time-validation`, a missing step is a `compile_error!` and the
scenario is not built. The missing-step warnings need nightly Rust: on stable,
a build without `strict-compile-time-validation` prints none, and the missing
step is reported when the scenario runs.

### Example feature file

```gherkin
Feature: Shopping basket

  Scenario: Add item to basket
    Given an empty basket
    When the user adds a pumpkin
    Then the basket contains one pumpkin
```

The feature file lives within the crate (commonly under `tests/features/`). The
path to this file will be referenced by the `#[scenario]` macro in the test
code.

### Internationalized scenarios

`rstest-bdd` reads the optional `# language: <code>` directive that appears at
the top of a feature file. When a locale is specified, the parser uses that
language's keyword catalogue, enabling teams to collaborate in their native
language. The `examples/japanese-ledger` crate demonstrates the end-to-end
workflow for Japanese:

```gherkin
# language: ja
フィーチャ: 家計簿の残高を管理する
  シナリオ: 収入を記録する
    前提 残高は0である
    もし 残高に5を加える
    ならば 残高は5である
```

Step definitions use the same Unicode phrases:

```rust,no_run
use japanese_ledger::HouseholdLedger;
use rstest_bdd::prelude::*;

#[given("残高は{start:i32}である")]
fn starting_balance(ledger: &HouseholdLedger, start: i32) {
    ledger.set_balance(start);
}
```

Running `cargo test -p japanese-ledger` executes both Japanese scenarios. The
full source lives under `examples/japanese-ledger/` for teams that want to copy
the structure into their projects.

## Importing `rstest-bdd`

An integration test that drives BDD scenarios usually needs the step
attributes, the scenario macros, the state and capture types, the runtime
context, and, when a step receives a table, the typed data table set. One glob
import supplies them all:

<!-- tested-example: prelude-glob-import -->

```rust
use rstest_bdd::prelude::*;
```

The prelude is a convenience over the crate root, not a separate API. Every
name it exports is available at `rstest_bdd`'s root as well, and it adds none
of its own, so spelling the same import out in full needs no second path:

<!-- tested-example: prelude-spelled-import -->

```rust
use rstest_bdd::{
    DataTable,
    DataTableError,
    DataTableRow,
    Harness,
    HarnessMut,
    Rows,
    ScenarioState,
    Slot,
    StepArgs,
    StepContext,
    StepError,
    StepResult,
    given,
    scenario,
    scenarios,
    then,
    when,
};
```

`ScenarioState`, `StepArgs`, and `DataTableRow` each name two items, a trait
and a derive macro. Rust keeps traits and macros in separate namespaces, so the
single import above brings both halves into scope, exactly as
`serde::Serialize` does. The table records which item each spelling delivers
and which crate defines it. The canonical path is the crate root rather than
the defining module, because the prelude re-exports these items instead of
redefining them.

| Item                 | Kind                | Defining crate      | Canonical path               |
| -------------------- | ------------------- | ------------------- | ---------------------------- |
| `given`              | attribute macro     | `rstest-bdd-macros` | `rstest_bdd::given`          |
| `when`               | attribute macro     | `rstest-bdd-macros` | `rstest_bdd::when`           |
| `then`               | attribute macro     | `rstest-bdd-macros` | `rstest_bdd::then`           |
| `scenario`           | attribute macro     | `rstest-bdd-macros` | `rstest_bdd::scenario`       |
| `scenarios`          | function-like macro | `rstest-bdd-macros` | `rstest_bdd::scenarios`      |
| `DataTable`          | derive macro        | `rstest-bdd-macros` | `rstest_bdd::DataTable`      |
| `DataTableRow`       | derive macro        | `rstest-bdd-macros` | `rstest_bdd::DataTableRow`   |
| `ScenarioState`      | derive macro        | `rstest-bdd-macros` | `rstest_bdd::ScenarioState`  |
| `ScenarioState`      | trait               | `rstest-bdd`        | `rstest_bdd::ScenarioState`  |
| `StepArgs`           | derive macro        | `rstest-bdd-macros` | `rstest_bdd::StepArgs`       |
| `StepArgs`           | trait               | `rstest-bdd`        | `rstest_bdd::StepArgs`       |
| `DataTableRow`       | trait               | `rstest-bdd`        | `rstest_bdd::DataTableRow`   |
| `DataTableError`     | enum                | `rstest-bdd`        | `rstest_bdd::DataTableError` |
| `Rows`               | struct              | `rstest-bdd`        | `rstest_bdd::Rows`           |
| `Harness`            | struct              | `rstest-bdd`        | `rstest_bdd::Harness`        |
| `HarnessMut`         | struct              | `rstest-bdd`        | `rstest_bdd::HarnessMut`     |
| `Slot`               | struct              | `rstest-bdd`        | `rstest_bdd::Slot`           |
| `StepContext`        | struct              | `rstest-bdd`        | `rstest_bdd::StepContext`    |
| `StepError`          | enum                | `rstest-bdd`        | `rstest_bdd::StepError`      |
| `StepResult`         | type alias          | `rstest-bdd`        | `rstest_bdd::StepResult`     |
| `#[harness_context]` | parameter marker    | none                | no import required           |

`#[harness_context]` is an inert marker that the step macros read from the
parameter's attribute syntax, so it needs no import at all.

The import a user writes never names the macro crate `rstest-bdd-macros`
directly: it is an implementation detail of the facade, which re-exports every
macro that crate publishes. The prelude carries the subset a step definition or
a scenario needs, including the typed data table set: a step that receives a
table names `Rows<T>` or a `DataTable` wrapper, derives or implements
`DataTableRow`, and reports failures as `DataTableError`. `#[step_library]`
sits outside it, at `rstest_bdd::step_library`, and the specialized datatable
helpers (`RowSpec`, `HeaderSpec`, `truthy_bool`, `CachedTable`) stay in
`rstest_bdd::datatable`. The prelude deliberately carries no harness adapter
traits, for the reason given in
[Harness adapter and attribute policy](#harness-adapter-and-attribute-policy).
It does carry the harness-context views `Harness` and `HarnessMut`, which a
step definition uses directly.

`scripts/check_prelude_exports.py` compares this table, the spelled example
above, and `crates/rstest-bdd/src/prelude.rs` against each other, so the three
cannot drift silently.

The prelude does not re-export `rstest::fixture` or `rstest::rstest`. The
generated code resolves `rstest` through the consuming crate's own manifest, so
keep `rstest` as a direct dependency and pick its version there. Renaming the
dependency is supported: write the alias in `Cargo.toml`, and the generated
attribute uses that alias. A consumer that omits the dependency receives the
`rstest-bdd[E003]` diagnostic described in
[the diagnostics section](#harness-and-attribute-policy-diagnostics). This
release is built and tested against `rstest` `^0.26.1`; a newer compatible
`0.26.x` should work, and a different minor version is untested.

## Step definitions

Developers implement the behaviour described in a feature by writing step
definition functions in Rust. Each step definition is an ordinary function
annotated with one of the attribute macros `#[given]`, `#[when]` or `#[then]`.
The annotation takes a single string literal that must match the text of the
corresponding step in the feature file. Placeholders in the form `{name}` or
`{name:Type}` are supported. The framework extracts matching substrings and
converts them using `FromStr`; type hints constrain the match using specialized
regular expressions. If the step text does not supply a capture for a declared
argument, the wrapper panics with
`pattern '<pattern>' missing capture for argument '<name>'`, making the
mismatch explicit.

Plain parameters bind to the placeholder they name, not to the capture
position. A function may list its step parameters in any order: the wrapper
reads each placeholder's captured value and type hint by name, then calls the
function in Rust declaration order. Implicit names ignore one leading
underscore, so `_count` binds `{count}`; use `#[from(name)]` when the Rust name
must differ from the placeholder. A parameter whose name matches no placeholder
is injected as a fixture, as described under
[Fixtures and implicit injection](#fixtures-and-implicit-injection). Macro
expansion still fails when a placeholder has no matching parameter, naming the
placeholders to add or rename.

```rust,no_run
#[given("{a} then {b}")]
fn swapped_parameters(b: i32, a: i32) {
    // `a` receives the first capture and `b` the second, despite the order.
    assert_eq!((a, b), (1, 2));
}
```

For cucumber-rs migration compatibility notes, see
[Migration and async patterns][migration-async-patterns].

The procedural macro implementation expands the annotated function into two
parts: the original function and a wrapper function that registers the step in
the built-in global library. The wrapper captures the step keyword, pattern
string and associated fixtures and uses the `inventory` crate to publish them
for later lookup.

### Step libraries

Use `#[step_library]` on a module to declare a named vocabulary. A scenario
selects an exact, closed list through `libraries = [...]`; an omitted list
selects only `rstest_bdd::global`, which contains unannotated definitions.

```rust,no_run
use rstest_bdd::prelude::*;
use rstest_bdd::step_library;

#[step_library]
mod accounts {
    use super::*;

    #[given("the domain is empty")]
    fn account_is_empty() {}
}

#[scenario(path = "tests/features/accounts.feature", libraries = [accounts])]
fn account_scenarios() {}
```

Library order never supplies precedence. If selected libraries provide equally
specific matches, execution fails with every candidate's library, pattern, and
source location. Add `rstest_bdd::global` explicitly when a scoped scenario
also needs compatibility definitions.

### Registry lookups

The public registry API provides metadata lookups for code that needs to
inspect or invoke a registered step. Use `lookup_step_with_metadata` for an
exact keyword and pattern match, or `find_step_with_metadata` when matching
step text against registered patterns. Both functions return
`Result<Option<ResolvedStep>, StepLookupError>`:

```rust,no_run
use rstest_bdd::{find_step_with_metadata, StepKeyword, StepText};

let step = find_step_with_metadata(
    StepKeyword::Given,
    StepText::from("the balance is 10"),
)
.expect("the scenario's step library is unambiguous")
.expect("a matching step exists");

let synchronous_handler = step.run;
let asynchronous_handler = step.run_async;
let execution_mode = step.execution_mode;
let step_ref = step.as_step();
```

`ResolvedStep` dereferences to `Step`, so its metadata and synchronous (`run`)
or asynchronous (`run_async`) handler can be accessed directly. The `as_step()`
method provides the underlying `&'static Step` when an explicit reference is
required. Constructing a `ResolvedStep` records the step as used for the
`cargo bdd unused` diagnostic; a lookup that finds no step records nothing.

The `Result` reports ambiguity: `StepLookupError` carries every equally
specific candidate when the scenario's selected libraries cannot decide between
them. `Ok(None)` is a separate outcome meaning no definition matched. So a step
with two matches is an error rather than an arbitrary pick, and pattern
precedence still resolves a genuinely more specific match.

`find_step_with_metadata_in_scope` is the pure query beneath both of them. It
takes an explicit `StepScope`, returns only
`Result<Option<&'static Step>, StepLookupError>`, and does not mark a step as
used. Scenario execution calls it, then marks the step itself, so inspecting a
step cannot make it look executed.

The projection functions (`find_step`, `find_step_async`,
`find_step_async_with_mode`, `find_step_with_mode`, `lookup_step`,
`lookup_step_async`, and `lookup_step_async_with_mode`) remain supported. Each
one delegates to the metadata pair and projects the field its name promises, so
it returns `Result<Option<_>, StepLookupError>` for the same reason. New code
that needs more than one field, or that needs `execution_mode` while choosing
between synchronous and asynchronous execution, should use the metadata pair
directly.

#### Migrating registry lookups (v0.7.0)

`find_step_with_metadata` now returns
`Result<Option<ResolvedStep>, StepLookupError>` rather than
`Option<&'static Step>`. Handle the ambiguity before the optional result, and
call `.as_step()` when a `&'static Step` is required. In the mapping below,
`keyword` is a `StepKeyword`, `pattern` is a `PatternStr`, and `text` is a
`StepText`:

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

For example, a synchronous lookup that previously used the projection helper
began like this:

```rust,no_run
use rstest_bdd::{StepKeyword, StepText, find_step};

let handler = find_step(StepKeyword::When, StepText::from("the balance is 10"));
```

The metadata lookup replaces it directly:

```rust,no_run
use rstest_bdd::{StepKeyword, StepText, find_step_with_metadata};

let handler = find_step_with_metadata(StepKeyword::When, StepText::from("the balance is 10"))
    .expect("the selected vocabulary is unambiguous")
    .map(|step| step.run);
```

Each replacement preserves the usage-tracking behaviour of the helper it
replaces: the metadata lookup records the step as used when it resolves. The
[v0.7.0 migration guide][v0-7-0-migration-guide] covers this change in full.

### Fixtures and implicit injection

`rstest‑bdd` builds on `rstest`’s fixture system rather than using a monolithic
“world” object. Fixtures are defined using `#[rstest::fixture]` in the usual
way. When a step function parameter does not correspond to a placeholder in the
step pattern, the macros treat it as a fixture and inject the value
automatically. The optional `#[from(name)]` attribute remains available when a
parameter name must differ from the fixture. Importing a symbol of the same
name is not required; do not alias a function or item just to satisfy the
compiler. Only the key stored in `StepContext` must match.

Implicit fixture keys derived from scenario and step parameter names normalize
at most one leading underscore. In practice, `world` and `_world` both resolve
to the implicit fixture key `world`, while `__world` resolves to `_world`.
Explicit `#[from(...)]` names remain exact and bypass this normalization, so
`#[from(_world)]` still requests the literal `_world` fixture key.

#### Supported `#[from]` forms

For the harness context specifically, prefer the typed
`Harness<T>`/`HarnessMut<T>` extractors described under
[Harness adapter and attribute policy](#harness-adapter-and-attribute-policy);
they name intent rather than the internal fixture key. The `#[harness_context]`
marker and `#[from(rstest_bdd_harness_context)]` remain supported.

`#[from]` selects which fixture key a parameter binds to. It accepts either no
arguments or exactly one identifier in parentheses:

```rust,no_run
#[given("the catalogue is loaded")]
fn catalogue_loaded(
    // Named: binds the `db_pool` fixture to a differently named parameter.
    #[from(db_pool)] pool: DbPool,
    // Bare: binds the fixture named after the parameter itself, `cache`.
    #[from] cache: Cache,
) {}
```

`#[from(name)]` requests the fixture key `name` exactly. Use it when the
parameter cannot carry the fixture's own name — because that name is already
taken at the call site, or because a shorter local name reads better.

Bare `#[from]` requests the parameter's own normalized fixture name, which is
what an unannotated parameter already does. It changes no lookup, so its
purpose is documentary: it marks a parameter as a deliberate fixture injection
at the binding site, rather than leaving a reader to infer that from the
absence of a matching placeholder in the step pattern.

Two spellings are rejected when the macro expands.

The name-value form is invalid, because `from` takes either no arguments or one
parenthesized identifier and never `= value`:

```text
error: invalid step function signature: #[from] expects an identifier or no arguments
```

Rewrite `#[from = "db_pool"]` as `#[from(db_pool)]`.

More than one `#[from]` on the same parameter is also invalid, including a
mixture of the bare and named forms, because the second would silently displace
the first:

```text
error: invalid step function signature: duplicate `#[from]` attribute

         = help: Remove one of the duplicate `#[from]` attributes.
```

Keep the single attribute naming the intended fixture and delete the others.

Internally, the step macros record the fixture names and generate wrapper code
that, at runtime, retrieves references from a `StepContext`. This context is a
key–value map of fixture names to type‑erased references. When a scenario runs,
the generated test inserts its arguments (the `rstest` fixtures) into the
`StepContext` before invoking each registered step.

If a required fixture is not present, the runtime diagnostic lists the missing
fixture name, the Rust type requested by the step, and the fixture keys already
inserted into the scenario context. For harness context specifically, a missing
`rstest_bdd_harness_context` fixture also includes a hint to select a
harness-backed scenario so the reserved context fixture is inserted.

### Mutable world fixtures

Each scenario owns its fixtures, so value fixtures are stored with exclusive
access. Step parameters declared as `&mut FixtureType` receive mutable
references, making “world” structs ergonomic without sprinkling `Cell` or
`RefCell` wrappers through the fields. Immutable references continue to work
exactly as before; mutability is an opt‑in convenience.

**When to use `&mut Fixture`**

- Prefer `&mut` when the world has straightforward owned fields and the steps
  mutate them directly.
- Prefer `Slot<T>` (from `rstest_bdd::Slot`) when state is optional, when a
  need to reset between steps, or when a step may override values conditionally
  without holding a mutable borrow.
- Combine both: keep the primary world mutable and store optional or
  late‑bound values in slots to avoid borrow checker churn inside complex
  scenarios.

#### Simple mutable world

```rust,no_run
use rstest::fixture;
use rstest_bdd::prelude::*;

#[derive(Default)]
struct CounterWorld {
    count: usize,
}

#[fixture]
fn world() -> CounterWorld {
    CounterWorld::default()
}

#[given("the world starts at {value}")]
fn seed(world: &mut CounterWorld, value: usize) {
    world.count = value;
}

#[when("the world increments")]
fn increment(world: &mut CounterWorld) {
    world.count += 1;
}

#[then("the world equals {expected}")]
fn check(world: &CounterWorld, expected: usize) {
    assert_eq!(world.count, expected);
}

#[scenario(path = "tests/features/mutable_world.feature", name = "Steps mutate shared state")]
fn mutable_world(world: CounterWorld) {
    assert_eq!(world.count, 3);
}
```

#### Recording overrides directly with `insert_value`

The automatic injection above is implemented on top of a lower-level API that
advanced tests may call directly. `StepContext::insert_value` records a
step-return override and returns an `InsertOutcome`, which distinguishes the
three results a bare `Option` previously conflated:

- `InsertOutcome::Inserted(previous)` — a fixture uniquely matched the value's
  type and the override was recorded. `previous` is `Some(_)` when it displaced
  an earlier override for that fixture, or `None` otherwise.
- `InsertOutcome::NoMatch` — no fixture uses the value's type, so the value was
  dropped.
- `InsertOutcome::AmbiguousIgnored` — more than one fixture matches the value's
  type, so the value was dropped to avoid an ambiguous override.

`insert_value` reports ambiguity only through the returned variant and emits no
ambiguity warning, so callers can test the decision without capturing output.
The higher-level `StepContext::insert_step_return` performs the same insert and
also warns on `AmbiguousIgnored`; the generated scenario runner and the
parser-neutral runner call that wrapper.

The wrapper's warning is emitted as a `tracing::warn!` event under the target
`rstest_bdd::context`. A `tracing` subscriber receives it when it accepts
`WARN`; otherwise, if no `tracing` dispatcher was ever installed and a `log`
logger (such as `env_logger`) accepts `WARN` for that target, the warning is
delivered through `tracing`'s log bridge. If neither route has a listener, the
message is mirrored to stderr so it remains visible in a test binary with no
logging configured.

`InsertOutcome` is `#[must_use]`, so the compiler warns when a direct caller
implicitly discards it and might miss a dropped step return; an explicit
`let _ = ctx.insert_step_return(…)` still suppresses that warning, as the
generated scenario runner does. Callers that need only the displaced previous
override — the value the old `Option<Box<dyn Any>>`-returning API yielded — can
call `InsertOutcome::into_previous()`, which returns the previous override for
the `Inserted` case and `None` for `NoMatch` and `AmbiguousIgnored`.
`InsertOutcome::is_inserted()` reports whether the override was recorded
without consuming the outcome.

#### Slot‑based state (unchanged and still useful)

```rust,no_run
use rstest::fixture;
use rstest_bdd::prelude::*;

#[derive(Default, ScenarioState)]
struct CartState {
    total: Slot<i32>,
}

#[fixture]
fn cart_state() -> CartState { CartState::default() }

#[when("I record {value:i32}")]
fn record(cart_state: &CartState, value: i32) { cart_state.total.set(value); }

#[then("the recorded value is {expected:i32}")]
fn check(cart_state: &CartState, expected: i32) {
    assert_eq!(cart_state.total.get(), Some(expected));
}

#[scenario(path = "tests/features/scenario_state.feature", name = "Recording a single value")]
fn keeps_value(_cart_state: CartState) {}
```

#### Mixed approach

```rust,no_run
#[derive(Default, ScenarioState)]
struct ReportWorld {
    total: usize,
    last_input: Slot<String>,
}

#[when("the total increases by {value:usize}")]
fn bump(world: &mut ReportWorld, value: usize) {
    world.total += value;
    world.last_input.set(format!("+{value}"));
}

#[then("the last input was recorded")]
fn last_input(world: &ReportWorld) {
    assert_eq!(world.last_input.get(), Some("+1".to_string()));
}
```

#### Best practices

- Keep world structs small and focused; extract helper methods when mutation
  requires validation or cross‑field consistency.
- Prefer immutable references in assertions to make read‑only intent obvious.
- Reserve `Slot<T>` for optional or resettable state; avoid mixing it in when a
  plain field would do.
- Add comments where mutation order matters between steps.

#### Troubleshooting

- A rustc internal compiler error (ICE) affected some nightly compilers when
  expanding macro‑driven scenarios with `&mut` fixtures. See
  `crates/rstest-bdd/tests/mutable_world_macro.rs` for a guarded example and
  `crates/rstest-bdd/tests/mutable_fixture.rs` for the context‑level regression
  test used until the upstream fix lands. Tracking details live in
  `docs/known-issues.md#rustc-internal-compiler-error-ice-with-mutable-world-macro`.
- For advanced cases—custom fixture injection or manual borrowing—use
  `StepContext::insert_owned` and `StepContext::borrow_mut` directly; the
  examples above cover most scenarios.

### Step return values

`#[when]` steps may return a value. The scenario runner scans the available
fixtures for ones whose `TypeId` matches the returned value. When exactly one
fixture uses that type, the override is recorded under that fixture’s name and
subsequent steps receive the most recent value (last write wins). Ambiguous or
missing matches leave fixtures untouched, keeping scenarios predictable while
still allowing a functional style without mutable fixtures.

Steps may also return `Result<T, E>`. An `Err` aborts the scenario, while an
`Ok` value is injected as above.

Unhinted non-unit steps are classified by their concrete return type. This
includes local aliases: an alias of `Result<T, E>` propagates `Err` and injects
the `T` from `Ok(T)`, while a genuine value alias remains a payload. A result
containing wrapper such as `Box<Result<T, E>>`, `Option<Result<T, E>>`, or
`&Result<T, E>` remains a value; the framework does not unwrap user types.

Use `#[when(result)]` only to force a fallible interpretation for an ambiguous
form. It is rejected for primitive return types. When used with an alias, the
compiler verifies that the alias is ultimately `Result`-like. Use
`#[when(value)]` only when a real `Result` is intentionally the payload,
because it suppresses that result's `Err`.

Use `#[when("...", value)]` (or `#[when(value)]` when using the inferred
pattern) to force treating the return value as a payload even when it is
`Result<..>`.

Returning `()` or `Ok(())` produces no stored value, so fixtures of `()` are
not overwritten.

```rust,no_run
use rstest::fixture;
use rstest_bdd::prelude::*;

#[fixture]
fn number() -> i32 { 1 }

#[when("it is incremented")]
fn increment(number: i32) -> i32 { number + 1 }

#[then("the result is 2")]
fn check(number: i32) { assert_eq!(number, 2); }

#[scenario(path = "tests/features/step_return.feature")]
fn returns_value(number: i32) { let _ = number; }
```

### Struct-based step arguments

When a step pattern contains several placeholders, the corresponding function
signatures quickly become unwieldy. Derive the `StepArgs` trait for a struct
whose fields mirror the placeholders and annotate the relevant parameter with
`#[step_args]` to request struct-based parsing. The attribute tells the macro
to consume every placeholder for that parameter, while fixtures and other
special arguments (`datatable`/`docstring`) continue to work as usual.

Fields bind by placeholder name rather than declaration order. A field uses its
Rust name by default; use `#[step_args(placeholder = "...")]` for a business
name that differs. `#[step_args(rename_all = "camelCase")]` applies the same
rename rules as named `DataTableRow` fields. Fields normally implement
`FromStr`; `trim` and `parse_with = parser` normalize and convert one capture
without affecting table-row policies.

```rust,no_run
use rstest::fixture;
use rstest_bdd::prelude::*;

#[derive(StepArgs)]
struct CartInput {
    quantity: u32,
    item: String,
    price: f32,
}

#[derive(Default)]
struct Cart {
    quantity: u32,
    item: String,
    price: f32,
}

impl Cart {
    fn set(&mut self, details: &CartInput) {
        self.quantity = details.quantity;
        self.item = details.item.clone();
        self.price = details.price;
    }
}

#[fixture]
fn cart() -> Cart { Cart::default() }

#[given("a cart containing {quantity:u32} {item} at ${price:f32}")]
fn seed_cart(#[step_args] details: CartInput, cart: &mut Cart) {
    cart.set(&details);
}

#[then("the cart summary shows {quantity:u32} {item} at ${price:f32}")]
fn cart_summary(#[step_args] expected: CartInput, cart: &Cart) {
    assert_eq!(cart.quantity, expected.quantity);
    assert_eq!(cart.item, expected.item);
    assert!((cart.price - expected.price).abs() < f32::EPSILON);
}
```

`#[step_args]` must not be combined with `#[from]` and cannot target reference
types because the macro needs to own the struct to parse it. Attempting to use
multiple `#[step_args]` parameters in a single step yields a compile-time
error. The compiler also surfaces an error when the step pattern does not
declare any placeholders.

Example:

```rust,no_run
use rstest::fixture;
use rstest_bdd::prelude::*;

// A fixture used by multiple steps.
#[fixture]
fn basket() -> Basket {
    Basket::new()
}

#[given("an empty basket")]
fn empty_basket(basket: &mut Basket) {
    basket.clear();
}

#[when("the user adds a pumpkin")]
fn add_pumpkin(basket: &mut Basket) {
    basket.add(Item::Pumpkin, 1);
}

#[then("the basket contains one pumpkin")]
fn assert_pumpkins(basket: &Basket) {
    assert_eq!(basket.count(Item::Pumpkin), 1);
}

#[scenario(path = "tests/features/shopping.feature")]
fn test_add_to_basket(#[with(basket)] _: Basket) {
    // optional assertions after the steps
}
```

### Scenario state slots

Complex scenarios often need to capture intermediate results or share mutable
state between multiple steps. Historically, this required wrapping every field
in `RefCell<Option<T>>`, introducing noise and risking forgotten resets. The
`rstest-bdd` runtime now provides `Slot<T>`, a thin wrapper that exposes a
focused API for populating, reading, and clearing per-scenario values. Each
slot starts empty and supports helpers such as `set`, `replace`,
`get_or_insert_with`, `take`, and predicates `is_empty`/`is_filled`.

Define a state struct whose fields are `Slot<T>` and derive [`ScenarioState`].
The derive macro clears every slot by implementing `ScenarioState::reset` and
it automatically adds a [`Default`] implementation that leaves all slots empty.
**Do not** also derive or implement `Default`: Rust will report a
duplicate-implementation error because the macro already provides it. For
custom initialization, plan to use the future `#[scenario_state(no_default)]`
flag (or equivalent) to opt out of the generated `Default` and supply bespoke
logic.

```rust,no_run
use rstest::fixture;
use rstest_bdd::prelude::*;

#[derive(ScenarioState)]
struct CliState {
    output: Slot<String>,
    exit_code: Slot<i32>,
}

#[fixture]
fn cli_state() -> CliState {
    CliState::default()
}

#[when("I run the CLI with {word}")]
fn run_command(cli_state: &CliState, argument: String) {
    let result = format!("ran {argument}");
    cli_state.output.set(result);
    cli_state.exit_code.set(0);
}

#[then("the CLI succeeded")]
fn cli_succeeded(cli_state: &CliState) {
    assert_eq!(cli_state.exit_code.get(), Some(0));
}

#[then("I can reset the state")]
fn reset_state(cli_state: &CliState) {
    cli_state.reset();
    assert!(cli_state.output.is_empty());
}

#[scenario(path = "tests/features/cli.feature")]
fn cli_behaviour(_cli_state: CliState) {}
```

Slots are independent, so scenarios can freely mix eager `set` calls with lazy
`get_or_insert_with` initializers. Because slots live inside a regular fixture,
the state benefits from `rstest`’s usual lifecycle: a fresh struct is produced
for each scenario invocation, yet it remains trivial to clear and reuse the
contents when chaining multiple behaviours inside a single test body.

### Implicit fixture injection

Implicit fixtures such as `basket` must already be in scope in the test module;
`#[from(name)]` only renames a fixture and does not create one.

In this example, the step texts in the annotations must match the feature file
verbatim. The `#[scenario]` macro binds the test function to the first scenario
in the specified feature file and runs all registered steps before executing
the body of `test_add_to_basket`.

### Inferred step patterns

Step macros may omit the pattern string or provide a string literal containing
only whitespace. In either case, the macro derives a pattern from the function
name by replacing underscores with spaces.

```rust,no_run
use rstest_bdd::prelude::*;

#[given]
fn user_logs_in() {
    // pattern "user logs in" is inferred
}
```

This reduces duplication between function names and patterns. A literal `""`
registers an empty pattern instead of inferring one.

> Note
> Inference preserves spaces derived from underscores:
>
> - Leading and trailing underscores become leading or trailing spaces.
> - Consecutive underscores become multiple spaces.
> - Letter case is preserved.

## State management across scenarios

Teams coming from cucumber-rs often ask where the shared `World` lives in
`rstest-bdd`. The short answer is: **fixtures are the world**, and scenario
isolation is the default.

Each `#[scenario]` expansion produces an ordinary Rust test. `rstest` builds
fresh fixture values for each test invocation, unless a different lifetime is
opted into, such as `#[once]`. `StepContext` is also created per scenario run,
so state mutated in one scenario is not automatically visible in another.

This design keeps scenarios independent, allows parallel execution, and avoids
order-dependent failures.

### Isolation defaults and what can be shared

- **Default behaviour:** every scenario receives fresh fixture instances.
- **Within one scenario:** use `&mut Fixture` or `Slot<T>` to share mutable
  state across steps.
- **Across scenarios:** share infrastructure (for example a database pool) and
  recreate scenario data from that infrastructure in each scenario.
- **Opt-in global sharing:** use `#[once]` fixtures only for expensive,
  effectively read-only resources; mutable process-global state introduces
  coupling and ordering hazards.

### Worked example: user management with a shared pool

The feature below reflects a common migration request. The second scenario does
not rely on step side effects from the first scenario; it states its own setup.

```gherkin
Feature: User management

  Scenario: Create user
    Given a database connection
    When user "alice" is created
    Then user "alice" exists

  Scenario: Update user
    Given a database connection
    And user "alice" exists
    When user "alice" is updated
    Then the update succeeds
```

```rust,no_run
use rstest::fixture;
use rstest_bdd::prelude::*;
use std::sync::OnceLock;

struct DbPool;
struct ScenarioDb;

impl DbPool {
    fn connect() -> Self { Self }
    fn begin_scenario(&'static self) -> ScenarioDb { ScenarioDb }
}

impl ScenarioDb {
    fn create_user(&mut self, _name: &str) {}
    fn ensure_user(&mut self, _name: &str) {}
    fn update_user(&mut self, _name: &str) {}
    fn has_user(&self, _name: &str) -> bool { true }
    fn last_update_succeeded(&self) -> bool { true }
}

#[fixture]
#[once]
fn db_pool() -> &'static DbPool {
    static POOL: OnceLock<DbPool> = OnceLock::new();
    POOL.get_or_init(DbPool::connect)
}

#[fixture]
fn scenario_db(db_pool: &'static DbPool) -> ScenarioDb {
    db_pool.begin_scenario()
}

#[given("a database connection")]
fn database_connection(_scenario_db: &ScenarioDb) {}

#[given("user {name} exists")]
fn user_exists(scenario_db: &mut ScenarioDb, name: String) {
    scenario_db.ensure_user(&name);
}

#[when("user {name} is created")]
fn create_user(scenario_db: &mut ScenarioDb, name: String) {
    scenario_db.create_user(&name);
}

#[when("user {name} is updated")]
fn update_user(scenario_db: &mut ScenarioDb, name: String) {
    scenario_db.update_user(&name);
}

#[then("user {name} exists")]
fn assert_user_exists(scenario_db: &ScenarioDb, name: String) {
    assert!(scenario_db.has_user(&name));
}

#[then("the update succeeds")]
fn assert_update_succeeds(scenario_db: &ScenarioDb) {
    assert!(scenario_db.last_update_succeeded());
}

#[scenario(path = "tests/features/user_management.feature", name = "Create user")]
fn create_user_scenario(scenario_db: ScenarioDb) {
    let _ = scenario_db;
}

#[scenario(path = "tests/features/user_management.feature", name = "Update user")]
fn update_user_scenario(scenario_db: ScenarioDb) {
    let _ = scenario_db;
}
```

In this pattern:

- `db_pool` is shared across scenarios (`#[once]`).
- `scenario_db` is recreated per scenario (isolation boundary).
- `Given a database connection` binds the scenario-scoped `scenario_db`
  fixture; the shared `db_pool` remains an infrastructure dependency.
- The update scenario declares its own precondition (`user {name} exists`)
  rather than depending on `Create user` running first.

### `StepContext::insert_owned` and manual mutable sharing

Most suites should not call `StepContext::insert_owned` directly. The generated
`#[scenario]` glue already inserts fixtures for the scenario function and
supports `&mut Fixture` step parameters.

`StepContext::owned_cell` creates the type-erased mutable storage required by
`insert_owned`.

Use `insert_owned` only when building custom step-execution plumbing outside
the usual macros and registering a mutable fixture manually:

```rust,no_run
use rstest_bdd::StepContext;

#[derive(Default)]
struct World {
    count: usize,
}

let mut ctx = StepContext::default();
let world = StepContext::owned_cell(World::default());
ctx.insert_owned::<World>("world", &world);
```

### Borrowing fixtures from `StepContext`

Custom step-execution plumbing can borrow fixtures through `&StepContext`.
`try_borrow` returns an opaque `FixtureRef<T>` for shared access, while
`try_borrow_mut` returns an opaque `FixtureRefMut<T>` for mutable access.
Borrow state is tracked per fixture, so mutable guards for distinct fixtures
can be held concurrently:

```rust,no_run
use rstest_bdd::{FixtureBorrowError, StepContext};

# fn main() -> Result<(), FixtureBorrowError> {
let mut ctx = StepContext::default();
let counter = StepContext::owned_cell(1_u32);
let label = StepContext::owned_cell(String::from("ready"));
ctx.insert_owned::<u32>("counter", &counter);
ctx.insert_owned::<String>("label", &label);

let mut counter_guard = ctx.try_borrow_mut::<u32>("counter")?;
let mut label_guard = ctx.try_borrow_mut::<String>("label")?;
*counter_guard += 1;
label_guard.push('!');
drop(counter_guard);
drop(label_guard);

assert_eq!(*ctx.try_borrow::<u32>("counter")?, 2);

let original = 3_u64;
ctx.insert("number", &original);
let outcome = ctx.insert_value(Box::new(7_u64));
assert!(outcome.is_inserted());
assert_eq!(*ctx.try_borrow::<u64>("number")?, 7);
assert_eq!(ctx.get::<u64>("number"), Some(&3));
# Ok(())
# }
```

Step-returned overrides take precedence in `try_borrow` and `try_borrow_mut`.
The older `get` lookup deliberately ignores override storage and reads shared
fixtures only, as the final two assertions show. The `borrow_ref` and
`borrow_mut` conveniences expose the same guards as `Option`; use the `try_*`
forms when the failure reason matters.

`FixtureBorrowError` distinguishes `NotFound`, `TypeMismatch`,
`AlreadyBorrowed`, and `NotMutable`. `NotMutable` applies when mutable access
is requested for a fixture inserted by shared reference and no step-returned
override is available; conflicting guards for the same fixture produce
`AlreadyBorrowed` instead.

### Migration notes for cucumber-rs users

For migrations from a cucumber `World`, map the concepts as follows:

- **`World` struct:** use one or more `rstest` fixtures.
- **Mutable world during a scenario:** use `&mut FixtureType` in step
  signatures.
- **Optional/intermediate values:** use `Slot<T>` fields in a
  `#[derive(ScenarioState)]` fixture.
- **Global expensive setup:** use a narrowly scoped `#[once]` fixture returning
  shared infrastructure, then derive scenario-local state from it.

### Antipatterns to avoid

- Depending on scenario execution order (for example "Scenario B uses data from
  Scenario A") because test ordering is not guaranteed.
- Putting all mutable test data in a process-global static and mutating it from
  multiple scenarios.
- Using `#[once]` for resources that require deterministic teardown in `Drop`.
- Reusing one giant fixture for unrelated concerns instead of composing smaller
  fixtures.

## Binding tests to scenarios

The `#[scenario]` macro is the entry point that ties a Rust test function to a
scenario defined in a `.feature` file. It accepts eight arguments:

| Argument                 | Purpose                                                                    | Status                                                                                                               |
| ------------------------ | -------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| `path: &str`             | Relative path to the feature file (required).                              | **Implemented**: resolved and parsed at macro-expansion time.                                                        |
| `index: usize`           | Optional zero-based scenario index (defaults to `0`).                      | **Implemented**: selects by position in flattened order (feature-level cases first, then rule-owned cases).          |
| `name: &str`             | Optional scenario title; resolves when unique.                             | **Implemented**: searches feature-level and rule-owned cases; errors when missing and directs duplicates to `index`. |
| `tags: &str`             | Optional tag-expression filter applied at expansion.                       | **Implemented**: filters scenarios and outline example rows; errors when nothing matches.                            |
| `harness: Path`          | Optional harness adapter type implementing `HarnessAdapter + Default`.     | **Implemented**: emits trait-bound assertions and delegates execution when specified.                                |
| `attributes: Path or []` | Optional attribute policy type, or `[]` for callable emission.             | **Implemented**: resolves policy-backed attributes, or emits a plain callable function (see below).                  |
| `libraries: [path, ...]` | Optional list of step-library module paths to search for step definitions. | **Implemented**: adds the listed libraries to the scenario's resolution scope.                                       |
| `skip_unless: Path`      | Optional `fn() -> Result<(), E>` guard (`E: Display`).                     | **Implemented**: records a skip before any step when the guard returns `Err`.                                        |

Tag filters run at macro-expansion time against the union of tags on the
feature, the matched scenario, and—when dealing with `Scenario Outline`—the
`Examples:` block that produced each generated row. Expressions support the
operators `and`, `or`, and `not` (case-insensitive) and respect the precedence
`not` > `and` > `or`; parentheses may be used to override this ordering. Tags
include the leading `@`. Tag names may contain ASCII letters, digits, `_`, `-`,
`:` and `.`, so a filter can name tags such as `@stage:draft` or `@v1.2`. When
the filter is combined with `index` or `name`, the macro emits a compile error
if the selected scenario does not satisfy the expression.

### Scenario Outline case names

Every retained `Examples` row becomes one generated test case. The case is
named after the sanitized value in the row's first column; when the `Examples`
block has a name, that name is prefixed to the column value. rstest reports the
case as `case_<n>_<name>`. For a `#[scenario]` function named `withdrawals`,
these rows run as `withdrawals::case_1_v_10` and
`withdrawals::case_2_overdrafts_150`:

```gherkin
  Scenario Outline: Withdrawals
    When <amount> is withdrawn
    Then the balance is <balance>

    Examples:
      | amount | balance |
      | 10     | 90      |

    Examples: Overdrafts
      | amount | balance |
      | 150    | -50     |
```

A label that would otherwise start with a digit gains a `v_` prefix, a label
that is a Rust keyword gains a trailing underscore, and a label that sanitizes
to nothing becomes `row`. Repeated labels gain `_2`, `_3`, and so on. Labels
are allocated before tag filtering, so a surviving row keeps its descriptive
suffix when `tags = ...` removes other rows; rstest may renumber the `case_<n>`
prefix. A row whose cells are all empty does not generate a case and consumes
no label.

The generated test name is part of the filter syntax and of runner history. An
exact filter that named an anonymous `case_1` must name the new case instead,
and runner history keyed by Rust test names may split an outline into new
entries after the upgrade.

### Scenario Outline display names

A `Scenario Outline` title is a template. For every retained `Examples` row,
`rstest-bdd` renders the title with that row's values, using the same
`<placeholder>` substitution as step text, doc strings, and data-table cells.
The rendered name is the display name recorded in `reporting` scenario records,
passed to harness adapters as `ScenarioMetadata::scenario_name`, and included
in step-failure messages. A title whose only placeholder is in the title, with
no placeholder in any step, still renders per row. An empty cell substitutes
empty text, exactly as it does in step content, and undeclared angle-bracket
text stays literal.

The declaration title remains distinct from the display name:

- `#[scenario(name = "...")]` matches the declaration title, including any
  `<placeholder>` tokens; it does not accept one row's rendered name. A title
  with no placeholders renders unchanged, so selection still uses its
  declaration spelling even when that equals a rendered name.
- `scenarios!` derives a Rust test identifier from the feature file stem and
  the declaration title, sanitized and deduplicated, while the `#[case]` label
  described above names the generated case. Each `Examples` row is one
  `#[case::<label>]` of that test, not a separate function with a per-row
  identifier.

Tag filters apply to whole rows before names are used. If a filter removes an
earlier `Examples` block, later blocks keep their own rows and rendered titles;
names never shift between rows.

### Harness adapter and attribute policy

The `harness` and `attributes` parameters accept Rust type paths pointing to
types that implement `HarnessAdapter` and `AttributePolicy` from the
`rstest-bdd-harness` crate. These enable third-party framework integrations
(per Architectural Decision Record (ADR-0027)) without coupling the core crates
to any specific runtime.

The prelude does not re-export `HarnessAdapter` or `AttributePolicy`. The
facade takes `rstest-bdd-harness` only as a development dependency, so neither
trait is reachable at the `rstest_bdd` crate root, and the prelude adds no name
that the root does not already have. Adapters are selected per scenario rather
than imported for step writing, so import these traits from
`rstest-bdd-harness` or from a first-party adapter crate.

A custom harness that renders panic diagnostics can enable the
`rstest-bdd-harness` crate's opt-in `localization` feature. It exposes the
shared Fluent catalogue and two public items: the
`rstest_bdd_harness::panic_message` renderer and the
`rstest_bdd_harness::localization` module, which provides the embedded
`Localizations` assets, the `language_loader()` constructor, and the
`ScopedLocalization` guard. The `rstest-bdd` runtime re-exports both items at
their existing paths (`rstest_bdd::panic_message` and
`rstest_bdd::localization`), so a harness adapter must not add `rstest-bdd` as
a normal dependency merely to render a panic. Enable the feature in the
adapter's manifest:

```toml
rstest-bdd-harness = { version = "0.7.0", features = ["localization"] }
```

Ordinary harness consumers pay nothing for it: without the feature the harness
builds without the Fluent dependencies and without the embedded catalogue.

Use them in this order of preference:

- Omit both when the default synchronous `StdHarness` path is sufficient.
- For first-party integrations, prefer `harness = ...` on its own and let the
  macro infer the matching default attribute policy.
- Add `attributes = ...` only when overriding the inferred default or
  selecting an attribute policy without harness delegation.
- Treat `runtime = "tokio-current-thread"` as legacy compatibility syntax for
  `scenarios!`, not as the canonical configuration surface.

When `harness` is specified, the generated test body delegates scenario
execution through the harness adapter. The macro wraps the runtime portion of
the test (context setup, step executor loop, skip handler, and user block) in a
`ScenarioRunner` body, constructs a `ScenarioRunRequest` with metadata (feature
path, scenario name, line number, and tags), and calls `HarnessAdapter::run()`.
The harness decides how the body is driven: a harness that owns an async
runtime awaits it, so `async fn` steps run to completion on that runtime, and
any other harness drives it on the current thread. The harness is instantiated
via `<HarnessType as Default>::default()`, so the harness type must implement
both `HarnessAdapter` and `Default`. The built-in `StdHarness` satisfies both
requirements and simply executes the body directly. `StdHarness` behavioural
tests cover three guarantees: metadata remains visible on the request passed to
the harness boundary, the runner closure executes once, and runner panics
propagate unchanged. If a harness cannot initialize its runtime or framework
environment, it returns `HarnessResult::Err(HarnessError::...)`; the generated
test then panics with the concrete error detail because harness initialization
is a fatal infrastructure error in this context.

When `harness` is omitted, the generated code executes steps inline without any
delegation, preserving backward compatibility.

When `attributes` is specified, the macro resolves policy-backed test
attributes. Currently this resolution is path-based:

- `rstest_bdd_harness_tokio::TokioAttributePolicy`, or an imported
  `TokioAttributePolicy`, emits Tokio current-thread test attributes for async
  scenario signatures,
- `rstest_bdd_harness_gpui::GpuiAttributePolicy`, or an imported
  `GpuiAttributePolicy`, emits `#[gpui::test]` for synchronous and async
  scenario signatures, and
- default and unknown policy paths emit the resolved `rstest` attribute and
  nothing else. The root is `rstest` unless the consuming manifest renames the
  dependency, in which case the alias is used.

Imported single-segment recognition only applies to unaliased first-party
names. If the adapter crates are renamed or aliased, or the policy types are
re-exported under different identifiers, use the canonical crate-root path (
`rstest_bdd_harness_tokio::TokioAttributePolicy` or
`rstest_bdd_harness_gpui::GpuiAttributePolicy`); the macro reports a diagnostic
when it cannot recognize the path. See
[the diagnostics section](#harness-and-attribute-policy-diagnostics).

#### Harness and attribute-policy diagnostics

`#[scenario]` and `scenarios!` diagnose six conditions. Five concern a
`harness` or `attributes` path, or a combination of selectors, silently
changing the shape of the generated test; the sixth concerns a consuming
manifest that omits the `rstest` dependency the generated attribute needs.
Every message begins with a stable code, so the code can be searched for and
quoted in a migration guide. The three `W` codes have two channels: on stable
Rust each is a `deprecated` warning whose message begins with the code, and on
nightly Rust each is a native warning. On stable, a build that sets
`-D warnings` or a crate that enables `#![deny(deprecated)]` turns one of those
warnings into a compile error. Native nightly warnings are not lints, so
neither setting escalates them; the opt-out below is a stable measure only. The
three `E` codes are `compile_error!`s on both channels, because each fires only
on a configuration that already fails to compile. The
[developers' guide][developers-guide-policy-diagnostics] documents the
implementation.

The macros can act only on what the tokens prove. A path carries first-party
evidence when three things hold together: the terminal segment is a first-party
adapter type name, the adapter crate's identifier appears anywhere below the
root segment, and the crate is a direct dependency. A custom type such as
`custom::TokioHarness` has no evidence and stays silent, because harness-only
third-party usage is valid.

##### W001: a non-canonical first-party path

Trigger: a `harness` or `attributes` path has first-party evidence but is not
the canonical spelling, so base harness API types were used. For example,
`attributes = alias::rstest_bdd_harness_tokio::TokioAttributePolicy`.

Message, for that example:

> rstest-bdd[W001]: this path was not recognized as the first-party
> `TokioAttributePolicy`, so base harness API types were used. Write
> `rstest_bdd_harness_tokio::TokioAttributePolicy`.

Fix: write the canonical path.

##### W002: a first-party harness without an attribute policy

Trigger: an evidenced harness has no `attributes = ...`, and the canonical
spelling would emit an attribute that the actual expansion does not. In
practice this is the GPUI harness, whose `#[gpui::test]` is unconditional.

Message (GPUI):

> rstest-bdd[W002]: no attribute policy could be inferred from this harness
> path and `#[gpui::test]` was not applied. Write
> `rstest_bdd_harness_gpui::GpuiHarness`, or add
> `attributes = rstest_bdd_harness_gpui::GpuiAttributePolicy` (which restores
> the attribute but leaves warning W001 for the harness path).

Fix: write the canonical harness path, or add
`attributes = rstest_bdd_harness_gpui::GpuiAttributePolicy`. The second fix
restores the attribute but leaves W001 for the harness path.

##### W003: harness and attributes select different frameworks

Trigger: the harness selection and the explicit `attributes` policy name
different frameworks. The explicit `attributes` takes precedence, so the
generated test uses the policy's attributes rather than the harness's.

Message (a Tokio harness with a GPUI policy):

> rstest-bdd[W003]: `harness` selects Tokio, but `attributes` selects GPUI; the
> explicit `attributes` takes precedence. Remove `attributes = ...`, or write
> `attributes = rstest_bdd_harness_tokio::TokioAttributePolicy`.

Fix: remove `attributes = ...`, or write the policy matching the harness. When
the harness path is non-canonical, apply the harness fix as well; the message
then says so.

##### E001: an async scenario has no executor

Trigger: an `async fn` scenario has no executor. `attributes = ...` adds none,
and no `harness` provides one.

Message:

> rstest-bdd[E001]: this `async fn` scenario has no executor:
> `attributes = ...` adds none, and no `harness` provides one. Remove
> `attributes = ...` (async scenarios default to Tokio), write
> `attributes = rstest_bdd_harness_tokio::TokioAttributePolicy`, or add an
> executor attribute such as `#[tokio::test]`.

Fix: remove `attributes = ...` (async scenarios default to Tokio), write
`attributes = rstest_bdd_harness_tokio::TokioAttributePolicy`, or add an
executor attribute such as `#[tokio::test]`. For a third-party policy the
message also says `rstest-bdd cannot read third-party attribute policies`.

##### E002: the runtime alias combined with a harness

Trigger: `scenarios!` combines `runtime = "tokio-current-thread"` with
`harness = ...`. The harness already selects the runtime.

Message:

> rstest-bdd[E002]: `runtime = "tokio-current-thread"` cannot be combined with
> `harness = ...`; the harness already selects the runtime. Remove
> `runtime = ...`.

Fix: remove `runtime = ...`. When the harness path is non-canonical, write the
canonical harness path too.

##### E003: the consumer does not declare `rstest`

Trigger: the consuming manifest does not declare `rstest` as a direct
dependency. Every generated scenario test carries an `rstest` attribute, and
the macro cannot resolve a path for a package Cargo cannot see. A dependency
that is only transitive does not count; `rstest` must be declared in the
consuming crate, usually under `[dev-dependencies]`.

Message:

> rstest-bdd[E003]: generated scenario tests are decorated with `rstest`, but
> `rstest` is not a direct dependency of this crate. Add it to
> `[dev-dependencies]`, for example `rstest = "0.26.1"`.

Fix: add `rstest` to the consuming manifest, for example `rstest = "0.26.1"`
under `[dev-dependencies]`. Renaming the dependency is supported; the generated
attribute uses the alias.

An empty `scenarios!` expansion generates no attribute, so it does not report
this error. An unreadable manifest is reported separately, with the Cargo
cause, rather than being described as a missing dependency.

##### Opting out and known limitations

On stable Rust, the three warnings can be opted out with a module-level
`#[allow(deprecated)]`. The marker is rendered as a sibling item of the
generated test, so a function-level allow cannot reach it. Nightly native
warnings cannot be suppressed. The three `E` codes are compile errors and
cannot be suppressed.

A renamed import such as
`use rstest_bdd_harness_tokio::TokioHarness as MyHarness` leaves no first-party
evidence, so it stays silent. A bare `TokioHarness` that is actually a local
type is indistinguishable from the adapter. A warning emitted through a
`macro_rules!` facade may not be reported by the `deprecated` lint.

Adding `rstest-bdd-harness` as a direct development dependency makes
re-exported paths compile. It is a workaround for compilation, not a fix for
any diagnostic: the finding remains.

Valid configurations stay silent: no selector at all, a third-party harness
without `attributes`, an explicit downgrade such as `harness = TokioHarness`
with `attributes = rstest_bdd_harness::DefaultAttributePolicy`, and the
deprecated alias on its own, whose deprecation warning remains nightly-only.

When `attributes` is omitted, known first-party harnesses infer matching
default attribute policies:

- `rstest_bdd_harness::StdHarness` resolves to rstest-only emission,
- `rstest_bdd_harness_tokio::TokioHarness`, or an imported `TokioHarness`,
  resolves to the Tokio current-thread policy, and
- `rstest_bdd_harness_gpui::GpuiHarness`, or an imported `GpuiHarness`,
  resolves to the GPUI test policy.

If the harness path is not one of those known first-party paths, the macro
falls back to the existing `RuntimeMode` compatibility behaviour. This keeps
the first-party Tokio compatibility path working while leaving third-party
policy resolution explicit about its current limitation: arbitrary user-defined
`AttributePolicy::test_attributes()` implementations are not evaluated during
macro expansion.

In simple terms, attribute selection works like this:

1. If `attributes = ...` is present, that explicit policy wins.
2. Otherwise, if `harness = ...` names `StdHarness`, `TokioHarness`, or
   `GpuiHarness`, the macro uses that harness's first-party default policy.
3. Otherwise, `scenarios!` keeps honouring the legacy
   `runtime = "tokio-current-thread"` compatibility alias when no explicit
   attributes or harness were selected.
4. Otherwise, if the `#[scenario]` function is `async fn`, the macro emits the
   resolved `rstest` attribute and `#[tokio::test(flavor = "current_thread")]`
   (unless the user already supplies a `#[tokio::test]` attribute, in which
   case deduplication suppresses the second copy).
5. If none of those apply, the macro emits the normal synchronous `rstest`
   attribute set.

#### Callable scenarios for doctests

Rustdoc removes `#[test]` items from a doctest crate, and `#[rstest::rstest]`
always emits one. A published `#[scenario]` example therefore cannot be called
by the doctest that loads it. Write `attributes = []` to opt into callable
emission: the macro emits a plain synchronous function with no generated test
attribute, and the doctest can call it by name.

Callable emission is intentionally narrow:

- the function must be synchronous;
- it must take no parameters, so fixtures and harness-supplied function
  parameters are unavailable;
- the selected scenario must not be an outline with `Examples` rows;
- the function must not carry a test attribute or test helper such as
  `#[test]`, `#[tokio::test]`, `#[gpui::test]`, `#[rstest]`, `#[test_case]`,
  `#[case]`, `#[should_panic]`, or `#[ignore]`.

Ordinary attributes such as `#[cfg]` and `#[doc]` are preserved. Conditional
attributes that expand to a test attribute cannot be evaluated during macro
expansion, so avoid them on a callable scenario.

Callable emission is available only on `#[scenario]`. The `scenarios!` macro
accepts an attribute policy path but rejects any attribute list, including
`attributes = []`.

Callable emission still runs the selected scenario through the normal step
executor, reporting guard, and harness adapter. The canonical
[`callable_scenario_example.md`](https://github.com/leynos/rstest-bdd/blob/main/crates/rstest-bdd/src/docs/callable_scenario_example.md)
is included in the `rstest-bdd` crate's documentation under `cfg(doctest)` and
executed by `cargo test --doc`, so the published fence itself is the test. The
[v0.8.0 migration guide][callable-scenario-migration] shows the before and
after forms.

#### Third-party harness adapter cookbook

A separate harness crate is appropriate when a framework needs setup, teardown,
runtime ownership, or typed context that should not become a dependency of the
core `rstest-bdd` crates. A Bevy integration, for example, should live in an
opt-in crate such as `rstest-bdd-harness-bevy` and expose two public types:

- a harness adapter, such as `BevyHarness`, implementing `HarnessAdapter`; and
- an optional attribute policy, such as `BevyAttributePolicy`, implementing
  `AttributePolicy`.

The adapter crate depends on the shared harness contract and on the framework
it integrates. In a real crate, the framework version should match the
application, and that configuration should stay out of `rstest-bdd` itself:

```toml
[package]
name = "rstest-bdd-harness-bevy"
version = "0.6.0"
edition = "2024"

[dependencies]
bevy = { version = "0.14", default-features = false }
rstest-bdd-harness = "0.7.0"

[dev-dependencies]
rstest-bdd = "0.7.0"
rstest-bdd-macros = "0.7.0"
```

The harness type must implement `Default` because generated scenario tests
instantiate it with `<Harness as Default>::default()`. It must also set the
associated `Context` type and run the scenario by passing a concrete context
value into `request.run(context)`. For a Bevy-like harness, that context would
normally be a `bevy::ecs::world::World` or a small wrapper around it:

```rust,no_run
use bevy::ecs::world::World;
use bevy::prelude::Resource;
use rstest_bdd_harness::{HarnessAdapter, HarnessResult, ScenarioRunRequest};

#[derive(Default)]
pub struct BevyHarness;

impl HarnessAdapter for BevyHarness {
    type Context = World;

    fn run<T>(
        &self,
        request: ScenarioRunRequest<'_, Self::Context, T>,
    ) -> HarnessResult<T> {
        let mut world = World::new();

        // Register test-only resources, plugins, or schedules before steps run.
        world.insert_resource(TestClock::default());

        let result = request.run(world);

        // Run framework-specific cleanup here if the framework requires it.
        Ok(result)
    }
}

#[derive(Default, Resource)]
struct TestClock {
    ticks: u64,
}
```

Unit-context harnesses, where `type Context = ()`, should instead call
`request.run_without_context()`. Non-unit context harnesses must call
`request.run(context)`, otherwise step functions cannot borrow the context via
the reserved fixture key. If a step requests the reserved fixture but the
scenario did not run through a context-providing harness, the missing-fixture
error reports `rstest_bdd_harness_context`, the requested context type, the
fixtures that were inserted, and a hint to use a harness-backed scenario.

##### Typed harness-context extractors

Step definitions request the harness context through the parameter type. A step
that only reads the context writes `Harness<T>`; a step that mutates it writes
`HarnessMut<T>`. `Harness<'a, T>` is a `Copy` shared view over `&'a T`, and
`HarnessMut<'a, T>` is an exclusive view over `&'a mut T`. Neither wraps the
adapter: the generated wrapper acquires the same guard it already acquires for
a marker `&T` or `&mut T`, then constructs the view through a sealed trait.
Both types are re-exported from the crate root, and the prelude carries both.

A GPUI-style step reads the harness-provided `TestAppContext` directly:

```rust,no_run
use rstest_bdd::prelude::*;

#[when("I record the GPUI test context")]
fn record_gpui_test_context(
    app: &CounterApp,
    context: Harness<'_, gpui::TestAppContext>,
) {
    let _ = context.test_function_name();
    app.record_gpui_context();
}
```

A step that mutates the context takes it by value and binds it `mut` so it can
call `DerefMut` methods:

```rust,no_run
use rstest_bdd::prelude::*;

#[derive(Debug, Default)]
struct CountingContext {
    counter: usize,
}

#[when("a step increments the harness context")]
fn increment_through_view(mut cx: HarnessMut<'_, CountingContext>) {
    cx.counter += 1;
}
```

The `#[harness_context]` marker remains the alternative spelling. The parameter
name is adapter-specific; the underlying fixture key is fixed:

```rust,no_run
use bevy::ecs::world::World;
use rstest_bdd::prelude::*;

#[given("the world starts empty")]
fn world_starts_empty(#[harness_context] world: &World) {
    assert_eq!(world.entities().len(), 0);
}

#[when("the app spawns one entity")]
fn app_spawns_one_entity(#[harness_context] world: &mut World) {
    world.spawn_empty();
}

#[then("the world contains one entity")]
fn world_contains_one_entity(#[harness_context] world: &World) {
    assert_eq!(world.entities().len(), 1);
}
```

These spellings are accepted. The marker and the two legacy spellings generate
identical wrapper code; an extractor reuses the same guard and adds the view
construction on top of it:

| Spelling                                      | Borrow    | When to use                              |
| --------------------------------------------- | --------- | ---------------------------------------- |
| `Harness<T>` or `Harness<'_, T>`              | shared    | The default for a read-only step.        |
| `HarnessMut<T>` or `HarnessMut<'_, T>`        | exclusive | A step that mutates the harness context. |
| `#[harness_context] ctx: &T` or `&mut T`      | from type | The marker; reads as intent.             |
| `rstest_bdd_harness_context: &T`              | from type | Legacy; the name is unwieldy.            |
| `#[from(rstest_bdd_harness_context)] ctx: &T` | from type | Legacy v0.6.0 code; still supported.     |

*Table 2: Ways to request the harness context in a step definition.*

Recognition is syntactic, because a procedural macro sees tokens rather than
resolved types: the type must be a path whose final segment is exactly
`Harness` or `HarnessMut`, with one context type and at most one outer
lifetime. An alias such as `type Cx<'a> = Harness<'a, Ctx>` and a renamed
import such as `use rstest_bdd::Harness as Cx` are not recognized. Write the
extractor's own type path, or opt the parameter out with `#[from]`.

A bare `#[from]` or `#[from(other_name)]` opts out: the parameter stays on the
ordinary pipeline, so it binds a step-pattern placeholder when the requested
name matches one and is an ordinary fixture otherwise, exactly as `#[from]`
means everywhere else. Use it when a fixture's type is genuinely named
`Harness` or `HarnessMut`. A foreign type that merely looks like an extractor
fails to compile through the sealed `HarnessView` trait, whose diagnostic names
the `#[from(..)]` opt-out.

On a reference type, the reserved-key spellings win over the extractor shape:
`#[harness_context] cx: &app::Harness<u32>`,
`#[from(rstest_bdd_harness_context)] cx: &app::Harness<u32>`, and
`rstest_bdd_harness_context: &app::Harness<u32>` keep their legacy context
meaning. On an owned type whose final segment is `Harness` or `HarnessMut`, the
extractor stage claims the parameter even when a reserved-key spelling is
present, because the macro cannot distinguish an unrelated `app::Harness<u32>`
from `rstest_bdd::Harness<Ctx>`. `#[harness_context]` and
`#[from(rstest_bdd_harness_context)]` on that owned shape are rejected with the
extractor-combination diagnostics, and the parameter-named spelling is an
extractor request that fails the extractor bound for a foreign type. A pre-0.7
owned request keeps working after aliasing the foreign type to a final segment
that is not `Harness` or `HarnessMut` (for example
`type AppHarness = app::Harness<u32>;`), or by taking a
`rstest_bdd::Harness<'_, app::Harness<u32>>` view.

The macro inserts `'_` when the outer lifetime is elided and rewrites nothing
else in the signature. An explicit `'static` outer lifetime is rejected, as is
any non-`'static` lifetime (named or `'_`) inside the context type, because the
stored context is `'static`. Step macros support only sized `T: Any` contexts,
so `Harness<str>`, `Harness<[u8]>`, and trait-object contexts are rejected too.
The parameter names `datatable` and `docstring` stay reserved for those
arguments, and an extractor whose normalized name matches a step-pattern
placeholder is rejected too, so rename it. An unused extractor may be written
`_`, and several may appear in one step.

A step may hold at most one exclusive harness borrow and no shared borrow
alongside it. A signature that asks for more can never run successfully,
because every guard is held until the step returns, so it is now a compile
error:

> conflicting harness-context borrows: `cx` borrows the harness context
> exclusively (`HarnessMut < '_ , Ctx >`) while `context` already borrows it
> shared (`Harness < '_ , Ctx >`); a step may hold one exclusive borrow or any
> number of shared borrows

The diagnostic is spanned at the earliest incompatible parameter and names both
that parameter and the first harness request it conflicts with. The rule
applies to every spelling in the table above.

A step that takes an extractor is an ordinary function, so a unit test can call
it directly. Construct the view from a context value:

```rust,no_run
use rstest_bdd::HarnessMut;

let mut context = CountingContext { counter: 0 };
increment_through_view(HarnessMut::new(&mut context));
assert_eq!(context.counter, 1);
```

`Harness::new(&context)` does the same for a shared view.

The stateful GPUI worked example under
[Stateful GPUI scenarios with durable handles](#stateful-gpui-scenarios-with-durable-handles)
is retained for projects on 0.6.x and uses the legacy
`#[from(rstest_bdd_harness_context)] context: &mut gpui::TestAppContext`
spelling in every step that needs the framework context.

The `#[harness_context]` marker takes no arguments, may appear once per
parameter, and cannot be combined with `#[from]`, `#[datatable]`, or
`#[step_args]`.

The adapter may also publish an attribute policy. This keeps the framework's
native test attribute beside the harness crate instead of teaching the macro
crate about the framework dependency:

```rust,no_run
use rstest_bdd_harness::{AttributePolicy, TestAttribute};

pub struct BevyAttributePolicy;

const BEVY_TEST_ATTRIBUTES: [TestAttribute; 1] = [
    TestAttribute::new("rstest::rstest"),
];

impl AttributePolicy for BevyAttributePolicy {
    fn test_attributes() -> &'static [TestAttribute] {
        &BEVY_TEST_ATTRIBUTES
    }
}
```

At present, custom policy paths are checked for the `AttributePolicy` trait,
but their `test_attributes()` methods are not evaluated by the procedural
macros. Unknown third-party policy paths therefore fall back to the resolved
`rstest` attribute during code generation. The `attributes = ...` configuration
remains useful for the trait check and as a forward-compatible configuration
point. If a framework requires a native test attribute, that attribute should
be added explicitly until the policy resolver supports the adapter crate.

The harness and policy can then be used from scenario tests like any other
macro configuration:

```rust,no_run
use rstest_bdd::prelude::*;
use rstest_bdd_harness_bevy::{BevyAttributePolicy, BevyHarness};

#[scenario(
    path = "tests/features/bevy_world.feature",
    harness = BevyHarness,
    attributes = BevyAttributePolicy,
)]
fn bevy_world_scenario() {}
```

A minimal feature for the example above can stay framework-neutral:

```gherkin
Feature: Bevy world

  Scenario: Spawn an entity
    Given the world starts empty
    When the app spawns one entity
    Then the world contains one entity
```

The compile-checked mirror for this cookbook lives at
`crates/rstest-bdd/tests/fixtures_macros/scenario_third_party_harness_cookbook.rs`.
Maintainers should keep that fixture and the snippets above aligned when the
third-party harness contract changes.

Harness adapters must faithfully propagate the runner's return value inside
`Ok(...)`. For fallible scenarios that return `Result<(), E>`, swallowing
errors would cause tests to pass silently. Use `Err(HarnessError::...)` only
for harness-level infrastructure failures, not for scenario assertion failures.
When migrating pre-ADR-0007 harness code, update `type Context`, the
`ScenarioRunner` constructor signature, and the request execution helper
together: unit-context harnesses (`StdHarness`, `TokioHarness`, and similar
adapters using `Context = ()`) should call `run_without_context()`, while
non-unit context harnesses should use `request.run(context)`.

For complete first-party examples, compare the `examples/tokio-reminders` and
`examples/gpui-counter` crates. They are not third-party templates, but they
show how an adapter crate keeps runtime or framework dependencies outside the
core runtime and macro crates.

### Using the Tokio harness

The `rstest-bdd-harness-tokio` crate provides a ready-made Tokio integration.
It is available as a dev-dependency:

```toml
[dev-dependencies]
rstest-bdd-harness-tokio = "0.7.0"
```

A direct `rstest-bdd-harness` dependency is not required when using
`TokioHarness` through this first-party adapter crate. Add the base harness
crate directly only when implementing a custom harness or importing base API
types such as `HarnessAdapter` or `ScenarioRunRequest`.

Generated asynchronous step wrappers obtain their runtime through the hidden
`rstest_bdd::__rstest_bdd_tokio` bridge. Consequently, a downstream crate does
not need a direct `tokio` dependency solely for generated wrappers; add one
when the crate's own code names Tokio APIs or attributes. The bridge is an
internal generated-code interface and downstream code must not call it directly.

`TokioHarness` can then be used directly in scenarios. For this first-party
adapter, the macro infers `TokioAttributePolicy` from the canonical harness
path when `attributes = ...` is omitted:

```rust,no_run
# use rstest_bdd::prelude::*;
#[scenario(
    path = "tests/features/reminders.feature",
    name = "Scheduling a reminder queues it for later delivery",
    harness = rstest_bdd_harness_tokio::TokioHarness,
)]
fn queues_a_scheduled_reminder() {}
```

Keep explicit `attributes = ...` only for overrides, attributes-only tests, or
unrecognized paths where the default cannot be inferred.

#### Async steps under the Tokio harness

The scenario function stays synchronous, and step definitions may be `async fn`.
`TokioHarness` awaits each async step on its current-thread runtime, so a step
that suspends is resumed until it completes. A step may await a timer, a
channel, a socket, or the `JoinHandle` of a task it spawned:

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

Synchronous and asynchronous steps can be mixed in one scenario. Every step
runs on the same runtime and `LocalSet`, so a task spawned by one step can be
awaited by a later one, and a skip, a panic, or a returned error behaves as it
does in an `async fn` scenario.

The harness guarantees completion of the work a step awaits. It does not wait
for detached tasks. After the scenario body returns, the harness performs a
single `tokio::task::yield_now().await` tick before the runtime is dropped, so
a simple detached task may still finish there; a task that needs further
wake-ups may still be pending when the scenario ends, and is dropped with the
runtime. Await the task's `JoinHandle` in a step when its completion is part of
the scenario.

The same holds for the legacy `runtime = "tokio-current-thread"` argument to
`scenarios!`, which resolves to `TokioHarness`.

### Using the GPUI harness

The `rstest-bdd-harness-gpui` crate provides Graphical Processing User
Interface (GPUI) integration for harness delegation and test attributes. Add it
as a dev-dependency:

```toml
[dev-dependencies]
rstest-bdd-harness-gpui = "0.7.0"
```

The adapter requires `gpui ^0.3.0` and Rust 1.100 or newer. Declare GPUI
alongside the harness with `default-features = false` and
`features = ["test-support"]`, and leave its `stacker` feature disabled so the
legacy `stacksafe` and `proc-macro-error2` crates stay out of the graph. The
[v0.7.0 migration guide][v0-7-0-migration-guide] gives the complete consumer
manifest.

A direct `rstest-bdd-harness` dependency is not required when using
`GpuiHarness` through this first-party adapter crate. Add the base harness
crate directly only when implementing a custom harness or importing base API
types such as `HarnessAdapter` or `ScenarioRunRequest`.

`GpuiHarness` can then be used directly in scenarios. For this first-party
adapter, the macro infers `GpuiAttributePolicy` from the canonical harness path
when `attributes = ...` is omitted:

Fallible `#[scenario]` bodies are consumed behind a unit-returning GPUI test
boundary. An `Err` fails the test by panicking with the fixed message
`scenario returned an error`; the error value is not formatted and need not
implement `Debug`. Std and Tokio scenarios retain their fallible signatures and
propagate results through Rust's native `Termination` support.

```rust,no_run
# use rstest_bdd::prelude::*;
# fn increment_counter() -> Result<(), std::io::Error> { Ok(()) }
#[scenario(
    path = "tests/features/counter.feature",
    name = "Increment a counter and observe GPUI context",
    harness = rstest_bdd_harness_gpui::GpuiHarness,
)]
fn increment_and_observe_gpui_context() -> Result<(), std::io::Error> {
    increment_counter()?;
    Ok(())
}
```

#### GPUI panic diagnostics carry scenario context

When a step running under `GpuiHarness` panics, the harness prepends the
feature path, scenario name, and feature-file line number to the panic message
before re-raising it through `panic::resume_unwind`. The same fields are
emitted as a `tracing::error!` record (`harness_type`, `feature_path`,
`scenario_name`, `scenario_line`) and as a matching `stderr` line, so test
runners that do not collect `tracing` events still surface the scenario name on
failure. This makes a failing GPUI scenario identifiable from the `cargo test`
or `cargo nextest` output without cross-referencing libtest function names
against feature files. For a concrete regression example, see
`crates/rstest-bdd-harness-gpui/tests/scenario_name_in_logs.rs`.

#### Stateful GPUI scenarios with durable handles

> **Note: this workaround is superseded from v0.7.0.**
>
> The thread-local scenario-state pattern below worked around the
> `StepContext::borrow_mut` contract in `rstest-bdd` 0.6.x (selected by
> [ADR-0007][adr-0007]), which prevented
> one step from borrowing two mutable fixtures (such as mutable harness
> context plus mutable world state) at once. From v0.7.0, fixture borrowing
> is guard-based ([ADR-0012][adr-0012]): steps can take `&mut` parameters for
> distinct fixtures — including
> `cx: HarnessMut<'_, gpui::TestAppContext>`
> alongside `world: &mut UiWorld` — and the framework builds a fresh
> `StepContext` for each scenario and drops its owned, scenario-scoped
> cells at the scenario boundary, so no thread-local reset discipline is
> required. Fixtures supplied by `rstest` keep their own scopes, so an
> `#[once]` fixture is still shared as `rstest` defines it. **New code
> should declare ordinary `&mut` fixture parameters instead of the
> pattern below.** The playbook is retained only for projects still on
> 0.6.x; migrate by moving thread-local state into an `rstest` fixture
> and deleting the reset calls.

<!-- -->

> **Which gpui does this playbook target?**
>
> The snippets below and the regression suite at
> `crates/rstest-bdd-harness-gpui/tests/stateful_window.rs` are written
> against the *vendored* gpui under `vendor/gpui`. Downstream crates using
> the *published* `gpui 0.3.0` on crates.io encounter a different test API.
> The four shapes that differ are:
>
> | Operation | Vendored gpui | Published `gpui 0.3.0` |
> | --- | --- | --- |
> | `add_window_view` | one-argument closure; returns `(Entity<T>, VisualTestContext)` | two-argument closure; returns `(Entity<V>, &mut VisualTestContext)` |
> | obtain window handle | `visual_cx.window_handle()` (inherent method on `VisualTestContext`) | `vcx.window_handle()` (same call, but `window_handle` is a `VisualContext` trait method, so add `use gpui::VisualContext;`) |
> | `from_window` | `Option<VisualTestContext>` | `VisualTestContext` |
> | read/update | `Option`/`Result` wrappers | direct `R` |
>
> *Table: Vendored-to-published gpui 0.3.0 API shape differences.*
>
> Adapt call sites when consuming the published crate. The harness itself
> (which only deals in `TestAppContext`) is not affected by this divergence.

#### When to reach for the stateful playbook

Stateful GPUI scenarios are those whose steps share durable resources, such as
a typed view entity and the window that owns it, and need mutable access to the
harness-provided `gpui::TestAppContext` as well. Scenarios that only read the
harness context, or that share state through ordinary
[`rstest`](https://docs.rs/rstest/) fixtures without also borrowing
`TestAppContext` mutably, should keep using plain fixtures and skip this
playbook. The pattern below is needed precisely when a single step must borrow
both `&mut TestAppContext` and shared mutable scenario state, which the v0.6
`StepContext` API cannot express in one borrow.

##### Durable handles versus visual context

`gpui::TestAppContext::add_window_view` creates a test window and returns the
typed view entity plus a visual context. The vendored fork returns
`(Entity<T>, VisualTestContext)` by value; published `gpui 0.3.0` returns
`(Entity<T>, &mut VisualTestContext)`. `Entity<T>` is the typed, durable handle
to the stored view, and `VisualTestContext::window_handle()` returns the
`AnyWindowHandle` that identifies the window itself. Both handles remain valid
across steps. `VisualTestContext`, by contrast, is tied to the `TestAppContext`
it was created against and must not be stored across steps: a later step
receives a fresh `&mut TestAppContext` from the harness. Stateful steps
therefore store `Entity<T>` and `AnyWindowHandle` only, and rebuild a fresh
`VisualTestContext` inside each step that needs visual interaction.

##### Reset protocol

Thread-local scenario state outlives any single scenario, so each scenario must
observe a two-sided reset protocol to prevent handle leakage across serial
scenarios on the same test thread:

- **Reset before assignment.** The first `#[given]` that opens a window
  resets the thread-local state before storing fresh handles. This makes a
  reused thread observe a clean slate even if the previous scenario aborted in
  a way that bypassed unwinding.
- **Reset after teardown.** A `Drop`-based fixture guard runs at scenario
  exit. Threading the guard through a `#[fixture]` ensures the reset runs on
  every unwind path: success, assertion failure, and panic alike.

Neither half is redundant. The constructor-side reset on the
`scenario_state_cleanup` fixture covers the case where a previous scenario
short-circuited (for example through `skip!`) or panicked in a way that
suppressed `Drop`. The `Drop` reset covers the symmetric case where the
*current* scenario panics and the next scenario's fixture is not yet
constructed when teardown happens. Deleting either call is a correctness
regression: the regression suite at
`crates/rstest-bdd-harness-gpui/tests/stateful_window.rs` asserts
`stale_window_count == 0` after the constructor-side reset to make the ordering
observable, and the second scenario in `tests/features/stateful_window.feature`
("Opening a second GPUI window starts from reset state") fails if the `Drop`
reset is removed.

Each `#[scenario]` that participates in this protocol must carry `#[serial]`
from the [`serial_test`](https://docs.rs/serial_test/) crate. GPUI scenarios
share a process-wide `TestAppContext` slot, and the thread-local reset protocol
assumes sequential execution; running stateful GPUI scenarios in parallel
breaks both invariants.

See
[test-runner parallelism and scenario state](#test-runner-parallelism-and-scenario-state)
for the full `#[serial]`, cargo-nextest, `#[file_serial]`, and nextest
test-group matrix.

#### Worked example

The scenario-state and vendored call-site snippets below mirror the regression
suite at `crates/rstest-bdd-harness-gpui/tests/stateful_window.rs`. Treat that
file as the executable reference: if a snippet here drifts from the suite, the
suite wins and this section should be updated to match. The suite exercises
these steps through the legacy `#[from(rstest_bdd_harness_context)]` spelling,
which the snippets below also use. The typed extractor spelling documented under
[Typed harness-context extractors](#typed-harness-context-extractors)
generates the same wrapper and is the recommended form for new code. Projects
consuming published `gpui 0.3.0` should use the parallel
[published call-site variants](#published-gpui-030-stateful-step-variants)
instead.

The first snippet declares the scenario-state container, the two reset helpers,
the `Drop`-based cleanup type, and the two `#[scenario]` functions that bind to
the feature file. Each scenario carries `#[serial]` and pulls in the
`scenario_state_cleanup` fixture so its constructor-side reset runs before any
step:

```rust,no_run
# use rstest::fixture;
# use rstest_bdd::prelude::*;
# use serial_test::serial;
# use std::cell::RefCell;
#[derive(Clone, Debug, Default)]
struct CounterView {
    value: usize,
}

#[derive(Clone, Debug, Default)]
struct ScenarioState {
    entity: Option<gpui::Entity<CounterView>>,
    window: Option<gpui::AnyWindowHandle>,
    opened_window_count: usize,
}

thread_local! {
    static SCENARIO_STATE: RefCell<ScenarioState> =
        RefCell::new(ScenarioState::default());
}

fn reset_state_before_assignment() {
    // Reset before assigning the next scenario's handles so a reused
    // serial test thread cannot observe handles left by a failed or
    // skipped scenario.
    reset_state_after_scenario();
}

fn reset_state_after_scenario() {
    SCENARIO_STATE.with(|state| *state.borrow_mut() = ScenarioState::default());
}

#[derive(Clone, Debug)]
struct ScenarioStateCleanup;

impl Drop for ScenarioStateCleanup {
    fn drop(&mut self) {
        reset_state_after_scenario();
    }
}

#[fixture]
fn scenario_state_cleanup() -> ScenarioStateCleanup {
    reset_state_before_assignment();
    ScenarioStateCleanup
}

#[scenario(
    path = "tests/features/stateful_window.feature",
    name = "Reconstruct visual context from durable handles",
    harness = rstest_bdd_harness_gpui::GpuiHarness,
)]
#[serial]
fn scenario_reconstructs_visual_context_from_durable_handles(
    #[from(scenario_state_cleanup)] _cleanup: ScenarioStateCleanup,
) {
}

#[scenario(
    path = "tests/features/stateful_window.feature",
    name = "Opening a second GPUI window starts from reset state",
    harness = rstest_bdd_harness_gpui::GpuiHarness,
)]
#[serial]
fn scenario_opening_second_window_starts_from_reset_state(
    #[from(scenario_state_cleanup)] _cleanup: ScenarioStateCleanup,
) {
}
```

The second snippet shows the `#[given]` that opens a fresh window. It
defensively re-runs the reset before storing handles and observes the
`stale_window_count` invariant that the regression suite encodes:

```rust,no_run
# use rstest_bdd::prelude::*;
# fn reset_state_before_assignment() {}
# fn with_state<R>(_: impl FnOnce(&mut ()) -> R) -> R { unimplemented!() }
#[given("a fresh GPUI window is opened")]
fn fresh_gpui_window_is_opened(
    #[from(rstest_bdd_harness_context)] context: &mut gpui::TestAppContext,
) {
    let stale_window_count = with_state(|state| usize::from(state.window.is_some()));
    reset_state_before_assignment();

    let (entity, visual_context) =
        context.add_window_view(|_context| CounterView::default());
    let window = visual_context.window_handle();

    with_state(|state| {
        state.entity = Some(entity);
        state.window = Some(window);
        state.opened_window_count = context.windows().len();
    });

    assert_eq!(
        stale_window_count, 0,
        "reset-before-assignment should remove stale scenario state"
    );
}
```

The third snippet shows a `#[when]` and a `#[then]` step that rebuild
`VisualTestContext` from the stored window handle plus the harness-provided
`TestAppContext`. `VisualTestContext::from_window` returns
`Option<VisualTestContext>` because the window handle and the borrowed context
must come from the same `TestAppContext`; the `let … else { panic!(…) }` shape
is appropriate here because a `None` value means an invariant of the playbook
has been violated, not a legitimate test outcome. This form also passes the
repository's pedantic lint profile:

```rust,no_run
# use rstest_bdd::prelude::*;
# fn current_handles() -> (gpui::Entity<()>, gpui::AnyWindowHandle) { unimplemented!() }
#[when("the view is updated through a reconstructed visual context")]
fn view_is_updated_through_reconstructed_visual_context(
    #[from(rstest_bdd_harness_context)] context: &mut gpui::TestAppContext,
) {
    let (entity, window) = current_handles();
    let Some(mut visual_context) = gpui::VisualTestContext::from_window(window, &mut *context) else {
        panic!("stored window handle should reconstruct visual context");
    };
    assert_eq!(
        visual_context.update_entity(entity, |view| view.value += 1),
        Ok(())
    );
}

#[then("the durable handles still identify the updated view")]
fn durable_handles_identify_the_updated_view(
    #[from(rstest_bdd_harness_context)] context: &mut gpui::TestAppContext,
) {
    let (entity, window) = current_handles();
    let Some(visual_context) = gpui::VisualTestContext::from_window(window, &mut *context) else {
        panic!("stored window handle should reconstruct visual context");
    };

    assert_eq!(
        visual_context.read_entity(entity, |view| view.value),
        Some(1)
    );
}
```

The error shape is consistent across all three snippets: surfaces of
infrastructure invariants (handle reconstruction, fixture-stored handles)
panic, and step-level domain assertions use `assert_eq!`. Steps that need to
distinguish a legitimate failure mode from a programming invariant should return
`StepResult<()>` and propagate the failure with `?`; mixing
panic-on-invariant-violation `let … else { panic!(…) }` branches and
`StepResult` within the same playbook reads ambiguously, so pick one shape per
scenario.

### Published gpui 0.3.0 stateful step variants

Projects that depend on `gpui = "0.3.0"` from crates.io can reuse the
scenario-state container, reset helpers, cleanup fixture, and scenario
functions above unchanged. Replace the vendored `#[given]`, `#[when]`, and
`#[then]` call sites with the variants below. The published methods used here
come from the `AppContext` and `VisualContext` traits, so both traits must be
in scope. Anonymous imports keep their names from colliding with application
types. Projects still on the v0.6.x harness, which requires `gpui 0.2.2`,
should use the
[GPUI 0.2.2 variants for v0.6.1](https://github.com/leynos/rstest-bdd/blob/v0.6.1/docs/users-guide.md#published-gpui-022-stateful-step-variants).

The published `#[given]` passes the window and view context to the view
constructor. `add_window_view` binds `visual_context` as
`&mut VisualTestContext`; copy the window handle before storing only the
durable handles:

```rust,ignore
use gpui::{AppContext as _, VisualContext as _};
use rstest_bdd::prelude::*;

#[given("a fresh GPUI window is opened")]
fn fresh_gpui_window_is_opened(
    #[from(rstest_bdd_harness_context)] context: &mut gpui::TestAppContext,
) {
    let stale_window_count = with_state(|state| usize::from(state.window.is_some()));
    reset_state_before_assignment();

    let (entity, visual_context) =
        context.add_window_view(|_window, view_cx| CounterView::new(view_cx));
    let window = visual_context.window_handle();

    with_state(|state| {
        state.entity = Some(entity);
        state.window = Some(window);
        state.opened_window_count = context.windows().len();
    });

    assert_eq!(
        stale_window_count, 0,
        "reset-before-assignment should remove stale scenario state"
    );
}
```

The published reconstruction constructor returns `VisualTestContext` by value.
Its entity methods take the entity by reference: `update_entity`'s callback
receives `&mut Context<T>` as its second argument, whereas `read_entity`'s
callback receives `&App`. Their `AppContext::Result<R>` alias is `R`, so
assertions compare the returned values directly rather than unwrapping `Option`
or `Result`. Unlike the vendored helper, the published helper clones the stored
entity because published `Entity<T>` is `Clone`, not `Copy`:

```rust,ignore
use gpui::AppContext as _;
use rstest_bdd::prelude::*;

fn current_handles() -> (gpui::Entity<CounterView>, gpui::AnyWindowHandle) {
    with_state(|state| {
        let Some(entity) = state.entity.clone() else {
            panic!("scenario should have stored an entity handle");
        };
        let Some(window) = state.window else {
            panic!("scenario should have stored a window handle");
        };
        (entity, window)
    })
}

#[when("the view is updated through a reconstructed visual context")]
fn view_is_updated_through_reconstructed_visual_context(
    #[from(rstest_bdd_harness_context)] context: &mut gpui::TestAppContext,
) {
    let (entity, window) = current_handles();
    let mut visual_context = gpui::VisualTestContext::from_window(window, &mut *context);
    visual_context.update_entity(&entity, |view, _view_cx| view.value += 1);
}

#[then("the durable handles still identify the updated view")]
fn durable_handles_identify_the_updated_view(
    #[from(rstest_bdd_harness_context)] context: &mut gpui::TestAppContext,
) {
    let (entity, window) = current_handles();
    let visual_context = gpui::VisualTestContext::from_window(window, &mut *context);

    assert_eq!(
        visual_context.read_entity(&entity, |view, _app| view.value),
        1
    );
}
```

These blocks use `rust,ignore` because this repository's doctest dependency is
the vendored gpui shim. They reproduce the published `gpui 0.3.0` signatures;
replace `CounterView::new` with the downstream view's constructor when copying
the pattern.

### Fixture key versus parameter name

Steps request the harness context through a typed extractor
(`Harness<T>`/`HarnessMut<T>`), the `#[harness_context]` marker, or one of the
legacy spellings, and every spelling resolves to the *reserved fixture key*
`rstest_bdd_harness_context`. The key is part of the public contract: every
first-party adapter (Tokio, GPUI, and any future harness) injects its typed
context through the same key, so step authors can rely on it across adapters.
The *parameter name* used on the receiving side (`context`, `cx`, or `world` in
the snippets above and in the regression suite) is adapter-agnostic and chosen
by the step author for readability. An extractor names the key in its type; a
`#[from(rstest_bdd_harness_context)]` attribute names it explicitly. Either
way, do not let parameter naming convince a reader the binding name is part of
the contract.

### Troubleshooting a missing harness context

A step that requests the harness context fails when the scenario does not
provide an `rstest_bdd_harness_context` fixture — for example, because it did
not run through a harness that supplies the requested context type and calls
`request.run(context)`. The generated wrapper reports:

> Missing fixture 'rstest_bdd_harness_context' of type
> 'Harness<'_, CountingContext>' for step function '…'

Pre-validation reports the missing key and, under
`Requested fixture information`, the same typed requirement:

> Step '…' (defined at …) requires fixtures rstest_bdd_harness_context, but
> the following are missing: rstest_bdd_harness_context. Requested fixture
> information: rstest_bdd_harness_context: Harness<'_, CountingContext>. …
> Select a harness-backed scenario so rstest_bdd_harness_context is inserted.

Both messages still name the reserved key, even when the step asked through
`Harness<T>`, and both report the extractor type recorded for the parameter
(`Harness<'_, T>`): the wrapper names it inline, and pre-validation pairs the
key with it as `name: type`, so the message points back to the step's own
signature. The usual fix is to bind the scenario to a harness that provides a
context of the requested type and runs the scenario through
`request.run(context)`. A scenario can instead bind an owned fixture of the
requested type under the reserved key: the scenario inserts it under
`rstest_bdd_harness_context`, and the generated wrapper borrows it. Using a
harness adapter remains the recommended route. `docs/known-issues.md` tracks
the wording as a residual.

### Where to read more

- [rstest-bdd design][rstest-bdd-design] §2.7.6.1 and §2.7.6.2 explain
  why the workaround took this shape under the 0.6.x borrow contract.
- [ADR-0012][adr-0012] records the v0.7.0 guard-based borrowing redesign that
  supersedes the thread-local approach.
- [ADR-0041][adr-0041] records the typed harness-context extractor decision,
  the syntactic recognition rule, and the verified borrow-compatibility kernel.
- `crates/rstest-bdd-harness-gpui/tests/stateful_window.rs` is the
  executable reference suite. Read it to confirm that the snippet here still
  matches the regression coverage.
- `crates/rstest-bdd-harness-gpui/tests/features/stateful_window.feature`
  shows the Gherkin shape the suite binds to.
- The v0.6.0 migration guide's [Migrate a stateful GPUI
  test][gpui-migration] subsection (inside "Adopt GPUI harness configuration")
  walks readers through moving an existing scenario to the playbook.
- Design-document §2.7.6.6 documents the feature-file rebuild-invalidation
  mechanism (`.feature`-only edits recompile the scenario binary).
- Design-document §2.7.6.7 documents the full cargo test versus nextest matrix
  for `#[serial]` and thread-local state.

### Pedantic lint profile

The snippets above are the lint-clean form used by the regression suite. The
full Whitaker suite run by `make lint` includes `no_unwrap_or_else_panic`, so
`unwrap_or_else(|| panic!(…))` is rejected even when it encodes an
infrastructure invariant. The workspace also denies `clippy::expect_used` and
`clippy::unwrap_used`, so `.expect(...)` and `.unwrap()` are not acceptable
replacements.

Clippy's `allow-expect-in-tests` escape hatch does not rescue these snippets.
It is not enabled in this workspace, and step functions and their helpers are
ordinary functions rather than `#[test]` functions, so Clippy does not treat
them as test code even when they live in a `tests/` binary. Downstream projects
that do enable the option inherit the same constraint for their step
definitions.

Use `let … else { panic!(…) }` with a fresh binding name:

```rust,no_run
# fn current_handles() -> Option<gpui::AnyWindowHandle> { unimplemented!() }
let Some(window) = current_handles() else {
    panic!("scenario should have stored a window handle");
};
```

Under Whitaker's `shadow_reuse` lint, avoid re-using the same name for a
trimmed or borrowed binding. For example, prefer a fresh guard name such as
`world_guard` over shadowing `world`. The full Whitaker suite is adopted as the
current `make lint` gate; [ADR-0013][adr-0013] records the current
compatibility contract.

### Bulk-migration cookbook

When migrating a large test suite, factor the whole durable-handle **step
library** — the `#[given]`/`#[when]`/`#[then]` steps together with the state
scaffolding — into one shared module per consuming crate, rather than copying
it into every test file. Under the v0.7 model, keep that shared module focused
on step definitions and fixture constructors. The framework builds a fresh
`StepContext` for each scenario and drops its owned, scenario-scoped cells at
the scenario boundary, while ADR-0012's guard-based borrowing permits
concurrent guards for distinct mutable fixtures. Framework-owned scenario state
therefore needs neither `ScenarioStore<T>` nor a cleanup-guard fixture macro.
Fixtures supplied by `rstest` keep their own scopes, so an `#[once]` fixture is
still shared as `rstest` defines it.

#### Why one shared module works

Steps register globally at binary link time through the
[`inventory`](https://docs.rs/inventory/) crate, so every step compiled into a
test binary is discoverable by every scenario in that binary, whatever module
defined it. Placing the steps in a module that each binding file compiles in
(through a `#[path]` include) therefore makes one library serve many scenarios
across many feature files. Each integration-test file is its own binary with
its own registry, so the same step text in two binaries never collides.

Keep the shared module in the `tests/common/` **subdirectory** form
(`tests/common/<name>.rs`), not `tests/<name>.rs`: Cargo compiles files placed
directly under `tests/` as their own test binaries, but treats files in a
subdirectory as ordinary modules. Mark every item a binding file references as
`pub`, because a `#[path]`-included module is a real module boundary — the
single-file worked example above never needed this.

#### Layout

```text
tests/
  common/
    ledger_steps.rs   # shared: state scaffolding + fixture + given/when/then
  features/
    first.feature
    second.feature
  first_bdd.rs        # #[path] include + one #[scenario]; no steps here
  second_bdd.rs
```

#### Binding a scenario

Each binding file includes the shared library and binds a `#[scenario]` with no
steps of its own. Bind the shared fixture with a module-qualified
`#[from(...)]` path so its provenance stays visible at the binding site:

```rust,no_run
#[path = "common/ledger_steps.rs"]
mod ledger_steps;

use rstest_bdd::prelude::*;

#[scenario(
    path = "tests/features/first.feature",
    name = "First scenario reuses the shared step library",
)]
fn first(
    #[from(ledger_steps::ledger_state)] _state: ledger_steps::LedgerState,
) {
}
```

The shared module keeps durable scenario state in a regular `rstest` fixture
backed by `Slot<T>` — the clean shape recommended when steps do not also need
mutable harness context — and defines the `#[given]`/`#[when]`/`#[then]` steps
once. This keeps the library in one place, avoids copy-paste drift, and makes a
consuming crate's growth cost one binding file per scenario rather than a fresh
copy of the helpers.

The executable reference for this shape lives at
`crates/rstest-bdd/tests/bulk_migration_cookbook_a.rs` and `_b.rs`, both sharing
`crates/rstest-bdd/tests/common/bulk_migration_steps.rs`; the compile-checked
mirror is the trybuild fixture
`crates/rstest-bdd/tests/fixtures_macros/scenario_bulk_migration_cookbook.rs`.
If a snippet here drifts from those, the suite wins.

#### Applying it to stateful GPUI scenarios

Under v0.7, the shared GPUI module defines a regular scenario fixture whose
world value stores durable `Entity<T>` and `AnyWindowHandle` handles, together
with the crate's `#[given]`/`#[when]`/`#[then]` steps. A step that needs both
sources of mutable state requests distinct fixture parameters, for example
`cx: HarnessMut<'_, gpui::TestAppContext>` and `world: &mut UiWorld`.
Guard-based borrowing permits both parameters to coexist, and the framework
creates and drops the fixture at the scenario boundary on success, failure, and
skip. No thread-local state, reset helper, or cleanup fixture is required.

The durable-handle details remain the same: store `Entity<T>` and
`AnyWindowHandle`, then rebuild `VisualTestContext` inside the step that needs
it. The executable GPUI reference is
`crates/rstest-bdd-harness-gpui/tests/stateful_window.rs`.

**Historical v0.6.x context:** the earlier worked example used thread-local
state, explicit reset helpers, and a `Drop` cleanup guard because its
`StepContext` could not hold both mutable borrows. That compatibility pattern
is retained above for projects still on v0.6.x, but it is not the v0.7 model.

Those GPUI snippets are written against the *vendored* gpui. Adopters on the
published `gpui 0.3.0` — the audience migrating real suites — should adapt them
using the vendored-to-published mapping table above (under "Durable handles
versus visual context").

Editing only a `.feature` file triggers a rebuild of the scenario binary (see
[Feature file rebuild invalidation](#feature-file-rebuild-invalidation)), so no
`touch` or `cargo clean` workaround is needed after changing feature text.

### Test-runner parallelism and scenario state

Historical v0.6.x scenarios that use thread-local state and the reset/cleanup
protocol need different serialization tools depending on the test runner. The
`#[serial]` attribute from the [`serial_test`](https://docs.rs/serial_test/)
crate is required for `cargo test` compatibility, even though cargo-nextest
runs each test in a separate operating-system process. The v0.7
framework-managed lifecycle for ordinary scenario fixtures does not require
serialization solely for cleanup. A suite with a separate process-wide GPUI
constraint still needs runner-appropriate cross-process exclusion independently
of the fixture lifecycle.

| Runner                     | `#[serial]` effect         | Cross-process exclusivity      |
| -------------------------- | -------------------------- | ------------------------------ |
| `cargo test`               | In-process mutex; required | Not provided by `#[serial]`    |
| nextest (process-per-test) | Redundant-but-harmless     | `#[file_serial]` or test-group |

*Table: `#[serial]` behaviour by test runner.*

Under `cargo test`, all tests in one integration-test binary run in a single
process using multiple threads. `#[serial]` serializes tests that carry the
same key, or all unkeyed `#[serial]` tests together, with an in-process mutex.
Historical v0.6.x GPUI scenarios therefore keep `#[serial]` so the reset
protocol is respected when the suite runs without nextest.

Under cargo-nextest (`cargo nextest run`, which this repository's `make test`
target uses), each test is run in its own process. The `#[serial]` mutex is not
contended across process boundaries, so the annotation is
redundant-but-harmless for nextest runs. Keep it for the v0.6.x compatibility
pattern under `cargo test`; do not remove it just because nextest already
isolates per-process thread-local state. The design rationale is recorded in
[design-document §2.7.6.7][design-runner-parallelism], and the maintainer
convention is summarized in [the developer guide][developer-serial-nextest].

When separate test processes or separate test binaries must not overlap, use a
cross-process mechanism instead of `#[serial]`. cargo-nextest
[test-groups][nextest-test-groups] define logical mutexes across the whole
nextest run. This example makes any test whose name contains `stateful_gpui::`
run one at a time:

```toml
[test-groups]
stateful-gpui = { max-threads = 1 }

[[profile.default.overrides]]
filter = 'test(stateful_gpui::)'
test-group = 'stateful-gpui'
```

Test-groups are available in cargo-nextest 0.9.48 and later. They apply only to
nextest scheduling; they do not change `cargo test` behaviour.

The `serial_test` crate also provides `#[file_serial]`, which uses a file lock
instead of the in-process mutex. Enable the crate's `file_locks` feature before
using it:

```toml
[dev-dependencies]
serial_test = { version = "2", features = ["file_locks"] }
```

The `file_locks` feature is available in the 2.x `serial_test` line used by
this example.

```rust,no_run

# use serial_test::file_serial;
#[test]
#[file_serial(stateful_gpui)]
fn opens_shared_gpui_resource() {
    // Exercise the shared resource.
}
```

`#[file_serial]` defaults to a lock file under the operating system's temporary
directory, and supports explicit `path` and key arguments. It does not mutually
exclude tests annotated with `#[serial]`; the two attributes use different lock
mechanisms. Use one cross-process convention consistently for tests that must
exclude one another.

[gpui-migration]:
v0-6-0-migration-guide.md#migrate-a-stateful-gpui-test

### Skipping scenarios

Steps or hooks may call `rstest_bdd::skip!` to stop executing the remaining
steps. The macro records a `Skipped` outcome and short-circuits the scenario so
the generated test returns before evaluating the annotated function body. Invoke
`skip!()` with no arguments to record a skipped outcome without a message.
Pass an optional string to describe the reason, and use the standard `format!`
syntax to interpolate values when needed. Set the `RSTEST_BDD_FAIL_ON_SKIPPED`
environment variable to `1`, or call
`rstest_bdd::config::set_fail_on_skipped(true)`, to escalate skipped scenarios
into test failures unless the feature, the scenario, or the `Examples:` block
that produced the row carries an `@allow_skipped` tag. Tags recorded for an
outline row are the union of the feature, the owning `Rule:` (for a rule-owned
scenario), the scenario, and that row's `Examples:` block; sibling rules and
blocks contribute nothing to each other's rows.

`skip!` records the skip by raising a panic payload that the generated wrapper
catches. A build that cannot unwind—a test profile compiled with
`panic = "abort"`, or the Cranelift backend shipped by rustup—aborts the test
process instead of recording the skip. A failing step still fails in those
builds; skipping is the one path that needs unwinding in order to succeed. Use
one of the non-unwinding routes below for those builds.

The macro captures the current execution scope internally, so helper functions
may freely call `skip!` as long as they eventually run within a step or hook.
When code outside that context—for example, a unit test or module
initialization routine—invokes the macro, it panics with the message
`rstest_bdd::skip! may only be used inside a step or hook generated by rstest-bdd`.
Each scope tracks the thread that entered it; issuing a skip from another
thread panics with
`rstest_bdd::skip! may only run on the thread executing the step ...`. Keep
skip requests on the thread that executes steps, so the runner can intercept
the panic payload.

```rust,no_run
# use rstest_bdd as bdd;
# use rstest_bdd::prelude::*;

#[given("a dependent service is unavailable")]
fn service_unavailable() {
    bdd::skip!("service still provisioning");
}

#[given("a maintenance window is scheduled")]
fn maintenance_window() {
    let component = "billing";
    bdd::skip!(
        "{component} maintenance in progress",
        component = component,
    );
}

#[scenario(path = "features/unhappy_path.feature")]
fn resilience_test() {
    panic!("scenario body is skipped");
}
```

When `fail_on_skipped` is enabled, apply `@allow_skipped` to the feature, the
scenario, or the `Examples:` block whose rows may skip, to document that the
skip is expected:

```gherkin
@allow_skipped
Scenario: Behaviour pending external contract
  Given a dependent service is unavailable
```

For an outline, place the tag on the `Examples:` block whose rows may skip. The
sibling block keeps its own policy:

```gherkin
Scenario Outline: Check <provider>
  Given the <provider> integration is unavailable

  @optional @allow_skipped
  Examples: Optional providers
    | provider |
    | preview  |

  @required
  Examples: Required providers
    | provider |
    | stable   |
```

Before the per-row policy existed, an `@allow_skipped` tag on an `Examples:`
block had no effect: with fail-on-skipped enabled, those rows were reported as
skipped and forced the run to fail. Tagged rows now pass. Remove the tag from
the block to keep those rows failing; a feature, owning `Rule:`, or scenario
`@allow_skipped` tag still permits every row.

#### Skipping without unwinding

Two routes record a skip without raising a panic. Both honour `fail_on_skipped`
and `@allow_skipped` exactly as `skip!` does: a skip without `@allow_skipped`
fails the test when `fail_on_skipped` is enabled, and its report carries the
same `forced_failure` flag.

A precondition decides before any step runs. Pass a path to a
`fn() -> Result<(), E>` with `E: Display` through `skip_unless`; an `Err`
records the scenario as skipped, using the error's `Display` text as the
reason, and the generated test enters no step. `Ok(())` proceeds normally. This
suits a credentials or environment gate:

```rust,no_run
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

The predicate runs once per generated test, so each row of a scenario outline
decides independently. It takes no fixtures and is evaluated before the
generated fixture prelude, so a rejected predicate records a skip even when a
fixture would return an error; a passing predicate leaves the fixture error to
propagate. An outer `rstest` attribute may still prepare its own arguments
before the test body runs. A gate that needs fixture state should decide inside
a step and use the returned-skip route instead. When the scenario delegates to
a harness adapter, the predicate runs before the adapter is constructed, so a
rejected scenario never initializes the harness.

A fallible step decides partway through execution. A step declared to return
`StepResult<T>` may return `rstest_bdd::skipped("reason")`; the generated
wrapper recognizes `StepError::Skipped` and stops the scenario without a panic:

```rust,no_run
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

`skip!` remains the more ergonomic choice wherever unwinding is available,
because it also works from nested helper functions whose own return type cannot
carry the marker. Under `panic = "abort"` and Cranelift, use the two routes
above: `skip!` cannot record a skip there, and the process aborts instead.
Before this release, an `@allow_skipped` tag on an `Examples:` block had no
effect, so a tagged row that skipped still failed under `fail_on_skipped`.
Tagged rows now pass. Remove the tag from the block to keep those rows failing;
a feature or scenario `@allow_skipped` tag still permits every row.

To record the step definitions bypassed by a skip, build a `BypassedScenario`
descriptor and pass the bypassed steps to `record_bypassed_steps`:

```rust,no_run
use rstest_bdd::{record_bypassed_steps, BypassedScenario, StepKeyword};

let tags = vec![String::from("@allow_skipped")];
let scenario = BypassedScenario::new(
    "features/unhappy_path.feature",
    "Behaviour pending external contract",
    12,
)
.with_tags(&tags)
.with_reason(Some("service still provisioning"));
record_bypassed_steps(
    scenario,
    [(StepKeyword::Given, "a dependent service is unavailable")],
);
```

`with_tags` and `with_reason` are optional. Recording is a no-op when the
`diagnostics` feature is disabled.

### Asserting skipped outcomes

Tests that exercise skip-heavy flows no longer need to match on enums to verify
that a step or scenario stopped executing. Use
`rstest_bdd::assert_step_skipped!` to unwrap a `StepExecution::Skipped`
outcome, optionally constraining its message, and
`rstest_bdd::assert_scenario_skipped!` to inspect
[`ScenarioStatus`][scenario-status] records. Both macros accept
`message_absent = true` to assert that no message was provided and substring
matching to confirm that a message contains the expected reason.

```rust,no_run
use rstest_bdd::{assert_scenario_skipped, assert_step_skipped, StepExecution};
use rstest_bdd::reporting::{ScenarioMetadata, ScenarioRecord, ScenarioStatus, SkippedScenario};

let outcome = StepExecution::skipped(Some("maintenance pending".into()));
let message = assert_step_skipped!(outcome, message = "maintenance");
assert_eq!(message, Some("maintenance pending".into()));

let metadata = ScenarioMetadata::new(
    "features/unhappy.feature",
    "pending work",
    12,
    vec!["@allow_skipped".into()],
);
let record = ScenarioRecord::from_metadata(
    metadata,
    ScenarioStatus::Skipped(SkippedScenario::new(None, true, false)),
);
let details = assert_scenario_skipped!(
    record.status(),
    message_absent = true,
    allow_skipped = true,
    forced_failure = false,
);
assert!(details.allow_skipped());
```

## Running a plan without the Gherkin frontend

Everything above reaches a scenario through a `.feature` file. The
`rstest_bdd::runner` module is the other half of that arrangement: it executes
a scenario the caller has already parsed, and it knows nothing about Gherkin,
Markdown, or `.feature` files. It supports a custom frontend — Markdown
checklists, a bespoke DSL, generated cases — while keeping the step
definitions, skip policy, and reporting semantics already in place. The
feasibility work and its constraints are recorded in
[ADR-0018][adr-0018-parser-neutral-runtime].

A run is two values. `ScenarioPlan` describes what to execute, and a runner
turns it into a `ScenarioOutcome`:

```rust,no_run
use rstest_bdd::{
    StepContext, StepKeyword,
    runner::{ScenarioPlanBuilder, ScenarioScope, run_scenario},
};

let plan = ScenarioPlanBuilder::new("Add two numbers", "notes/arithmetic.md")
    .at_line(42)
    .step_at(StepKeyword::Given, "a calculator", 43)
    .step_at(StepKeyword::When, "I add two numbers", 44)
    .step_at(StepKeyword::Then, "the total is correct", 45)
    .build();

let mut context = StepContext::default();
let outcome = run_scenario(&plan, ScenarioScope::new(&mut context));
```

The steps are looked up in the same inventory the Gherkin macros register into,
so a plan runs ordinary `#[given]`/`#[when]`/`#[then]` definitions;
`StepInvocation` also carries an optional docstring and data table. `source` is
whatever identifier the frontend supplies — it is a path to the runner, not a
filesystem path it will open. Each step keeps the path, line, and optional
column it was given, and the plan's own scenario line travels with the outcome,
so a result can be reported against the frontend's document rather than against
a `.feature` file that never existed.

### Reading the outcome

`ScenarioOutcome` is the whole result of the run: a `ScenarioStatus`, one
`StepOutcome` per planned invocation in plan order, and, when the run stopped
early, a `ScenarioSkip` or a `ScenarioFailure`. Steps after a terminal one are
recorded as bypassed rather than dropped, so a frontend's report is built by
walking `steps()` and can show what did not run:

```rust,no_run
# use rstest_bdd::runner::{ScenarioOutcome, ScenarioStatus, StepStatus};
# fn report(outcome: &ScenarioOutcome) {
match outcome.status() {
    ScenarioStatus::Passed => println!("passed ({} steps)", outcome.steps().len()),
    ScenarioStatus::Skipped => {
        if let Some(skip) = outcome.skip() {
            println!("skipped at step {}: {:?}", skip.at(), skip.message());
        }
    }
    ScenarioStatus::Failed => {
        if let Some(failure) = outcome.failure() {
            println!("failed: {failure}");
        }
    }
    _ => println!("a status this version does not know"),
}
for step in outcome.steps().iter().filter(|s| s.status() == StepStatus::Bypassed) {
    println!("did not run: {} {}", step.keyword(), step.text());
}
# }
```

A failing step is reported in the outcome rather than unwinding, so a step body
that panics does not take the test harness down. The one failure channel is
`failure()`; a value whose destructor panics during cleanup is caught and
logged as a warning instead, because an outcome with two failure channels would
leave no way to tell which was primary.

`ScenarioFailure` implements `Display` and `std::error::Error`, so the
`println!` above is the whole of what a reporter needs for a failed step. Both
it and `ScenarioOutcome` render the failing step's path when it has one, and
the scenario's path otherwise. An ambiguous-step failure is the exception: its
stored registry message is rendered unchanged and names no plan path. A forced
skip or an empty plan renders no path either; read the document from
`terminal_source()` or `scenario_path()` below. Neither ever reads a path back
out of a runtime error.

### Reading a failure's source identity

A plan's scenario identity — the document path and, when supplied, the
scenario's one-based line — is carried on every outcome and every folded
failure. The terminal invocation's own location is carried on the outcome's
terminal record and on the failure the fold returns. Columns are optional,
one-based, and counted in Unicode scalar values; a frontend converting a byte
offset must count characters first:

```rust,no_run
# use rstest_bdd::{StepContext, StepKeyword};
# use rstest_bdd::runner::{
#     ScenarioPlanBuilder, ScenarioScope, SourceLocation, StepInvocation, run_scenario,
# };
let line_text = "  Given a calculator";
let byte = line_text.find("Given").expect("the line contains the keyword");
let column = u32::try_from(
    line_text.get(..byte).map_or(0, |prefix| prefix.chars().count()) + 1,
)
.expect("the column fits in u32");

let step = StepInvocation::new(StepKeyword::Given, "a calculator")
    .at(SourceLocation::new_static("notes/arithmetic.md", 43, Some(column)));
let plan = ScenarioPlanBuilder::new("Add two numbers", "notes/arithmetic.md")
    .at_line(42)
    .step(step)
    .build();
let mut context = StepContext::default();
let outcome = run_scenario(&plan, ScenarioScope::new(&mut context));

// Before folding: the invocation that ended the run, when there was one.
if let Some(source) = outcome.terminal_source() {
    println!(
        "{}:{} (column {:?})",
        source.path(),
        source.line(),
        source.column()
    );
}
if let Err(failure) = outcome.into_harness_result() {
    // The step-level location survives the fold.
    if let Some(source) = failure.step_source() {
        println!("failed at {}:{}", source.path(), source.line());
    }
    // The scenario's document survives even a failure with no located step.
    println!("in {}", failure.scenario_path());
    if let Some(line) = failure.scenario_line() {
        println!("scenario declared at line {line}");
    }
    if let Some(skip) = failure.skip() {
        println!("forced skip at step {}", skip.at());
    }
}
```

`ScenarioFailure` is opaque, so branch on `failure.site()` rather than
destructuring it. `FailureSite::Step(index)` and
`FailureSite::ForcedSkip(index)` name `plan.steps()[index]`, which is the join
key for a frontend that keeps a richer source map — byte ranges, for example —
without forcing that map into `SourceLocation`. Rendered messages carry the
step or scenario path but not the line or column until the source-neutral
message lands; an ambiguous-step message, a forced skip, and an empty plan
carry no plan path at all, so read the accessors for every coordinate.

### Deciding whether a run passes a suite

`is_passed()` reports a clean pass and is not the success test. Whether a
permitted skip should fail a suite depends on `fail_on_skipped`, and
`into_harness_result` is the one place that policy is folded — it also rejects
a plan that parsed to no steps at all:

```rust,no_run
# use rstest_bdd::runner::{ScenarioOutcome, ScenarioPlanBuilder, ScenarioScope, run_scenario};
# use rstest_bdd::StepContext;
# let plan = ScenarioPlanBuilder::new("demo", "notes/demo.md").build();
let mut context = StepContext::default();
let outcome = run_scenario(&plan, ScenarioScope::new(&mut context));
// An empty plan lands here too: a document that parsed to no steps is a
// malformed frontend result, not a run that vacuously passed.
if let Err(failure) = outcome.into_harness_result() {
    panic!("{failure}");
}
```

The plan built above deliberately carries no steps, so this example reaches
that branch: `into_harness_result` returns `Err` and the test fails rather than
passing on a plan that never executed anything.

`ScenarioScope::with_skip_policy` sets the `fail_on_skipped` input for one run;
`ScenarioPlanBuilder::allow_skipped` carries the plan's own permission, which a
Gherkin frontend derives from `@allow_skipped`. A run permits a skip when
either says so, and the resolved values are recorded on the outcome so a
difference between a local run and CI is attributable.

### Asynchronous plans

`run_scenario_async` is the counterpart for steps registered in
`StepExecutionMode::Async` or `Both`. For a plan whose every step is registered
in `Both`, the two runners produce equal outcomes.

```rust,no_run
use rstest_bdd::{
    StepContext, StepKeyword,
    runner::{ScenarioPlanBuilder, ScenarioScope, run_scenario_async},
};

let plan = ScenarioPlanBuilder::new("Add two numbers", "notes/arithmetic.md")
    .step_at(StepKeyword::Given, "a calculator", 43)
    .build();
let runtime = tokio::runtime::Builder::new_current_thread()
    .build()
    .expect("a current-thread runtime builds");
let mut context = StepContext::default();
let outcome = runtime.block_on(run_scenario_async(&plan, ScenarioScope::new(&mut context)));
```

The future is deliberately **not** `Send`, because step scope guards are thread
bound: use a current-thread or thread-per-scenario runtime rather than spawning
the future onto a work-stealing one. Dropping the future cancels the run — no
outcome is produced, the in-flight step's future is dropped where it stood, and
synchronous scope cleanup still runs.

### Reporting a runner outcome

`reporting::conversion::record_from` is the one production projection from a
`ScenarioPlan` and its `ScenarioOutcome` to a `reporting::ScenarioRecord`. A
record carries the scenario's name, source path, optional declared line (an
absent line serializes as `null`), tags, step-library scope and status. The
status is `Passed`, `Skipped(SkippedScenario)` or the opaque
`Failed(FailedScenario)`, which carries the failure kind and the terminal
invocation's optional path, line and column. `ScenarioStatus` is
`#[non_exhaustive]`; match it with a wildcard arm.

```rust,no_run
use rstest_bdd::{
    StepContext,
    reporting::{ScenarioStatus, conversion::record_from},
    runner::{ScenarioPlanBuilder, ScenarioScope, run_scenario},
};

let plan = ScenarioPlanBuilder::new("Add two numbers", "notes/arithmetic.md")
    .at_line(42)
    .step_at(rstest_bdd::StepKeyword::Given, "a calculator", 43)
    .build();
let mut context = StepContext::default();
let outcome = run_scenario(&plan, ScenarioScope::new(&mut context));
let record = record_from(&plan, &outcome).expect("a runner outcome converts");
match record.status() {
    ScenarioStatus::Passed => {}
    ScenarioStatus::Skipped(details) => {
        println!("skipped: {:?} (allowed: {})", details.message(), details.allow_skipped());
    }
    ScenarioStatus::Failed(details) => {
        println!("failed: {:?}", details.kind());
    }
    _ => {}
}
```

`record_from` validates the pair it is given: a mismatched path, scenario line,
scenario name, tags, step-library scope, skip permission, step count, or
recorded step index, keyword, text, source, docstring or data table; a failure
record naming another identity than its outcome; a forced skip under a plan
that permits skipping; and a pass that carries a skip or failure are all
rejected with a `ConversionError` rather than published as a false record. The
record's `allow_skipped` is the plan's own permission (derived from
`@allow_skipped` for a Gherkin frontend), not the ambient effective permission,
so a report does not change with `fail_on_skipped`; `forced_failure` is the
suite's policy consequence.

JSON, JUnit and the diagnostics registry dump all emit the failure kind and any
terminal coordinates. An empty plan is classified as `FailureKind::EmptyPlan`
(wire label `empty_plan`), distinct from an unclassified `Other` failure with
no terminal coordinates. `reporting::junit::counts` is the single count
mapping: a pass contributes `(1, 0, 0)`, an ordinary skip `(1, 1, 0)`, a forced
skip `(1, 1, 1)` (including a precondition skip that `fail_on_skipped` forces
to fail), and a failure or empty plan `(1, 0, 1)`. Empty plans never report as
passes, even when a precondition also rejects them; that rejection panics with
the empty-plan diagnostic rather than the `fail_on_skipped` skip message. A
generated scenario whose plan contains no steps — the applicable feature and
rule `Background` steps, then the scenario's own steps — publishes an
`EmptyPlan` failure and fails its test rather than passing silently. A scenario
declared on an `async fn` without a harness records a pass only after its body
completes, so dropping the future at a suspension point publishes nothing.

## Autodiscovering scenarios

For large suites, it is tedious to bind each scenario manually. The
`scenarios!` macro scans a directory recursively for `.feature` files and
generates a module with a test for every `Scenario` found, including scenarios
declared under a `Rule`. A feature-level test is named after the feature file
and scenario title. A rule-owned test adds the rule name between them, as
`{feature_stem}_{rule}_{scenario}`, so two cases that share a display title
still receive distinct names. Identifiers are sanitized (ASCII-only) and
deduplicated by appending a numeric suffix when collisions occur. The `dir`
argument is resolved relative to `CARGO_MANIFEST_DIR` at macro-expansion time.

```rust,no_run
use rstest_bdd::prelude::*;

#[given("a precondition")] fn precondition() {}
#[when("an action occurs")] fn action() {}
#[then("events are recorded")] fn events() {}

scenarios!("tests/features/auto");

// Only expand scenarios tagged @smoke and not marked @wip
scenarios!("tests/features/auto", tags = "@smoke and not @wip");
```

When `tags` is supplied the macro evaluates the expression against the same
union of feature, rule, scenario, and example tags described above. Scenarios
that do not match simply do not generate a test, and outline examples drop
unmatched rows.

`#[scenario]` and `scenarios!` reject a bound `.feature` file whose raw byte
length exceeds 1 MiB (1,048,576 bytes, inclusive): the file may contain at most
1,048,576 bytes before the loader appends a missing terminal newline. A file
larger than that, malformed UTF-8, or an unreadable file fails macro expansion
with a `failed to parse feature file` diagnostic that names the requested path
and the reason. Reduce or split an oversized feature file.

The generated Rust test identifier comes from the feature file stem and the
declaration title. Outline rows are `#[case::<label>]` values of that
identifier, not separate functions; their runtime display names are rendered
per row as described in
[Scenario Outline display names](#scenario-outline-display-names).

Use `libraries = [path, ...]` to select the step vocabularies for every
scenario generated by one invocation. The list is closed: only the named
libraries participate in lookup, and its order does not provide precedence.
When the argument is omitted, `scenarios!` selects only the built-in
`rstest_bdd::global` library. Include that path explicitly when a scoped
invocation also needs unannotated steps.

```rust,no_run
use rstest_bdd::prelude::*;
use rstest_bdd::step_library;

#[step_library]
mod accounts {
    use super::*;

    #[given("the account is empty")]
    fn account_is_empty() {}
}

scenarios!(
    "tests/features/accounts",
    libraries = [rstest_bdd::global, accounts],
);
```

If two selected libraries contain equally specific definitions, execution and
preflight validation report an ambiguity instead of choosing the first entry.
Definitions in an unselected library are not used and are identified in
missing-step diagnostics when they match the feature text.

### Fixture injection with `scenarios!`

The `fixtures = [name: Type, ...]` parameter injects fixtures into all
generated scenario tests. Fixtures are bound via rstest and inserted into the
step context, making them available to step functions that declare the
corresponding parameter.

```rust,no_run
use rstest::fixture;
use rstest_bdd::prelude::*;

struct TestWorld { value: i32 }

#[fixture]
fn world() -> TestWorld { TestWorld { value: 42 } }

#[given("a precondition")]
fn step_uses_world(world: &TestWorld) {
    assert_eq!(world.value, 42);
}

scenarios!("tests/features/auto", fixtures = [world: TestWorld]);
```

The macro adds `#[expect(unused_variables)]` to generated test functions when
fixtures are present, preventing lint warnings since fixture parameters are
consumed via `StepContext` rather than referenced directly in the test body.

## Async scenario execution

Scenarios can run asynchronously under Tokio's current-thread runtime. This
enables test code to `.await` async operations while preserving the `RefCell`
-backed fixture model for mutable borrows across await points.

### Using `#[scenario]` with async

Declare the test function as `async fn` and add
`#[tokio::test(flavor = "current_thread")]` before the `#[scenario]` attribute.
The macro detects the async signature and generates an async step executor:

```rust,no_run
use rstest::fixture;
use rstest_bdd::prelude::*;

#[derive(Default)]
struct Counter {
    value: i32,
}

#[fixture]
fn counter() -> Counter {
    Counter::default()
}

#[given("a counter initialized to 0")]
fn init(counter: &mut Counter) {
    counter.value = 0;
}

#[when("the counter is incremented")]
fn increment(counter: &mut Counter) {
    counter.value += 1;
}

#[then(expr = "the counter value is {n}")]
fn check_value(counter: &Counter, n: i32) {
    assert_eq!(counter.value, n);
}

#[scenario(path = "tests/features/counter.feature", name = "Increment counter")]
#[tokio::test(flavor = "current_thread")]
async fn increment_counter(counter: Counter) {}
```

The macro generates `#[rstest::rstest]` without duplicating
`#[tokio::test(flavor = "current_thread")]` when the user already supplies it.

### Using `scenarios!` with async

**Deprecation notice:** The legacy `runtime = "tokio-current-thread"` argument
is deprecated as of roadmap item 9.2.4. It now resolves to the explicit
`harness = rstest_bdd_harness_tokio::TokioHarness` form and emits a
compile-time warning. For new code, use the explicit harness form described in
[Using the Tokio harness](#using-the-tokio-harness).

The deprecated `runtime = "tokio-current-thread"` syntax generates synchronous
(not `async fn`) test functions executed via `TokioHarness`. Async step
definitions (`async fn`) are supported and are awaited to completion, exactly
as under the explicit `harness = rstest_bdd_harness_tokio::TokioHarness` form;
see [Async steps under the Tokio harness](#async-steps-under-the-tokio-harness).

### Recommended patterns for async work in steps

Async scenarios run on Tokio's current-thread runtime. Step functions may be
`async fn` and are awaited sequentially, keeping fixture borrows valid across
`.await` points. Use one of the following patterns to keep async work safe and
predictable. This section summarizes the canonical guidance in
[Migration and async patterns][migration-async-patterns].

- **Prefer async fixtures:** If a step needs async data, move the async call
  into a fixture and inject the resolved value into the step. The scenario
  runtime awaits the fixture once, then passes the result to the synchronous
  step.

```rust,no_run
use rstest::fixture;
use rstest_bdd::prelude::*;

struct StreamEnd;

impl StreamEnd {
    async fn connect() -> Self {
        StreamEnd
    }

    fn trigger(&self) {}
}

#[fixture]
async fn stream_end() -> StreamEnd {
    StreamEnd::connect().await
}

#[when("the stream ends")]
fn end_stream(stream_end: &StreamEnd) {
    stream_end.trigger();
}

// Note: runtime = "tokio-current-thread" is deprecated; prefer explicit harness form
scenarios!(
    "tests/features/streams.feature",
    harness = rstest_bdd_harness_tokio::TokioHarness,
    fixtures = [stream_end]
);
```

- **Use a per-step runtime only in synchronous scenarios:** When an async-only
  step runs under a synchronous scenario, `rstest-bdd` falls back to a per-step
  Tokio runtime and blocks on the step. Avoid building additional runtimes
  inside an async scenario because nested runtimes can fail. For async
  scenarios, prefer async steps, async fixtures, or the async test body.

```rust,no_run
use rstest_bdd::prelude::*;

#[when("the stream ends")]
fn end_stream() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build step runtime");
    runtime.block_on(async {
        // async work here
    });
}
```

The sequence below shows how synchronous scenarios execute async-only steps
through the Tokio fallback runtime.

```mermaid
sequenceDiagram
    actor Tester
    participant TestRunner
    participant ScenarioSync
    participant StepAsync
    participant TokioFallbackRuntime

    Tester->>TestRunner: run_tests()
    TestRunner->>ScenarioSync: invoke_scenario()

    ScenarioSync->>ScenarioSync: execute_sync_steps()
    ScenarioSync->>ScenarioSync: encounter_async_only_step()
    ScenarioSync->>TokioFallbackRuntime: create_runtime_if_needed()

    TokioFallbackRuntime->>StepAsync: run_step_async()
    StepAsync-->>TokioFallbackRuntime: await_completion()
    TokioFallbackRuntime-->>ScenarioSync: step_result()

    ScenarioSync->>TokioFallbackRuntime: drop_runtime()
    ScenarioSync-->>TestRunner: scenario_result()
    TestRunner-->>Tester: report_result()

    Note over ScenarioSync,TokioFallbackRuntime: Nested runtimes in async scenarios are guarded and will fail
```

*Figure: Per-step Tokio fallback flow when a synchronous scenario reaches an
async-only step.*

### Manual async wrapper pattern

Most step code does not need to name the fixture lifetime directly. When an
explicit async wrapper is written around a synchronous `StepFn`, prefer
`rstest_bdd::async_step::sync_to_async` and keep the context argument as
`StepContext<'_>`:

This pattern is useful when a codebase already has synchronous handlers that
must run in an async-only path, such as custom registries, reusable step helper
layers, or adapter crates that expose async execution.

The resulting wrapper can be wired into normal step execution points, including
`run_async` in custom `Step` registrations or explicit step-macro functions
that delegate to shared handlers. Existing `StepFn` implementations remain
reusable without rewriting their business logic.

```rust,no_run
use rstest_bdd::async_step::sync_to_async;
use rstest_bdd::{StepContext, StepError, StepExecution, StepFuture};

fn sync_step(
    _ctx: &mut StepContext<'_>,
    _text: &str,
    _docstring: Option<&str>,
    _table: Option<&[&[&str]]>,
) -> Result<StepExecution, StepError> {
    Ok(StepExecution::from_value(None))
}

fn async_wrapper<'ctx>(
    ctx: &'ctx mut StepContext<'_>,
    text: &'ctx str,
    docstring: Option<&'ctx str>,
    table: Option<&'ctx [&'ctx [&'ctx str]]>,
) -> StepFuture<'ctx> {
    sync_to_async(sync_step)(ctx, text, docstring, table)
}
```

For shorter signatures, use the exported aliases: `StepCtx<'ctx, '_>`,
`StepTextRef<'ctx>`, `StepDoc<'ctx>`, and `StepTable<'ctx>`.

```rust,no_run
use rstest_bdd::async_step::sync_to_async;
use rstest_bdd::{
    StepContext, StepCtx, StepDoc, StepError, StepExecution, StepFuture,
    StepTable, StepTextRef,
};

fn sync_step(
    _ctx: &mut StepContext<'_>,
    _text: &str,
    _docstring: Option<&str>,
    _table: Option<&[&[&str]]>,
) -> Result<StepExecution, StepError> {
    Ok(StepExecution::from_value(None))
}

fn async_wrapper_with_aliases<'ctx>(
    ctx: StepCtx<'ctx, '_>,
    text: StepTextRef<'ctx>,
    docstring: StepDoc<'ctx>,
    table: StepTable<'ctx>,
) -> StepFuture<'ctx> {
    sync_to_async(sync_step)(ctx, text, docstring, table)
}
```

### Current limitations

- **Tokio current-thread mode only:** Multi-threaded Tokio mode would require
  `Send` futures, which conflicts with the `RefCell`-backed fixture storage.
  See [ADR-0001][adr-0001] for the full design rationale.
- **Nested runtime safeguards:** Async-only steps running in synchronous
  scenarios use a per-step runtime fallback, which refuses to run when a Tokio
  runtime is already active on the current thread.
- **No `async_std` runtime:** Only Tokio is supported at present.

## Harness adapter core APIs

Architectural Decision Record (ADR-0027) introduces a harness adapter layer, so
framework integrations can live in opt-in crates. Phase 9.1 ships the core
contracts in `rstest-bdd-harness`.

`#[scenario]` and `scenarios!` now support harness and attribute-policy macro
parameters. The legacy `runtime = "tokio-current-thread"` argument in
`scenarios!` remains supported as compatibility syntax for Tokio harness
selection. The core crate remains immediately useful for adapter authors
building Tokio, Graphical Processing User Interface (GPUI), or other harness
plug-ins.

### Defining a harness adapter

Use `HarnessAdapter` with `ScenarioRunRequest<'a, C, T>` and
`ScenarioRunner<'a, C, T>` to execute one scenario closure inside the harness
environment. `C` is the harness-specific context type:

```rust,no_run
use rstest_bdd_harness::{
    HarnessAdapter, HarnessResult, ScenarioMetadata, ScenarioRunRequest, ScenarioRunner,
};

struct MyHarness;

impl HarnessAdapter for MyHarness {
    type Context = ();

    fn run<T>(
        &self,
        request: ScenarioRunRequest<'_, Self::Context, T>,
    ) -> HarnessResult<T> {
        // Optional harness-specific setup using request.metadata().
        Ok(request.run_without_context())
    }
}

let request = ScenarioRunRequest::new(
    ScenarioMetadata::new(
        "tests/features/login.feature",
        "Successful login",
        12,
        vec!["@smoke".to_string()],
    ),
    ScenarioRunner::new(|()| "ok"),
);

let harness = MyHarness;
assert_eq!(harness.run(request).expect("harness should not fail"), "ok");
```

Harnesses that need framework resources can choose a non-unit context type and
pass it through `request.run(context)`. For example, a GPUI harness can use
`TestAppContext`, and a Bevy harness can use `bevy::ecs::World`.

A harness that owns an async runtime should await `request.run_async(context)`
on that runtime instead of calling `request.run(context)`. The scenario body
then runs each `async fn` step through its native async handler, and a step
that suspends is resumed by the harness's executor. The future is not `Send`,
so it must be awaited on the thread that received the request. Await it inside a
`LocalSet`, as `TokioHarness` does: a step may call
`tokio::task::spawn_local`, and `block_on` alone does not establish the local
task set that call needs:

```rust,no_run
use rstest_bdd_harness::{HarnessAdapter, HarnessError, HarnessResult, ScenarioRunRequest};

#[derive(Default)]
struct MyAsyncHarness;

impl HarnessAdapter for MyAsyncHarness {
    type Context = ();

    fn run<T>(
        &self,
        request: ScenarioRunRequest<'_, Self::Context, T>,
    ) -> HarnessResult<T> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(HarnessError::RuntimeBuildFailed)?;
        let local_set = tokio::task::LocalSet::new();
        Ok(local_set.block_on(&runtime, request.run_async(())))
    }
}
```

A harness that starts a Tokio runtime and still calls `request.run(context)`
gives async steps no way to be resumed: a step that suspends fails with an
error saying that it was run synchronously while a runtime was active.
`request.run(context)` remains the right call for a harness with no async
runtime, where an async step falls back to a runtime of its own.

The built-in `StdHarness` implements the same trait and runs the closure
synchronously without an async runtime or UI harness.

This user guide focuses on how to use the delivered harness API. The design
document records the underlying trust model and architectural rationale, in
particular the path-based first-party policy mapping and the associated
`Context` handoff introduced by ADR-0007.

### Defining an attribute policy

`AttributePolicy` supplies test attributes that macro expansion should apply.
The default policy emits only `#[rstest::rstest]`:

```rust,no_run
use rstest_bdd_harness::{AttributePolicy, DefaultAttributePolicy};

let attrs = DefaultAttributePolicy::test_attributes();
assert_eq!(attrs.len(), 1);
assert_eq!(attrs[0].render(), "#[rstest::rstest]");
```

`rstest::rstest` is the canonical value the policy API reports. When a scenario
test is generated, the macro substitutes the consuming manifest's resolved
`rstest` root, so a renamed dependency still works without changing the policy
value.

Adapter crates can define custom policies with additional attributes, such as
Tokio runtime options, while keeping those dependencies out of the core
`rstest-bdd` crates. At present, macro code generation recognizes only the
first-party canonical policy paths for Tokio and GPUI; unknown third-party
policy paths fall back to the resolved `rstest` attribute.

### Verifying an attribute policy

`rstest-bdd-harness` ships the conformance check every adapter policy is
expected to pass. Supply the attributes the policy should render, in order:

```rust,no_run
use rstest_bdd_harness::DefaultAttributePolicy;
use rstest_bdd_harness::policy_conformance::assert_attribute_policy_conformance;

assert_attribute_policy_conformance::<DefaultAttributePolicy>(
    &["#[rstest::rstest]"],
);
```

It pins three invariants, panicking with a descriptive message when any of them
is violated:

- **Emit** — the policy returns exactly as many attributes as expected.
- **Render** — each attribute renders to the corresponding expected string, in
  the same order.
- **`rstest` is first** — the leading attribute path is `rstest::rstest`, so
  fixture expansion runs before the runtime-specific test macro.

Call it from a single `#[test]` in your adapter crate rather than
re-implementing the assertions; only the expected rendered attributes are
adapter-specific.

One placement caveat: if the adapter's library target sets `test = false` in
its manifest — as the GPUI adapter does — an in-module `#[cfg(test)]` block is
never compiled, so the check would silently never run. Put the call in an
integration test under `tests/` in that case.

### Preparing nested Cargo builds

The `nested_cargo` module of `rstest-bdd-harness` supports tests that spawn a
nested `cargo` from inside a test run. It addresses two failure modes:

- **Environment isolation.** A coverage run exports `CARGO_MAKEFLAGS`, which
  names a jobserver the child cannot open, and `cargo-llvm-cov` control
  variables that redirect the child's build and profile output into the
  coverage driver. Either can hang a child while appearing to be a normal
  compile, so the helpers start every child from a filtered environment and
  resolve `cargo` through the `CARGO` compile-time variable rather than a
  `PATH` lookup.
- **Cold builds inside timed assertions.** A nested build that pays for a cold
  dependency compile can exhaust the test's own deadline even when the
  assertion is sound. The preparation helpers build those artefacts up front
  and gate the timed test on a stamp.

The module is available from every build of `rstest-bdd-harness`; it is not
feature-gated.

Construct the child environment with `build_child_env`, which captures the
current environment, removes the outer build and coverage variables, and
resolves the child's target directory to an absolute path, using the
caller-supplied fallback when the parent names none. `env_from_vars` builds the
same environment from an explicit variable snapshot, which is intended for
tests that check the filtering rules without mutating the process environment.
Both are fallible: a relative `CARGO_TARGET_DIR` is resolved against the
process's working directory, because the child would resolve it against its
own, and that lookup is the one step that can fail. `env_for_directory` is
**internal**: it exists to serve `Preparation::for_fixture`, whose whole point
is that the stamped directory outranks an inherited `CARGO_TARGET_DIR`, and it
is not the right constructor for a nested build that should keep the outer
cache. Then run the command through `run_bounded`, which applies a 300 s
default bound, or `run_bounded_with_timeout` to size the bound yourself:

```rust,no_run
use std::path::Path;

use rstest_bdd_harness::nested_cargo::{
    ProfileDestination, build_child_env, cargo_command, run_bounded,
};

let env = build_child_env(
    Path::new("target"),
    ProfileDestination::ChildScratch,
)
.expect("nested Cargo environment should resolve");
let mut cmd = cargo_command(&env, Path::new("fixtures"));
cmd.args(["check", "--locked"]);

let output = run_bounded(&mut cmd).expect("nested cargo check");
assert!(output.status.success());
```

Both output pipes are drained concurrently, so a chatty build cannot fill a
pipe buffer and deadlock. On timeout the child is killed, both pipes are
drained with a bounded grace period so the call returns even when a grandchild
inherited the pipe write ends, and the returned `io::ErrorKind::TimedOut` error
carries the output captured so far. Pass `ProfileDestination::ChildScratch` for
a nested build, whose incidental coverage must not merge into the caller's
gated profile, and `ProfileDestination::Caller` for the process under test,
whose coverage is the measurement. `filtered_command` applies the same
environment to a program other than `cargo`, such as a binary under test that
itself spawns nested builds.

`run_bounded_with_timeout_and_output_limit(cmd, timeout, output_limit)` is an
additive variant that also caps what is retained. The cap applies per stream
and is opt-in: excess bytes are read and discarded, and the retained prefix is
returned, including in an `io::ErrorKind::TimedOut` error. `run_bounded` and
`run_bounded_with_timeout` keep whole streams. Use the capped variant only when
the output is read as a report, not when it is structured data the caller must
parse.

The successful-exit path uses the same bounded collection, and that has a
consequence worth knowing before relying on the captured text. A drain that
waited for EOF would block for as long as any descendant kept the inherited
write ends open, which is unbounded for a process that daemonizes a child and
exits; so the collector stops a grace period after the direct child exits.
Collection continues until that deadline, so a descendant writing during the
grace period *is* captured; one still writing when the deadline arrives is not
waited for, and whatever it would have written is absent from `stdout` and
`stderr`.

The same deadline can also fall while the direct child's own output is still
being drained. The captured text is therefore bounded by *time*, not by the
child's exit, and may end mid-stream — even mid-line. Do not require a complete
final line or a trailing terminator when parsing it. The exit status is
unaffected. When the complete output matters, for example because a build
delegates its diagnostics to a long-lived helper, wrap the invocation in a
supervisor that waits for the whole process tree.

Preparation moves a cold fixture build out of the timed test body. Name the
family, a variant label and a caller-supplied hash of the fixture inputs with
`Sources`, then describe the preparation with `Preparation::new`, which derives
the artefact directories from the environment's target directory. Both
`Preparation::new` and the public `Preparation::for_fixture` are fallible for
that reason: deriving an artefact path from an unresolvable target directory
would record a relative path that the gate then checks against the wrong root.
`Preparation::for_fixture` describes a family whose nested builds all run
against the stamped directory. Build the artefacts in a named preparation test
with `prepare_now`, and gate the timed test on `ensure_prepared_building`:

```rust,no_run
use std::{io, path::PathBuf};

use rstest_bdd_harness::nested_cargo::{
    NestedCargoEnv, Preparation, PreparationSummary, Sources, admit,
    ensure_prepared_building, prepare_now, running_under_nextest,
};

fn fixture(env: NestedCargoEnv, inputs: String) -> io::Result<Preparation> {
    Preparation::new(
        Sources::new("my-fixture", "all-features", inputs),
        PathBuf::from("target/tests/my-fixture"),
        env,
    )
}

fn prepare(preparation: &Preparation) -> io::Result<()> {
    prepare_now(preparation, || {
        // Run the cold nested build; report what it compiled.
        Ok(PreparationSummary::default())
    })
}

fn timed_test(preparation: &Preparation) -> io::Result<()> {
    ensure_prepared_building(preparation, running_under_nextest(), || {
        // Reached only under plain `cargo test` with no stamp.
        Ok(PreparationSummary::default())
    })?;
    Ok(())
}

fn report_only(preparation: &Preparation) -> io::Result<()> {
    // The read-only question: no build, no stamp write, no lock.
    let admission = admit(preparation, running_under_nextest())?;
    println!("{admission:?}");
    Ok(())
}
```

A preparation writes a stamp inside `Preparation::directory`, recording a
fingerprint of the build-relevant environment, the toolchain identity (Cargo's
`-vV` and the selected compiler's own), the variant label and the caller's
input hash. The compiler is selected the way Cargo selects it: `RUSTC`, then
`CARGO_BUILD_RUSTC`, then `build.rustc` in the Cargo configuration the nested
build reads, and only then does the probe identify the `rustc` beside Cargo.
The identity recorded is the compiler's complete `-vV` output, which is what
Cargo hashes for its own fingerprint; a replacement reporting identical
complete output is indistinguishable, as it is to Cargo. The probe also applies
the effective Cargo `[env]` configuration, honouring `force` and `relative`, as
Cargo does for the `rustc -vV` invocation it fingerprints. Option fields merge
across configuration files as Cargo merges them, so a nearer `value` can keep
an ancestor's `force` or `relative`; a relative value is anchored at the
nearest file that defines the entry, and a table/scalar pair Cargo refuses to
merge is a preparation error. A `CARGO_ENV_<key>` variable overrides an entry,
keeping the key's spelling, and replaces it with a plain string. A field the
entry's table defines can be overridden through `CARGO_ENV_<key>_<field>` with
the field's lowercase spelling (`_value`, `_force`, `_relative`); a field the
table omits keeps its default, and a malformed boolean field in the file is a
preparation error even when an override supplies a usable value. Both run
exactly as they do for Cargo. `input_hash` and `cargo_config_inputs` derive
that hash from fixture sources and the workspace Cargo configuration; the
latter returns an error, rather than skipping an entry, when a configuration
path exists but cannot be inspected. A later run trusts the stamp only when the
fingerprint matches and every directory in `Preparation::artefacts` still holds
its outputs. Each preparation command is bounded by
`PREPARATION_COMMAND_TIMEOUT`, which is deliberately separate from every
assertion deadline. That constant is a value, not a wrapper: it does not bound
anything by itself. A caller that spawns a preparation command must pass it to
`run_bounded_with_timeout`, or the command runs unbounded.

One preparation path cannot be bounded this way. `trybuild` spawns its own
nested `cargo` and offers no hook to bound or capture that child, so a trybuild
preparation has **no per-command bound at all**. It is limited only by the test
runner, which is a distinction that matters in both directions:

- Under `cargo nextest`, `.config/nextest.toml` gives the compile-test binaries
  a 20-minute `slow-timeout` and the preparation tests an 80-minute one. The
  `local` profile that every timed Makefile nextest recipe selects raises them
  to 120 and 240 minutes, for hosts whose compile queue is deep. The opt-in
  `local-deep-queue` preparation profile raises the preparation period to 480
  minutes; see the [developers' guide][developers-guide]. That runner period is
  the only limit a trybuild preparation has.
- Under plain `cargo test` there is no per-command bound *and* no per-test
  bound, so a wedged trybuild child is limited only by whatever the invocation
  itself supplies.

That exception is deliberate: the alternative would be re-implementing
`trybuild`'s spawn, and a wedged trybuild build is reported as a runner
slow-timeout without captured output.

`prepare_now` is idempotent: when the stamp and artefact checks both pass it
does not run the build closure, so a warm target directory costs the toolchain
probes and those two checks, and no build. Under `cargo nextest`,
`ensure_prepared_building` fails fast with the command that prepares the family,
`make prepare-nested-fixtures` in this repository, because a timed test
running in its own process cannot prepare without paying the cost it is meant
to avoid. Under plain `cargo test` it prepares lazily behind a process-wide
lock. Its return value states which happened: `PreparationOutcome::Reused`
means the preparation callback did not run, and `PreparationOutcome::Prepared`
means the closure did.

A family whose preparation callback *creates* the directory its nested builds
run in should use `prepare_now_staged` and `ensure_prepared_building_staged`
instead. Both take a `stage` closure that copies that tree, and run it before
the toolchain is identified. Without it the cold run identifies the compiler
from the nearest existing ancestor: a relative `RUSTC` beneath the directory
names a file that is not there yet, and a `rust-toolchain.toml` the callback
copies in is not seen, so the stamp records a compiler the build does not run
and the first warm gate refuses it. `stage` must be idempotent and must not
build. `prepare_now_staged` always runs it; `ensure_prepared_building_staged`
runs it only where the gate may build, so a timed test under `cargo nextest`
never writes the tree it is about to judge. Under `cargo nextest` a family
whose working directory is absent is refused with the preparation command. Both
run `stage` under the same process-wide lock the preparation takes, so a
staging step never overlaps another staging step or another caller's build.

A family that builds into a profile shared with other builds names the units
its stamp speaks for. `Preparation::owned_packages` lists package or target
names that the preparation must each have produced an artefact for.
`Preparation::owned_if_built` lists names that are owned when built and excused
when not, which suits a list read from a lockfile: it names packages for every
platform, and no one host builds them all. In both lists a name may be a
package or a Cargo target. A unit's output is named for its target, so a target
whose name differs from its package, such as `[lib] name = "engine"` in a
package called `adapter`, must be listed as well, or its output is not covered.
A family that owns its whole target directory leaves both empty.

`Reused` is a statement about the callback, not about blocking. On the
uncontended fast path the stamp and artefact checks are answered before the
lock is requested, so a warm family pays those checks and no build. But under
plain `cargo test` two callers can both observe a missing stamp, and the loser
of that race then takes the lock, re-reads the stamp the winner wrote, and
returns `Reused` from there.

Neither path is free of work: judging a stamp means identifying the toolchain,
which spawns `cargo -vV` and `rustc -vV`, and a matching stamp under `admit` is
followed by the filesystem check that the recorded artefacts are still there.
What `admit` promises is narrower than "never blocks": it never takes the
preparation lock, so it cannot wait behind another caller's build. Use it when
that is the wait you need to avoid.

The gate's name and the runner decision are two separate things, on purpose.
Nothing inside the gate reads the environment: `running_under_nextest` is
called at the boundary that owns the test, and the answer is passed in. That
keeps a gate's behaviour a property of its arguments rather than of the ambient
process, which is what lets a test exercise both runners in one binary.

The runner limits differ, and a suite that relies on preparing lazily should
expect that. `.config/nextest.toml` gives the preparation tests an 80-minute
`slow-timeout` — the budget `PREPARATION_COMMAND_TIMEOUT` and
`MAX_SEQUENTIAL_COMMANDS` are sized to stay inside. Plain `cargo test` imposes
no such bound: it has no per-test timeout at all, so a lazy preparation there
is limited, for a command that goes through `run_bounded_with_timeout`, only by
`PREPARATION_COMMAND_TIMEOUT` times `MAX_SEQUENTIAL_COMMANDS`, and for a
trybuild preparation by nothing at all. That is a difference in the runner, not
in this module, and it is why the named preparation test exists as a separate
Nextest pass rather than being left to the timed tests.

The artefact check discovers each vouched-for profile's contents rather than
naming Cargo's directories, because Cargo's build-directory layout is not a
stable interface: the current layout moved every compiled unit out of
`<profile>/deps` and left that directory absent. The check requires a directory
holding rustc dep-info records beside their outputs — that pairing is rustc's,
not Cargo's, so it holds in every layout — and a non-empty fingerprint store.
It then requires every output the preparation recorded to still be present. It
proves that what the preparation produced is still there, not that the whole
tree is warm for a different feature set or profile.

A toolchain that cannot be identified is reported as a preparation error rather
than recorded as an `"unknown"` fingerprint field. An `"unknown"` field would
be identical on every host where identification fails, so a stamp written under
it would survive a toolchain change — the one invalidation the field exists to
force. A relative `CARGO_TARGET_DIR` is resolved to an absolute path once,
before it reaches a child or a stamp, so the stamp continues to describe the
directory the child actually builds in.

This API exists for test-support code and is not intended for production paths.

### Locating workspace binaries in integration tests

The `binary_test_support` module of `rstest-bdd-harness` helps a test find a
workspace binary and build it when it is absent. The module is `#[doc(hidden)]`
test support and is not part of the supported public API, so use it only from
test helpers. It compiles only when the harness's `test-support` feature is
enabled:

```toml
[dev-dependencies]
rstest-bdd-harness = { version = "0.7.0", features = ["test-support"] }
```

The feature also enables the optional `cargo_metadata` dependency the module
uses. Without it, the harness and every crate that depends on it avoid
compiling that dependency on the harness's behalf.

`locate_or_build_binary` returns a `std::process::Command` for the binary. It
first settles on one candidate path, and falls back to metadata when that path
is not a file:

1. **The candidate path.** Exactly one of these supplies it:
   - If `CARGO_BIN_EXE_<name>` is set, its value is the candidate. The name is
     used exactly as given, so `todo-cli` reads `CARGO_BIN_EXE_todo-cli`. The
     profile directory is not probed in this case, even when the value does
     not name a file.
   - If the variable is unset, the helper starts from the running test
     executable and takes its profile directory: the parent of `deps`, or,
     under Cargo's `build/<package>/<hash>/out` layout, the directory above
     `build`. An executable in neither layout uses its own parent directory.
     The candidate is `<profile>/<name>` with the platform executable suffix.
     If the executable path cannot be read, the candidate is `./<name>`.

   The candidate is used if it is a file.
2. **Metadata and build.** Otherwise `cargo metadata --no-deps` for the manifest
   gives the target directory, and `<target>/debug/<name>` is used if it is a
   file. If it is not, `cargo build --locked --offline --bin <name>` runs in
   the workspace root. A failed build returns `BinaryLocateError::BuildFailed`
   with the captured output. If the binary is still absent, the result is
   `BinaryLocateError::MissingBinary`.

   The build is locked and offline on purpose. `--offline` stops it reaching
   the network, and `--locked` stops it rewriting the lockfile; dependencies
   already in the local cache still resolve. A package the prefetch has not
   fetched fails the build rather than being downloaded.

The profile probe is a single check: it does not consult the target root and
does not search other directories.

`target_directory_of(executable: &Path) -> Option<PathBuf>` is a separate
helper that the steps above do not call. It walks up from the executable,
skipping the executable itself, and returns the first directory that holds
Cargo's `CACHEDIR.TAG`, which marks a target directory root. It returns `None`
when no ancestor carries the tag. The caller should then fall back to
`target_directory_for_manifest` rather than guess a directory.

```rust,no_run
use std::path::{Path, PathBuf};

use rstest_bdd_harness::binary_test_support::{
    BinaryName, locate_or_build_binary, target_directory_of,
};

fn todo_cli() -> Result<std::process::Command, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let cmd = locate_or_build_binary(
        &root.join("Cargo.toml"),
        root,
        BinaryName::new("todo-cli"),
    )?;
    Ok(cmd)
}

fn target_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    target_directory_of(&exe)
}
```

## Running and maintaining tests

Once feature files and step definitions are in place, scenarios run via the
usual `cargo test` command. Test functions created by the `#[scenario]` macro
behave like other `rstest` tests; they honour `#[tokio::test]` attributes if
applied to the original function. Each scenario runs its steps sequentially in
the order defined in the feature file. By default, missing steps emit a
compile‑time warning and are checked again at runtime, so steps can live in
other crates. Enabling the `compile-time-validation` feature on
`rstest-bdd-macros` registers steps and performs compile‑time validation,
emitting warnings for any that are missing. The
`strict-compile-time-validation` feature builds on this and turns those
warnings into `compile_error!`s when all step definitions are local. This
prevents behaviour specifications from silently drifting from the code while
still permitting cross‑crate step sharing.

To enable validation, pin a feature in the project's `dev-dependencies`:

```toml
[dev-dependencies]
rstest-bdd-macros = { version = "0.7.0", features = ["compile-time-validation"] }
```

For strict checking use:

```toml
[dev-dependencies]
rstest-bdd-macros = { version = "0.7.0", features = ["strict-compile-time-validation"] }
```

Steps are only validated when one of these features is enabled.

Best practices for writing effective scenarios include:

- **Keep scenarios focused.** Each scenario should test a single behaviour and
  contain exactly one `When` step. If multiple actions need to be tested, break
  them into separate scenarios.

- **Make outcomes observable.** Assertions in `Then` steps should verify
  externally visible results such as UI messages or API responses, not internal
  state or database rows.

- **Avoid user interactions in** `Given` **steps.** `Given` steps establish
  context but should not perform actions.

- **Write feature files collaboratively.** The value of Gherkin lies in the
  conversation between the three amigos; ensure that business stakeholders read
  and contribute to the feature files.

- **Use placeholders for dynamic values.** Pattern strings may include
  `format!`-style placeholders such as `{count:u32}`. Type hints narrow the
  match. Numeric hints support all Rust primitives (`u8..u128`, `i8..i128`,
  `usize`, `isize`, `f32`, `f64`). Floating-point hints accept integers,
  decimal forms with optional leading or trailing digits, scientific notation
  (for example, `1e3`, `-1E-9`), and the special values `NaN`, `inf`, and
  `Infinity` (matched case-insensitively). Matching is anchored: the entire
  step text must match the pattern; partial matches do not succeed. Escape
  literal braces with `{{` and `}}`. Use `\` to match a single backslash. A
  trailing `\` or any other backslash escape is treated literally, so `\d`
  matches the two-character sequence `\d`. Nested braces inside placeholders
  are not supported. Braces are not allowed inside type hints. Placeholders use
  `{name}` or `{name:type}`; the type hint must not contain braces (for example,
  `{n:{u32}}` and `{n:Vec<{u32}>}` are rejected). To describe braces in the
  surrounding step text (for example, referring to `{u32}`), escape them as
  `{{` and `}}` rather than placing them inside `{name:type}`. The lexer closes
  the placeholder at the first `}` after the optional type hint; any characters
  between the `:type` and that first `}` are ignored (for example,
  `{n:u32 extra}` parses as `name = n`, `type = u32`). `name` must start with a
  letter or underscore and may contain letters, digits, or underscores
  (`[A-Za-z_][A-Za-z0-9_]*`). Whitespace within the type hint is ignored (for
  example, `{count: u32}` and `{count:u32}` are both accepted), but whitespace
  is not allowed between the name and the colon. Prefer the compact form
  `{count:u32}` in new code. When a pattern contains no placeholders, the step
  text must match exactly. Unknown type hints are treated as generic
  placeholders and capture any non-newline text using a non-greedy match.

## Data tables and doc strings

Steps may supply structured or free-form data via a trailing argument. A data
table is received by including a parameter annotated with `#[datatable]` or
named `datatable`. The declared type must implement
`TryFrom<Vec<Vec<String>>>`, so the wrapper can convert the parsed cells.
Existing code can continue to accept a raw `Vec<Vec<String>>`, while the
`rstest_bdd::datatable` module offers strongly typed helpers.

`Rows<T>` wraps a vector of parsed rows and derives `Deref<Target = [T]>`,
`From<Vec<T>>`, and `IntoIterator`, enabling direct consumption of the table.
The `DataTableRow` trait describes how each row should be interpreted for a
given type. When `T::REQUIRES_HEADER` is `true`, the first table row is treated
as a header and exposed via the `HeaderSpec` helpers. The four items a typed
table step names are in the prelude; `RowSpec`, `HeaderSpec`, `truthy_bool` and
`CachedTable` stay in `rstest_bdd::datatable`.

```rust,no_run
use rstest_bdd::datatable::{self, RowSpec};
use rstest_bdd::prelude::*;

#[derive(Debug, PartialEq, Eq)]
struct UserRow {
    name: String,
    email: String,
    active: bool,
}

impl DataTableRow for UserRow {
    const REQUIRES_HEADER: bool = true;

    fn parse_row(mut row: RowSpec<'_>) -> Result<Self, DataTableError> {
        let name = row.take_column("name")?;
        let email = row.take_column("email")?;
        let active = row.parse_column_with(
            "active",
            datatable::truthy_bool,
        )?;
        Ok(Self { name, email, active })
    }
}

#[given("the following users exist:")]
fn users_exist(#[datatable] rows: Rows<UserRow>) {
    for row in rows {
        assert!(row.active || row.name == "Bob");
    }
}
```

Projects that prefer to work with raw rows can declare the argument as
`Vec<Vec<String>>` and handle parsing manually. Both forms can co-exist within
the same project, allowing incremental adoption of typed tables.

### Performance and caching

Data tables are now converted once per distinct table literal and cached for
reuse. The generated wrappers key the cache by the table content, so repeated
executions of the same step with the same table reuse the stored
`Vec<Vec<String>>` without re-parsing cell text. The cache is scoped to the
step wrapper, preventing different steps or tables from sharing entries.

For zero-allocation access on subsequent executions, prefer the
`datatable::CachedTable` argument type. It borrows the cached rows via an
`Arc`, avoiding fresh string allocations when the step runs multiple times.
Existing `Vec<Vec<String>>` signatures remain supported; they clone the cached
rows when binding the argument, which still avoids re-parsing but retains the
ownership semantics of the older API. The cache lives for the lifetime of the
test process, so large tables remain available to later scenarios without
additional conversion overhead.

A derive macro removes the boilerplate when mapping headers to fields. Annotate
the struct with `#[derive(DataTableRow)]` and customize behaviour via field
attributes:

- `#[datatable(rename_all = "kebab-case")]` applies a casing rule to unnamed
  fields.
- `#[datatable(column = "Email address")]` targets a specific header.
- `#[datatable(optional)]` treats missing cells as `None`.
- `#[datatable(default)]` or `#[datatable(default = path::to_fn)]` supplies a
  fallback when the column is absent.
- `#[datatable(trim)]` trims whitespace before parsing.
- `#[datatable(truthy)]` parses tolerant booleans using
  `datatable::truthy_bool`.
- `#[datatable(parse_with = path::to_fn)]` calls a custom parser that returns a
  `Result<T, E>`.

```rust,no_run
use rstest_bdd::prelude::*;

fn default_region() -> String { String::from("EMEA") }

fn parse_age(value: &str) -> Result<u8, std::num::ParseIntError> {
    value.trim().parse()
}

#[derive(Debug, PartialEq, Eq, DataTableRow)]
#[datatable(rename_all = "kebab-case")]
struct UserRow {
    given_name: String,
    #[datatable(column = "email address")]
    email: String,
    #[datatable(truthy)]
    active: bool,
    #[datatable(optional)]
    nickname: Option<String>,
    #[datatable(default = default_region)]
    region: String,
    #[datatable(parse_with = parse_age)]
    age: u8,
}

fn load_users(rows: Rows<UserRow>) -> Result<Vec<UserRow>, DataTableError> {
    Ok(rows.into_vec())
}
```

`#[derive(DataTableRow)]` enforces these attributes at compile time. Optional
fields must use `Option<T>`; applying `#[datatable(optional)]` to any other
type triggers an error. Optional fields also cannot declare defaults because
those behaviours are contradictory. Likewise, `#[datatable(truthy)]` and
`#[datatable(parse_with = …)]` are mutually exclusive, ensuring the macro can
select a single parsing strategy.

Tuple structs that wrap collections can derive `DataTable` to implement
`TryFrom<Vec<Vec<String>>>`. The macro accepts optional hooks to post-process
rows before exposing them to the step function:

- `#[datatable(map = path::to_fn)]` transforms the parsed rows.
- `#[datatable(try_map = path::to_fn)]` performs fallible conversion, returning
  a `DataTableError` on failure.

```rust,no_run
use rstest_bdd::prelude::*;

#[derive(Debug, PartialEq, Eq, DataTableRow)]
struct UserRow {
    name: String,
    #[datatable(truthy)]
    active: bool,
}

#[derive(Debug, PartialEq, Eq, DataTable)]
#[datatable(row = UserRow, try_map = collect_active)] // Converts rows into a bespoke type.
struct ActiveUsers(Vec<String>);

fn collect_active(rows: Rows<UserRow>) -> Result<Vec<String>, DataTableError> {
    Ok(rows
        .into_iter()
        .filter(|row| row.active)
        .map(|row| row.name)
        .collect())
}
```

### Doc strings

A Gherkin Docstring is available through an argument named `docstring` of type
`String`. Both the name and the type must match exactly for the procedural
macros to detect it. When both a data table and a docstring are declared, place
`datatable` before `docstring` at the end of the parameter list.

<!-- tested-example: docstring-feature -->
```gherkin
Scenario: capture table and docstring
  Given the following numbers:
    | a | b |
    | 1 | 2 |
  When I submit:
    """
    payload
    """
```

<!-- tested-example: docstring-step-functions -->
```rust,no_run
# use rstest_bdd::{given, then, when};
#
#[given("the following numbers:")]
fn capture_table(datatable: Vec<Vec<String>>) {
    // ...
#     let _ = datatable;
}

#[when("I submit:")]
fn capture_docstring(docstring: String) {
    // ...
#     let _ = docstring;
}

#[then("table and text:")]
fn capture_both(datatable: Vec<Vec<String>>, docstring: String) {
    // datatable must precede docstring
#     let _ = (datatable, docstring);
}
```

At runtime, the generated wrapper converts the table cells or copies the block
text and passes them to the step function. It reports an execution error if the
step declares `datatable` or `docstring` but the feature omits the content.
These doc strings may be delimited by triple double-quotes or triple backticks.

### Debugging data table errors

`Rows<T>` propagates [`DataTableError`] variants unchanged, making it easy to
surface context when something goes wrong. Matching on the error value enables
inspection of the row and column that triggered the failure:

<!-- tested-example: datatable-missing-column-error -->
```rust,no_run
# use rstest_bdd::prelude::*;
#
# #[derive(Debug, PartialEq, Eq, DataTableRow)]
# struct UserRow {
#     name: String,
#     #[datatable(truthy)]
#     active: bool,
# }

let table = vec![vec!["name".into()], vec!["Alice".into()]];

let Err(DataTableError::MissingColumn { row_number, column }) =
    Rows::<UserRow>::try_from(table)
else {
    panic!("expected the table to be missing the 'active' column");
};

assert_eq!(row_number, 2, "the failure should name the offending row");
assert_eq!(
    column, "active",
    "the failure should name the missing column"
);
```

Custom parsers bubble their source error through `DataTableError::CellParse`.
Inspecting the formatted message shows the precise location of the failure,
including the human-readable column label:

<!-- tested-example: datatable-cell-parse-error -->
```rust,no_run
# use rstest_bdd::{
#     DataTableRow,
#     datatable::{DataTableError, Rows},
# };
#
# #[derive(Debug, PartialEq, Eq, DataTableRow)]
# struct UserRow {
#     name: String,
#     #[datatable(truthy)]
#     active: bool,
# }

let result = Rows::<UserRow>::try_from(vec![
    vec!["name".into(), "active".into()],
    vec!["Alice".into(), "maybe".into()],
]);

let Err(err) = result else {
    panic!("expected the 'maybe' flag to trigger a parse error");
};

let DataTableError::CellParse {
    row_number,
    column_index,
    ..
} = err
else {
    panic!("unexpected error variant");
};
assert_eq!(row_number, 2, "the failure should name the offending row");
assert_eq!(
    column_index, 2,
    "the failure should name the offending column"
);
assert!(
    err.to_string()
        .contains("unrecognised boolean value 'maybe'"),
    "the formatted message should name the rejected value: {err}"
);
```

[`DataTableError`]: <https://docs.rs/rstest-bdd/latest/rstest_bdd/datatable/enum.DataTableError.html>

### Doc string media types

A doc string may name its media type after the opening delimiter, as in
`"""json` or ```` ```application/json ````. The annotation is not part of the
text the step receives: an annotated doc string yields exactly the same string
as the same doc string with a bare delimiter, including its leading and
trailing newlines. When the text after the opening delimiter is a single
media-type token (an ASCII letter or digit followed by ASCII letters and
digits, plus `.`, `+`, `-`, `_` and `/`), that text is removed. The token may
carry parameters, as in `"""application/json; charset=utf-8`; the whole
annotation, parameters included, is removed. Everything after the first `;` is
removed whether or not it forms valid parameters, so do not place content after
a semicolon on the opening line. A token on its own body line is content and is
preserved. A same-line docstring such as `"""json"""` is content too: the step
receives `json`. Annotation removal applies to the multiline form, where the
media type sits on the opening delimiter line; the closing delimiter may be on
its own line or directly after the body. If a step previously stripped the
annotation itself, see
[Stop stripping doc string media types by hand][docstring-media-types-migration]
in the v0.8.0 migration guide.

Feature files without a media-type annotation are parsed once; an annotated
file is rewritten and parsed a second time only to remove the annotation. In
the language server, the reported DocString range covers the opening delimiter
line through the closing delimiter, excluding the closing line's line ending,
and is computed from the unmodified source text.

A doc string needs a closing delimiter inside its own step's parsed bounds,
before the next parsed step, table, `Examples` block or enclosing Rule or
scenario. If no closing delimiter is found there, locating the doc string is an
error; the scanner never searches past those bounds for a later step's closing
delimiter. The pinned Gherkin parser derives those bounds, and it may absorb a
line that looks like a later step into the doc string body until it finds a
closing delimiter; such a line is then part of the doc string, not a boundary.
The first matching closing delimiter after the opening delimiter closes the
block. After that delimiter, the rest of its line must hold only spaces or
tabs, optionally followed by a `#` comment, up to the line ending or end of the
file; the pinned parser's next element (a following step, table, tag list or
`Examples:`) may also begin after separating spaces or tabs on the same line.
Any other text after the delimiter on that line is not a valid closer. In the
language server, a feature file that fails to parse is logged as a parse
failure, and a doc string whose span cannot be located fails indexing with a
doc string span failure outcome; a macro build reports a doc string parse or
location failure as a compile error naming the feature file.

## Limitations and roadmap

The `rstest‑bdd` project is evolving. Several features described in the design
document and README remain unimplemented in the current codebase:

- **Restricted placeholder types.** Only placeholders that parse via
  `FromStr` are supported, and they must be well-formed and non-overlapping.

Consult the project’s roadmap or repository for updates. The addition of new
features may result in patterns or examples changing. Meanwhile, adopting
`rstest‑bdd` in its current form will be most effective when teams keep feature
files simple. Step definitions should remain explicit.

## Assertion macros

When step functions return `Result` values it is common to assert on their
outcome. The `rstest-bdd` crate exports two helper macros to streamline these
checks:

```rust,no_run
use rstest_bdd::{assert_step_err, assert_step_ok};

let ok: Result<(), &str> = Ok(());
assert_step_ok!(ok);

let err: Result<(), &str> = Err("boom");
let e = assert_step_err!(err, "boom");
assert_eq!(e, "boom");
```

`assert_step_ok!` unwraps an `Ok` value and panics with the error message when
the result is `Err`. `assert_step_err!` unwraps the error and optionally checks
that its display contains a substring. Both macros return their unwrapped
values, allowing further inspection when required.

## Internationalization and localization

### Writing feature files in other languages

Feature files can opt into any Gherkin localization. Add a `# language: <code>`
directive on the first line of the `.feature` file and keep the remainder of
the scenario in the target language:

```gherkin
# language: es
Característica: Control de stock
  Escenario: Añadir una calabaza
    Dado un inventario vacío
    Cuando registro una calabaza
    Entonces el inventario contiene una calabaza
```

The scenario parser reads the declaration and hands keyword matching to the
`gherkin` crate, so existing `#[given]`, `#[when]`, and `#[then]` definitions
continue to match without code changes. Omitting the directive keeps the
default English vocabulary to preserve backwards compatibility.

### Localizing runtime diagnostics

`rstest-bdd` now ships its user-facing diagnostics via Fluent translation
files. The crate bundles English strings by default and falls back to them when
no translation is available. Applications can opt into additional locales by
embedding the provided assets and selecting a language at runtime.

Localization tooling can be added to `Cargo.toml` as follows:

```toml
[dependencies]
rstest-bdd = "0.7.0"
i18n-embed = { version = "0.16", features = ["fluent-system", "desktop-requester"] }
unic-langid = "0.9"
```

The crate exposes the embedded assets via the [`Localizations`] helper. This
type implements `i18n_embed::I18nAssets`, allowing applications with existing
Fluent infrastructure to load resources into their own
[`FluentLanguageLoader`]. Libraries without a localization framework can rely
on the built-in loader and request a different language at runtime:

[`Localizations`]: <https://docs.rs/rstest-bdd/latest/rstest_bdd/localization/>
[`FluentLanguageLoader`]:
<https://docs.rs/i18n-embed/latest/i18n_embed/fluent/struct.FluentLanguageLoader.html>

```rust,no_run
# fn scope_locale() -> Result<(), rstest_bdd::localization::LocalizationError> {
use rstest_bdd::select_localizations;
use unic_langid::langid;

select_localizations(&[langid!("fr")])?; // Switch diagnostics to French
# Ok(())
# }
```

The selection function preserves the caller-supplied order, so applications can
pass a list of preferred locales. The helper resolves to the best available
translation and continues to fall back to English when a requested locale is
not shipped with the crate. Procedural macro diagnostics remain in English so
compile-time output stays deterministic regardless of the host machine’s
language settings.

When the global loader lock is poisoned and no thread-local override is active,
`select_localizations` and `current_languages` return
`LocalizationError::Poisoned`. In the same condition, `message`,
`message_with_args`, and the `StepError` and `ExecutionError` `Display` output
render the fixed text `localization state is poisoned` instead of panicking. A
thread-local `ScopedLocalization` override keeps working and takes precedence
over the poisoned global state. See the
[canonical loader-access pattern][canonical-loader-access] for implementation
detail.

## Diagnostic tooling

`rstest-bdd` bundles a small helper binary exposed as the cargo subcommand
`cargo bdd`.

Synopsis

- `cargo bdd steps`
- `cargo bdd steps --skipped`
- `cargo bdd unused`
- `cargo bdd duplicates`
- `cargo bdd skipped`

Examples

- `cargo bdd steps`
- `cargo bdd steps --skipped --json`
- `cargo bdd unused`
- `cargo bdd duplicates`
- `cargo bdd skipped --reasons`
- `cargo bdd skipped --json`
- `cargo-bdd bdd steps --skipped --json`
- `cargo bdd steps --json` requires an effective `skipped = true` setting.
  This may come from a configuration file or environment variable; otherwise
  the CLI reports its existing missing-`--skipped` parse error.

The tool inspects the runtime step registry and offers four commands:

- `cargo bdd steps` prints every registered step with its library and source
  location, then appends any skipped scenario outcomes using lowercase status
  labels whilst preserving long messages.
- `cargo bdd steps --skipped` limits the listing to step definitions that were
  bypassed after a scenario requested a skip, preserving the scenario context.
- `cargo bdd unused` lists steps that were never executed in the current
  process.
- `cargo bdd duplicates` groups step definitions that share the same library,
  keyword, and pattern, helping to identify accidental copies without treating
  the same phrase in separate libraries as a duplicate. Groups are ordered
  deterministically by library, keyword, and pattern.
- `cargo bdd skipped` lists skipped scenarios and supports `--reasons` to show
  file and line numbers alongside the explanatory message.

Configuration is layered: discovered TOML files first, then `CARGO_BDD_CMDS_*`
environment variables, then explicitly typed flags. A field key overlapped by a
nested environment key is a configuration error rather than an order-dependent
result. For example, if `CARGO_BDD_CMDS_STEPS_SKIPPED` and
`CARGO_BDD_CMDS_STEPS_SKIPPED__NESTED` are both set, remove the nested key.
Keep the flat boolean when its value is intended, whether `true` or `false`; a
nested key cannot set a boolean field, so removing the scalar alone leaves the
configuration unloadable. See the
[v0.8.0 migration guide](v0-8-0-migration-guide.md) for the before and after
behaviour and a checklist. Discovery reads `$HOME`/`USERPROFILE` and the XDG
bases; a relative home value is resolved against the process working directory
before discovery, preserving the documented file locations.

The subcommand builds each test target in the workspace and runs the resulting
binary with `RSTEST_BDD_DUMP_STEPS=1` and a private `--dump-steps` flag to
collect the registered steps and recently executed scenario outcomes as JSON.
Because usage tracking is process local, `unused` only reflects steps invoked
during that same execution. The merged output powers the commands above and the
skip status summary, helping to keep the step library tidy and discover dead
code early in the development cycle.

Ordinary test binaries that reject the private `--dump-steps` flag are treated
as unsupported targets and skipped. They contribute no registry entries or
fallback result to the command output. Other execution failures still return an
error, so a broken test binary is not silently hidden.

`steps --skipped` and `skipped` accept `--json` and emit objects that always
include `feature`, `scenario`, `line`, `tags`, `libraries`, and `reason`
fields. The former adds an embedded `step` object describing each bypassed
definition (library, keyword, pattern, file, and line) to help trace which
definitions were sidelined by a runtime skip. The scenario-level `libraries`
array records the closed vocabulary selected by the scenario, while
`step.library` identifies the library that owns the bypassed definition.

The runtime registry dump consumed by `cargo bdd` uses the same identities:
each step and bypassed-step entry has a `library` field, and each scenario and
bypassed-step entry has a `libraries` array. When these fields are absent from
an older dump, the CLI treats the entry as belonging to `rstest_bdd::global`.

### Configuration files and environment

The `steps` options `--skipped` and `--json`, and the `skipped` options
`--reasons` and `--json`, can be set in TOML or with environment variables. The
default for each option is `false`, so runs without configuration keep their
existing flags, output, exit statuses and streams.

Put settings under the matching subcommand table:

```toml
[cmds.steps]
skipped = true
json = true

[cmds.skipped]
reasons = true
json = true
```

On Unix and Redox, `cargo-bdd` merges `~/.cargo_bdd.toml`, one XDG
`cargo_bdd/config.toml`, and `./.cargo_bdd.toml`, in that order. The XDG file
is chosen rather than merged: the search order is `$XDG_CONFIG_HOME/cargo_bdd`
(when `XDG_CONFIG_HOME` is an absolute path, and otherwise
`$HOME/.config/cargo_bdd`), then every absolute directory in `XDG_CONFIG_DIRS`
in the order listed, then `/etc/xdg/cargo_bdd` if `XDG_CONFIG_DIRS` is unset,
empty, or holds no absolute directory. The first base that contains
`config.toml` supplies the XDG file and later bases are not read, so a file in
a later base is ignored entirely when an earlier base has one, even if the
earlier file omits the setting you are looking for.

On other platforms, it checks the home `.cargo_bdd.toml`, the native
`cargo_bdd/config.toml` directory, then the working-directory
`.cargo_bdd.toml`. On Windows the native directory is resolved through the
Known Folder API rather than from `%APPDATA%`. Missing optional files are
ignored. A discovered file that is unreadable or malformed stops the command
with an error. Unknown keys are ignored, so check table and field names
carefully when a setting has no effect.

The environment prefix is `CARGO_BDD_`:

```sh
export CARGO_BDD_CMDS_STEPS_SKIPPED=true
export CARGO_BDD_CMDS_STEPS_JSON=true
export CARGO_BDD_CMDS_SKIPPED_REASONS=true
export CARGO_BDD_CMDS_SKIPPED_JSON=true
```

Values are resolved in this order: defaults, configuration files, environment,
then explicitly supplied command-line flags. The CLI exposes these as
positive-only flags, while environment values accept `true` or `false` and
override file values. For one non-JSON run when TOML enables both `steps`
settings, set both environment values to `false`:

```sh
CARGO_BDD_CMDS_STEPS_SKIPPED=false \
  CARGO_BDD_CMDS_STEPS_JSON=false cargo bdd steps
```

Unset both variables to use the TOML values again. The `steps` JSON output
still requires `skipped = true`, whether those values come from TOML, the
environment or the CLI.

#### Tracing configuration loading

`CARGO_BDD_LOG` opts in to tracing output on stderr. It is unset by default, so
runs without it keep their existing output, exit statuses and streams.
`RUST_LOG` is ignored, so a host toolchain or wrapper script cannot change this
binary's output. The value is an `EnvFilter` directive set, such as `info`, or
a target-scoped directive such as `cargo_bdd=trace`.

Each command emits one close line per configuration load, naming the command
and the time spent resolving its sources:

```text
INFO cargo_bdd.configuration{command="steps"}: cargo_bdd::config: close time.busy=… time.idle=…
```

The span records only the command name. Configuration values, discovered file
paths and environment lookups are not logged, so the trace is safe to share
when reporting a slow or surprising configuration load. Colour is used only
when stderr is a terminal, so redirected logs and CI captures stay plain text.

Both `cargo bdd <subcommand>` and `cargo-bdd bdd <subcommand>` consume Cargo's
injected `bdd` token. The original flat form, `cargo-bdd <subcommand>`,
continues to work as well. There is no `--config-path` option or profile
support. Help and command-line parse errors remain in English.

Building `cargo-bdd` requires Rust 1.89 because of its configuration
dependency. The reusable library crates retain their Rust 1.88 minimum, except
`rstest-bdd-harness-gpui`, which requires Rust 1.100 for GPUI 0.3.0.

### Scenario report writers

Projects that need to persist scenario results outside the CLI can rely on the
runtime reporting modules. `rstest_bdd::reporting::json` offers helper
functions that serialize the collector snapshot into a predictable schema whose
`status` field carries a lowercase label: `passed`, `skipped` or `failed`.
Skipped scenarios include a `skip` object with the optional message, the
`allow_skipped` and `forced_failure` flags and any terminal coordinates; failed
scenarios include a `failure` object with a lowercase failure kind (`undefined`,
`missing_fixture`, `assertion`, `panic`, `other` or `empty_plan`) and any
terminal coordinates:

```rust,no_run
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut buffer = Vec::new();
    rstest_bdd::reporting::json::write_snapshot(&mut buffer)?;
    Ok(())
}
```

The companion `rstest_bdd::reporting::junit` module renders the same snapshot
as JUnit XML. Each skipped scenario emits a `<skipped>` element with an optional
`message` attribute so continuous integration (CI) servers surface the reason;
a skip that `fail_on_skipped` turns into a failure also emits a
`<failure type="fail_on_skipped">` element. Each failed scenario emits a
`<failure>` element whose `type` is the failure kind and whose text is the
terminal location when known, and the suite's `tests`, `failures` and `skipped`
attributes count one test per scenario:

```rust,no_run
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut xml = String::new();
    rstest_bdd::reporting::junit::write_snapshot(&mut xml)?;
    Ok(())
}
```

Both writers accept explicit `&[ScenarioRecord]` slices when callers want to
serialize a custom selection of outcomes rather than the full snapshot.

## Language server

The `rstest-bdd-server` crate provides a Language Server Protocol (LSP)
implementation that bridges Gherkin `.feature` files and Rust step definitions.
The binary is named `rstest-bdd-lsp` and communicates over stdin/stdout using
JSON-RPC, making it compatible with any editor supporting the LSP (VS Code,
Neovim, Zed, Helix, etc.).

### Installation

Build and install the language server from the workspace:

```bash
cargo install --path crates/rstest-bdd-server
```

The binary `rstest-bdd-lsp` is placed in the Cargo bin directory.

### Configuration

The server reads configuration from environment variables:

| Variable                        | Description                                         | Default |
| ------------------------------- | --------------------------------------------------- | ------- |
| `RSTEST_BDD_LSP_LOG_LEVEL`      | Logging verbosity (trace, debug, info, warn, error) | `info`  |
| `RSTEST_BDD_LSP_DEBOUNCE_MS`    | Delay (ms) before processing file changes           | `300`   |
| `RSTEST_BDD_LSP_WORKSPACE_ROOT` | Override workspace root path for discovery          | (auto)  |

Example:

```bash
RSTEST_BDD_LSP_LOG_LEVEL=debug rstest-bdd-lsp
```

### Command-line options

The server also accepts command-line flags that override environment variables:

```bash
rstest-bdd-lsp --log-level debug --debounce-ms 100 --workspace-root /path/to/project
```

| Flag               | Description                                            | Default |
| ------------------ | ------------------------------------------------------ | ------- |
| `--log-level`      | Logging verbosity (trace, debug, info, warn, error)    | `info`  |
| `--debounce-ms`    | Delay (ms) before processing file changes              | `300`   |
| `--workspace-root` | Override workspace root path; bypasses LSP client root | (auto)  |

Configuration precedence: Default → Environment variables → CLI flags.

The `--workspace-root` flag overrides the LSP client's root URI and workspace
folders for workspace discovery. This is useful when the editor sends incorrect
paths or during headless or scripted testing scenarios.

### Workspace discovery API

Applications embedding the `rstest-bdd-server` crate can discover Gherkin
feature files with `discovery::find_feature_files`:

```rust,no_run
use std::path::Path;

use rstest_bdd_server::discovery::find_feature_files;
use rstest_bdd_server::error::ServerError;

fn discover_features(root: &Path) -> Result<(), ServerError> {
    let feature_files = find_feature_files(root)?;
    println!("discovered {} feature files", feature_files.len());
    Ok(())
}
```

The function returns `Result<Vec<PathBuf>, ServerError>`. An absent optional
feature directory is ignored, but workspace and feature-directory metadata,
read, and directory-entry iteration failures are returned as `ServerError::Io`.
Callers should propagate or report those errors rather than treating them as an
empty feature list.

### Editor integration

#### VS Code

Add a configuration in the `settings.json` file or use an extension that allows
custom LSP servers. A minimal example using the
[LSP-client](https://marketplace.visualstudio.com/items?itemName=ACharLuk.easy-lsp-client)
extension:

```json
{
  "easylsp.servers": [
    {
      "language": ["rust", "gherkin"],
      "command": "rstest-bdd-lsp"
    }
  ]
}
```

#### Neovim (nvim-lspconfig)

```lua
local lspconfig = require('lspconfig')
local configs = require('lspconfig.configs')

if not configs.rstest_bdd then
  configs.rstest_bdd = {
    default_config = {
      cmd = { 'rstest-bdd-lsp' },
      filetypes = { 'rust', 'cucumber' },
      root_dir = lspconfig.util.root_pattern('Cargo.toml'),
    },
  }
end

lspconfig.rstest_bdd.setup({})
```

#### Zed

Zed uses its extension system to register language servers. Configure the
binary via Zed's `settings.json`:

```json
{
  "lsp": {
    "rstest-bdd-lsp": {
      "binary": {
        "path": "rstest-bdd-lsp",
        "arguments": ["--log-level", "info"]
      }
    }
  },
  "languages": {
    "Rust": {
      "language_servers": ["rust-analyzer", "rstest-bdd-lsp", "..."]
    }
  }
}
```

Diagnostics and navigation require saving files to trigger indexing.

### Language-server step-library scopes

The language server reads the library selection from Rust bindings that use
`#[scenario]` or `scenarios!`. When `libraries = [...]` is omitted, the binding
selects only `rstest_bdd::global`. An explicit list is closed, so completion,
navigation, and feature-step diagnostics consider definitions only from the
listed libraries; definitions in other libraries do not satisfy a missing step.

The selection is associated with the feature binding rather than inferred from
the order of library entries. Equally specific definitions in selected
libraries produce an ambiguity diagnostic, while a matching definition in an
unselected library remains outside the active vocabulary. If bindings for the
same feature select different library sets, the server reports the conflicting
scopes and does not guess which vocabulary should apply.

### Current capabilities

The language server provides the following capabilities:

- **Lifecycle handlers**: Responds to `initialize`, `initialized`, and
  `shutdown` requests per the LSP specification.
- **Workspace discovery**: Uses `cargo metadata` to locate the workspace root
  and enumerate packages.
- **Workspace preparation and save replay**: Workspace capability installation
  is asynchronous. Disk-backed `didSave` indexing waits until the workspace is
  ready; queued saves are coalesced to the latest notification per URI and
  replayed in order. The queue is limited to 128 notifications and 4 MiB of
  combined URI and source text. Saves that exceed either limit are dropped with
  a warning, and the server continues without failing.
- **Feature indexing (on save)**: Parses saved `.feature` files using the
  `gherkin` parser and records steps, doc strings, data tables, and Examples
  header columns with byte offsets. Parse failures are logged, and a doc string
  whose span cannot be located fails indexing with a doc string span failure
  outcome. Feature sources are admitted before parsing: the raw file or
  supplied text may contain at most 1 MiB (1,048,576 bytes), and the normalized
  length (raw length plus one when the source is empty or does not already end
  in `\n`) must stay below the `line-index` ceiling of `u32::MAX` bytes. A
  source over the raw cap, at or over that ceiling, malformed UTF-8, or
  unreadable is rejected with a distinct error
  (`FeatureIndexError::SourceTooLarge` for the size rejections,
  `FeatureIndexError::Read` for malformed UTF-8 or a read failure); the
  rejection is logged and no truncated prefix is parsed. A `SourceTooLarge`
  rejection drops any retained index and its diagnostics for that file so
  navigation cannot resolve stale steps; a `Read` failure leaves the previous
  index in place, so navigation may still resolve steps from the file's last
  successfully indexed revision until a later save replaces or drops it. Files
  that were previously accepted between 1 MiB and just under 4 GiB are now
  rejected and must be reduced. A non-zero column on a final empty line clamps
  to the end of the text, and a column past a line's content clamps before its
  `\n` or `\r\n` terminator.
- **Rust step indexing (on save)**: Parses saved `.rs` files with `syn` and
  records `#[given]`, `#[when]`, and `#[then]` functions, including the step
  keyword, pattern string (including inferred patterns when the attribute has
  no arguments), the parameter list, and whether the step expects a data table
  or doc string. The `RustStepIndexResult` API owns the file index and any
  recoverable per-function diagnostics. Invalid functions are reported without
  discarding valid neighbouring step definitions. Rust sources are admitted
  before parsing under an inclusive raw cap of 2 MiB (2,097,152 bytes) with no
  newline normalization; excess is reported as `RustStepIndexError::Read` with
  `InvalidData` carrying a typed payload, while malformed UTF-8 and other
  file-read failures keep their own `ErrorKind`. A failed save removes the
  file's stale step index and scenario bindings. Both Rust indexing entry
  points return this result after a successful read and whole-source parse;
  read and parse failures remain `RustStepIndexError` values. Disk-backed
  feature saves read through the validated workspace root using a root-relative
  path, while saves that supply source text use the owned input buffer without
  rereading the file from disk.
- **Step pattern registry (on save)**: Compiles the indexed step patterns with
  `rstest-bdd-patterns` and caches compiled regex matchers in a keyword-keyed
  in-memory registry. The registry is updated incrementally per file save, so
  removed steps do not linger.
  - **API note (embedding)**: `StepDefinitionRegistry::{steps_for_keyword,
    steps_for_file}` returns `Arc<CompiledStepDefinition>` entries so the
    compiled matcher and metadata are shared between the per-file and
    per-keyword indices.
- **Structured logging**: Configurable via environment variables; logs are
  written to stderr using the `tracing` framework.

### Navigation (Go to Definition)

The language server supports navigation from Rust step definitions to matching
feature steps. This enables developers to quickly find all usages of a step
definition across feature files.

**Usage:**

1. Place the cursor on a Rust function annotated with `#[given]`, `#[when]`, or
   `#[then]`.
2. Invoke "Go to Definition" (typically F12 or Ctrl+Click in most editors).
3. The editor navigates to all matching steps in `.feature` files.

When multiple feature files contain matching steps, the editor presents a list
of locations to choose from.

**How matching works:**

- Matching is keyword-aware: a `#[given]` step only matches `Given` steps in
  feature files. The parser correctly handles `And` and `But` keywords by
  resolving them to their contextual step type, and a `*` bullet continues the
  previous primary keyword, including across a rule background.
- Patterns with placeholders (e.g., `"I have {count:u32} items"`) match feature
  steps using the same regex semantics as the runtime.

#### Go to Implementation (Feature → Rust)

The inverse navigation—from feature steps to Rust implementations—is provided
via the `textDocument/implementation` handler. This enables developers to jump
from a step line in a `.feature` file directly to the Rust function(s) that
implement it.

**Usage:**

1. Place the cursor on a step line in a `.feature` file (e.g.,
   `Given a user exists`).
2. Invoke "Go to Implementation" (typically Ctrl+F12 or a similar keybinding in
   most editors).
3. The editor navigates to all matching Rust step functions.

When multiple implementations match (duplicate step patterns), the editor
presents a list of locations to choose from.

**How matching works:**

- Matching is keyword-aware: a `Given` step in a feature file only matches
  `#[given]` implementations in Rust.
- The step text is matched against the compiled regex patterns from the step
  registry, ensuring consistency with the runtime.

### Diagnostics (on save)

The language server publishes diagnostics when files are saved, helping
developers identify consistency issues between feature files and Rust step
definitions:

- **Multiple step attributes** (`multiple-step-attributes`): When one Rust
  function has more than one of `#[given]`, `#[when]`, or `#[then]`, saving its
  `.rs` file publishes a recoverable warning naming that function.

- **Invalid step attribute arguments** (`invalid-step-attribute-arguments`):
  When a step attribute has malformed arguments or an argument that is not a
  string literal, saving its `.rs` file publishes a recoverable warning that
  includes the attribute and parser error.

These Rust-index warnings are recoverable per function. When the rest of the
file parses successfully, valid neighbouring step definitions remain indexed
and available for navigation and diagnostics; only the function with the
offending attributes is omitted.

- **Unimplemented feature steps** (`unimplemented-step`): When a step in a
  `.feature` file has no matching Rust implementation, a warning diagnostic is
  published at the step location. The message indicates the step keyword and
  text that needs an implementation.

- **Unused step definitions** (`unused-step-definition`): When a Rust step
  definition (annotated with `#[given]`, `#[when]`, or `#[then]`) is not
  matched by any feature step, a warning diagnostic is published at the
  function definition. This helps identify dead code or typos in step patterns.

- **Placeholder count mismatch** (`placeholder-count-mismatch`): When a step
  pattern contains a different number of placeholder occurrences than the
  function has step arguments, a warning diagnostic is published on the Rust
  step definition. Each placeholder occurrence is counted separately (e.g.,
  `{x} and {x}` counts as two placeholders), matching the macro's capture
  semantics. A step argument is a function parameter whose normalized name
  matches a placeholder name in the pattern; `datatable`, `docstring`, and
  fixture parameters are excluded from the count.

- **Data table expected** (`table-expected`): When a Rust step expects a data
  table (has a `datatable` parameter) but the matching feature step does not
  provide one, a warning diagnostic is published on the feature step.

- **Data table not expected** (`table-not-expected`): When a feature step
  provides a data table but the matching Rust implementation does not expect
  one, a warning diagnostic is published on the data table in the feature file.

- **Doc string expected** (`docstring-expected`): When a Rust step expects a doc
  string (has a `docstring: String` parameter) but the matching feature step
  does not provide one, a warning diagnostic is published on the feature step.

- **Doc string not expected** (`docstring-not-expected`): When a feature step
  provides a doc string but the matching Rust implementation does not expect
  one, a warning diagnostic is published on the doc string in the feature file.

- **Surplus Examples column** (`example-column-surplus`): When an Examples
  table includes a column header that is not referenced by any `<placeholder>`
  in the Scenario Outline's steps, a warning diagnostic is published on the
  unused column header. This helps identify redundant data in the Examples
  table that may indicate a copy-paste error or an incomplete refactoring.

There is no diagnostic for an undeclared angle-bracket reference. Literal
angle-bracket text is valid outline content, so
`<message><item>apples</item></message>`, `<item id="<id>">`, and
`Vec<HashMap<String>>` are all passed through unchanged unless their tokens
exactly name a declared Examples header. Check the spelling of an Examples
header when an expected reference stays literal.

A declared header wins over markup: if an Examples header is named `item`, a
literal `<item>` tag spells the same token and is substituted. Choose header
names that do not collide with the payload's angle-bracket text.

Diagnostics are updated incrementally:

- Saving a `.feature` file recomputes diagnostics for that file, including
  unimplemented steps, table/docstring expectation mismatches, and surplus
  scenario outline columns.
- Saving a `.rs` file recomputes diagnostics for all feature files (since new
  or removed step definitions may affect which steps are implemented) and
  checks for unused definitions and placeholder count mismatches in the saved
  file.

When a recomputation finds nothing to report, the server publishes an empty
diagnostic list for that file. Resolved warnings therefore clear from the
Problems panel on the next save, rather than lingering until the editor or the
server is restarted.

A file the server has not indexed is skipped rather than cleared. A `.feature`
file that has not been saved since the server started has no index yet, so
saving an unrelated file leaves whatever diagnostics the editor already shows
for it untouched instead of blanking them. Saving the file itself indexes it
and refreshes its diagnostics.

Diagnostics appear in the editor's Problems panel and as inline warnings,
similar to compiler diagnostics. They use the source `rstest-bdd` and the codes
listed above for filtering.

## Summary

`rstest‑bdd` seeks to bring the collaborative clarity of Behaviour‑Driven
Development to Rust without sacrificing the ergonomics of `rstest` and the
convenience of `cargo test`. In its present form, the framework provides a core
workflow: write Gherkin scenarios, implement matching Rust functions with
`#[given]`, `#[when]` and `#[then]` annotations, rely on matching parameter
names for fixture injection (use `#[from]` when renaming), and bind tests to
scenarios with `#[scenario]`. Step definitions are discovered at link time via
the `inventory` crate, and scenarios execute all steps in sequence before
running any remaining test code. While advanced Gherkin constructs and
parameterization remain on the horizon, this foundation allows teams to
integrate acceptance criteria into their Rust test suites and to engage all
three amigos in the specification process.

[scenario-status]: https://docs.rs/rstest-bdd/latest/rstest_bdd/reporting/enum.ScenarioStatus.html
[adr-0018-parser-neutral-runtime]: https://github.com/leynos/rstest-bdd/blob/main/docs/adrs/adr-0018-parser-neutral-scenario-execution.md
[adr-0001]: https://github.com/leynos/rstest-bdd/blob/main/docs/adrs/adr-0001-async-fixtures-and-test.md
[adr-0007]: https://github.com/leynos/rstest-bdd/blob/main/docs/adrs/adr-0007-harness-context-injection.md
[adr-0012]: https://github.com/leynos/rstest-bdd/blob/main/docs/adrs/adr-0012-guard-based-stepcontext-borrowing.md
[adr-0013]: https://github.com/leynos/rstest-bdd/blob/main/docs/adrs/adr-0013-adopt-whitaker-no-unwrap-or-else-panic.md
[adr-0041]: https://github.com/leynos/rstest-bdd/blob/main/docs/adrs/adr-0041-typed-harness-context-extractors.md
[gherkin-syntax]: https://github.com/leynos/rstest-bdd/blob/main/docs/gherkin-syntax.md#section-12-the-anatomy-of-a-feature-file
[migration-async-patterns]: https://github.com/leynos/rstest-bdd/blob/main/docs/cucumber-rs-migration-and-async-patterns.md
[v0-7-0-migration-guide]: https://github.com/leynos/rstest-bdd/blob/main/docs/v0-7-0-migration-guide.md
[docstring-media-types-migration]: https://github.com/leynos/rstest-bdd/blob/main/docs/v0-8-0-migration-guide.md#5-stop-stripping-doc-string-media-types-by-hand
[callable-scenario-migration]: https://github.com/leynos/rstest-bdd/blob/main/docs/v0-8-0-migration-guide.md#7-optionally-adopt-callable-scenario-emission
[rstest-bdd-design]: https://github.com/leynos/rstest-bdd/blob/main/docs/rstest-bdd-design.md
[design-runner-parallelism]: https://github.com/leynos/rstest-bdd/blob/main/docs/rstest-bdd-design.md#2767-test-runner-parallelism-and-scenario-state
[developers-guide-policy-diagnostics]: https://github.com/leynos/rstest-bdd/blob/main/docs/developers-guide.md#policy-diagnostics
[developer-serial-nextest]: https://github.com/leynos/rstest-bdd/blob/main/docs/developers-guide.md#serial-file_serial-and-nextest-test-groups
[canonical-loader-access]: https://github.com/leynos/rstest-bdd/blob/main/docs/developers-guide.md#canonical-localization-loader-access
[developers-guide]: https://github.com/leynos/rstest-bdd/blob/main/docs/developers-guide.md
[nextest-test-groups]: https://nexte.st/docs/configuration/test-groups/

### Feature file rebuild invalidation

Since v0.6.0, `#[scenario]` and `scenarios!` register every bound `.feature`
file as a Cargo rebuild dependency: the macro emits an `include_bytes!` binding
whose path is built from `CARGO_MANIFEST_DIR`, so rustc records the file in
dep-info and Cargo recompiles the scenario binary whenever the file changes.
Editing only a `.feature` file therefore recompiles the crate, and the tests
reflect the new text immediately.

`#[scenario]` tracks its single bound file. `scenarios!` tracks every
`.feature` file it discovers in the bound directory — including files whose
scenarios are excluded by a `tags =` filter.

A bound `.feature` file whose raw byte length exceeds 1 MiB (1,048,576 bytes,
inclusive) is rejected at compile time before parsing. `#[scenario]` reports a
`failed to parse feature file <path>` diagnostic whose message is
`source is too large: <len> bytes exceeds the raw limit 1048576`, and
`scenarios!` reports the same diagnostic for each oversized file it discovers.
Malformed UTF-8 and unreadable files also fail expansion through the same
path-bearing diagnostic. Reduce or split an oversized file; the cap counts raw
bytes, so a missing terminal newline does not change the limit.

Generated scenario metadata renders feature paths as manifest-relative paths
with `/` separators when the file is inside the consuming crate's manifest
directory. A file outside that directory remains absolute when it shares the
same filesystem root; an unrelated root is rejected at compile time. The
rendered value is carried by `ScenarioMetadata::feature_path` and appears in
JSON and JUnit reports and in `cargo bdd --dump-steps` output.

Per-file tracking covers *edits* to files that existed when the macro ran. It
cannot see a file that is *added* afterwards, because nothing referenced a file
that did not exist at expansion time. To close that gap, add a `build.rs` to
the consuming crate. It tells Cargo to rerun the build script whenever the
bound directory changes:

<!-- tested-example: scenarios-build-script -->

```rust
fn main() {
    println!("cargo::rerun-if-changed=tests/features");
}
```

Cargo scans a `rerun-if-changed` **directory** recursively, so a single
directory line covers new files and subdirectories; a hand-maintained per-file
list can silently omit a new subdirectory, which is the failure mode this
mechanism exists to prevent. The snippet above is executed by this repository's
test suite (it is extracted from this document and run against a scratch crate,
see the [developers' guide][developers-guide]), so it cannot rot.

#### Cost

Per-file tracking makes a previously free operation cost something: editing one
`.feature` file now rebuilds the whole test binary containing the `scenarios!`
invocation that binds it, which re-parses every feature file in the bound
directory. Measured at roughly 5.4 s for 100 files with five scenarios each on
a development host. For large feature directories, split them across several
test binaries with disjoint `scenarios!` invocations.
