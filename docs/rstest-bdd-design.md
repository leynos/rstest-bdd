# Proposed design for `rstest-bdd`: a behaviour-driven development (BDD) framework for Rust

## Part 1: Vision and user-facing design

This part of the report details the user-facing aspects of the proposed
`rstest-bdd` framework. It outlines the core philosophy, provides a
comprehensive usage example, and explores advanced features, focusing on
creating an ergonomic and powerful BDD experience that is idiomatic to the Rust
ecosystem.

### 1.1 Introduction: A synergistic approach to BDD in Rust

Behaviour-Driven Development (BDD) is a software development process that
encourages collaboration between developers, quality assurance experts, and
non-technical business participants. It achieves this by using a natural,
domain-specific language to describe an application's behaviour from the user's
perspective.[^1] The proposed

`rstest-bdd` framework is designed to bring this collaborative power to Rust by
deeply integrating BDD principles with the `rstest` testing crate.

The core philosophy of `rstest-bdd` is to fuse the human-readable,
requirement-driven specifications of Gherkin 3 with the powerful,
developer-centric features of

`rstest`.[^2] The primary value proposition is the unification of high-level
functional and acceptance tests with low-level unit tests. Both test types
coexist within the same project, use the same fixture model for dependency
injection, and are executed by the standard `cargo test` command. This approach
eliminates the need for a separate test runner, reducing continuous integration
(CI) and continuous delivery (CD) configuration complexity and lowering the
barrier to adoption for teams already invested in the Rust testing ecosystem.[
^3]

The design is heavily modelled on `pytest-bdd`, a successful plugin for Python's
`pytest` framework.[^4]

`pytest-bdd`'s success stems from its ability to leverage the full power of its
host framework—including fixtures, parameterization, and a vast plugin
ecosystem—rather than replacing it.[^1] By emulating this model,

`rstest-bdd` will provide a familiar and robust BDD experience that feels
native to Rust developers who appreciate the capabilities of `rstest`.

### 1.2 A complete usage example: The "Web search" scenario

To illustrate the intended workflow, this section presents a complete,
narrative example of testing a web search feature. This walkthrough mirrors the
structure of typical `pytest-bdd` tutorials, demonstrating the journey from a
plain-language specification to an executable test.[^1]

#### 1.2.1 Step 1: The feature file

The process begins with a `.feature` file written in Gherkin. This file
describes the desired functionality in a way that can be understood and
validated by non-technical stakeholders.[^1]

**File:** `tests/features/web_search.feature`

```gherkin
Feature: Web Search
  In order to find information, a user performs a web search.

  Scenario: Simple web search
    Given the DuckDuckGo home page is displayed
    When a user searches for "Rust programming language"
    Then the search results page is displayed
    And the results contain "Rust Programming Language"
```

#### 1.2.2 Step 2: The step definition file

Next, developers create a corresponding Rust test file to implement the logic
for each step defined in the Gherkin scenario. This is where the core
`rstest-bdd` macros come into play.

A key design choice, inherited from `pytest-bdd`, is that the Rust test module
is the primary entry point, not the feature file.[^5] A test function is
explicitly bound to a Gherkin scenario using the

`#[scenario]` attribute macro, which is a direct parallel to `pytest-bdd`'s
`@scenario` decorator.[^3]

State is managed and passed between steps using `rstest`'s native fixture
system, a cornerstone of this design. This contrasts with other BDD frameworks
that often rely on a monolithic `World` object.[^6] By using fixtures,

`rstest-bdd` allows for the reuse of setup and teardown logic already written
for unit tests, promoting a Don't Repeat Yourself (DRY) approach.[^1]

**File:** `tests/test_web_search.rs`

> **Note:** This example demonstrates the async API using `async fn` test
> functions with `#[tokio::test]`. Async scenario execution is now implemented
> for Tokio current-thread mode; see §2.5 and the users guide for details.
> Step definitions may be `async fn` and are awaited sequentially under the
> async scenario runtime. ADR-0027 introduces harness adapters and attribute
> policies so Tokio (or GPUI) test attributes are supplied by opt-in plugin
> crates rather than core features.

```rust,no_run
use rstest::fixture;
use rstest_bdd::{scenario, given, when, then};
// Assume 'thirtyfour' or another WebDriver crate is used for browser automation.
use thirtyfour::prelude::*;

// An rstest fixture that provides the WebDriver instance for the test.
// This is standard rstest functionality.[4, 12]
#[fixture]
async fn browser() -> WebDriverResult<WebDriver> {
    let caps = DesiredCapabilities::firefox();
    // The fixture yields the browser to the test, and will handle cleanup after.
    Ok(WebDriver::new("http://localhost:4444", caps).await?)
}

// The #[scenario] macro binds this test function to a specific scenario.
// It will generate the necessary code to run the Gherkin steps.
// The test attribute (e.g., #[tokio::test]) is supplied by the selected
// harness adapter or attribute policy plugin, keeping core crates lean.
#[tokio::test]
async fn test_simple_search(#[future] browser: WebDriver) {
    // The body of this function runs *after* all Gherkin steps have passed.
    // It can be used for final assertions or complex cleanup.[6]
    // The example assumes the browser closes implicitly when the 'browser'
    // fixture goes out of scope.
}

// Step definitions are just decorated functions.
// The fixture is injected when the parameter name matches the fixture.
#[given("the DuckDuckGo home page is displayed")]
async fn go_to_home(browser: &mut WebDriver) -> WebDriverResult<()> {
    browser.goto("https://duckduckgo.com/").await?;
    Ok(())
}

// The framework will parse the quoted string and pass it as an argument.
#[when("I search for \"{phrase}\"")]
async fn search_for_phrase(browser: &mut WebDriver, phrase: String) -> WebDriverResult<()> {
    let form = browser.find(By::Id("search_form_input_homepage")).await?;
    form.send_keys(&phrase).await?;
    form.submit().await?;
    Ok(())
}

#[then("the search results page is displayed")]
async fn results_page_is_displayed(browser: &mut WebDriver) -> WebDriverResult<()> {
    browser.find(By::Id("links")).await?;
    Ok(())
}

#[then("the results contain \"(.*)\"")]
async fn results_contain_text(browser: &mut WebDriver, text: String) -> WebDriverResult<()> {
    let content = browser.source().await?;
    if content.contains(&text) { Ok(()) }
    else { Err(thirtyfour::error::WebDriverError::CustomError(
        format!("Result text not found: expected substring '{text}'")
    )) }
}
```

#### 1.2.3 Step 3: Running the tests

With the feature and step definition files in place, the user simply runs the
standard Rust test command:

```bash
cargo test
```

`rstest-bdd` ensures that `test_simple_search` is executed as a regular test.
`rstest` handles the `browser` fixture setup, and the code generated by
`#[scenario]` orchestrates the execution of the `given`, `when`, and `then`
steps in the correct order. This seamless integration means all standard
`cargo` and `rstest` features, such as test filtering and parallel execution,
work out of the box.[^7]

### 1.3 Advanced usage patterns

Beyond the basic workflow, `rstest-bdd` is designed to support the advanced
Gherkin features necessary for comprehensive testing.

#### 1.3.1 Parameterization with `Scenario Outline`

Gherkin's `Scenario Outline` allows a single scenario to be run with multiple
sets of data from an `Examples` table.[^8]

`rstest-bdd` will map this concept directly to `rstest`'s powerful
parameterization capabilities. The `#[scenario]` macro will detect a
`Scenario Outline` and generate code equivalent to a standard `rstest`
parameterized test using multiple `#[case]` attributes.[^9]

Each retained Examples row is emitted in rstest's named case form, so the
generated test name identifies the row: the label is the sanitized first cell,
prefixed with the Examples block name when present. Labels are allocated before
tag filtering, so a surviving row keeps its descriptive suffix even when rstest
renumbers the `case_<n>` prefix. A row whose cells are all empty remains
excluded from case generation and consumes no label. The hidden index that
selects a row's substituted steps is computed after the same exclusions, which
keeps the index and the step array referring to the same row. The full
sanitization and collision rules are in the users' guide.

Each `Examples` row is also a separate Gherkin Pickle (one executable case):
the scenario title is rendered against that row, exactly as placeholders in
step text, doc strings, and data tables are. `rstest-bdd` records that rendered
title as the runtime display name, while keeping the declaration title for
`#[scenario(name = ...)]` selection and for `scenarios!` test identifiers.
Titles whose steps contain no placeholders still render per row, because every
`Examples`-bearing scenario with a surviving row takes the outline path and
carries one rendered title per case. Rows pruned by a tag filter are removed as
whole records, so a retained row always carries the title rendered from its own
values.

**Feature File (**`login.feature`**):**

```gherkin
Feature: User Login

  Scenario Outline: Login with different credentials
  Given the login page is displayed
  When a user enters username "<username>" and password "<password>"
  Then the message "<message>" is shown

    Examples:

   | username | password | message |
   | user | correctpass | "Welcome, user!" |
   | user | wrongpass | "Invalid credentials" |
   | admin | adminpass | "Welcome, administrator!" |
```

**Step Definition (**`test_login.rs`**):**

> **Note:** This example shows async scenario execution. The test function uses
> `async fn` with `#[tokio::test]`. Step definitions may also be `async fn` and
> are awaited sequentially under the scenario runtime. See §2.5 for design
> details. In the harness adapter architecture (ADR-0027), this attribute comes
> from the selected attribute policy plugin rather than core macros.

```rust,no_run
//...
#[scenario(path = "features/login.feature", index = 0)]
#[tokio::test]
async fn test_login_scenarios(#[future] browser: WebDriver) {}

// Placeholders from the 'Examples' table are passed as typed arguments to the step functions.
#[when("A user enters username {username} and password {password}")]
async fn enter_credentials(
    browser: &mut WebDriver,
    username: String,
    password: String,
) -> WebDriverResult<()> {
    //... implementation...
    Ok(())
}

#[then("The message {message} is shown")]
async fn see_message(browser: &mut WebDriver, message: String) -> WebDriverResult<()> {
    //... assert message is visible...
    Ok(())
}
```

#### 1.3.2 Step argument parsing

To provide an ergonomic and type-safe way of extracting parameters from step
strings, `rstest-bdd` will support a `format!`-like syntax. This avoids the
need for raw regular expressions in most cases and leverages Rust's existing
`FromStr` trait for "magic conversion", a core feature of `rstest`.[^2] This is
directly analogous to the `parsers` module in `pytest-bdd`.1.

**Example:**

```rust,no_run
// Step in.feature file:
// When 50 dollars are deposited

// Step definition in.rs file:
#[when("a user deposits {amount:u32} dollars")]
fn deposit_amount(#[from(account)] acc: &mut Account, amount: u32) {
    acc.deposit(amount);
}
```

The framework will parse the string "50", use `u32::from_str("50")` to convert
it, and pass the resulting `u32` value to the `deposit_amount` function.

#### 1.3.3 Using `Background`, data tables, and Doc strings

To achieve feature parity with modern BDD tools, the framework supports other
essential Gherkin constructs.

- Background: Steps defined in a `Background` section run before each
  `Scenario` in a feature file.[^10] The parser prepends these steps to each
  scenario's step list so the `#[scenario]` macro runs them first.

- Data Tables: A Gherkin data table provides a way to pass a structured block
  of data to a single step. The step function declares a single optional
  parameter annotated with `#[datatable]` or named `datatable`. Legacy code may
  keep using `Vec<Vec<String>>`, while the runtime `rstest_bdd::datatable`
  module offers typed parsing utilities.

  - `datatable::Rows<T>` wraps a `Vec<T>` and derives `Deref<Target = [T]>`,
    `From<Vec<T>>`, and `IntoIterator` via `derive_more`, letting steps consume
    parsed rows ergonomically. Steps that must regain ownership call
    `Rows::into_vec()` to retrieve the backing vector. The blanket
    `TryFrom<Vec<Vec<String>>>` implementation inspects the
    `T::REQUIRES_HEADER` flag: when true the first row is parsed into a
    `HeaderSpec`; otherwise the table is treated as headerless. Each remaining
    row is converted into a `RowSpec` and handed to `T::parse_row`.
  - `datatable::DataTableRow` defines the parsing contract. Implementors
    receive ownership of each row, can remove cells via `take_cell` /
    `take_column`, and can parse values with the `parse_*` helpers. Until the
    derive macros are implemented consumers must write these impls manually.
  - `DataTableError` (via `thiserror`) surfaces header mismatches, missing
    columns, uneven rows, and row or cell parsing failures. Step wrappers
    format the error into `StepError` so behaviour test output includes precise
    diagnostics.
- `RowSpec` and `HeaderSpec` provide indexed and named cell access, exposing
  row numbers (1-based including headers) to keep user-defined error messages
  consistent. `HeaderSpec::require` powers name lookups while the
  `RowSpec::parse_*` helpers attach column metadata to downstream errors.
- Convenience helpers such as `truthy_bool` and `trimmed<T: FromStr>` support
  tolerant boolean parsing and whitespace handling without bespoke loops.
- The runtime surfaces the primary datatable types described above. The class
  diagram below illustrates the relationships between the error hierarchy, row
  parsing trait, and collection wrapper.

```mermaid
classDiagram
    class DataTableRow {
        <<trait>>
        +const REQUIRES_HEADER: bool
        +parse_row(row: RowSpec) Result<Self, DataTableError>
    }
    class Rows {
        +into_vec() -> Vec<T>
    }
    class DataTableError {
        <<enum>>
        +MissingHeader
        +DuplicateHeader
        +UnevenRow
        +MissingColumn
        +MissingCell
        +RowParse
        +CellParse
    }
    class HeaderSpec {
        +new(header_row: Vec<String>) Result<Self, DataTableError>
        +len() usize
        +require(name: &str) Result<usize, DataTableError>
    }
    class RowSpec {
        +new(header, row_number, index, row) Result<Self, DataTableError>
        +take_column(name) Result<String, DataTableError>
        +parse_column_with(name, parser) Result<T, DataTableError>
    }
    class TruthyBoolError {
        +value(&self) -> &str
    }
    class TrimmedParseError {
        +source: E
        +original_input: String
    }
    DataTableRow <|.. Rows : T implements
    Rows o-- DataTableRow : T
    Rows o-- DataTableError
    Rows o-- HeaderSpec
    Rows o-- RowSpec
    RowSpec o-- HeaderSpec
    RowSpec o-- DataTableError
    DataTableError <|-- TruthyBoolError
    DataTableError <|-- TrimmedParseError
```

- `#[derive(DataTableRow)]` will generate `DataTableRow` implementations for
  structs and tuple structs. Field attributes like
  `#[datatable(column = "Task name")]`, `#[datatable(optional)]`,
  `#[datatable(parse_with = "path::to_fn")]`, and struct-level
  `#[datatable(rename_all = "...")]` will cover column mapping, optional cells,
  trimming, and custom parsers. The derive will set `REQUIRES_HEADER` when any
  field depends on header lookup.
  - `#[derive(DataTable)]` will target tuple structs that wrap collections. It
    will compose parsed rows with optional `map` or `convert` hooks, so steps
    can expose domain-specific containers without manual loops.

  The implementation uses `convert_case` to provide familiar serde-style rename
  rules (`lowercase`, `PascalCase`, `kebab-case`, and screaming variants).
  Field attributes support header overrides (`column`), tolerant booleans (
  `truthy`), whitespace normalization (`trim`), optional cells (`optional` on
  `Option<T>`), and defaults (`default` or `default = path`). Absent a custom
  parser, the derive falls back to `FromStr` with error types constrained to
  `std::error::Error`. Custom parsers are functions of the form
  `fn(&str) -> Result<T, E>` where `E: Error + Send + Sync + 'static`. The
  generated code matches `DataTableError::MissingColumn` and
  `DataTableError::MissingCell` to drive optional and default behaviour while
  propagating all other failures unchanged. The `truthy` attribute is limited to
  `bool` fields to maintain clear semantics.

  Trybuild fixtures lock down these invariants. Dedicated compile-fail cases
  assert that `#[datatable(optional)]` only applies to `Option<T>` fields,
  reject defaults on optional fields, and flag mutually exclusive combinations
  such as `optional` with `default` or `truthy` with `parse_with`. The fixtures
  act as regression tests for the derive validation logic, mirroring the
  user-facing compiler messages expected from the macros.

  `#[derive(DataTable)]` recognizes tuple structs that wrap either `Rows<T>` or
  `Vec<T>`, defaulting to `Rows::try_from` and `Rows::into_vec` conversions.
  When consumers need bespoke containers, `map` hooks transform `Rows<T>`
  directly, while `try_map` surfaces fallible aggregation returning
  `DataTableError`. Both hooks consume the parsed `Rows<T>`, keeping ownership
  transfer explicit and predictable.

  Existing custom `TryFrom<Vec<Vec<String>>>` implementations continue to work,
  letting projects adopt typed tables gradually. The decision to gate header
  detection behind `REQUIRES_HEADER` keeps the runtime predictable and avoids
  heuristics that might silently strip legitimate first rows from headerless
  tables.

  **Feature File:**

```gherkin
  Given the following users exist:

  | name  | email              | active |
  | Alice | alice@example.com | yes    |
  | Bob   | bob@example.com   | no     |
```

**Step definition (`tests/steps/create_users.rs`):**

```rust,no_run
use rstest_bdd::datatable::{self, Rows};
use rstest_bdd_macros::DataTableRow;

#[derive(DataTableRow)]
#[datatable(rename_all = "kebab-case")]
struct UserRow {
    name: String,
    #[datatable(parse_with = "datatable::truthy_bool")]
    active: bool,
    #[datatable(column = "email")]
    email: String,
}

#[given("the following users exist:")]
fn create_users(
    #[from(db)] conn: &mut DbConnection,
    #[datatable] users: Rows<UserRow>,
) {
    for row in users {
        conn.insert_user(&row.name, &row.email, row.active);
    }
}
```

- Doc strings: A Gherkin docstring allows a larger block of multi-line text
  to be passed to a step. This will be provided as a `String` argument to the
  step function, again mirroring `pytest-bdd`.[^11]

#### 1.3.4 Filtering scenarios with tags

Tags provide a convenient way to organize scenarios and control which tests
run. The `#[scenario]` macro will accept an optional `tags` argument containing
an expression such as `"@fast and not @wip"`. Only scenarios whose tags satisfy
this expression will expand into test functions. Filtering occurs at
macro-expansion time; unmatched scenarios do not generate tests (no runtime
skipping). The `scenarios!` macro will offer the same argument to filter an
entire directory of feature files.

Tag scope:

- Scenario tags inherit all tags declared at the `Feature:` level.
- A rule-owned scenario also inherits tags declared on its `Rule:`.
- For `Scenario Outline`, tags on the outline and on each `Examples:` block
  apply to the expanded cases produced from that block.
- Tag composition uses set union; duplicates are ignored. There is no implicit
  removal or override of inherited tags.
- Each expanded case carries its own effective tag set into reporting and
  harness metadata. The `@allow_skipped` skip policy is derived from that same
  per-case set, so a tag on one `Examples:` block never grants permission to a
  sibling block's rows.

On the code-generation side, every Examples-bearing scenario uses the outline
path, including outlines whose steps contain no placeholders. Placeholder-free
outlines share one step table across their rows and vary only the per-row
metadata and skip policy by the hidden case index. Case attributes, runtime
step arrays, and per-row metadata all follow `ExampleTable::cases()`, the dense
order that drops blank separator rows, so no consumer numbers rows
independently.

**Example:**

```rust,no_run
#[scenario(path = "search.feature", tags = "@fast and not @wip")]
fn search_fast() {}
```

The macro emits a test only when the matched scenario carries the `@fast` tag
and lacks the `@wip` tag.

Grammar and semantics:

- Tokens:
- Tags are identifiers prefixed with `@` and match `[A-Za-z0-9_.:-]+`.
  - Operators: `and`, `or`, `not`.
  - Parentheses `(` `)` group sub-expressions.
- Precedence: `not` > `and` > `or`. Parentheses override precedence.
- Associativity: `and` and `or` are left-associative; `not` is unary-prefix.
- Whitespace is ignored between tokens.
- Tag matching is case-sensitive; operator keywords are case-insensitive.
- Invalid expressions cause a `compile_error!` with a message that includes the
  byte offset of the failure and a short reason.
- Omitting the `tags` argument applies no filter; an explicit `""` or unknown
  tokens (e.g., `&&`, `||`, `!`) are invalid and emit `compile_error!`.
- Empty parentheses `()` and dangling operators (`@a and`, `or @b`, leading
  `and`/`or`) are invalid.
- Matching is set-membership only; tags do not carry values.

Both macros delegate tag-expression parsing to a shared module so that
`#[scenario]` and `scenarios!` share identical grammar and diagnostics.

Extended Backus–Naur Form (EBNF):

```ebnf
expr      ::= or_expr
or_expr   ::= and_expr { "or" and_expr }
and_expr  ::= not_expr { "and" not_expr }
not_expr  ::= [ "not" ] primary
primary   ::= TAG | "(" expr ")"
TAG       ::= "@" IDENT
IDENT     ::= { A..Z | a..z | 0..9 | "_" | "-" | ":" | "." }+
```

Implementation stores the parsed expression as an abstract syntax tree (AST)
shared by both macros so they emit identical diagnostics. `#[scenario]`
continues to default to the first matching scenario but emits a compile error
when a supplied `name` or `index` refers to a scenario that fails the tag
filter. Scenario outlines prune unmatched example rows at expansion, ensuring
the generated `rstest` only contains relevant cases.

Example diagnostic:

```text
error: invalid tag expression at byte 7: expected tag or '(' after 'and'
```

`scenarios!` usage:

```rust,no_run
// Include smoke OR (critical AND not wip):
scenarios!("tests/features/", tags = "@smoke or (@critical and not @wip)");

// Exclude slow:
scenarios!("tests/features/", tags = "not @slow");

// Operator keywords are case-insensitive:
scenarios!("tests/features/", tags = "@SMOKE Or Not @Wip");
```

#### 1.3.5 Rule grouping and wildcard steps

The `gherkin` parser stores scenarios declared under a `Rule:` in
`Feature::rules`, separately from feature-level `Feature::scenarios`. Both
macros therefore select cases through a borrowed flattened view rather than
enumerating `Feature::scenarios` alone. The view preserves AST ownership and
orders cases deterministically:

1. Every feature-level scenario, in source order.
2. Every rule's scenarios, in rule and source order.

Appending rule-owned cases keeps every existing zero-based `index = N`
selection pointing at the same feature-level scenario. Name selection searches
the same flattened sequence, so a rule-owned case resolves by title and a
duplicate title across feature and rule remains an ambiguity reported by index
and line.

A rule-owned case composes its execution context from its containers: the
feature background runs first, then the owning rule's background, then the
case's own steps. Its effective tags are the feature tags, then the rule tags,
then the scenario tags, deduplicated in first-seen order. Feature-level cases
never inherit rule background steps or rule tags. `scenarios!` qualifies a
rule-owned test identifier with the rule name, producing
`{feature_stem}_{rule}_{scenario}`; feature-level identifiers stay
`{feature_stem}_{scenario}`, and the existing numeric-suffix deduplication
still applies.

Composition happens once per selected case. A rule-owned outline substitutes
each Examples row into the same composed step sequence, so every row starts
again from the feature and rule backgrounds and receives its own per-test
fixture instance; a `#[once]` fixture keeps one value shared across rows. A
rule background never enters a feature-level case or a sibling rule's case.

Each composed step retains its own source line and authored keyword. The macros
emit those literals beside the generated step invocation, and the generated
loop appends a localized failure-context block to the deferred non-skip failure
panic. After the existing `ExecutionError` prefix, the block reports
`at <feature path>:<line>`, an optional `rule:` line for a rule-owned scenario,
`scenario:`, an optional `example:` line for an outline row, and `step:` with
the authored keyword and executed text. The labels resolve through the shared
Fluent catalogue at the panic boundary, so the block is built only on failure.
The `fail_on_skipped` panic keeps its `at <feature path>:<line>` suffix, and a
permitted skip records the terminal step's line on `SkippedScenario` and in the
JSON report. The location and authored data remain outside `ExecutionError`,
which stays parser-neutral. See
[#934](https://github.com/leynos/rstest-bdd/issues/934).

Gherkin's `*` step keyword is a wildcard that continues the previous primary
keyword. The parser lists `*` in its keyword classes and matches the `given`
alternative first, so it types every `*` step as `Given` and consumers cannot
rely on `StepType` alone. During Gherkin ingestion the raw textual keyword is
inspected through the shared `rstest_bdd_patterns::resolve_step_type` helper,
which both the macros and the language server call: a trimmed `*` is resolved
to the last primary keyword seen in execution order, or to `Given` when no
primary keyword precedes it. `And` and `But` keep their existing fold in the
macro path, including its look-ahead seeding. The helper recognizes English
conjunctions only; a localized conjunction is treated as a primary keyword, so
a bullet after one continues the parser's reset type. That limitation is
documented in the users' guide. No `Star` keyword variant, wildcard registry
lookup, or new step attribute is introduced, and the registry's keyword
matching stays unchanged.

## Part 2: Architectural and API specification

This part transitions from the user's perspective to the technical
implementation, detailing the procedural macro API, the core architectural
challenges and solutions, and the end-to-end code generation process.

### 2.1 Procedural macro API design

The user-facing functionality is enabled by a suite of procedural macros. Each
macro has a distinct role in the compile-time orchestration of the BDD tests.

- `#[scenario("…")]` or `#[scenario(path = "…", index = N)]` – the primary
  entry point and orchestrator.

  - Arguments:

    - `path: &str`: A mandatory, relative path from the crate root to the
      `.feature` file containing the scenario. The path can be provided as a
      bare string literal or with the explicit `path =` form when other
      arguments are used.

    - `index: usize` (optional): Selects which scenario in the feature file to
      execute. Defaults to `0` when omitted.

  - Functionality: This macro is responsible for the heavy lifting. At
    compile time, it reads and parses the specified feature file, finds the
    matching scenario, and generates a complete, new test function annotated
    with `#[rstest]`. This generated function contains the runtime logic to
    execute the Gherkin steps.

- `#[given("...")]`, `#[when("...")]`, `#[then("...")]` - these macros attach to
  the step implementation functions.

- Argument: An optional string literal representing the Gherkin step text. If
  omitted or containing only whitespace, the pattern is inferred from the
  function name by replacing underscores with spaces. A literal `""` registers
  an empty pattern. Inference preserves whitespace semantics: leading and
  trailing underscores become spaces, consecutive underscores become multiple
  spaces, and letter case is preserved. This avoids duplicating names while
  keeping the macros simple.

  - Functionality: These macros have a single, critical purpose: to
    register the decorated function and its associated metadata (the pattern
    string, keyword, and source location) into a global, discoverable registry.
    They do not generate any executable code on their own.

  The initial implementation delegates registration to the runtime crate's
  `step!` helper. Each macro expands to the original function followed by a
  call to `rstest_bdd::step!`, which internally uses `inventory::submit!` to
  add a `Step` to the registry.

- Data Tables: Step functions may include a single optional parameter declared
  either by annotating it with `#[datatable]` or by naming it `datatable`.
  Legacy consumers can continue to request a `Vec<Vec<String>>`. A future
  `datatable::Rows<T>` newtype will be supported. When implemented, the wrapper
  will materialize the runtime `&[&[&str]]` payload into `Vec<Vec<String>>` and
  invoke `TryFrom<Vec<Vec<String>>>`. The planned implementation will cover
  `Rows<T>` where `T: DataTableRow`. Conversion failures will yield a
  `DataTableError`, and the generated wrapper will format the error's `Display`
  output into the resulting `StepError`, preserving row and column diagnostics.
  The data table parameter must precede any Doc String argument, must not be
  combined with `#[from]`, and a missing table triggers a runtime error.

- Doc strings: A multi-line text block immediately following a step is
  exposed to the step function through an optional `docstring` parameter of type
  `String`. The runner passes the raw block to the wrapper as `Option<&str>`,
  and the wrapper clones it into an owned `String` before calling the step
  function. As with data tables, the parameter must use this exact name and
  concrete type for detection. The wrapper fails at runtime if the docstring is
  absent. A data table must precede any docstring parameter, and feature files
  may delimit the block using either triple double-quotes or triple backticks.
  Section 2.8 specifies the proposed extension for attributed DocStrings and
  caller-provided decoding; its APIs are not yet implemented.

Macro attribute expansion relies on `rstest-bdd-macros::MacroPattern` to
compile and cache regular expressions during macro execution. The helper
delegates to the shared `rstest-bdd-patterns` crate so that compile-time and
runtime code paths agree on placeholder semantics. The cached `Regex` is
exposed to the macro via a `OnceLock`, avoiding repeated compilation when the
same pattern is referenced multiple times within a single expansion.

```mermaid
sequenceDiagram
  autonumber
  actor Dev
  participant Macros as rstest-bdd-macros::MacroPattern
  participant Patterns as rstest-bdd-patterns
  participant Regex as regex::Regex

  Dev->>Macros: MacroPattern::new("Given {n:i32}")
  Dev->>Macros: MacroPattern::regex(span)
  Macros->>Patterns: build_regex_from_pattern(text)
  alt compiled OK
    Patterns-->>Macros: regex source
    Macros->>Regex: Regex::new(source)
    Regex-->>Macros: compiled Regex
    Macros-->>Dev: &Regex (cached via OnceLock)
  else compile error
    Patterns-->>Macros: PatternError
    Macros->>Dev: proc_macro_error3::abort(span, error)
  end
```

Figure: Procedural macros compile patterns through the shared parser and cache
successful results to avoid redundant work within a single expansion.

### 2.2 The core architectural challenge: Stateless step discovery

The most significant technical hurdle in this design is the inherent nature of
Rust's procedural macros. Each macro invocation is executed by the compiler in
an isolated, stateless environment.[^12] This means that when the

`#[scenario]` macro is expanding, it has no direct way to discover the
functions that have been decorated with `#[given]`, `#[when]`, or `#[then]`. It
cannot scan the project's source code, reflect on other modules, or access a
shared compile-time state to build a map of available steps.[^13] This stands
in stark contrast to

`pytest`, which provides a rich runtime plugin system that `pytest-bdd` hooks
into to discover tests and steps dynamically during a collection phase.[^7]

This fundamental constraint of the Rust compiler forces a specific
architectural choice. Several potential solutions exist, but only one aligns
with the project's core goals:

1. **Custom Test Runner:** The framework could provide its own test runner
   binary, similar to the `cucumber` crate which requires a `main` function to
   invoke `World::run(...)`.[^6] This runner would be responsible for
   discovering feature files and step definitions. However, this approach would
   completely bypass

   `rstest` and `cargo test`, violating the primary design goal of seamless
   integration. It would effectively be a reimplementation of `cucumber-rs`, not
    `rstest-bdd`.
2. `build.rs` **Code Generation:** A build script (`build.rs`) could be used to
   parse all `.rs` files in the `tests` directory before the main compilation.
   It could find all the step-definition attributes and generate a single,
   monolithic `steps.rs` file containing a registry of all steps. The
   `#[scenario]` macro could then `include!` this generated file. This approach
   is technically feasible but suffers from major drawbacks: it is complex to
   implement robustly, significantly slows down compilation, is notoriously
   brittle, and often provides a poor experience with IDE tools like
   `rust-analyzer` which may not be aware of the generated code.
3. **Link-Time Collection:** The ideal solution is a mechanism that allows each
   step-definition macro to emit metadata independently, with this metadata
   being collected into a single registry *after* all macros have run. This can
   be achieved by placing the metadata in a specific linker section of the
   compiled object file. At runtime, the application can read this linker
   section to discover all the registered items.

The third option, link-time collection, is the only one that satisfies all
design constraints. It preserves the standard `cargo test` workflow, avoids the
fragility of build scripts, and allows for fully decoupled step definitions.

To surface missing steps earlier, the macros crate maintains a small,
compile‑time registry, and each `#[given]`, `#[when]`, and `#[then]` invocation
records its keyword and pattern there. When `#[scenario]` expands, it consults
this registry and emits a `compile_error!` for any Gherkin step that lacks a
unique definition. Because the registry only sees steps from the current
compilation unit, each entry stores the originating crate’s identifier to avoid
false positives from unrelated crates compiled in the same process. Scenarios
that reference steps in other crates would otherwise fail to compile, so the
crate defaults to a permissive mode that prints warnings for unknown steps.
Enabling the `strict-compile-time-validation` feature turns those warnings into
errors. The registry simply records metadata but reuses the runtime crate’s
pattern‑matching logic during validation, introducing a build-time dependency.
`inventory` is employed later for runtime, cross‑crate discovery and does not
power this compile‑time registry.

Step definitions are recorded per crate and grouped by keyword, enabling direct
lookups without scanning unrelated patterns. When the current crate has no
registered steps, non-strict validation emits a warning and continues, so that
definitions from other crates can satisfy the scenario.

The following sequence diagram illustrates the feature-gated step registration
and scenario validation flow:

```mermaid
sequenceDiagram
  autonumber
  actor Dev as Developer
  participant Attr as Step attribute macro
  participant Reg as validation::steps (gated)
  participant Scen as Scenario macro

  rect rgba(240,248,255,0.6)
    note over Attr: Step attribute expansion
    Dev->>Attr: define step fn(pattern)
    alt feature compile-time-validation
      Attr->>Reg: register_step(keyword, pattern)
      Reg-->>Attr: Ok
    else no feature
      Attr--xReg: registration code not compiled
    end
  end

  rect rgba(240,255,240,0.6)
    note over Scen: Scenario macro expansion & validation
    Dev->>Scen: #[scenario(...)]
    Scen->>Scen: parse steps → ParsedStep{keyword,text,docstring,table, span?}
    alt strict-compile-time-validation
      Scen->>Reg: validate(steps, strict=true)
      Reg-->>Scen: Err(missing with spans)
      Scen-->>Dev: compile_error at missing span
    else compile-time-validation only
      Scen->>Reg: validate(steps, strict=false)
      Reg-->>Scen: warnings (per-span)
      Scen-->>Dev: expanded scenario (with warnings)
    else no validation features
      Scen-->>Dev: expanded scenario (no validation)
    end
  end
```

Continuous integration verifies Rust and Markdown formatting and diagram
rendering. The tools lane installs the pinned `nightly-2026-08-07` `rustfmt`
toolchain and runs `make check-fmt`; contributors use `make fmt` with the same
`FMT_TOOLCHAIN` rather than stable `cargo fmt`. Every workspace member,
including examples, declares `[lints] workspace = true` so the root Clippy,
Rust, and Rustdoc policy applies consistently. The remaining documentation
checks run `make markdownlint` and `make nixie`; the job fails if any
formatting or Mermaid rendering check fails. See
[ADR-0016](adrs/adr-0016-pinned-nightly-rustfmt.md) for the accepted toolchain
and lint-inheritance decision.

Because registration occurs as the compiler encounters each attribute, step
definitions must appear earlier in a module than any `#[scenario]` that uses
them. Declaring a scenario first would trigger validation before the step is
registered, producing a spurious "No matching step definition" error. A UI test
(`scenario_out_of_order`) documents this requirement.

### 2.3 The `inventory` solution: A global step registry

#### Lexical step-library scopes

Named libraries retain inventory registration while partitioning the registry
by declared Rust module. Scenario code passes a closed `StepScope`; lookup uses
only that scope and rejects equally specific candidates. Library order and the
previously matched step are deliberately absent from dispatch, preserving a
lexical, deterministic specification vocabulary. RFC 0001
([explicit step-library scopes](rfcs/rfc-0001-explicit-step-library-scopes.md))
defines the public selection contract, ambiguity model, and tooling scope.

The `inventory` crate provides a clean and powerful abstraction over the
link-time collection mechanism described above. It offers "typed distributed
plugin registration," allowing different parts of a program to submit items
into a collection that can be iterated over at runtime.[^14]

For `rstest-bdd`, this pattern is used to create a global registry of all step
definitions. First, a struct is defined to hold the metadata for each step.
This struct will contain a type-erased function pointer to the user's
implementation, the pattern string to match against Gherkin text, and source
location information for generating clear error messages.

**Definition of the** `Step` **struct (within the** `rstest-bdd` **crate):**

```rust,no_run
// A simplified representation of the step metadata.
#[derive(Debug)]
pub struct Step {
    pub keyword: StepKeyword, // e.g., Given, When, Then, And or But
    pub pattern: &'static StepPattern, // The pattern string from the attribute,
                                       // e.g., "A user has {count} cucumbers"
    // A type-erased function pointer. Arguments will be wired up by the
    // scenario orchestrator in later phases.
    pub run: fn(),
    // Location info for better error messages.
    pub file: &'static str,
    pub line: u32,
}

// This macro call creates the global collection for 'Step' structs.
inventory::collect!(Step);
```

The [`StepKeyword`](../crates/rstest-bdd/src/types/mod.rs) enum implements
`FromStr`. Parsing failures return a `StepKeywordParseError` to ensure invalid
step keywords are surfaced early. Matching ignores case and surrounding
whitespace. All five Gherkin keywords are recognized and `And`/`But` are
resolved to the preceding primary keyword during parsing.

The [`StepPattern`](../crates/rstest-bdd/src/pattern.rs) wrapper encapsulates
the pattern text so that step lookups cannot accidentally mix arbitrary strings
with registered patterns. Each pattern is compiled into a regular expression
when the step registry is initialized, surfacing invalid syntax immediately.
Equality and hashing rely solely on the pattern text. Transient fields like the
cached `Regex` are ignored to preserve identity-by-source-text semantics. The
global registry stores `(StepKeyword, &'static StepPattern)` keys in a
`hashbrown::HashMap` and uses the raw-entry API for constant-time lookups by
hashing the pattern text directly.

Placeholder parsing follows a two-stage pipeline that first tokenizes the
pattern and then translates the resulting tokens into an anchored regular
expression. This architecture keeps the lexing responsibilities focused and
isolated from the regex synthesis step, making it easier to extend placeholder
semantics without touching the compiler.

The lexer (`pattern::lexer::lex_pattern`) walks the pattern once and produces a
sequence of semantic tokens:

- `Token::Literal(String)` — runs of literal text copied verbatim into the
  regex after escaping.
- `Token::Placeholder { start, name, hint }` — captures placeholder metadata;
  the `start` index feeds error reporting while the optional `hint` maps to a
  type-aware sub-pattern.
- `Token::OpenBrace { index }` / `Token::CloseBrace { index }` — unmatched
  braces preserved in the output so literal braces still require doubling.

Escaped braces (`\{`, `\}`) and doubled braces (`{{`, `}}`) remain purely
lexical concerns. Nested placeholders are handled by delegating to
`pattern::placeholder::parse_placeholder`, which understands balanced brace
pairs within a placeholder body. The compiler module applies
`build_regex_from_pattern` to iterate over the tokens, escape literal runs,
replace placeholders with capturing groups, and surface structural mistakes
such as unbalanced braces.

```mermaid
sequenceDiagram
  autonumber
  actor Dev as Developer
  participant SP as StepPattern
  participant LX as lex_pattern (pub(crate))
  participant PP as parse_placeholder (pub(crate))
  participant CP as build_regex_from_pattern (pub(crate))
  participant RX as regex::Regex

  Dev->>SP: compile()
  SP->>CP: build_regex_from_pattern(text)
  CP->>LX: lex_pattern(text)
  loop over pattern bytes
    alt doubled brace or escape
      LX-->>CP: Token::Literal("{" | "}")
    else placeholder start
      LX->>PP: parse_placeholder(bytes, index)
      alt OK
        PP-->>LX: PlaceholderSpec
        LX-->>CP: Token::Placeholder
      else malformed
        PP-->>LX: PatternError
        LX-->>CP: Err(PatternError)
        CP-->>SP: Err(PatternError)
        SP-->>Dev: Err
      end
    else unmatched brace
      LX-->>CP: Token::OpenBrace / Token::CloseBrace
    else literal
      LX-->>CP: Token::Literal
    end
  end
  alt stray depth != 0
    CP-->>SP: Err(PatternError)
    SP-->>Dev: Err
  else balanced
    CP-->>SP: Ok(src)
    SP->>RX: Regex::new(src)
    RX-->>SP: Ok(Regex)
    SP-->>Dev: Ok(())
  end
```

Figure: `compile` delegates to the lexer–compiler pipeline. At compile time,
`StepPattern::compile` returns a `Result<(), regex::Error>`, and
`extract_placeholders` wraps any compile error as
`PlaceholderError::InvalidPattern` at runtime.

Runtime placeholder extraction reuses the same parser. The sequence below
summarizes the call path when placeholders are resolved at runtime.

```mermaid
sequenceDiagram
  autonumber
  participant Runtime as rstest-bdd::extract_placeholders
  participant Patterns as rstest-bdd-patterns

  Runtime->>Patterns: build_regex_from_pattern(pattern_text)
  Patterns->>Patterns: Regex::new(src)
  Patterns->>Patterns: extract_captured_values(&regex, input)
  alt match
    Patterns-->>Runtime: Some(Vec<String>)
    Runtime-->>Caller: Ok(Vec)
  else no match
    Patterns-->>Runtime: None
    Runtime-->>Caller: Err(PlaceholderError::PatternMismatch)
  end
```

Figure: Runtime placeholder extraction delegates to `rstest-bdd-patterns` to
compile a regex and report matches or errors to the caller.

Duplicate step definitions are rejected when the registry is built. Attempting
to register the same keyword and pattern combination twice results in a panic
that points to the conflicting definition so that errors surface early during
test startup.

Placing the `Step` struct in the runtime crate avoids a circular dependency
between the procedural macros and the library. The macros will simply re-export
the type when they begin submitting steps to the registry.

A small convenience macro, `step!`, wraps `inventory::submit!` and directly
constructs a `Step`. It captures the file and line number automatically so that
users only provide the keyword, pattern, and handler when registering a step.

The `#[given]`, `#[when]`, and `#[then]` macros will expand into an
`inventory::submit!` block. This macro call constructs an instance of the
`Step` struct at compile time and registers it for collection.[^14]

At runtime, the code generated by the `#[scenario]` macro can retrieve a
complete list of all step definitions across the entire application simply by
calling `inventory::iter::<Step>()`. This provides an iterator over all
registered `Step` instances, regardless of the file, module, or crate in which
they were defined.

For screen readers: The following class diagram shows the relationships among
the core step types. The `Step` struct references `StepKeyword`, `StepPattern`,
and either `StepFn` (synchronous) or `AsyncStepFn` (asynchronous, see §2.5).

```mermaid
classDiagram
    class Step {
        + keyword: StepKeyword
        + pattern: &'static StepPattern
        + run: StepFn
        + run_async: AsyncStepFn
    }
    class StepKeyword
    class StepFn
    class AsyncStepFn
    class StepFuture~'a~
    class StepContext
    Step --> StepPattern : pattern
    Step --> StepKeyword : keyword
    Step --> StepFn : run (sync)
    Step --> AsyncStepFn : run_async (async)
    AsyncStepFn --> StepFuture~'a~ : returns
    class STEP_MAP {
        + (StepKeyword, &'static StepPattern) => Step
    }
    StepPattern : +as_str(&self) -> &'static str
    STEP_MAP --> Step : maps to
    StepContext --> Step : uses
```

*Figure: Core step types showing both synchronous and asynchronous execution
paths.*

For screen readers: The following class diagram shows the step wrapper
architecture for both synchronous and asynchronous execution modes.

```mermaid
classDiagram
    class StepContext {
    }
    class StepArg {
        pat: Ident
        ty: Type
    }
    class FixtureArg {
        pat: Ident
        name: Ident
        ty: Type
    }
    class Step {
        keyword: StepKeyword
        pattern: StepPattern
        run: StepFn
        run_async: AsyncStepFn
    }
    class StepFn
    class AsyncStepFn
    class StepWrapper
    class AsyncStepWrapper
    StepWrapper : extract_placeholders(pattern, text)
    StepWrapper : parse captures with FromStr
    StepWrapper : call StepFunction
    AsyncStepWrapper : extract_placeholders(pattern, text)
    AsyncStepWrapper : parse captures with FromStr
    AsyncStepWrapper : call async StepFunction
    AsyncStepWrapper : returns StepFuture<'a>
    StepFn <|-- StepWrapper
    AsyncStepFn <|-- AsyncStepWrapper
    StepContext <.. StepWrapper
    StepContext <.. AsyncStepWrapper
    StepArg <.. StepWrapper
    StepArg <.. AsyncStepWrapper
    FixtureArg <.. StepWrapper
    FixtureArg <.. AsyncStepWrapper
    Step o-- StepFn
    Step o-- AsyncStepFn
```

*Figure: Step wrapper architecture for sync and async execution.*

#### Registry interaction diagrams

```mermaid
sequenceDiagram
  autonumber
  actor Dev as Macro User
  participant V as validate_steps_exist
  participant RS as Registry State
  participant VA as Validators
  participant D as Diagnostics

  Dev->>V: validate_steps_exist(steps, strict)
  V->>RS: validate_registry_state(defs, crate_id, strict)
  alt Definitions present
    V->>VA: validate_individual_steps(steps, defs)
    loop each step
      VA->>VA: find_step_matches(step, patterns)
      VA->>VA: validate_single_step(step, kw, matches)
      VA-->>D: Optional (span, message)
    end
    V-->>Dev: Emit per-step diagnostics (if any)
  else No definitions
    RS-->>D: Warning/Errors per strict mode
    V-->>Dev: Report outcome
  end
```

Figure: `validate_steps_exist` drives step validation and diagnostics.

```mermaid
sequenceDiagram
  autonumber
  participant U as Caller
  participant RSO as register_step
  participant RSI as register_step_inner
  participant REG as Registry

  U->>RSO: register_step(pattern, handler)
  RSO->>RSI: register_step_inner(current_crate_id(), ...)
  RSI->>RSI: normalize_crate_id -> Box<str>
  RSI->>REG: Insert step pattern under crate key
  REG-->>U: Registered
```

Figure: Step registration flows through a thin wrapper to the registry.

```mermaid
classDiagram
    class StepKeyword
    class StepPattern {
        +new(pattern: &str)
        +compile()
        +as_str()
    }
    class CrateDefs {
        +patterns(keyword: StepKeyword): &[StepPattern]
        +is_empty()
    }
    class ParsedStep {
        +text: String
    }
    class StepRegistry {
        +REGISTERED: Mutex<HashMap<String, CrateDefs>>
        +register_step_inner(keyword: StepKeyword, pattern: &syn::LitStr, crate_id: impl Into<String>)
        +register_step(keyword: StepKeyword, pattern: &syn::LitStr)
        +register_step_for_crate(keyword: StepKeyword, literal: &str, crate_id: &str)
        +validate_steps_exist(steps: &[ParsedStep], strict: bool): Result<(), syn::Error>
    }
    StepRegistry --> CrateDefs
    CrateDefs --> StepPattern
    StepRegistry --> ParsedStep
    StepRegistry --> StepKeyword
```

Figure: Core types involved in registration and validation.

### 2.4 The macro expansion process: A compile-time to runtime journey

The interaction between the user's code, the `rstest-bdd` macros, and the final
test execution can be broken down into a sequence of compile-time and runtime
events.

**1.** `#[given]` **Expansion (Compile-Time)**

- **Input Code:**

```rust,no_run

#[given("a user exists")]
fn given_i_am_a_user(mut user_context: UserContext) { /\*... \*/ }
```

- **Macro Action:** The `#[given]` proc-macro parses its attribute string
  (`"a user exists"`) and the function it's attached to. It then generates an
  `inventory::submit!` block. This block contains the static definition of a
  `Step` struct, where the `run` field is a type-erased pointer to a wrapper
  around the `given_i_am_a_user` function.

**2.** `#[scenario]` **Expansion (Compile-Time)**

- **Input Code:**

```rust,no_run
fn test_sample_scenario(my_fixture: MyFixture) { /\* final assertion \*/ }
```

- **Macro Action:**

1. The `#[scenario]` proc-macro performs file reads to load the contents of
   `f.feature`.
2. It uses a Gherkin parser crate (such as `gherkin` [^15]) to parse the feature
   file content into an abstract syntax tree (AST).
3. It traverses the AST to find the `Scenario` with the name "Sample Scenario".
4. During compilation, the macro validates that each Gherkin step has a
   matching definition recorded by the step macros and emits `compile_error!`
   when one is missing. At runtime, the generated test still performs lookup via
    `inventory::iter::<Step>()` to resolve the concrete function and to perform
   placeholder matching and argument extraction.
5. Using the `quote!` macro [^16], it generates a completely new Rust function.
   This generated function replaces the original

   `test_sample_scenario` function.
6. The generated function is annotated with `#[rstest]`, and it preserves the
   original function's signature, including the `my_fixture: MyFixture`
   argument. This is critical for ensuring `rstest`'s dependency injection
   continues to work.
7. The body of this new, generated function contains the runtime logic for the
   BDD test:

   - It initializes a context or state object for the scenario.

   - It iterates through the steps of "Sample Scenario" as defined in the
     Gherkin AST.

   - For each Gherkin step, it iterates through the global step registry again
     (this time at runtime) by calling `inventory::iter::<Step>()`.

   - It finds the correct registered `Step` by matching the Gherkin step's text
     against the `pattern` field of each registered `Step`.

   - If a match is found, it parses any arguments from the Gherkin text.

   - It invokes the `run` function pointer from the matched `Step` struct,
     passing it the necessary context (which includes access to fixtures and
     step arguments).

   - After the step-execution loop, it includes the user's original code from
     the body of `test_my_scenario`.

### 3. Test execution (runtime)

1. The user runs `cargo test`.
2. The `rstest` test runner discovers the generated `test_my_scenario` function.
3. `rstest` first resolves and provides the `my_fixture` dependency.
4. `rstest` then executes the body of the generated function.
5. The generated code looks up each step using a map built from the global step
   registry. This map is initialized once via `LazyLock`, avoiding repeated
   iteration over `inventory::iter`. Fixtures like `my_fixture` are made
   available to the step functions through the context object passed to the
   call site.
6. If all steps pass, the original code from the user's `test_my_scenario`
   function body is executed.

This architecture successfully bridges the gap between the stateless
compile-time world of procedural macros and the stateful, ordered execution
required for a BDD scenario, all while remaining fully compatible with the
`rstest` framework.

### 2.5 Async step execution

The step execution model described in §2.4 is synchronous: step wrappers are
function pointers that execute immediately and return a `Result`. This section
describes the asynchronous execution model that enables async scenario tests
under Tokio. For the full architectural decision record, see
[ADR-0001](adrs/adr-0001-async-fixtures-and-test.md).

> **Implementation status:** Async scenario execution is now implemented for
> Tokio current-thread mode. The `scenarios!` macro accepts
> `runtime = "tokio-current-thread"`, and `#[scenario]` detects `async fn` test
> signatures. Step definitions may be `async fn` and are awaited sequentially
> via the registered async wrapper (`AsyncStepFn`). ADR-0027 moves runtime
> selection into harness adapters and attribute policy plugins, and
> `scenarios!` now treats `runtime = "tokio-current-thread"` as a
> compatibility alias for Tokio harness selection.

#### 2.5.1 Motivation

Many Rust applications use Tokio for asynchronous I/O, and their integration
tests naturally involve async operations such as HTTP requests, database
queries, and message queue interactions. Without native async support, step
definitions must resort to blocking the runtime with `block_on` calls or
restructuring tests to avoid async fixtures entirely.

The async execution model addresses this by:

- Supporting `async fn` step definitions that are awaited sequentially.
- Preserving compatibility with `rstest` asynchronous fixtures.
- Maintaining the existing `skip!` and panic interception behaviour.

#### 2.5.2 Step future type

Async step wrappers return a boxed future tied to the lifetime of the borrowed
`StepContext`. The returned future cannot be `'static` because it may hold
references to fixtures stored in the context.

For screen readers: The following Rust snippet shows the type aliases for async
step execution.

```rust,no_run
use std::future::Future;
use std::pin::Pin;

/// The future returned by an async step wrapper.
type StepFuture<'a> =
    Pin<Box<dyn Future<Output = Result<StepExecution, StepError>> + 'a>>;

/// An async step function pointer.
type AsyncStepFn = for<'ctx, 'fixtures> fn(
    &'ctx mut StepContext<'fixtures>,
    &'ctx str,                          // step text
    Option<&'ctx str>,                  // docstring
    Option<&'ctx [&'ctx [&'ctx str]]>,  // datatable
) -> StepFuture<'ctx>;
```

*Figure: Type aliases for async step wrappers.*

#### 2.5.3 Dual execution model

Async support coexists with the synchronous implementation. The execution model
is selected per scenario or per `scenarios!` invocation:

- **Synchronous pipeline (default):** Step wrappers are called and return
  immediately. This is the existing behaviour and remains the default for
  backwards compatibility.
- **Async pipeline (opt-in):** Step wrappers return futures that the scenario
  runner awaits sequentially. This mode is activated when a scenario test uses
  `#[tokio::test]` annotation with an explicit `async fn` scenario.

The legacy `runtime = "tokio-current-thread"` argument to `scenarios!` is a
compatibility alias (per ADR-0027) that resolves to
`harness = rstest_bdd_harness_tokio::TokioHarness`. This generates synchronous
(not `async fn`) scenario test functions executed via `TokioHarness`, which
provides the Tokio current-thread runtime. Async step functions are awaited to
completion under this alias, exactly as under the explicit harness form,
because the harness awaits the scenario body
([ADR-0033](adrs/adr-0033-await-scenario-bodies-through-the-harness-boundary.md)).

Sync step definitions are normalized into the async interface by wrapping their
result in an immediately ready future. This allows mixed sync and async step
definitions within a single scenario when async mode is enabled.

For screen readers: The following sequence diagram shows how a synchronous step
definition executes through the async pathway, including the registry lookup
and the immediate resolution of the wrapped future.

```mermaid
sequenceDiagram
    actor TestCode
    participant Registry
    participant Step
    participant SyncWrapper
    participant AsyncWrapper
    participant TokioRuntime

    TestCode->>Registry: find_step_with_metadata(keyword, text)
    Registry->>Registry: resolve_step(keyword, text)
    Registry-->>TestCode: ResolvedStep (records the step as used)
    TestCode->>TestCode: project run_async

    TestCode->>TokioRuntime: spawn(async move { call AsyncStepFn })

    Note over TestCode,AsyncWrapper: Async execution of a sync-defined step

    TokioRuntime->>AsyncWrapper: async_fn(&mut ctx, text, doc, table)
    AsyncWrapper->>SyncWrapper: call sync_wrapper(&mut ctx, text, doc, table)
    SyncWrapper-->>AsyncWrapper: Result~StepExecution, StepError~
    AsyncWrapper-->>TokioRuntime: StepFuture (ready(Result))
    TokioRuntime-->>TestCode: await StepFuture => Result
```

*Figure: Async execution of a sync-defined step via the normalized async
wrapper.*

When a scenario runs in synchronous mode but references an `async fn` step
definition, the framework rejects this at compile time. The step wrapper
generated for synchronous execution cannot await a future, so the macro emits a
`compile_error!` diagnostic indicating that the step requires async mode. This
fail-fast behaviour prevents silent runtime issues.

#### 2.5.4 Tokio current-thread mode

The initial implementation targets Tokio current-thread mode (
`#[tokio::test(flavor = "current_thread")]`). This mode aligns with the existing
`RefCell`-backed fixture model:

- Step futures may be `!Send` because they execute on a single thread.
- Steps can hold `RefMut` guards or `&mut T` borrows across `.await` points.
- No additional synchronization primitives are required for mutable fixtures.

Multi-thread mode (`#[tokio::test(flavor = "multi_thread")]`) requires step
futures to be `Send`, which would necessitate redesigning the fixture storage
model. This is deferred to a follow-on ADR.

For screen readers: The following diagram shows the async step execution flow.

```mermaid
sequenceDiagram
    autonumber
    participant Test as Scenario Test
    participant Runner as ScenarioRunner
    participant Registry as StepRegistry
    participant Wrapper as AsyncStepWrapper

    Test->>Runner: execute_async(scenario)
    loop for each Gherkin step
        Runner->>Registry: lookup(keyword, text)
        Registry-->>Runner: AsyncStepFn
        Runner->>Wrapper: call(ctx, text, docstring, table)
        Wrapper-->>Runner: StepFuture<'a>
        Runner->>Runner: .await StepFuture
        alt step panics or skips
            Runner->>Runner: catch_unwind / intercept skip
        end
    end
    Runner-->>Test: scenario result
```

*Figure: Sequence diagram for async step execution.*

#### 2.5.5 Macro integration

Manual scenario tests can opt into async execution by annotating the test
function with `#[tokio::test]` and declaring it `async fn`.

For auto-generated tests, ADR-0027 introduces a harness adapter selection path.
The legacy `runtime = "tokio-current-thread"` argument is retained as
compatibility syntax and now resolves to
`rstest_bdd_harness_tokio::TokioHarness` (activated in roadmap item 9.2.4). The
macro emits a deprecation warning when this legacy syntax is used, recommending
migration to the explicit form
`harness = rstest_bdd_harness_tokio::TokioHarness`.

When the runtime compatibility alias is activated, the generated scenario test
function is synchronous (not `async fn`), and the `TokioHarness` provides the
Tokio current-thread runtime for step execution. Async step definitions are
awaited to completion under this mode, exactly as under the explicit harness
form: the harness awaits the scenario body, and each async step runs through
its native async handler
([ADR-0033](adrs/adr-0033-await-scenario-bodies-through-the-harness-boundary.md)).
Users no longer need to move such scenarios to manual `#[tokio::test]`
bindings.

#### 2.5.6 Unwind and skip handling

The synchronous runner uses `std::panic::catch_unwind` to intercept panics and
`skip!` requests. For async steps, the implementation must use a `Future`-aware
catch mechanism (for example, `futures::FutureExt::catch_unwind` or an
equivalent).

Key behaviours preserved in async mode:

- Panics are captured with step index, keyword, and text context.
- `skip!` continues to halt execution and record a skipped outcome.
- Feature and scenario metadata remain available in failure reports.

#### 2.5.7 Current-thread limitations

Tokio current-thread mode has documented limitations that affect step authoring:

- **Blocking operations:** Calls to `std::thread::sleep`, synchronous I/O, or
  CPU-intensive work block the runtime thread and can stall the scenario. Move
  blocking work to `tokio::task::spawn_blocking`.
- **`tokio::spawn` with `!Send` futures:** Code that spawns tasks with
  `tokio::spawn` will fail if the captured future is `!Send`. Use `spawn_local`
  with a `LocalSet` instead, or select multi-thread mode when available.
- **Nested runtimes:** Creating a new Tokio runtime inside a step will panic.
  Avoid `Runtime::block_on` within step definitions.

These constraints are inherent to the current-thread execution model and should
be considered when designing step implementations.

#### 2.5.8 Skip routes that do not unwind

`skip!` implements skipping as a panic carrying a `SkipRequest` payload, which
a generated wrapper catches. That mechanism is unavailable in a test profile
compiled with `panic = "abort"`, and in the Cranelift backend shipped by
rustup, which cannot unwind. In those builds a `skip!` aborts the test process
instead of recording a skip. A failing step still fails there; skipping is the
only outcome that depends on unwinding in order to succeed.

Two routes record a skip without a panic. ADR-0036 records the decision and its
alternatives.

The first is a scenario precondition,
`#[scenario(path = "…", skip_unless = predicate)]`, where `predicate` is a
`fn() -> Result<(), E>` with `E: Display`. The generated test calls it before
the step loop. An `Err` feeds its `Display` text into the same skip handler that
`skip!` uses, so `fail_on_skipped`, `@allow_skipped` and the reporting schema
are unchanged. A precondition skip has no executed step, so diagnostics record
every scenario step as bypassed by treating the absent skip index as "before
step 0". The predicate takes no fixtures and runs once per generated test,
including each outline row. It is evaluated before the generated fixture
prelude, so a rejected predicate records a skip even when a fixture would
return an error; a passing predicate leaves the fixture error to propagate.
When a harness adapter is configured, the predicate is evaluated before the
adapter runs, and a rejected scenario records its skip through the same handler
without constructing the adapter.

The second is a returned skip. `StepError` gains a `Skipped { message }`
variant, and `rstest_bdd::skipped("reason")` constructs it as a `StepResult`.
The wrapper's return bridge detects `Result<T, StepError>` by type identity,
using the same inherent-method precedence as the Result/value probe in
ADR-0019, and maps the variant to `StepExecution::Skipped` before failure
classification. No `Any`, `'static`, `Send` or `Error` bound is added to step
error types, so existing borrowed error types keep working. Because the mapping
lives in the shared wrapper emission, `#[scenario]`, `scenarios!` and the
parser-neutral runner all observe the returned skip identically.

The retained contract is that `fail_on_skipped` still fails a scenario that
lacks `@allow_skipped`. That forced failure is intentional, is recorded before
the failure, and can terminate an abort build; the non-unwinding routes remove
the dependency on unwinding for *successful* skips, not for deliberate policy
failures. `skip!` remains supported and documented as requiring unwinding.

### 2.6 Runtime execution module

The `rstest_bdd::execution` module provides the runtime infrastructure for step
execution, centralizing policy decisions that were previously embedded in the
codegen layer. This separation keeps macro-generated code lightweight and makes
runtime behaviour easier to test independently.

ADR 0018 records the accepted design for parser-neutral plans and a canonical
structured scenario runner built on this module. Stage 1 of that decision —
§2.6.4's types and the two runners — has **landed**; the remaining staged work
is the migration of the Gherkin frontend onto it and the lifecycle hooks, and
is recorded in `docs/roadmap.md` under 13.1.1, 13.2.1 and 13.3.1.

#### 2.6.1 Design rationale

Prior to this refactoring, the macro crate generated inline helper functions
for fixture validation, skip message encoding/decoding, and step execution.
This embedded policy decisions (sync vs async, error handling) within the code
generation layer, creating architectural drift between the lightweight codegen
principle and actual implementation.

The solution moves these helpers to a dedicated runtime module:

- **`execute_step`**: Core step execution logic (registry lookup, fixture
  validation, handler invocation, result handling). Returns
  `Result<Option<Box<dyn Any>>, ExecutionError>` with structured error variants.
- **`ExecutionError`**: Enum capturing all execution failure modes:
  - `Skip { message }`: Control flow signal for skipping scenarios
  - `StepNotFound { index, keyword, text, ... }`: Unregistered step pattern
  - `MissingFixtures(Arc<MissingFixturesDetails>)`: Required fixtures
    unavailable
  - `HandlerFailed { index, keyword, text, error, ... }`: Step handler returned
    error
- **`validate_required_fixtures`**: Fixture availability checking that returns
  `Result<(), ExecutionError>`. When fixtures are unavailable, returns
  `Err(ExecutionError::MissingFixtures(Arc<MissingFixturesDetails>))` instead
  of panicking. Callers (primarily `execute_step`) propagate this Result
  through the structured error flow

#### 2.6.2 RuntimeMode and TestAttributeHint

The `RuntimeMode` enum defines available execution strategies:

```rust
pub enum RuntimeMode {
    Sync,              // Default synchronous execution
    TokioCurrentThread, // Tokio current-thread runtime
}
```

The `TestAttributeHint` enum provides compile-time guidance for attribute
generation:

```rust
pub enum TestAttributeHint {
    RstestOnly,                    // Generate #[rstest::rstest] only
    RstestWithTokioCurrentThread,  // Add #[tokio::test(flavor = "current_thread")]
}
```

These enums now live in `rstest-bdd-policy`, which acts as the shared source of
truth for both the runtime crate and the proc-macro crate. The runtime module
re-exports them from `rstest_bdd::execution` to preserve the public API, while
the macro crate imports them directly from `rstest-bdd-policy`. That eliminates
the manual synchronization risk that existed when each crate kept its own copy.

ADR-0027 supersedes these enums with harness adapters and attribute policy
plugins. The harness adapter selects the execution strategy (sync, Tokio, GPUI,
etc.), while an attribute policy plugin supplies the test attributes that must
decorate generated scenario functions. This avoids embedding Tokio or GPUI
knowledge in the core runtime and macro crates, keeping dependencies opt-in.

#### 2.6.3 Generated code structure

With this architecture, macro-generated step executors become thin wrappers:

```rust
fn __rstest_bdd_execute_single_step(...) -> Result<Option<Box<dyn Any>>, ExecutionError> {
    rstest_bdd::execution::execute_step(...)
}

fn __rstest_bdd_extract_skip_message(error: &ExecutionError) -> Option<Option<String>> {
    // Returns Some(Some(msg)) for skip with message,
    //         Some(None) for skip without message,
    //         None for non-skip errors
    if error.is_skip() {
        Some(error.skip_message().map(String::from))
    } else {
        None
    }
}
```

This reduces generated code size and centralizes policy logic where it can be
tested and modified without regenerating macro output.

#### 2.6.4 The parser-neutral scenario runner

`rstest_bdd::runner` is ADR-0018's Stage 1. It executes a scenario the caller
has already parsed, and it holds no frontend types: no `gherkin`, no Markdown,
no Trymark, no process or reporter types. A non-Gherkin frontend therefore
keeps its own source paths and line numbers all the way into the outcome.

The surface is four groups of types and two functions.

- **Source identity** — `SourcePath` and `SourceLocation`. `SourcePath` is an
  opaque source identifier backed by static or shared text: it is supplied by
  the frontend, not a filesystem path the runner will open. It is an enum with a
  `Static` and a `Shared` variant rather than a bare `Cow`, so the common
  compile-time case clones by copy. `SourceLocation` adds a one-based line and
  an optional column, and its constructor rejects line zero in every profile.
- **The plan** — `ScenarioPlan`, its `StepInvocation` entries, and
  `ScenarioPlanBuilder`, the single construction path. A plan is `Clone` and
  `'static`; step text and tags are `Cow<'static, str>` so the macro path
  borrows its literals while a dynamically parsed frontend owns its strings,
  and either way the plan outlives the buffer it was parsed from. Fields are
  private and the type is deliberately not `#[non_exhaustive]`: external
  construction and exhaustive destructuring are already impossible, so the
  attribute would add nothing.
- **The outcome** — `ScenarioOutcome`, `ScenarioStatus`, `StepOutcome`,
  `StepStatus`, `ScenarioSkip`, `ScenarioFailure`, `FailureSite`, `FailureKind`
  and `ValueFate`. The outcome is opaque for the same reason: every payload
  sits behind an accessor, and the status enums are fieldless, so a
  representation change is not a breaking change to a caller's `match`.
- **The scope** — `ScenarioScope` and its `NoHooks` default, which carry the
  `StepContext` and the `fail_on_skipped` input into a run.
- **The runners** — `run_scenario` and `run_scenario_async`, thin adapters over
  `engine::drive_sync::drive` and `engine::drive_async::drive`.

`engine/policy.rs` holds every decision a run makes; the drivers walk the plan
and stop at the first terminal event, and contain no policy of their own. This
is what makes the synchronous and asynchronous paths comparable rather than
merely similar: both classify and assemble through the same code, and the
property suite asserts that the two produce *equal outcomes* for a plan whose
every step is registered in `StepExecutionMode::Both` (INV-5). The two loops
themselves are deliberately not shared — see D23 in the ExecPlan — because the
abstraction that would merge them is exactly the thing under test.

Two contracts are worth stating here because they are choices rather than
consequences. A step failure is **returned** in the outcome rather than
unwound, so a panicking step body does not take a caller's harness down. And a
run whose skip is permitted reports `ScenarioStatus::Skipped`, not a failure:
`ScenarioOutcome::into_harness_result` is the one canonical place the
`fail_on_skipped` policy is folded, and it also rejects a plan that parsed to
no invocations. `is_passed` is deliberately not that fold, and the two disagree
in the permitted-skip case.

**Source-neutral diagnostics** (roadmap 13.1.2, ADR-0018). The outcome carries
the plan's `ScenarioIdentity` — its path and optional scenario line — for every
status, and `ScenarioFailure` is an opaque struct over a private representation
rather than a public enum. A step failure stores the failing invocation's own
`SourceLocation`; a forced skip stores the whole `ScenarioSkip`, including the
skipping step's location; an empty plan stores none. The read surface is
`step_source`, `skip`, `scenario_path`, and `scenario_line`, with `FailureSite`
as the matchable projection and `FailureKind` as the classification. `Display`
renders a step failure's step path when present and the scenario path
otherwise; an ambiguous-step failure is the exception, rendering the registry's
stored message with no plan path. A forced skip or an empty plan renders no
path either, and a reporter reads the document from `scenario_path`. It never
reads the plan's path out of an `ExecutionError`: locations are carried by the
outcome, not inferred from error text. The step index is the documented join
key for a frontend's richer source map, and it names `plan.steps()[index]`. The
runtime error types are unchanged, and `execution/error/shape_tests.rs` is a
compile-time tripwire that stops the build if any of them gains a variant or
field.

#### 2.6.5 Runner-to-report conversion and failure status

ADR 0044 records the one-way projection from a runner outcome to a reporting
record. `reporting::conversion::record_from(plan, outcome)` is the single
production conversion: the plan supplies the scenario's name, path, optional
line, tags, step-library scope and its own `allow_skipped` permission, while
the outcome supplies the status, the forced-failure consequence, the failure
kind and the terminal invocation's coordinates. The pair is validated before a
record is built — including the scenario name, tags, scope and skip permission
from the outcome's private bound-plan snapshot, each recorded step's index,
keyword, text and source, and each step's docstring and data table against the
planned invocation at that position — so a contradictory or mismatched pair is
a typed `ConversionError` rather than a false record, and reporting depends on
the runner without the runner depending on reporting or a frontend. The status
and skip-policy decision lives in a heap-free `Copy` kernel,
`reporting::conversion::decision`, which the public conversion calls after
extracting its inputs in `reporting::conversion::validate`; Kani explores that
kernel symbolically.

`reporting::ScenarioStatus` gains a non-exhaustive `Failed(FailedScenario)`
variant; `FailedScenario` is opaque and carries the failure kind plus optional
scenario and terminal coordinates. `ScenarioRecord::line()` is `Option<u32>`
and serializes as `null` when the frontend omitted the line. JSON, JUnit and
the diagnostics registry dump emit the failure kind and terminal coordinates;
an empty plan is classified as `FailureKind::EmptyPlan` (wire label
`empty_plan`) so it is distinct from an `Other` step failure without terminal
coordinates, and the *task* counts in JUnit follow one mapping — pass
`(1, 0, 0)`, ordinary skip `(1, 1, 0)`, forced skip `(1, 1, 1)` (including a
precondition skip forced by policy), failure or empty plan `(1, 0, 1)` —
exposed as `reporting::junit::counts`. Conversion compares the outcome's
private bound-plan snapshot (scenario name, tags, step-library scope, the
plan's own `allow_skipped` permission, and each step's docstring and table)
with the plan it is handed, so a same-location plan cannot relabel a run. The
compatibility boundary and the skip-permission rule (the record carries the
plan's `@allow_skipped` decision, not the ambient effective permission) are
recorded in ADR 0044 and the v0.8.0 migration guide.

Generated tests build a `ScenarioPlan` once, route each step result through the
runner's `absorb` and `step_outcome` in the macro support bridge, assemble with
the runner's `assemble`, and publish once through `record_from`; the
`skip_unless` rejection goes through `runner::precondition_skip`. A pass is
recorded only at the completion boundary, and the guard's `recorded` flag
prevents a second record after a failure or skip. For an awaited scenario
without a harness, the generated body passes its outcome to the guard before
the guard can drop, so a future cancelled at a suspension point in a step or in
the user body publishes nothing. `assemble` treats an empty plan as an
`EmptyPlan` failure before it interprets any terminal, including a precondition
rejection; the precondition bridge panics with the empty-plan diagnostic rather
than claiming `fail_on_skipped`. The completion boundary likewise publishes
through `publish_completion`, which folds the assembled outcome after
publishing, so an empty generated scenario publishes one failed record and
fails the harness instead of returning a green test.

### 2.7 Harness adapters and attribute policy plugins (ADR-0027, ADR-0007)

Framework-specific test harnesses (Tokio, GPUI, Bevy, and others) should not
inflate the default dependency graph of the core runtime or macros. ADR-0027
introduces a harness adapter layer and a small attribute policy plugin
interface so those integrations live in opt-in crates.

#### 2.7.1 Harness adapter core (`rstest-bdd-harness`)

The harness adapter layer isolates runtime execution from framework details.
The core crate defines:

- A small harness adapter trait that executes a scenario runner closure inside
  a harness-specific environment.
- Shared types describing the scenario runner entry point and harness-provided
  fixtures (for example, GPUI's `TestAppContext`).
- A default `StdHarness` implementation that runs the synchronous pipeline
  without an async runtime or UI harness.

The `#[scenario]` and `scenarios!` macros accept `harness = path::ToHarness`,
defaulting to `StdHarness` when omitted. The generated test body delegates to
the chosen harness adapter, which controls runtime setup, teardown, and any
framework-specific fixture injection. For recognized first-party harness paths,
the macro also infers the matching default attribute policy when
`attributes = ...` is omitted.

Phase 9.1 implements the core crate with the following interfaces:

```rust,no_run
use rstest_bdd_harness::{
    HarnessAdapter, ScenarioMetadata, ScenarioRunRequest, ScenarioRunner,
    StdHarness,
};

let request = ScenarioRunRequest::new(
    ScenarioMetadata::new(
        "tests/features/login.feature",
        "Successful login",
        12,
        vec!["@smoke".to_string()],
    ),
    ScenarioRunner::new(|()| "ok"),
);

let harness = StdHarness::new();
assert_eq!(harness.run(request).expect("std harness should not fail"), "ok");
```

`ScenarioMetadata`, `ScenarioRunner<'a, C, T>`, and
`ScenarioRunRequest<'a, C, T>` are the shared runner primitives for first-party
and third-party harness crates. ADR-0007 introduces `HarnessAdapter::Context`
so harnesses can inject typed, framework-specific resources at the runner
boundary without thread-local conventions.

Phase 9.3.6 adds dedicated `StdHarness` behavioural coverage for parity with
the Tokio harness test surface. The behavioural suite validates three baseline
guarantees: request metadata remains available on the harness boundary, the
runner closure executes exactly once and returns its value, and panics raised
inside the runner propagate through `StdHarness::run` without being swallowed.

The optional `localization` feature extends the core with the shared Fluent
catalogue (`crates/rstest-bdd-harness/i18n/`), the `localization` module and
its loader state, and the `panic_message` renderer. `rstest-bdd` re-exports
those items, so runtime paths and localized diagnostics are unchanged. A
harness adapter that reports panic diagnostics, such as
`rstest-bdd-harness-gpui`, enables the feature instead of depending on the
runtime crate. See the
[ADR-0027 amendment](adrs/adr-0027-harness-adapter-crates-for-framework-specific-test-integration.md).

#### 2.7.2 Attribute policy plugins

Harnesses frequently require a specific test attribute (for example,
`#[tokio::test]` or a GPUI test attribute). To avoid hard-coding those
attributes in `rstest-bdd-macros`, attribute policy plugins provide a simple
opt-in layer:

- `rstest-bdd-harness` defines a minimal attribute policy interface that
  supplies a list of test attributes to apply during macro expansion.
- The `#[scenario]` and `scenarios!` macros accept
  `attributes = path::ToPolicy` or infer a policy from the chosen harness.
- Policies live in separate crates so additional attributes can be introduced
  without adding framework dependencies to the core runtime or macros.

Phase 9.1 provides this interface in `rstest-bdd-harness`:

```rust,no_run
use rstest_bdd_harness::{AttributePolicy, DefaultAttributePolicy};

let attrs = DefaultAttributePolicy::test_attributes();
assert_eq!(attrs.len(), 1);
assert_eq!(attrs[0].render(), "#[rstest::rstest]");
```

The default policy intentionally emits only `#[rstest::rstest]`, preserving a
framework-agnostic baseline while Tokio and GPUI policies move to opt-in
adapter crates. That value is the policy API's canonical description; the macro
layer substitutes the consuming manifest's resolved `rstest` root when it
generates the attribute, so a renamed dependency is addressed by its alias
(ADR-0031).

#### 2.7.3 Macro integration (Phase 9.2)

The `#[scenario]` and `scenarios!` macros accept two new optional parameters:

- `harness = path::ToHarness` — a type implementing `HarnessAdapter` and
  `Default`.
- `attributes = path::ToPolicy` — a type implementing `AttributePolicy`.

Both accept `syn::Path` values so users can reference types from any crate.
Omitting both preserves exact backward compatibility.

**Compile-time trait-bound assertions (Phase 9.2.1).** Rust procedural macros
cannot call user-defined trait methods at expansion time. The macro cannot
evaluate `AttributePolicy::test_attributes()` for an arbitrary user-provided
type during expansion. Instead, the macro emits compile-time const trait-bound
assertions:

```rust
const _: () = {
    fn __assert_harness<T: rstest_bdd_harness::HarnessAdapter + Default>() {}
    fn __call() { __assert_harness::<UserHarness>(); }
};
```

These assertions validate the type at compile time and produce clear errors
when the type does not implement the required trait.

**Execution delegation (Phase 9.2.2).** When `harness` is specified, the
generated test body delegates scenario execution through the harness adapter.
The macro wraps the runtime portion of the test (context setup, step executor
loop, skip handler, context postlude, and user block) in a
`ScenarioRunner<'_, C, T>` body. Item definitions (constants, inner `fn` and
`struct`) remain outside the body because they are Rust items visible by name
resolution, not captured variables.

The generated delegation code:

1. Constructs a `ScenarioMetadata` from compile-time constants (feature path,
   scenario name, line number, tags).
2. Wraps the runtime execution in
   `ScenarioRunner::new_async(move |ctx, run_mode| async move { ... })`, where
   `ctx` has type `<HarnessType as HarnessAdapter>::Context` and `run_mode` is
   the `RunMode` the harness selected.
3. Bundles metadata and runner into `ScenarioRunRequest::new(metadata, runner)`.
4. Instantiates the harness via `<HarnessType as Default>::default()`.
5. Calls `<HarnessType as HarnessAdapter>::run(&harness, request)`
   (UFCS avoids requiring the trait to be in scope).

The `Default` requirement enables zero-config harness instantiation from
proc-macro generated code without needing to evaluate arbitrary user
expressions at expansion time. `StdHarness` derives `Default`; third-party
harness types must also implement `Default`.

For fallible scenarios (`Result<(), E>` return type), the closure's return type
is `Result<(), E>`. `HarnessAdapter::run` now returns `HarnessResult<T>`, so
`T = Result<(), E>` composes naturally as `HarnessResult<Result<(), E>>`.
Macro-generated tests call `unwrap_or_else(|err| panic!(...))` at the harness
boundary, preserving scenario-level `Result<(), E>` behaviour while surfacing
harness initialization failures as fatal test infrastructure errors with the
underlying `HarnessError` detail.

**Run modes (ADR-0033).** The decision is recorded in
[ADR-0033](adrs/adr-0033-await-scenario-bodies-through-the-harness-boundary.md).
The scenario body is generated once, in async form, and the harness chooses
how to drive it. `ScenarioRunRequest::run` drives it on the current thread and
passes `RunMode::Blocking`; `ScenarioRunRequest::run_async` returns it as a
future for the harness to await and passes `RunMode::Async`. The generated
`__rstest_bdd_process_harness_step` executor reads the mode for every step:
under `Async` it awaits `execution::execute_step_async`, the same native async
path an `async fn` scenario uses, and under `Blocking` it calls
`execution::execute_step`, whose synchronous handlers never suspend. A body
driven by `run` therefore completes on its first poll, and `run` panics rather
than hangs if a handwritten body suspends. The user's block is placed in a
synchronous closure inside the body, so a scenario function declared without
`async` cannot use `.await`. Because a harness may drop the body's future at a
suspension point, a harness-driven scenario's report guard records a pass only
after the body has called `complete` on it, which is the body's last act; a
scenario abandoned part-way records nothing. Three internal types keep this
selection in one place: `StepDriver` chooses the executor for a scenario,
`StepCall` describes the call the step loop makes to it, and `BlockPlacement`
describes where the user's block sits. Regular and outline scenarios share
them, so the two shapes cannot select different executors.

A gauss migration on v0.6.0-beta3 showed that the outer generated GPUI test
body did not consume a fallible scenario's `Result`, producing
`unused_must_use` under `-D warnings`. This is a generated-wrapper defect, not
a reason to weaken the fallible-scenario contract: every harness path must
consume or propagate the scenario result. Unit-returning scenario functions
already propagate fallible step errors and remain the simpler shape when the
user body does not itself need `?` (ADR-0006; roadmap 11.3.2).

**Context handoff (Phase 9.4.1 / ADR-0007).** The harness contract now includes
an associated context type:

```rust,no_run
pub trait HarnessAdapter {
    type Context;

    fn run<T>(
        &self,
        request: ScenarioRunRequest<'_, Self::Context, T>,
    ) -> HarnessResult<T>;
}
```

This keeps context injection explicit and typed for GPUI and Bevy adapters.
`StdHarness` and `TokioHarness` use `Context = ()`.

**Async rejection.** Combining `harness` with `async fn` scenario signatures
produces a `compile_error!` (`scenario.rs`). Three cases govern how async step
definitions interact with the runtime:

1. **Async steps in async scenarios (no harness):** supported. The macro calls
   the async step wrapper directly within the async scenario context. No sync
   wrapper is involved.
2. **Async steps under a harness that awaits the scenario body:** supported.
   `TokioHarness` awaits `ScenarioRunRequest::run_async`, so each async step
   runs through its native async handler and is polled until it completes. No
   sync wrapper is involved.
3. **Async steps under a harness that drives the body with `run`:** the step
   runs through the sync wrapper generated by `generate_sync_wrapper_from_async`
   (`emit.rs`). With no Tokio runtime active, the wrapper builds one for the
   step and drives it to completion, which is the `StdHarness` behaviour. With
   a runtime already active, the wrapper cannot block on it again, so it polls
   the step once: a step that is immediately ready succeeds, and one that yields
   `Pending` fails with a runtime error naming the remedy, which is for the
   harness to await `run_async`.

The `TokioHarness` awaits the scenario body inside a Tokio runtime with a
`LocalSet`, making `tokio::runtime::Handle::current()` and
`tokio::task::spawn_local` available in step functions without requiring
`async fn` scenario signatures.

**Runtime compatibility alias (Phases 9.2.3, 9.2.4).** For `scenarios!`,
`runtime = "tokio-current-thread"` is treated as compatibility syntax for Tokio
harness selection. The macro records this as a
`RuntimeCompatibilityAlias::TokioHarnessAdapter` during argument resolution and
resolves it to `rstest_bdd_harness_tokio::TokioHarness` (activated in phase
9.2.4). When the alias is activated, the generated scenario test function is
synchronous (not `async fn`), and the `TokioHarness` provides the Tokio
current-thread runtime for step execution. The macro emits a deprecation
warning recommending migration to the explicit form
`harness = rstest_bdd_harness_tokio::TokioHarness`. Async step definitions
behave under the activated alias exactly as under explicit `TokioHarness`
usage: the harness awaits them, so a step that yields `Pending` is resumed
until it completes. A migration canary binds one feature whose steps perform
local socket I/O through both spellings
(`crates/rstest-bdd-harness-tokio/tests/runtime_alias_multi_poll.rs`); its Unix
lanes use a filesystem-domain socket so the canary also runs under the
network-denied coverage profile.

**Attribute policy trust model (updated in 9.3.4).** The macro resolves an
attribute policy and emits its test attributes during code generation. Because
procedural macros still cannot evaluate arbitrary user-defined trait methods at
expansion time, this resolution is currently path-based:

- `rstest_bdd_harness_tokio::TokioAttributePolicy` resolves to
  `#[rstest::rstest]` plus `#[tokio::test(flavor = "current_thread")]` for
  async scenario signatures. Matching is constrained to that canonical path to
  avoid false positives from unrelated `TokioAttributePolicy` type names.
- `rstest_bdd_harness_gpui::GpuiAttributePolicy` resolves to
  `#[rstest::rstest]` plus `#[gpui::test]` for both sync and async scenario
  signatures. Matching is constrained to that canonical path to avoid false
  positives from unrelated `GpuiAttributePolicy` type names.
- `DefaultAttributePolicy` and unknown third-party policy paths resolve to
  `#[rstest::rstest]` only.

The canonical path-to-hint mapping lives in `rstest-bdd-policy`, so adding
first-party policy mappings no longer requires editing macro-local resolution
tables.

Attribute resolution follows the ADR-0008 precedence order:

1. explicit `attributes = ...`
2. known first-party `harness = ...` mapping
3. deprecated `runtime = "tokio-current-thread"` compatibility alias
4. existing runtime-mode or synchronous fallback

The first-party harness mappings also live in `rstest-bdd-policy` and the macro
layer recognizes both canonical crate-root paths and imported single-segment
adapter type names:

- `rstest_bdd_harness::StdHarness` -> rstest-only
- `rstest_bdd_harness_tokio::TokioHarness` -> Tokio current-thread
- `rstest_bdd_harness_gpui::GpuiHarness` -> GPUI test

Imported single-segment recognition only applies to unaliased adapter type
names. Renamed or aliased imports, such as
`use rstest_bdd_harness_tokio::TokioHarness as MyHarness`, are not recognized
by the macro; callers must use the full canonical crate-root path used in
`rstest-bdd-policy`, or expose the adapter under its original unaliased name
for the macro to resolve it. Adding an explicit `rstest-bdd-harness` dependency
makes a re-exported path compile but does not remove the diagnostic described
below.

Unknown harness paths still fall back to runtime compatibility behaviour
because procedural macros do not evaluate arbitrary third-party
`AttributePolicy::test_attributes()` implementations during expansion.
`#[tokio::test]` is omitted for synchronous test signatures because Tokio
requires `async fn`.

**Policy diagnostics (ADR-0029).** Five diagnostics report the conditions under
which a `harness` or `attributes` path, or a combination of selectors, silently
changes the shape of the generated test. Each message begins with a stable,
searchable code:

- `rstest-bdd[W001]`: a `harness` or `attributes` path carries first-party
  evidence but is not the canonical spelling, so base harness API types were
  used.
- `rstest-bdd[W002]`: an evidenced harness has no `attributes = ...` and the
  canonical spelling would emit an attribute the expansion does not. In
  practice this is the GPUI harness, whose `#[gpui::test]` is unconditional.
- `rstest-bdd[W003]`: the harness selection and the explicit `attributes`
  policy name different frameworks; the explicit policy takes precedence.
- `rstest-bdd[E001]`: an `async fn` scenario has no executor, because
  `attributes = ...` adds none and no `harness` provides one.
- `rstest-bdd[E002]`: `scenarios!` combines
  `runtime = "tokio-current-thread"` with `harness = ...`, although the harness
  already selects the runtime.
- `rstest-bdd[E003]`: the consuming manifest does not declare `rstest` as a
  direct dependency, so no path can be resolved for the attribute every
  generated test carries. The message names the missing dependency and shows
  the manifest fix. An unreadable manifest is reported as its own cause, and an
  empty `scenarios!` expansion is not rejected.

Evidence is three conditions together: the terminal path segment is a
first-party adapter type name, the adapter crate's identifier appears anywhere
below the root segment, and the crate is a direct dependency of the caller.
This resolvability conjunct keeps a custom type such as `custom::TokioHarness`
silent, because ADR-0008 declares harness-only third-party usage valid; a path
with no first-party evidence is not diagnosed.

For the three warnings, stable arrives through a generated deprecated item, and
`#![deny(deprecated)]` or `-D warnings` turns one into an error; nightly uses a
native warning. The documented stable opt-out is a module-level
`#[allow(deprecated)]`, because the marker is a sibling item of the generated
test that a function-level allow cannot reach; nightly native warnings cannot
be suppressed, and the three errors cannot be suppressed at all.

Errors suppress warnings at the same expansion boundary. `E001`, `E002`, and
`E003` fire only on configurations that already fail to compile, so a clearer
error rejects nothing new. When one fires, the boundary emits no warnings:
rustc's handling of lints beside a `compile_error!` varies, and each message
already carries the fix where one applies.

Every diagnostic names a fix that removes the finding it is attached to.
Workarounds belong in the user-facing guide, not in the message: adding a direct
`rstest-bdd-harness` dependency makes a re-exported path compile, but it does
not remove `W001`. The channel and ownership contract remains that of
[ADR-0017](adrs/adr-0017-toolchain-aware-adapter-fallback-diagnostics.md):
`codegen::policy_diagnostics` is the only emitter. Resolution is pure apart
from its injected Cargo reads: a read failure becomes a `ResolveError` and is
reported, never treated as absence, and an unreadable manifest fails the
invocation even when it generated no test. Only the two expansion boundaries
emit. `scenarios!` resolves once before iterating the discovered scenarios, so
a feature directory holding many scenarios still reports one diagnostic per
supplied path rather than one per generated test.
[ADR-0029](adrs/adr-0029-evidence-based-harness-and-policy-diagnostics.md)
records the evidence rule, the code set, and the fix-convergence lemma.

The user-facing guidance for this feature should lead with harness-only
first-party configuration, with explicit `attributes = ...` documented as the
override and third-party escape hatch. The deprecated
`runtime = "tokio-current-thread"` form remains compatibility syntax for
`scenarios!`, not the primary configuration surface.

**The `rstest` attribute is always emitted for tests.** Every generated
scenario test is decorated with an `rstest` attribute because the framework
fundamentally relies on rstest for fixture injection, regardless of the harness
or attribute policy in use. The path is resolved from the consuming manifest
through `proc_macro_crate`, once per expansion boundary, so a renamed `rstest`
dependency is addressed by its alias. `FoundCrate::Itself` maps to the
canonical root, matching the existing crate-path convention. A consumer that
omits the dependency receives one actionable `rstest-bdd[E003]` error instead
of a bare `unresolved import rstest` in generated code. An unreadable manifest
retains its own error, and an empty `scenarios!` expansion does not report the
missing dependency because it emits no attribute; an unreadable manifest is
still reported even when no test is generated. The explicit callable opt-in in
§2.7.7 is the one exception: it emits no generated test attribute at all.

**Dependency addition.** The macro crate (`rstest-bdd-macros`) gains a
compile-time dependency on `rstest-bdd-harness` so it can emit fully-qualified
trait paths in const assertions and harness delegation code. This is acceptable
because `rstest-bdd-harness` is dependency-light per ADR-0027.

#### 2.7.4 ADR-0008 codegen refactoring: harness-led attribute defaults

ADR-0008 did not only change user-facing precedence; it also refactored the
macro codegen path so that the implementation could express that precedence
without further stretching the `scenario` module. In
`crates/rstest-bdd-macros/src/codegen/scenario/test_attrs.rs`,
`generate_test_attrs` now takes a `TestAttrPolicy<'a>` parameter object with
`pub(super)` visibility, keeping it internal to the `scenario` codegen module
while giving the grouping a name that matches ADR-0008 terminology. The struct
contains three policy-resolution inputs: `runtime: RuntimeMode`, which is the
field that governs attribute-resolution fallback semantics when no harness or
explicit attribute path is supplied, populated from
`ScenarioConfig.attribute_runtime`; execution behaviour belongs to
`ScenarioConfig.runtime` and the async pipeline described in §2.7.3 Macro
integration; `harness: Option<&'a syn::Path>`, which carries the user-provided
harness type path such as `rstest_bdd_harness_tokio::TokioHarness`; and
`attributes: Option<&'a syn::Path>`, which carries the explicit attribute
policy path and therefore has the highest precedence. This replaced the older
five-argument `generate_test_attrs` signature with a three-parameter interface,
bringing the function back under the project's four-argument cohesion threshold
while making the policy inputs explicit as one coherent object.

The resulting resolution logic in `resolve_attribute_policy` now mirrors the
precedence described in §2.7.3 Macro integration and builds on the
`RuntimeMode` and `TestAttributeHint` model from §2.6.2 RuntimeMode and
TestAttributeHint. The waterfall has four levels. First, an explicit
`attributes = ...` path is resolved through
`resolve_attribute_hint_from_policy_path` and overrides everything else.
Second, when `attributes` is `None`, a known first-party harness path is
resolved via `resolve_test_attribute_hint_for_harness_path` in
`rstest-bdd-policy`. Third, if no explicit path or known harness mapping is
present, the deprecated `runtime = "tokio-current-thread"` alias still reaches
Tokio behaviour through `RuntimeMode::test_attribute_hint()` when the runtime is
`TokioCurrentThread`. Fourth, all remaining cases fall back to the sync or
generic-async baseline, which emits `#[rstest::rstest]` only. This preserves
ADR-0008's "explicit policy beats harness default beats compatibility alias
beats fallback" ordering while still producing `TokenStream2` output from one
macro-local code path.

Diagram: Attribute policy resolution flow for `TestAttrPolicy` calling
`resolve_attribute_policy` and ending at `generate_test_attrs`.

```mermaid
flowchart TD
    A[TestAttrPolicy input] --> B[resolve_attribute_policy]
    B --> C{attributes are set?}
    C -- yes --> D[use explicit attributes]
    C -- no --> E{known first-party harness?}
    E -- yes --> F[resolve_test_attribute_hint_for_harness_path]
    E -- no --> G{runtime is tokio-current-thread?}
    G -- yes --> H[use runtime compatibility alias]
    G -- no --> I[use attribute_runtime or synchronous fallback]

    D --> J[generate_test_attrs]
    F --> J
    H --> J
    I --> J

    J --> K[emit framework test attributes with de-duplication]
```

*Figure 2: Attribute policy resolution starts from `TestAttrPolicy`, gives
explicit `attributes = ...` first refusal, then checks known first-party
harness defaults, then the Tokio compatibility runtime alias, and finally the
attribute-runtime or synchronous fallback before `generate_test_attrs` emits
de-duplicated framework test attributes.*

ADR-0008 also introduced a deliberate split inside `ScenarioConfig` between
`runtime: RuntimeMode` and `attribute_runtime: RuntimeMode`. The `runtime`
field governs execution: whether the generated test body is `async fn`, which
executor drives the body, and how the surrounding scenario machinery treats the
function. The `attribute_runtime` field governs emitted test attributes:
whether the generated function receives rstest-only, Tokio current-thread, or
GPUI annotations. The two values are usually identical, but they may diverge
when execution and attribute selection are intentionally decoupled, such as
when a synchronous attribute policy is paired with an async execution harness
or when `scenarios!` receives the deprecated `runtime = "tokio-current-thread"`
token and must still emit Tokio attributes without changing the execution model
selected elsewhere. Accordingly, `generate_test_attrs` receives
`config.attribute_runtime` through `TestAttrPolicy.runtime`, while
`config.runtime.is_async()` is still passed separately as the `is_async`
boolean. That split keeps attribute selection from accidentally collapsing back
into execution scheduling.

The harness-side lookup that makes the second precedence level work lives in
`crates/rstest-bdd-policy/src/lib.rs` as
`resolve_test_attribute_hint_for_harness_path`. It accepts a `&[&str]` of path
segments and returns `Option<TestAttributeHint>`. The canonical mappings are
held in the `FIRST_PARTY_ADAPTER_HINTS` table with the matching policy paths:
`STD_HARNESS_PATH` (`["rstest_bdd_harness", "StdHarness"]`) maps to
`TestAttributeHint::RstestOnly`; `TOKIO_HARNESS_PATH`
(`["rstest_bdd_harness_tokio", "TokioHarness"]`) maps to
`TestAttributeHint::RstestWithTokioCurrentThread`, and `GPUI_HARNESS_PATH` (
`["rstest_bdd_harness_gpui", "GpuiHarness"]`) maps to
`TestAttributeHint::RstestWithGpuiTest`. Unknown third-party paths return
`None`, causing `resolve_attribute_policy` to continue down to the runtime
fallback. The helper is annotated `#[must_use]` because discarding a `Some`
result would silently bypass the harness default. Keeping this mapping in
`rstest-bdd-policy`, rather than in the macros crate, also keeps the policy
layer independent of `syn` and `proc-macro2` and leaves the same
`TestAttributeHint` lookup reusable for future non-macro consumers.

Renamed and imported adapter roots are resolved by `AdapterRoots` and reach the
same table through the macros crate's `CrateSpec.hint_path`.
`first_party_adapter_attribute_hint` resolves the stored canonical harness path
with `resolve_test_attribute_hint_for_harness_path`, so the fallback carries no
second hint mapping.

#### 2.7.5 First-party plugin targets

The first official adapters and policies are:

- `rstest-bdd-harness-tokio` (implemented, phase 9.3): provides `TokioHarness`
  and `TokioAttributePolicy`. `TokioHarness` implements `HarnessAdapter` by
  building a `tokio::runtime::Builder::new_current_thread().enable_all()`
  runtime with a `tokio::task::LocalSet`, then calling
  `local_set.block_on(&runtime, async { ... })`. This establishes a Tokio
  runtime and `LocalSet` context on the current thread so that
  `tokio::runtime::Handle::current()` and `tokio::task::spawn_local` are
  available inside step functions. `TokioAttributePolicy` implements
  `AttributePolicy` and emits `#[rstest::rstest]` followed by
  `#[tokio::test(flavor = "current_thread")]`. The crate depends only on
  `rstest-bdd-harness` (workspace) and `tokio` (version "1", features = ["
  rt"]), keeping the dependency footprint minimal per ADR-0027. Async step
  *definitions* (`async fn` steps) run natively inside `TokioHarness`: the
  harness awaits `request.run_async(context)`, so a step that yields `Pending`
  is resumed by the harness runtime until it completes (ADR-0033). The harness
  guarantees completion only of the work a step awaits. `TokioHarness::run`
  performs one `tokio::task::yield_now()` tick after the scenario body returns;
  this advances simple queued local tasks but is deliberately not a `LocalSet`
  drain, so a detached task that needs further wake-ups is dropped with the
  runtime. The user-facing demonstration crate under `examples/tokio-reminders`
  models a local reminder queue whose BDD suite exercises `TokioHarness` with
  harness-led default attributes end-to-end, including a step that awaits
  `flush()` until every queued reminder task has run. User-facing examples
  should therefore lead with `harness = rstest_bdd_harness_tokio::TokioHarness`
  alone and reserve `attributes = ...` for explicit overrides or
  attributes-only cases.
- `rstest-bdd-harness-gpui` (implemented, phase 9.4): provides `GpuiHarness`
  and `GpuiAttributePolicy`. `GpuiHarness` implements `HarnessAdapter` by
  running each `ScenarioRunRequest` inside `gpui::run_test`, building a
  `gpui::TestAppContext`, and passing that context through `request.run(...)`
  so steps can access it through `Harness<T>`/`HarnessMut<T>` (or the marker
  and legacy spellings, which share the same reserved key).
  `GpuiAttributePolicy` implements `AttributePolicy` and emits
  `#[rstest::rstest]` followed by `#[gpui::test]`. The workspace uses a
  `version` plus `path` dependency for local GPUI test support so the harness
  keeps the stable-compatible `run_test`/`TestAppContext`/`#[gpui::test]`
  surface without reintroducing `async-trait` or a root patch table.
  Publish-check automation synthesizes a standalone package artefact for
  `rstest-bdd-harness-gpui` and compiles a generated validator crate against
  upstream `gpui`; GPUI behavioural and integration tests remain feature-gated
  behind `native-gpui-tests` as an explicit opt-in suite. A user-facing
  demonstration crate under `examples/gpui-counter` models a simple counter
  application whose BDD suite exercises `GpuiHarness` with harness-led default
  attributes end-to-end, with step definitions that access the injected
  `TestAppContext` through `Harness<'_, TestAppContext>`. Focused `rstest-bdd`
  integration coverage also verifies canonical GPUI policy resolution for
  `scenarios!`, canonical and absolute first-party GPUI policy paths for
  `#[scenario]`, harness-led defaults for both `#[scenario]` and `scenarios!`,
  and deduplication when a generated `#[scenario]` test already has
  `#[gpui::test]`. When a GPUI step panics, `GpuiHarness` augments the resumed
  panic payload, `tracing::error!`, and stderr with the feature path, scenario
  name, and feature-file line number without changing the public harness
  contract. The example requires no native-library setup beyond the workspace
  GPUI shim.

Future adapters (for example, Bevy) are planned to follow the same pattern
without requiring new dependencies in `rstest-bdd` or `rstest-bdd-macros`.

Validation for the delivered model is intentionally split across layers:

- unit tests in `rstest-bdd-policy`, `rstest-bdd-harness`,
  `rstest-bdd-harness-tokio`, `rstest-bdd-harness-gpui`, and
  `rstest-bdd-macros` verify policy resolution, emitted attributes, and
  harness-runner contracts;
- behavioural and integration tests in `rstest-bdd` verify custom harness
  delegation, `rstest_bdd_harness_context` injection, Tokio runtime
  compatibility, GPUI integration, GPUI attribute-policy resolution through both
  `#[scenario]` and `scenarios!`, and the deprecated runtime alias path.

#### 2.7.6 First-cut beta feedback and adoption implications

The first downstream beta migration against `rstest-bdd` 0.6.0 exposed a gap
between the delivered harness architecture and stateful user-interface tests.
The typed `HarnessAdapter::Context` handoff works, but the step-facing API
still makes complex GPUI scenarios harder than the counter example suggests.

##### 2.7.6.1 Borrow constraint exposed by GPUI adoption

The important constraint is `StepContext::borrow_mut`. Its current signature
takes `&mut self` and returns a guard whose lifetime is tied to that borrow.
Generated step wrappers therefore cannot comfortably borrow two mutable
fixtures from the same `StepContext` at once. A step that requests both
`#[from(rstest_bdd_harness_context)] cx: &mut gpui::TestAppContext` and
`world: &mut UiWorld` can fail with `E0499` or `E0502`, even when the fixtures
are logically distinct. This is a design limitation of the current context API,
not a GPUI-only behaviour.

The problematic shape is ordinary-looking step code:

```rust
#[given("the shell is open")]
fn given_shell_open(
    #[from(rstest_bdd_harness_context)] cx: &mut gpui::TestAppContext,
    world: &mut UiWorld,
) -> StepResult<()> {
    let (shell, visual_cx) = cx.add_window_view(|_context| Shell::default());
    world.shell = Some(shell);
    world.window = Some(visual_cx.window_handle());
    Ok(())
}
```

Generated wrappers must borrow mutable harness context and mutable world state
from the same `StepContext` before calling that function. The current
`borrow_mut(&mut self, ...)` contract makes that pair the troublesome part, not
the step body itself. The snippet already stores only the durable window
handle, as §2.7.6.2 requires, so the rejection turns solely on the two mutable
fixture parameters.

##### 2.7.6.2 Interim GPUI state pattern

Until the borrow API is redesigned, GPUI guidance should recommend one of two
state patterns:

- keep ordinary domain state in regular `rstest` fixtures when steps do not
  also need mutable harness context; or
- use interior-mutable or thread-local scenario state with an explicit reset
  protocol when a step must also borrow mutable harness context.

Thread-local scenario state is an adoption workaround, not a replacement for
the typed harness-context architecture selected by ADR-0007. Any thread-local
world must be reset before assigning scenario state, so failed or skipped
scenarios cannot leak handles into a later scenario on the same test thread.

The same downstream migration also clarified a reusable GPUI pattern:
`VisualTestContext` should not be treated as durable world state. Stateful GPUI
BDD tests should store durable handles such as `Entity<T>` and
`AnyWindowHandle`, then reconstruct `VisualTestContext` from the window handle
and the harness-provided `TestAppContext` inside each step that needs visual
interaction.

> **Which gpui does this section target?** The code snippets below, and the
> companion regression suite at
> `crates/rstest-bdd-harness-gpui/tests/stateful_window.rs`, are written
> against the *vendored* gpui under `vendor/gpui` (the `path` dependency in
> `Cargo.toml`). Downstream crates that depend on the *published* `gpui 0.3.0`
> on crates.io encounter a different test API. The four shapes that differ are
> documented in the mapping table below; adapt snippets accordingly when
> consuming the published crate.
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
> Beyond those four shapes, published `gpui 0.3.0` returns
> `(Entity<V>, &mut VisualTestContext)` from `add_window_view`, while the
> vendored fork returns `(Entity<T>, VisualTestContext)` by value. Adopters
> bind the visual context by mutable reference rather than owning it.
>
> The vendored fork also gives `update_entity` a typed
> `Result<(), EntityError>` missing-entity path and wraps `read_entity` in
> `Option<R>`. Published `gpui` returns `R` directly, so adopters cannot depend
> on that typed error channel.
>
> The playbook's primary accessor form avoids `shadow_reuse` and
> `unwrap_or_else(|| panic!(…))`. ADR-0013 records the `make lint` Whitaker gate
> that enforces `no_unwrap_or_else_panic`, and the user guide carries the
> executable `let … else { panic!(…) }` shape mirrored by the regression suite.
>
> The workspace keeps these vendored shims aligned to GPUI 0.3.0 rather than
> retiring them in favour of the real crate, because the `stateful_window` suite
> asserts the shim's typed handles and foreign-window rejection and ordinary
> workspace builds avoid GPUI's native window libraries. The published fixtures
> and the staged component consumer check verify the real crates.io dependency
> graph. See
> [ADR-0044](adrs/adr-0044-retain-vendored-gpui-test-shims.md).

The mapping table is necessary but not sufficient for downstream adoption. The
gauss v0.6.0-beta3 trial confirmed that the harness and published `gpui 0.2.2`
share one compatible `TestAppContext` type, while translating the vendored-only
`given` and `when` snippets still imposed avoidable work. Roadmap 10.2.8
therefore adds compile-checked published variants for those steps. It also
records that Clippy treats step functions and helpers as ordinary functions, so
`allow-expect-in-tests` does not exempt them from `expect_used`; the lint-clean
invariant form remains `let … else { panic!(…) }`. The v0.7.0 release
revalidates the same compatibility against `gpui 0.3.0` through the published
API fixture, the staged end-to-end fixture, and the component graph check.

The recommended v0.6-compatible shape keeps only durable handles in resettable
scenario state. In schematic form (vendored gpui API):

```rust
thread_local! {
    static WORLD: RefCell<UiWorld> = RefCell::new(UiWorld::default());
}

fn reset_world() {
    WORLD.with(|world| *world.borrow_mut() = UiWorld::default());
}

#[given("the shell is open")]
fn given_shell_open(
    #[from(rstest_bdd_harness_context)] cx: &mut gpui::TestAppContext,
) -> StepResult<()> {
    reset_world();

    let (shell, visual_cx) = cx.add_window_view(|_context| Shell::default());
    let window = visual_cx.window_handle();

    WORLD.with(|world| {
        let mut world_guard = world.borrow_mut();
        world_guard.shell = Some(shell);
        world_guard.window = Some(window);
    });

    Ok(())
}

#[when("the user presses Tab")]
fn press_tab(
    #[from(rstest_bdd_harness_context)] cx: &mut gpui::TestAppContext,
) -> StepResult<()> {
    let window = WORLD.with(|world| world.borrow().window.ok_or("missing window"))?;
    let Some(mut visual_cx) = gpui::VisualTestContext::from_window(window, cx) else {
        panic!("stored window handle should reconstruct visual context");
    };

    visual_cx.simulate_keystrokes("tab");
    Ok(())
}
```

The reset must run before assigning new scenario state. The world stores the
window handle, not `VisualTestContext`, so later steps can rebuild the visual
context from the handle and the current harness context. The schematic uses a
fresh `world_guard` binding and `let … else { panic!(…) }` for infrastructure
invariants so it passes `clippy::shadow_reuse`, `clippy::expect_used`,
`clippy::unwrap_used`, and Whitaker `no_unwrap_or_else_panic`.

The feature-gated GPUI harness regression suite under
`crates/rstest-bdd-harness-gpui/tests/stateful_window.rs` exercises this
interim pattern. It creates a window, stores durable `Entity<T>` and
`AnyWindowHandle` values in resettable scenario state, reconstructs
`VisualTestContext` from the window handle in later steps, and comments the
reset-before-assignment protocol beside the reset helper.

For teams migrating a large suite, the recommended bulk-migration shape is to
place the whole durable-handle *step library* — the `#[given]`/`#[when]`/
`#[then]` steps together with the state scaffolding and cleanup fixture — in
one shared module per consuming crate, included by each `#[scenario]` binding
through a `#[path]` module. Because steps register per binary through
`inventory`, one shared module serves many scenarios across many feature files
with no per-scenario copy; the binding files carry no step definitions of their
own. This sharing mechanism is harness-agnostic, so it is proven by a
harness-agnostic runtime reference,
`crates/rstest-bdd/tests/bulk_migration_cookbook_a.rs` and `_b.rs` sharing
`crates/rstest-bdd/tests/common/bulk_migration_steps.rs`, plus a trybuild
compile-pass mirror,
`crates/rstest-bdd/tests/fixtures_macros/scenario_bulk_migration_cookbook.rs`;
the GPUI durable-handle specialization remains proven by `stateful_window.rs`.
The user guide's "Bulk-migration cookbook" subsection documents the shape and
bridges its GPUI snippets to published `gpui 0.3.0` through the vendored-to-
published mapping table. This handwritten shared block is superseded by the
v0.7.0 guard-based model (ADR-0012); `ScenarioStore<T>` and the cleanup-guard
fixture macro were proposed under ADR-0011 (roadmap 10.3.1 and 10.3.2) but
never shipped.

##### 2.7.6.3 v0.6.0-beta2 quick wins

The release strategy is therefore split by compatibility risk:

- **v0.6.0-beta2 quick wins:** improve adoption diagnostics and examples
  without changing public contracts. The highest-value items are a dependency
  matrix for harness crates, clearer missing-fixture diagnostics that include
  `StepContext::available_fixtures()`, a realistic GPUI smoke test that stores
  entity/window handles and resets world state, and migration-guide coverage
  for feature-gated downstream tests such as `cargo test --all-features`.
  Missing-fixture diagnostics are backed by typed fixture requirement metadata
  emitted by generated step wrappers. The public `Step::fixtures` field remains
  the compatibility surface for name-only fixture consumers; generated wrappers
  publish `FixtureRequirement { name, ty }` records through a hidden inventory
  sidecar so execution-time validation can report requested fixture names,
  requested Rust types, available fixture keys, and a harness-context hint
  without requiring a breaking `Step` layout change.

  The first dependency-matrix quick win keeps the public harness traits in
  `rstest-bdd-harness`, but lets first-party adapter users depend only on the
  selected adapter crate. `rstest-bdd-harness-tokio` and
  `rstest-bdd-harness-gpui` re-export the base API used by generated tests, and
  the macro targets that adapter crate root when it can prove that the selected
  harness or attribute policy is the canonical Tokio or GPUI first-party type.
  Custom harnesses and explicit base API imports still require a direct
  `rstest-bdd-harness` dependency.

##### 2.7.6.4 v0.6.1 early-life support helpers

- **v0.6.1 early-life support:** add semver-compatible helper APIs. Delivered:
  the explicit harness-context parameter marker `#[harness_context]` (roadmap
  11.2.1). It desugars to the reserved fixture key `rstest_bdd_harness_context`
  internally, and the legacy `#[from(rstest_bdd_harness_context)]` form is
  retained without deprecation. See the
  [ADR-0007 addendum](adrs/adr-0007-harness-context-injection.md). Delivered:
  the public prelude for common integration imports (roadmap 11.2.2).
  `rstest_bdd::prelude` publishes the step attributes, the scenario macros,
  `ScenarioState`, `StepArgs`, `Slot`, `StepContext`, `StepError`,
  `StepResult`, and the typed data table set (`DataTable`, `DataTableRow`,
  `Rows`, `DataTableError`) as a strict subset of the crate root, and the
  facade re-exports each of them, so an integration test reaches its whole
  surface through one import. See
  [ADR-0028](adrs/adr-0028-publish-a-facade-prelude.md). Delivered: harness and
  attribute-policy diagnostics (roadmap 11.2.3). Five code-prefixed diagnostics
  report a non-canonical first-party path, a missing attribute policy,
  conflicting framework selectors, a missing executor, and the runtime alias
  combined with a harness. See
  [ADR-0029](adrs/adr-0029-evidence-based-harness-and-policy-diagnostics.md)
  and ExecPlan
  `docs/execplans/11-2-3-diagnostics-detect-non-canonical-harness-paths.md`.
  Remaining candidates, not yet shipped: a typed borrow-error enum, and
  generated-wrapper coverage for mutable harness context plus scenario state. A
  first-party scenario-state helper (`ScenarioStore<T>` in `rstest-bdd`,
  `GpuiScenarioStore` in `rstest-bdd-harness-gpui`) and a cleanup-guard fixture
  macro were proposed under
  [ADR-0011](adrs/adr-0011-first-party-scenario-state-and-cleanup.md) but were
  superseded by ADR-0012 before implementation and never shipped.

##### 2.7.6.5 v0.7.0 pre-1.0.0 redesign

- **Historical v0.6 guidance:** sections 2.7.6.1 and 2.7.6.2 record the former
  borrow constraint and its thread-local interim pattern for readers
  maintaining 0.6.x suites. They do not describe the current architecture.
  ADR-0012's implemented v0.7 contract uses `&self` borrow methods,
  `try_borrow`/ `try_borrow_mut` with typed `FixtureBorrowError` values, opaque
  guards that permit concurrent borrows of distinct mutable fixtures, and
  framework-guaranteed scenario-boundary cleanup. That contract supersedes both
  the interim pattern and the proposed `ScenarioStore<T>` helper.

  **Delivered: typed harness-context extractors (roadmap 12.2.1).** Steps
  request the harness context through `Harness<'a, T>`, a `Copy` shared view
  over `&'a T`, or `HarnessMut<'a, T>`, an exclusive view over `&'a mut T`.
  Both are re-exported from the crate root, and the prelude carries the views;
  `Harness::new(&ctx)` and `HarnessMut::new(&mut ctx)` let a unit test call a
  step directly. Recognition is syntactic: a path type whose final segment is
  exactly `Harness` or `HarnessMut`, with one context type and at most one
  outer lifetime. Aliases and renamed imports are not recognized, and a foreign
  type that merely looks like an extractor fails to compile through the sealed
  `HarnessView` trait. A bare `#[from]` or `#[from(other_name)]` opts out and
  leaves the parameter on the ordinary pipeline, where it binds a step-pattern
  placeholder when the requested name matches one and is an ordinary fixture
  otherwise. An owned foreign type ending in `Harness` or `HarnessMut` is
  claimed by the extractor stage even when a reserved-key spelling is present;
  D35 defers the reference forms, and D40 records the owned alias migration.
  The macro inserts `'_` when the outer lifetime is elided and rewrites nothing
  else in the signature; an explicit `'static` outer lifetime, a named lifetime
  inside the context type, and an unsized context are compile errors, because
  step macros support only sized `T: Any` contexts.

  Classifier precedence follows the contract recorded as ExecPlan decision D15.
  The extractor stage runs before `#[step_args]` and before the placeholder
  short-circuit, gated on the extractor shape and the absence of an opt-out;
  `_` is admitted only for extractor parameters, and several are allowed. Every
  other parameter follows the previous pipeline. After the whole list is
  classified, the borrow-compatibility kernel rejects a signature that holds
  more than one exclusive harness borrow or a shared borrow alongside it. The
  diagnostic is spanned at the earliest incompatible parameter and names both
  it and the first harness request. The kernel is a pure forward scan over
  `Option<HarnessAccess>`; its properties T1–T5 are machine-checked with Verus
  in `verus/harness_borrow/`, six seeded negative controls must each be
  rejected, and a trust audit reports zero trusted items. See
  [ADR-0041](adrs/adr-0041-typed-harness-context-extractors.md).

  The marker and the two legacy spellings keep compiling unchanged, except that
  an owned foreign lookalike type ending in `Harness` or `HarnessMut` is
  claimed by the extractor stage (D40); a non-extractor-shaped alias or the
  reference form remains the migration. Run-time diagnostics deliberately keep
  their existing wording, so a missing harness still reports the reserved key
  `rstest_bdd_harness_context` together with the recorded extractor type.
  Harness-aware wording is a proposed follow-up (roadmap 12.2.8). The remaining
  candidates are configurable harness construction without a `Default`
  requirement, a declarative attribute-policy extension model, first-class
  world lifecycle hooks, and a unified generated-test model for scenarios and
  outline rows.

##### 2.7.6.6 Feature-file rebuild invalidation

Since v0.6.0, `#[scenario]` and `scenarios!` register every bound `.feature`
file as a Cargo rebuild dependency. Cargo decides whether to recompile from
dep-info, and rustc only records a file there when it was pulled in through
`include_str!`, `include_bytes!`, `include!`, or a build-script
`cargo::rerun-if-changed` directive; a procedural macro that opens a file with
ordinary filesystem calls is invisible to that machinery.

The shipping mechanism (ADR-0010, accepted) is the **tracking binding**: each
macro emits, once per bound feature file and at item scope, an anonymous
`const` whose value is
`include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/", <relative literal>))`.
Item scope matters because `scenarios!` can parse a file and generate zero
tests from it under a `tags =` filter, and because the harness-led path
replaces the generated function body entirely — a binding inside the generated
body would track nothing for a filtered-out file. The deferred path
construction keeps the emitted token stream free of absolute paths; rustc
registers the file in dep-info; and the unused `const` is elided, so neither
the path nor the file contents land in a binary (the `rlib` retains them in
metadata, which is why the no-absolute-path guarantee is scoped to binary and
test targets). `include_bytes!` rather than `include_str!` because the former
does not hard-error on a non-UTF-8 `.feature` file yet registers dep-info
identically. The relative literal follows the normalization table in the
ExecPlan: `.` segments are dropped, `..` segments are retained (collapsing them
could name a different file through a symlink), the backslash rule is
Windows-only, and an absolute path outside `CARGO_MANIFEST_DIR`'s subtree
becomes a component-wise `..` offset. Only a genuinely unrelatable root — a
different Windows drive, a UNC prefix, a non-UTF-8 path, an empty path —
hard-errors with a `compile_error!` naming the file.

The embedded `__RSTEST_BDD_FEATURE_PATH` constant is manifest-relative to the
consuming crate when the file lies within its manifest directory and absolute
otherwise (ExecPlan Decision D3); the change is a breaking one for JUnit
`classname` and the JSON/DumpSteps `feature_path` value, documented in the
v0.6.0 migration guide.

Per-file tracking covers *edits* to files that existed when the macro ran. It
cannot see a file *added* afterwards, because nothing references a file that
did not exist at expansion time. That residual gap is closed by a tested
`build.rs` recipe — a single `cargo::rerun-if-changed` directory line, which
Cargo scans recursively (rust-lang/cargo#8973) — carried as *executed* living
documentation in the users' guide (ExecPlan Decision D2): the test suite
extracts the recipe and proves a newly added `.feature` file is compiled and
run.

OUT_DIR AST caching (noted in `§3.2.2` below) is a *performance* optimization,
not an invalidation mechanism; it does not close this gap.

##### 2.7.6.7 Test-runner parallelism and scenario state

Stateful GPUI scenarios carry `#[serial]` from the
[`serial_test`](https://docs.rs/serial_test/) crate to prevent concurrent
execution from corrupting thread-local state. The effect of `#[serial]` differs
significantly between the two common test runners:

**Under `cargo test`** (the default): all integration tests in a binary run in
a single process using multiple threads. `#[serial]` serializes tests that
carry the same `name` argument (or all `#[serial]` tests when no name is given)
using an in-process mutex, ensuring that only one scenario runs at a time and
the thread-local reset protocol is respected. `#[serial]` is **required** for
stateful GPUI scenarios under `cargo test`.

**Under cargo-nextest** (`cargo nextest run`, which `make test` uses): each
test is run in its own process. Every `#[serial]` test therefore runs in
isolation by default; the in-process mutex serializes nothing across the
process boundary. `#[serial]` is **redundant-but-harmless** under nextest
because process-per-test already isolates per-process thread-local state.

**Cross-binary and cross-process serialization:** if two scenario binaries must
not run concurrently (for example, both share a locked hardware resource or a
single-process GPUI session), `#[serial]` is insufficient under both runners.
Use `#[file_serial]` (a file-lock-backed variant in `serial_test`) or configure
a [nextest test-group](https://nexte.st/docs/configuration/test-groups/) with
`max-threads = 1`.

| Runner                     | `#[serial]` effect         | Cross-process exclusivity      |
| -------------------------- | -------------------------- | ------------------------------ |
| `cargo test`               | In-process mutex; required | Not provided by `#[serial]`    |
| nextest (process-per-test) | Redundant-but-harmless     | `#[file_serial]` or test-group |

*Table: `#[serial]` behaviour by test runner.*

The `make test` target in this repository uses nextest. Adopters whose
consuming crates also use nextest will find `#[serial]` is still a safe
annotation but provides no within-binary serialization benefit. The
recommendation is to keep `#[serial]` annotations so that `cargo test`
continues to work correctly, and to rely on nextest's process isolation for the
default safe-execution guarantee.

Use a nextest test-group when nextest-managed tests must not overlap across
processes or binaries. Test-groups are available in cargo-nextest 0.9.48 and
later, and a `max-threads = 1` group acts as a logical mutex across the whole
nextest run:

```toml
[test-groups]
stateful-gpui = { max-threads = 1 }

[[profile.default.overrides]]
filter = 'test(stateful_gpui::)'
test-group = 'stateful-gpui'
```

Use `#[file_serial]` when the same cross-process exclusion should live in the
Rust test annotation rather than the nextest configuration. The attribute is
available only when the `serial_test` crate's `file_locks` feature is enabled:

```toml
[dev-dependencies]
serial_test = { version = "...", features = ["file_locks"] }
```

The `file_locks` feature is the load-bearing part of the manifest fragment;
choose the major version already used by the consuming workspace. The file lock
defaults to a file under the operating system's temporary directory, and can be
customized with `path` and key arguments. `#[file_serial]` does not mutually
exclude tests annotated with `#[serial]`, because the two attributes lock using
different mechanisms.

#### 2.7.7 Callable scenario emission for doctests (ADR-0039)

Rustdoc removes `#[test]` items from a doctest crate. Because every ADR-0008
policy includes `#[rstest::rstest]`, and `rstest` emits `#[test]`, a published
`#[scenario]` example cannot run from the doctest that loads it. ADR-0039 adds
a third `attributes` state: the empty list.

The parser represents omission, a policy path, and the empty list distinctly.
Callable emission is selected explicitly before the ADR-0008 resolver runs. It
emits no generated test attribute and applies no GPUI return adaptation, while
retaining feature tracking, selector and tag handling, step scope and
validation, harness resolution and trait assertions, reporting, and the unit or
fallible return contract. The generated function is therefore a plain
synchronous function that a doctest can call by name.

The callable contract is deliberately narrow: synchronous, parameterless, and
row-free. An `async fn`, any function parameter (including a fixture), a
selected `Examples` table, and test-wrapper attributes are rejected against the
user's syntax before fixture extraction and before any native warning. Ordinary
attributes such as `cfg` and `doc` are preserved; conditional attributes that
expand to a test attribute cannot be evaluated by a procedural macro and are
documented as unsupported.

Policy diagnostics keep their ownership and channel rules. A callable expansion
still reports an unreadable manifest and a non-canonical harness path, but
findings that reason about an inferred or required test attribute are
suppressed because the empty list is an explicit decision to emit none.
`scenarios!` keeps the existing test path and rejects the empty list.

The canonical example is a Markdown file inside the `rstest-bdd` crate,
included in the library documentation under `cfg(doctest)`. It defines a local
harness and steps, calls the generated binding, and asserts the scenario's
externally observable effect. The users' guide documents the opt-in and links
to that canonical file.

### 2.8 Attributed DocStrings and caller-provided decoding

Status: proposed. This section defines the implementation contract for
[issue #1017](https://github.com/leynos/rstest-bdd/issues/1017), subject to
[ADR-0032](adrs/adr-0032-attributed-docstrings-and-caller-owned-decoding.md).
Roadmap phase 15 stages delivery. The audience is implementers of the macros,
runtime, and language server. Every API introduced below is proposed.

#### 2.8.1 Problem and boundaries

An attributed DocString carries a content-type annotation after its opening
fence, such as `json` or `application/json`. Steps need that annotation to
validate a payload or select an application-owned decoder. The framework must
preserve the annotation without choosing a format crate or requiring a Serde
trait bound.

The current `ParsedStep` and `StepInvocation` carry optional text without
separate content-type metadata. The upstream `gherkin` 0.16 parser captures the
opening annotation as the first line of that text, then applies
`textwrap::dedent`; the annotation can consequently prevent dedenting. Its
`Step.span` ends on the step directive line and excludes the DocString.
[Upstream parser source][attributed-gh-parser] establishes both behaviours.
[PR #931](https://github.com/leynos/rstest-bdd/pull/931) corrects body
contamination and dedenting, but does not expose metadata. This design extends
that work and replaces inference from normalized body text with source-based
extraction.

The initial scope covers optional annotation metadata, owned access in steps,
and explicit fallible conversion. It preserves the existing bare-DocString body
convention, including boundary newlines. Cucumber's
[token matcher][attributed-gh-token-matcher] removes indentation relative to
the opening fence and treats its trimmed suffix as an opaque annotation; the
current Rust parser uses common-indent dedenting. Changing that wider
whitespace contract, replacing the Gherkin grammar, automatic media-type
dispatch, and borrowed decoder outputs require separate decisions.

#### 2.8.2 Value and ownership model

Add opaque `DocString` and `DocStringRef<'a>` types in the runtime crate's
`docstring` module, re-exported at the crate root. `DocString` owns or borrows
static content using `Cow<'static, str>`. Its optional annotation uses the same
representation, and its optional source uses the existing parser-neutral
`SourceLocation`. `DocStringRef` is a copyable borrowed view of those fields.

| Surface                   | Contract                                                                                 |
| ------------------------- | ---------------------------------------------------------------------------------------- |
| `DocString::new(content)` | Construct a present DocString, including an empty body, without an annotation or source. |
| `with_media_type(value)`  | Attach an opaque annotation; do not parse, lowercase, or map it to a decoder.            |
| `at(SourceLocation)`      | Attach a source identity supplied by the frontend.                                       |
| `content()`               | Borrow the normalized, case-specific body.                                               |
| `media_type()`            | Borrow the optional, case-specific annotation.                                           |
| `source()`                | Borrow the optional opening-fence source location.                                       |
| `as_ref()` / `to_owned()` | Borrow an owned value / detach a view into an owned value.                               |

*Table: proposed DocString construction and access contracts.*

The Gherkin frontend trims the opening suffix and records `None` when no
annotation exists. An inline argument that closes on its opening line, such as
`"""hello"""`, has no annotation: `hello` is the body. It accepts custom labels
and parameters, including `application/json; charset=utf-8`, without validating
MIME syntax. An explicit annotation that becomes empty after outline
interpolation remains present. An absent DocString remains `None`; an empty
body is a present `DocString`. These distinctions must survive dispatch. Source
ranges remain frontend byte offsets, separate from the normalized body and the
runtime source identity.

Keep `StepInvocation::with_docstring(text)` and
`StepInvocation::docstring() -> Option<&str>` as body-only conveniences. Add
`with_attributed_docstring(DocString)` and
`docstring_argument() -> Option<DocStringRef<'_>>`. Both builders replace the
same argument; the body-only builder clears previous annotation and DocString
source metadata. External frontends can construct attributed arguments without
importing `gherkin` or supplying a filesystem path.

#### 2.8.3 Source recovery and lowering

Read a feature once, retain its source, and parse and scan that same snapshot.
The language-server cache holds the retained source and the line index derived
from it together in `FeatureFileIndex`, and the proc-macro cache holds one
shared `Arc<Feature>` AST per feature for both canonical and requested path
aliases. If a trailing newline is necessary for the parser, prepare the common
buffer before both operations and record the original length; the server
appends it in place at the end of the authorized buffer so authored byte
offsets never shift, and the macro loader records the authored length before
appending. Do not reread a file while resolving positions from an older AST or
report a synthetic byte as original source. Convert byte-based Gherkin
positions to the runtime's one-based Unicode-scalar columns explicitly; do not
copy byte columns into `SourceLocation`.

Extract the language server's existing fence-location logic into a small
`rstest-bdd-patterns::docstring` source utility. Both macros and the language
server already depend on that crate. The utility accepts source slices and
bounded byte ranges and returns fence/body ranges, indentation, and the opening
suffix. It introduces no `gherkin`, runtime, Serde, or filesystem dependency.
This extends the crate's shared text-interpretation role; the utility owns
source recognition, not step execution or format decoding. The macros must not
depend on the language-server crate or the runtime crate.

The existing locator scans to the end of the source, so moving it unchanged
would not meet this contract. For each AST-confirmed DocString:

1. Derive a search range after the owning step directive and before the next
   AST element or enclosing-container boundary. Account for any preceding
   argument supported by the parser.
2. Skip only permitted trivia before the opening fence. A different statement
   is a source/AST disagreement, not permission to search a later step.
3. Recognize triple quotes or backticks, retain the trimmed opening suffix,
   and locate the matching closing fence within the range. Keep separate
   opening, body, and complete-argument byte ranges. When the opening line
   carries its own matching closing fence, as in `"""hello"""`, the enclosed
   text is the body and the annotation is absent; never classify that inline
   text as an annotation.
4. Reconstruct the body as the equivalent bare-fence payload before applying
   the existing normalization. Remove only the opening annotation; never remove
   a body line because it resembles `json` or a media type.
5. Substitute outline values in both content and annotation once, using the
   selected row's bindings. A placeholder in the annotation alone must trigger
   per-row expansion. Keep source identity tied to the original argument.

Unknown annotations remain opaque. Follow Cucumber's
[annotation and interpolation contracts][attributed-gh-compiler], while
retaining the stated whitespace compatibility boundary. Reuse the common
outline-substitution path and the single-pass contract of
[PR #928](https://github.com/leynos/rstest-bdd/pull/928). Coordinate literal
angle-bracket handling with
[#1015](https://github.com/leynos/rstest-bdd/issues/1015). Do not create a
second placeholder language inside DocStrings.

Single-pass substitution deliberately differs from the cited Cucumber compiler,
which replaces placeholders in sequence. With columns `x` and `y` valued `<y>`
and `42`, Cucumber rewrites `<x>` to `<y>` and then substitutes that introduced
placeholder again to reach `42`. This design leaves the result at `<y>`: a
substituted value is never re-read as a placeholder. State that divergence
wherever the Cucumber contract is cited, so a conformance test does not demand
Cucumber's sequential result.

Visit feature backgrounds, Rule backgrounds, ordinary scenarios, and outlines
without losing ownership.
[#1016](https://github.com/leynos/rstest-bdd/issues/1016) owns Rule-background
execution; this feature must preserve each inherited argument's metadata when
that execution support lands. The language server must convert byte offsets to
its protocol coordinates explicitly, including non-ASCII text. A source/AST
mismatch produces a diagnostic and stops lowering that argument. It must never
silently become an unannotated string.

#### 2.8.4 Step bindings and bring-your-own Serde

Keep `docstring: String` as the existing body-only binding. Add two explicit
parameter forms:

- `#[docstring] document: DocString` receives an owned metadata-bearing value.
- `#[docstring(with = decode)] value: T` invokes the named callable with
  `DocStringRef<'_>` and binds its successful result to `T`.

The callable returns `Result<T, E>` with `E: Display`. Its output must not
borrow from the input view. The callback contract is higher-ranked over the
view lifetime with a fixed output type; arbitrary borrowed deserialization is
out of the initial scope. No `Deserialize`, `FromStr`, `Send`, or `Sync` bound
follows from this extension. Existing execution-mode constraints still apply.
Applications can receive an owned `DocString` and borrow from it inside the
step when that suits their decoder.

The following proposed binding accepts an application-selected JSON format
crate and a foreign target type, without a framework conversion trait:

```rust,ignore
use rstest_bdd::{DocStringRef, given};

fn decode_json(document: DocStringRef<'_>) -> Result<serde_json::Value, String> {
    match document.media_type() {
        Some("json" | "application/json") =>
            serde_json::from_str(document.content()).map_err(|error| error.to_string()),
        _ => Err("expected json or application/json".into()),
    }
}

#[given("the request payload")]
fn request_payload(#[docstring(with = decode_json)] payload: serde_json::Value) {
    assert!(payload.get("id").is_some(), "the request requires an id");
}
```

The example's application owns `serde_json` and its annotation policy. A
different callable may accept parameters, treat missing metadata as a default,
or use a parser unrelated to Serde. The framework does not infer any of these
choices from the Rust target type. A callback also avoids requiring a newtype
solely to implement a framework trait for a foreign target such as
`serde_json::Value`.

The wrapper calls the decoder exactly once for each executed step, after
outline substitution and before invoking the step body. A missing required
DocString or failed conversion prevents the body from running. Filtered cases
and bypassed steps never call the decoder. Conversion is synchronous even for
an async step; applications perform asynchronous work inside the step body.

Permit one DocString parameter, with either implicit legacy detection or an
explicit marker. Reject multiple bindings, duplicate or unknown marker keys,
and conflicting fixture, data-table, or capture markers. Preserve existing
argument-order constraints. Resolve callable paths in the caller's scope and
runtime paths through the existing renamed-crate mechanism. The language server
must recognize explicit markers and aliases without mistaking the parameter for
a fixture.

#### 2.8.5 Dispatch and compatibility

Use `Option<DocStringRef<'a>>` consistently through `StepFn`, `AsyncStepFn`,
`StepDoc`, execution requests, registry handlers, and sync-to-async adapters.
Update both the current generated execution path and the parser-neutral runner.
Macro migration under roadmap 13.2.1 must then preserve this same contract;
attributed DocStrings do not require that migration to finish first.

This is a source-breaking change for direct low-level callers. Existing
function aliases, public registry fields, and registration macros expose
`Option<&str>` today. The implementation must use a declared breaking release,
coordinate workspace crate versions, and provide migration examples that project
`document.content()` where handlers previously consumed a string. Do not
conceal the change with ambient `StepContext` metadata or parallel
legacy/enriched registries.

The compatibility promise covers existing macro-authored `docstring: String`
steps and the body-only `StepInvocation` conveniences. It does not promise
source compatibility for manually registered handlers, direct execution
requests, or code spelling the function-pointer aliases. Existing low-level
borrowed-string support is not evidence that macro parameters already accept
`docstring: &str`.

#### 2.8.6 Failures and source information

Keep malformed feature syntax and inconsistent source spans as frontend
diagnostics. Treat missing required arguments and decoder failures as ordinary
step failures. An unrecognized annotation is not itself an error: the
application decides whether to reject it.

Add a distinct `StepError::DocStringDecode` case containing the step pattern,
function, decoder path, and the decoder error's `Display` message. Add the
fieldless `FailureKind::Argument` variant and map conversion failures to it.
Keep format-specific error types and source metadata out of `StepError`, in
line with ADR-0018. Missing DocStrings retain the existing missing-argument
path. Decoder panics follow the existing panic-handling policy.

Preserve the invocation identity exposed by `StepOutcome::source()` and
`ScenarioOutcome::terminal_source()`. Add `StepOutcome::argument_source()` for
the supplied DocString location and `ScenarioFailure::diagnostic_source()` to
select it for conversion failures, falling back to the invocation location. The
generated execution path uses the same reporting rule. Distinct argument and
invocation locations must remain inspectable; selecting a diagnostic must not
overwrite either identity.

Report the opening location and identify any decoder-reported line/column as
relative to the normalized, substituted body. Dedenting and interpolation
invalidate naive offset addition; exact interior source mapping is deferred.

Do not append the entire body to errors or logs. The application controls its
error text; the framework must escape annotation text when rendering it and
must not promise to redact arbitrary text returned by a caller. Update Fluent
messages and maintained translations with the new conversion diagnostic.

#### 2.8.7 Verification contracts

Four properties define completion:

- **Source ownership:** recovered ranges stay inside the owning argument and
  the retained source snapshot. Bounded property tests vary UTF-8 prefixes,
  indentation, newline conventions, and repeated bodies; adjacent steps must
  never donate metadata to one another.
- **Content preservation:** removing an annotation changes metadata, not the
  equivalent bare body. Named fixtures cover both fences, inline arguments
  whose opening line also closes, blank and empty bodies, first body lines
  resembling annotations, relative indentation, LF, CRLF, and missing final
  newlines. Existing bare-body fixtures remain stable.
- **Dispatch equivalence:** macros and directly constructed plans deliver the
  same content, annotation, and source in synchronous and asynchronous runs.
  Outline fixtures vary body and annotation independently, including an
  annotation-only placeholder, values containing angle brackets, and values
  that spell another column's placeholder.
- **Conversion isolation:** successful executed steps call their decoder once;
  missing arguments, filtered cases, and bypassed steps call it zero times.
  Failed conversion calls no step body, preserves failure context, and stops
  subsequent execution. An invocation and its DocString at different locations
  retain both identities while the diagnostic selects the argument. A Serde
  JSON consumer and a non-Serde consumer prove application ownership of
  dependencies and conversion policy.

Compile fixtures cover marker conflicts, aliases, renamed dependencies, foreign
target types, and low-level signature migration. The combined end-to-end suite
covers feature and Rule backgrounds, multiple Examples blocks, tag filtering,
sync/async dispatch, and the language server's parameter/source indexing. Full
phase completion requires Rule-background execution under #1016. Do not replace
public-boundary checks with assertions on generated tokens alone.

#### 2.8.8 Delivery boundary

Roadmap phase 15 delivers metadata access before typed conversion and then
proves the combined public surfaces. Keep every delivery task open until its
acceptance criteria pass. Accepting this design does not implement #1017 or
promise a release date. Whole-grammar conformance, changes to bare-string
whitespace, exact transformed-body source maps, and framework-owned format
adapters remain outside this extension.

[attributed-gh-parser]: https://github.com/cucumber-rs/gherkin/blob/v0.16.0/src/parser.rs
[attributed-gh-token-matcher]: https://github.com/cucumber/gherkin/blob/d79a93edacb4d595df1484fd8ea14c26cf2cd1aa/python/src/gherkin/token_matcher.py
[attributed-gh-compiler]: https://github.com/cucumber/gherkin/blob/d79a93edacb4d595df1484fd8ea14c26cf2cd1aa/python/src/gherkin/pickles/compiler.py

## Part 3: Implementation and strategic analysis

This final part outlines a practical implementation strategy for `rstest-bdd`
and provides a critical analysis of the proposed design, including its
strengths, weaknesses, limitations, and a comparison to the existing `cucumber`
crate.

### 3.1 Phased implementation strategy

A phased approach is recommended to manage complexity and deliver value
incrementally.

- **Phase 1: Core Mechanics & Proof of Concept**

- Establish the two-crate workspace: `rstest-bdd` (the runtime library) and
  `rstest-bdd-macros` (the proc-macro implementation).

- Implement the `inventory`-based step registry. Define the `Step` struct and
  the `#[given]`, `#[when]`, and `#[then]` macros to populate the registry using
  `inventory::submit!`.

- Implement a basic `#[scenario]` macro. This includes compile-time Gherkin
  file parsing and a lookup map built at runtime from the step registry.
  Initially, this map supports exact string matching with no argument parsing.
  only exact string matching with no argument parsing.

- The goal of this phase is to validate the core architectural choice: that a
  `#[scenario]` macro can successfully find and execute steps registered by
  other macros at runtime.

- **Phase 2: Fixtures and Parameterization**

- Enhance the macro system to inspect the signatures of step functions and
  integrate with `rstest`'s fixture system. This allows steps to request
  fixtures directly.

- Implement support for `Scenario Outline`. The `#[scenario]` macro detects this
  Gherkin construct and generates the corresponding `#[rstest]` `#[case(…)]`
  attributes on the test function. This behaviour is implemented and verified
  by the test suite. Substitution follows Gherkin's declared-header rule: only a
  `<name>` token whose interior exactly matches a declared Examples header is
  replaced, and every other angle-bracket sequence is literal text. The rule
  lives in `rstest-bdd-patterns` so macro generation and language-server
  diagnostics agree, and it deliberately allows XML payloads, attributes, and
  generic-type-like text without escaping
  ([ADR-0038](adrs/adr-0038-match-declared-examples-headers-in-outlines.md)).
- Introduced lightweight `ExampleTable` and `ScenarioData` structs in the
  macros crate. They encapsulate outline table rows and scenario metadata,
  replacing a complex tuple return and enabling clearer helper functions.
- Improved diagnostics when a `Scenario Outline` column does not match a test
  parameter. The macro lists available parameters, so mismatches can be
  resolved quickly.
- Errors for missing outline parameters use `syn::Error::new_spanned` for more
  precise diagnostics.

- Introduce the `{name:Type}` step argument parser, leveraging the `FromStr`
  trait for type conversion.

- **Phase 3: Advanced Gherkin Features & Ergonomics**

- Add support for Data Tables and Doc strings, passing them as special
  arguments to step functions.

- Implement robust compile-time error handling. The `#[scenario]` macro should
  emit clear compiler errors if a feature file cannot be parsed or if no
  matching step definition can be found for a Gherkin step. The macro validates
  that the referenced feature file exists before invoking the Gherkin parser.
  Missing or malformed files cause `compile_error!` to be emitted, failing fast
  during compilation.

- Develop a `scenarios!` helper macro, analogous to the one in `pytest-bdd` 9,
  which can automatically bind all scenarios within one or more feature files,
  reducing boilerplate for the user.

  - Increase the minimum supported Rust version (MSRV) to 1.85 and remove the
    `async_trait` dependency from `World` and writer traits to simplify
    implementations and match Cucumber v0.21. Set `rust-version = "1.85"` in
    all Cargo manifests, remove `async-trait` from dependencies and imports,
    and add a CI check that fails if it reappears.

    The project advertises Rust 1.85 as the baseline across every crate in the
    workspace and standardizes on the Rust 2024 edition. The development
    toolchain is pinned via `rust-toolchain.toml` so contributors share the
    same formatter and lint behaviour. Step registration continues to rely on
    synchronous function pointers (`StepFn`), so no trait requires async method
    sugar and `async-trait` stays absent from the dependency graph. A small CI
    guard (`make forbid-async-trait`) scans Rust and Cargo sources and fails the
    workflow should the crate reappear. Asynchronous step execution under Tokio
    is planned; see §2.5 for the design and the roadmap for implementation
    status.

- Introduce a `skip!` macro that step or hook functions can invoke to record a
  `Skipped` outcome and halt the remaining steps. The macro accepts an optional
  message and integrates with the scenario orchestrator, so the scenario is
  marked as skipped rather than failed. The concrete implementation mirrors
  familiar formatting macros: additional arguments invoke `format!`, so callers
  may interpolate contextual state without constructing the message manually.
  Using `panic::resume_unwind` maintains the existing panic-based plumbing,
  allowing step wrappers to intercept the payload and convert it into
  `StepExecution::Skipped` without changing the surrounding control flow.

  Subsequent ergonomic work replaced the macro helper with a thread-local scope
  stack. Attribute macros still inject a guard, but `skip!` discovers the
  innermost scope at runtime, so helper functions can call it transparently.
  When no scope is active the macro panics with
  `rstest_bdd::skip! may only be used inside a step or hook generated by rstest-bdd`,
  which surfaces misuse without breaking helper-based flows. The guard records
  the originating file, function, and thread id; `skip!` verifies that the
  calling thread matches the one that entered the guard and panics with a
  descriptive message if another thread attempts to short-circuit execution.
  This makes thread hopping bugs explicit instead of silently losing the panic
  payload.

- Extend tag filtering to recognize an `@allow_skipped` tag and provide a
  `fail_on_skipped` setting (cargo-bdd flag: `--fail-on-skipped`, env:
  `RSTEST_BDD_FAIL_ON_SKIPPED=1`). Precedence: CLI flag > env var > default
  (false). Scenarios tagged `@allow_skipped` never cause a failure when
  `fail_on_skipped` is enabled.

  The macro derives the skip decision from the effective tag set of the
  generated case: feature and scenario tags plus the tags of the `Examples:`
  block that produced that row. Generated cases use the hidden `rstest` case
  index to select that row's tags for reporting and harness metadata, so
  per-example overrides apply without altering public APIs and sibling blocks
  cannot leak tags to one another. When macro execution migrates to
  `ScenarioPlan`, the same per-row values populate `ScenarioPlanBuilder::tag`
  and `::allow_skipped`.

  The runtime exposes a small `config` module so callers (and the CLI) can
  override the `fail_on_skipped` flag programmatically before falling back to
  the `RSTEST_BDD_FAIL_ON_SKIPPED` environment variable. Step wrappers return a
  `StepExecution` enum that distinguishes between a successful step and one
  that requested a skip. The new `skip!` macro raises a `SkipRequest` panic
  payload; wrapper code intercepts that payload, records the skipped outcome,
  and allows the scenario loop to stop executing further steps.

  - Skip outcomes flow through the `cargo-bdd` CLI and dedicated writers in
    the runtime crate. The `reporting::json` module serializes the collector
    snapshot into a stable schema that records lowercase status labels and skip
    metadata (`message`, `allow_skipped`, `forced_failure`). The companion
    `reporting::junit` module renders a single `<testsuite>` document and emits
    a `<skipped>` child for each skipped scenario, including the original
    message when present. When `fail_on_skipped` escalates a skip into a panic
    the writer adds a `<failure>` element so CI systems surface the failure
    alongside the skip reason.

- Document the `skip!` macro, the `@allow_skipped` tag and the Rust 1.85 /
  edition 2024 migration with examples illustrating `fail_on_skipped` behaviour.

Subsequent phases refine these capabilities: Phase 5 will streamline the
macro’s syntax and add compile-time diagnostics, while Phase 6 will surface
skip details in diagnostic tooling and IDE integrations.

- 2025-12-10: Diagnostic tooling now records scenario line numbers and tag
  sets alongside skip reasons, and tracks bypassed step definitions when
  execution halts early. `cargo bdd skipped` and `cargo bdd steps --skipped`
  surface this data (with JSON fields `feature`, `scenario`, `line`, `tags`, and
  `reason`) to support IDE integrations and CLI consumers.
- 2025-12-12: Bypassed-step recording is gated at codegen time with
  `cfg(feature = "diagnostics")` to keep non-diagnostic builds linkable. The
  runtime reuses the scenario tag vector for reporting to avoid repeated
  allocations, and the registry deduplicates bypassed steps with a `HashSet` to
  avoid quadratic scans in large suites.

- 2026-07-30: Bypassed-step recording now takes a `BypassedScenario` descriptor
  containing the feature path, scenario name, one-based line, tags, and
  optional skip reason. `record_bypassed_steps` accepts that descriptor plus
  the bypassed step iterator. This replaces the former six-argument call and
  the separate `record_bypassed_steps_with_tags` entry point, keeping scenario
  metadata together while preserving the no-op, non-diagnostic build path.

- 2026-12-08: `ScenarioMetadata::scenario_name` carries the rendered display
  name for a `Scenario Outline` row (`Accept the pro plan`), not the
  declaration template (`Accept the <plan> plan`). The declaration title
  remains compile-time selection metadata for `#[scenario(name = ...)]` and for
  generated Rust test identifiers.

### 3.2 Strengths and weaknesses of the proposed architecture

The proposed design has a distinct set of advantages and disadvantages rooted
in its tight integration with the Rust compiler and `rstest`.

#### 3.2.1 Advantages

- **Seamless Ecosystem Integration:** The framework uses `cargo test` as its
  runner and `rstest` as its foundation. This means it works out-of-the-box
  with the entire Rust ecosystem, including CI/CD pipelines, code coverage
  tools, and test filtering mechanisms, without requiring a separate runner or
  special configuration.[^3]

- **Powerful Fixture Reuse:** By leveraging `rstest` fixtures for state
  management, developers can reuse existing setup/teardown logic from their
  unit tests for BDD scenarios. This promotes code reuse and consistency across
  the entire test suite.[^1]

- **Compile-Time Safety:** By validating that every Gherkin step has a
  corresponding implementation at compile time, the framework can fail fast
  with a clear `compile_error!`, preventing difficult-to-debug runtime panics
  from missing steps.

- **High Performance:** The test code is fully compiled Rust. While there is a
  small runtime overhead for matching Gherkin steps to functions, the core
  logic executes at native speed.

- **Decoupled and Reusable Steps:** Thanks to the `inventory`-based discovery,
  step definitions can be placed in any module (e.g., a central
  `tests/steps/common.rs` file, akin to `conftest.py` 9) and will be
  automatically available to any scenario, promoting modular and maintainable
  test code.

#### 3.2.2 Disadvantages

- **High Macro Complexity:** The implementation of the `#[scenario]` macro is
  non-trivial. It involves compile-time file reads and writes, parsing, and
  extensive code generation via `quote!`. Debugging and maintaining this macro
  will be a significant challenge.[^17]

- **Reliance on "Magic" and Portability:** The `inventory` crate's use of
  linker sections is powerful but potentially "magic." It abstracts away
  complex system-level behaviour that may be a conceptual hurdle for some users
  and has platform-specific considerations that may not be suitable for all
  targets, such as some embedded systems or Windows/portable executable (PE)
  environments.[^14]

**Mitigation:** For niche targets, a `no-inventory` feature flag could be
provided. This would trigger a fallback mechanism using a `build.rs` script to
scan for step definitions and generate a central registry file (e.g.,
`OUT_DIR/steps.rs`), which is then included via `include!` by the `#[scenario]`
macro.

- **Compile-Time Overhead:** The `#[scenario]` macro performs file reads and
  parsing during compilation. For projects with many feature files, this could
  introduce a noticeable overhead to compile times. **Mitigation
  (performance):** This can be significantly optimized by caching the parsed
  Gherkin ASTs in `OUT_DIR`. The macro would only re-parse a `.feature` file if
  its modification time has changed, similar to how tools like `prost-build`
  handle `.proto` files. **Note:** OUT_DIR caching is a *performance*
  optimization and is orthogonal to *rebuild invalidation* (making Cargo aware
  that a `.feature`-only edit requires recompilation). The invalidation problem
  is separate and addressed by `§2.7.6.6` and
  [ADR-0010](adrs/adr-0010-feature-file-change-detection.md). Confusing the two
  leads to a plausible-sounding but ineffective mitigation: a cache that checks
  `mtime` still does not tell Cargo to re-run the compiler.

- **Runtime Step Matching:** The connection between a Gherkin step and its
  implementing function is resolved at the beginning of each scenario's
  execution. This is a deliberate trade-off that enables decoupled steps, but
  it carries a minor performance cost compared to a fully pre-compiled approach
  where function calls are resolved at compile time.

### 3.3 Framework limitations

The design choices lead to several inherent limitations that users should be
aware of.

- **Static Gherkin Files:** Feature files are dependencies that are read and
  processed at compile time. The framework cannot load or select `.feature`
  files dynamically at runtime.

- **Static Step Definitions:** All step definitions must be known at compile
  time, so they can be registered. It is not possible to dynamically generate
  or register new step definitions at runtime.

- **IDE Support Challenges:** While test execution via `cargo test` will
  integrate perfectly with IDEs, more advanced features like "Go to Definition"
  (navigating from a Gherkin step in a `.feature` file directly to the
  implementing Rust function) will not work out-of-the-box. **Mitigation:**
  This functionality would require a dedicated IDE extension. Potential
  solutions include shipping a `rust-analyzer` proc-macro server stub that can
  surface the pattern-to-function mapping, or publishing a dedicated VS Code
  extension that generates virtual documents to bridge the gap between
  `.feature` files and Rust code.

### 3.4 Comparative analysis: `rstest-bdd` vs. `cucumber`

The primary existing BDD framework in the Rust ecosystem is `cucumber`. A
comparison highlights the fundamental philosophical differences between the two
approaches.

The core distinction lies in their integration philosophy. `cucumber-rs`
provides a *Cucumber implementation in Rust*. It brings the established,
cross-language Cucumber ecosystem's concepts—such as a dedicated test runner, a
mandatory `World` state object, and built-in concurrency management—into a Rust
project.[^6] It aims for consistency with

`cucumber-jvm`, `cucumber-js`, etc.

In contrast, the proposed `rstest-bdd` provides a *BDD layer for the native
Rust testing ecosystem*. It adapts BDD principles to be idiomatic within the
existing paradigms of `cargo test` and `rstest`.[^18] This leads to a different
developer experience. A

`cucumber-rs` users often ask how to manage state in a `World` struct, whereas
`rstest-bdd` users focus on which `rstest` fixture should provide that state.
This makes `rstest-bdd` a potentially more natural fit for teams already
heavily invested in `rstest`, as they can leverage their existing knowledge and
fixtures directly. `cucumber-rs` is better suited for teams seeking strict
adherence to the global Cucumber standard or those who prefer a hard separation
between their BDD acceptance tests and their other unit/integration tests.

The following table summarizes the key differences:

| Feature          | rstest-bdd (Proposed)                                                                                                                            | cucumber                                                                        |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------- |
| Test Runner      | Standard cargo test (via rstest expansion)                                                                                                       | Custom runner invoked from a main function (World::run(…)) [^19]                |
| State Management | rstest fixtures; dependency injection model [^1]                                                                                                 | Mandatory World struct; a central state object per scenario [^11]               |
| Step Discovery   | Automatic via compile-time registration (inventory) and runtime matching                                                                         | Explicit collection in the test runner setup (World::cucumber().steps(…)) [^20] |
| Parameterization | Gherkin Scenario Outline maps to rstest's #[case] parameterization [^21]                                                                         | Handled internally by the cucumber runner                                       |
| Async Support    | Tokio current-thread mode delivered via `TokioHarness`; multi-thread runtimes future work ([ADR-0001](adrs/adr-0001-async-fixtures-and-test.md)) | Built-in; requires specifying an async runtime [^11]                            |
| Ecosystem        | Seamless integration with rstest and cargo features                                                                                              | Self-contained framework; can use any Rust library within steps                 |
| Ergonomics       | pytest-bdd-like; explicit #[scenario] binding links test code to features [^6]                                                                   | cucumber-jvm/js-like; feature-driven, with a central test runner                |
| Core Philosophy  | BDD as an extension of the existing rstest framework                                                                                             | A native Rust implementation of the Cucumber framework standard                 |

### 3.5 Potential extensions

Based on the successful patterns of `pytest-bdd` and the needs of a growing
Rust testing ecosystem, several extensions could be considered after the core
functionality is implemented:

- `scenarios!` **Macro:** Implemented to reduce boilerplate. The macro walks a
  directory recursively using the `walkdir` crate, discovers `.feature` files,
  and generates a module containing a test for each `Scenario`. Function names
  derive from the feature file stem and scenario title, sanitized and
  deduplicated. Generated tests do not currently accept fixtures.

  The following diagram summarizes the relationships between the macro and its
  helper modules:

  ```mermaid
  classDiagram
      class scenarios {
          +scenarios(input: TokenStream) TokenStream
      }
      class ScenarioConfig {
          +attrs: &Vec<syn::Attribute>
          +vis: &syn::Visibility
          +sig: &syn::Signature
          +block: &syn::Block
          +feature_path: String
          +scenario_name: String
          +steps: Vec<Step>
          +examples: Vec<Example>
      }
      class scenario {
          +generate_scenario_code(config: ScenarioConfig, iter: Iterator) proc_macro::TokenStream
      }
      class feature {
          +extract_scenario_steps(feature, idx: Option<usize>) -> Result<Data, Error>
          +parse_and_load_feature(path: &Path) -> Result<Feature, Error>
      }
      class errors {
          +error_to_tokens(err: &syn::Error) -> TokenStream
      }
      scenarios --> scenario : uses
      scenarios --> feature : uses
      scenarios --> errors : uses
      scenario <.. ScenarioConfig : uses
      feature <.. Step
      ScenarioConfig <.. Step
      ScenarioConfig <.. Example
  ```

  The following sequence diagram captures macro expansion and test execution:

  ```mermaid
  sequenceDiagram
      actor Dev as Developer
      participant RustC as Rust Compiler
      participant Macro as scenarios! (proc-macro)
      participant FS as Filesystem
      participant Parser as feature parser
      participant Gen as scenario::generate_scenario_code
      participant TestRunner as Test Runner

      Dev->>RustC: cargo test (compile)
      RustC->>Macro: expand scenarios!("path")
      Macro->>FS: list *.feature recursively
      loop per feature file
          Macro->>Parser: parse_and_load_feature(path)
          Parser-->>Macro: Feature with Scenarios
          loop per scenario
              Macro->>Parser: extract_scenario_steps(feature, idx)
              Macro->>Gen: generate_scenario_code(config)
              Gen-->>Macro: test item tokens
          end
      end
      Macro-->>RustC: emit module with generated tests
      RustC->>Dev: build complete
      Dev->>TestRunner: run tests
      TestRunner->>GeneratedTests: execute steps -> step functions
  ```

- **Diagnostic CLI:** A small helper utility, perhaps integrated as a cargo
  subcommand (`cargo bdd`), could provide diagnostic information. For example,
  `cargo bdd list-steps` could dump the entire registered step registry,
  helping developers find available steps and detect unused or duplicate
  definitions.

  The implemented tool lives in a standalone `cargo-bdd` crate that acts as a
  cargo subcommand. It queries the runtime step registry and exposes three
  commands: `steps`, `unused`, and `duplicates`. Step usage is tracked in
  memory and appended to `<target-dir>/.rstest-bdd-usage.json`, allowing
  diagnostics to persist across binaries. Because `inventory` operates per
  binary, the subcommand compiles each test target and executes it with
  `RSTEST_BDD_DUMP_STEPS=1` and a private `--dump-steps` flag to stream the
  registry as JSON. The tool merges these dumps so diagnostics cover the entire
  workspace.

  The sequence below illustrates the diagnostic workflow:

```mermaid
sequenceDiagram
  autonumber
  actor Dev as Developer
  participant CB as cargo-bdd
  participant CM as cargo (metadata/build)
  participant TB as Test Binaries
  participant FS as target/.rstest-bdd-usage.json

  Dev->>CB: cargo bdd [steps|unused|duplicates]
  CB->>CM: cargo metadata (detect test targets)
  alt targets found
    CB->>CM: cargo test --no-run --message-format=json
    CM-->>CB: compiler-artifact JSON (paths to test binaries)
    loop per test binary
      CB->>TB: exec test-binary --dump-steps
      TB->>FS: append usage (on step lookups)
      TB-->>CB: stdout JSON (registered steps + usage flags)
    end
    CB->>CB: merge/aggregate steps
    opt unused
      CB->>CB: filter used==false
    end
    opt duplicates
      CB->>CB: group by (keyword, pattern) size>1
    end
    CB-->>Dev: print diagnostics
  else no targets
    CB-->>Dev: no output / empty
  end
```

  The usage file lives under the Cargo target directory and honours the
  `CARGO_TARGET_DIR` environment variable.

- **Teardown Hooks:** While `rstest` fixtures handle teardown via `Drop`, more
  explicit post-scenario cleanup, especially in the case of a step panic, could
  be valuable. A feature like `#[fixture(after)]` could be explored, either
  within `rstest-bdd` or as a proposal to `rstest` itself, to attach teardown
  logic that is guaranteed to run after a scenario completes, regardless of its
  outcome.

In conclusion, `rstest-bdd` is designed not to replace `cucumber` but to offer
a compelling alternative for a different audience: developers who prioritize
deep integration with Rust's native testing tools and want to unify their BDD
and unit testing workflows under the powerful `rstest` umbrella.

### 3.6 Workspace layout decisions

The project uses a Cargo workspace to keep runtime, macro, tooling, and
extension crates separate. The core Behaviour-Driven Development (BDD) members
now include:

- `rstest-bdd` — the runtime library.
- `rstest-bdd-macros` — the crate providing attribute macros.
- `rstest-bdd-policy` — shared execution policy enums.
- `rstest-bdd-harness` — framework-agnostic harness adapter traits and
  attribute policy interfaces.
- `rstest-bdd-harness-tokio` — Tokio runtime harness adapter; owns Tokio
  scenario and compile tests.
- `rstest-bdd-harness-gpui` — GPUI test harness adapter; owns GPUI scenario
  and compile tests (feature-gated behind `native-gpui-tests`).

This layout allows each crate to evolve independently while sharing common
configuration and lints at the workspace level.

### 3.6a `cargo-bdd` configuration boundary (ADR-0026)

`crates/cargo-bdd` is a driving adapter. It is the only workspace member with a
command line, and therefore the only member that layers settings from a
command-line configuration source. The library crates describe behaviour and
never learn where a setting came from. This section records the shape of that
boundary; [ADR 0026](adrs/adr-0026-adopt-ortho-config-for-the-cargo-bdd-cli.md)
records why OrthoConfig was chosen over the alternatives.

The adopted dependency is `ortho_config` v0.12.0, taken with default features
enabled. Default features matter: the matches-aware subcommand loaders used
here are gated on `serde_json`, and TOML file discovery is gated on `toml`. The
`json5`, `yaml` and `metrics` features remain off, so only TOML files are
discovered. No other member gains the dependency.

The v0.12.0 typed subcommand loaders require `RequiredConfigSchema` alongside
their existing bounds; the `OrthoConfig` derive supplies it, so
`merge_from_sources` only names the additional bound. The upgrade changes one
observable behaviour. A field key overlapped by a nested environment key, for
example `CARGO_BDD_CMDS_STEPS_SKIPPED=true` beside
`CARGO_BDD_CMDS_STEPS_SKIPPED__NESTED=true`, now fails with
``environment key `skipped` conflicts: found object and string``. v0.10.0
silently ignored the nested key.

The release's subcommand path discovery treats a relative or drive-less rooted
`HOME` or `USERPROFILE` as unusable, because that resolver has no working
directory to anchor it to; v0.10.0 probed such a value relative to the process
directory. `AbsoluteHomeEnv` wraps the process discovery source and resolves
those variables against the source's working directory before the loader sees
them, so the application's documented discovery locations are unchanged. Unit
tests pin relative `HOME` and `USERPROFILE` resolution, unchanged absolute
values, and the Windows drive-less shape.

The release also preserves an explicit command-line value equal to the
configured default. That rule is not expressible through this application's
CLI: each configurable flag uses Clap's presence-only `SetTrue` action, rejects
`--flag=false`, and defaults to `false`, so an explicit value can never equal
the default. Adding the optional `=<BOOL>` form would change the frozen help
text, so the resolver rule is pinned by a test-only command instead and the
shipped parser stays byte-for-byte unchanged.

The lockfile resolves `cargo-platform` to v0.3.2 so library crates that depend
on `cargo_metadata` can retain the workspace's Rust 1.88 MSRV. The previously
locked v0.3.3 release raises its floor to Rust 1.91; `cargo_metadata` v0.23.1
accepts the v0.3.2 release under its `0.3.0` requirement. The direct MSRV check
covers this lockfile constraint. `rstest-bdd-harness-gpui` declares its own
Rust 1.100 minimum: a clean consumer of the staged 0.7.0 artefacts against
registry GPUI 0.3.0 fails on Rust 1.88 because `smol_str` and `uuid` require
1.89, and fails through Rust 1.99 because `gpui-macros` uses the unstable
`trim_prefix_suffix` and `gpui_util` uses the unstable `slice_as_array`; Rust
1.100.0 compiles it. The remaining library crates stay at 1.88 and `cargo-bdd`
at 1.89.

#### Configurable and command-line-only settings

The settings that can come from a file or the environment are exactly the
toggles that already exist, and nothing else:

| Subcommand | Flag        | File key  | Environment variable             |
| ---------- | ----------- | --------- | -------------------------------- |
| `steps`    | `--skipped` | `skipped` | `CARGO_BDD_CMDS_STEPS_SKIPPED`   |
| `steps`    | `--json`    | `json`    | `CARGO_BDD_CMDS_STEPS_JSON`      |
| `skipped`  | `--reasons` | `reasons` | `CARGO_BDD_CMDS_SKIPPED_REASONS` |
| `skipped`  | `--json`    | `json`    | `CARGO_BDD_CMDS_SKIPPED_JSON`    |

*Table 1: Configurable settings per subcommand.*

The choice of subcommand, help, and version remain command-line-only. The
`steps` JSON constraint applies to resolved settings across every source:
`json = true` requires `skipped = true`, whether that value comes from TOML,
the environment, or the command line. The application calls `validate_steps`
after merging all sources, so a file or environment setting can satisfy an
explicit `--json`. A configuration source that enables JSON without enabling
skipped steps receives an actionable configuration error.

To preserve the existing no-configuration contract, an explicit `--json` with
no effective `skipped = true` makes the CLI adapter invoke Clap again only to
reproduce the old parse failure, including its status and output stream. Clap
does not reject the first parse, which lets configuration sources contribute to
the resolved requirement before validation.

#### File name, discovery, and formats

Configuration files are TOML, and a file's settings for a subcommand live in a
`[cmds.<subcommand>]` table:

```toml
[cmds.steps]
skipped = true
json = true

[cmds.skipped]
reasons = true
```

The table path is not an arbitrary convention: it is the path the derive builds
from `clap`'s own command name, so the file spelling and the parser cannot
drift apart. The derived command name is fixed with an explicit
`#[command(name = "…")]` on each argument struct rather than left to the crate
name.

The subcommand loader derives its file stem from the normalized prefix
`cargo_bdd`. On Unix and Redox, it checks these locations in order:

1. `$HOME/.cargo_bdd.toml`, when `HOME` is available.
2. The first existing `config.toml` under the ordered XDG bases:
   `$XDG_CONFIG_HOME/cargo_bdd`, or `$HOME/.config/cargo_bdd` when
   `XDG_CONFIG_HOME` is unset or not absolute; then each absolute entry of
   `$XDG_CONFIG_DIRS/cargo_bdd`. If no absolute `XDG_CONFIG_DIRS` entry is
   available, `/etc/xdg/cargo_bdd` is used.
3. `./.cargo_bdd.toml` under the current working directory.

On other platforms, discovery checks `.cargo_bdd.toml` under `HOME` or
`USERPROFILE` (falling back to the platform home directory), then `config.toml`
under the native `cargo_bdd` configuration directory, then `./.cargo_bdd.toml`
under the working directory. On Windows the native configuration directory is
resolved through the Known Folder API, not from `%APPDATA%`.

The home dotfile, the selected XDG or native configuration file, and the
working-directory dotfile are merged in that order. Missing optional files
contribute nothing. A malformed or unreadable file that is found is reported;
on Unix and Redox, an XDG metadata probe that fails for a reason other than
absence is also reported rather than treated as a missing file.

This subcommand loader does not expose OrthoConfig's hidden `--config-path`
option or a `CARGO_BDD_CONFIG_PATH` selector. Its file inputs are the default
discovery locations above.

One comment in the imported OrthoConfig guide overstates its isolation. The
`guide-subcommand-sources` example supplies a map holding only
`XDG_CONFIG_HOME` and `XDG_CONFIG_DIRS`, and its comment says "nothing outside
this map and the explicit base is consulted". That is true on Unix and Redox,
where those are the whole search. It is not true elsewhere: on non-Unix targets
the same example still consults `HOME`/`USERPROFILE` or the platform home
fallback, and `EnvSource::config_dir_fallback` when available, so a reader who
copies it on Windows does not get the isolation the comment promises. The
repository imports the guide verbatim and does not correct it in place; see
[the provenance record](ortho-config-v0-12-0-provenance.md). Supplying a home
alongside the XDG variables is what closes that part of the gap, and
`empty_configuration_home_variables` does it for the CLI tests described below.

That closes the home dotfile and nothing more. The two test fixtures redirect
different amounts. `empty_configuration_home_variables` sets `HOME` and leaves
`USERPROFILE` inherited, because the Windows profile Known Folder API resolves
from it and `sccache` panics when it cannot; the separate native configuration
directory comes from that API rather than from `APPDATA`, so no variable
redirects it, and that fixture remains non-hermetic on Windows as `V5` records.
The invocation fixture clears the environment and sets both `HOME` and
`USERPROFILE`, which covers the native lookup as far as any variable can. Both
are the best isolation their platform permits, not full isolation; only Unix
and Redox, where the XDG bases are the whole search, are fully isolated.

#### Environment prefix and legacy names

The prefix is `CARGO_BDD_`. A subcommand setting is spelled
`CARGO_BDD_CMDS_<SUBCOMMAND>_<FIELD>`, with the subcommand and field names
upper-cased and hyphens turned into underscores. There are no legacy variables
and no legacy file names to honour, because `cargo-bdd` has never been
configurable; the prefix is introduced whole, so no compatibility alias is
warranted.

#### Precedence and `cli_default_as_absent`

Precedence runs from lowest to highest: the struct's `Default` implementation,
then configuration files, then the environment, then the command line.

Command-line precedence needs one explicit marker. A `bool` argument is not
nullable: clap gives it `false` when the flag is absent, and `false` is a real
value, so a naive merge would let an untyped flag outrank a file that says
`true`. Each configurable field is therefore annotated with
`#[ortho_config(cli_default_as_absent)]`, which makes the derive ask the
`ArgMatches` whether the value came from the command line rather than from
clap's default. Only a value the user actually typed joins the command-line
tier. The loaders that do this are the `_with_matches` family; the plain
`load_and_merge` cannot distinguish the two cases and is not used.

Because the subcommand merge starts from `Default`, each struct's `Default`
implementation must agree with its clap defaults. Today all four fields default
to `false`, and `Default` says the same.

#### Per-subcommand namespaces

Each subcommand gets its own namespace rather than sharing one flat table. A
repository that always wants JSON from `skipped` but not from `steps` writes
`cmds.skipped.json = true` and stops there. The environment mirrors the same
split, so a CI variable can be scoped to one subcommand.

#### Help and parse-failure localization

Help text and parse failures stay English. No localizer is installed, so
OrthoConfig's `NoOpLocalizer` remains in force. This is a deliberate choice
rather than an omission: the workspace's localization roadmap targets library
messages, and substituting localized help would change the wording the
command-line contract already freezes.

#### Profiles

There are no configuration profiles and no `--profile` flag. OrthoConfig
v0.12.0's subcommand path does not load profiles; adding a repository-side
profile tier would mean hand-writing a layer upstream does not provide, for a
tool with four booleans.

#### Cargo external-subcommand entry shape

Cargo runs `cargo bdd steps` by executing `cargo-bdd` with the subcommand name
injected, so the process sees `cargo-bdd bdd steps`. Before this change, that
invocation is rejected with `error: unrecognized subcommand 'bdd'`, exit 2,
nothing on stdout and the message on stderr, which is why the flat
`cargo-bdd steps` contract could not be reached through `cargo bdd` at all.

Two parser shapes are needed, not one. The flat form `cargo-bdd steps` is the
existing contract: `crates/cargo-bdd/tests/cli.rs` exercises successful listing
output and must pass unmodified, while the captured help and parser failures
are pinned by new byte-level tests. The helper
`ortho_config::cargo::external_subcommand` necessarily wraps the inner command
in a synthetic `cargo` parent, renames it, and resets its `bin_name`, so
routing the flat form through it would change the very text that must not move.
The entry point therefore selects a parser by invocation form:

- If the first argument is `bdd`, the arguments are the Cargo form. They are
  parsed through `external_subcommand("cargo-bdd", "bdd", Cli::command())`,
  which consumes the injected token and leaves the tool's own subcommands one
  level down.
- Otherwise the arguments are the flat form and are parsed by the existing
  `Cli` parser, untouched.

Both branches yield the same `Cli` value, so dispatch is written once. The
upstream invocation hint — which tells the user to invoke the tool via
`cargo <name>` or `cargo-<name> <name>` — is deliberately not installed,
because it would omit the flat form that remains first-class here and would
therefore mislead.

`--config-path` is not offered. The derive generates that flag only on its own
hidden CLI struct, and no subcommand loader consults it, so accepting it on
`cargo-bdd` would mean either wiring it by hand or shipping a flag that
silently does nothing. The discovery locations and the environment variable
cover the need instead.

#### Settings handed to the domain

The configuration layer stops at the argument structs. Dispatch merges and
validates them into `StepsSettings` and `SkippedSettings`, and hands those
validated settings to the handlers. The handlers are the only callers that see
a settings type: `handle_steps` reads `skipped` to choose between the filtered
listing and the bypassed listing, and `handle_skipped` reads `reasons` and
`json`. Both then forward only individual booleans to `src/output.rs` — the
JSON mode, the reason mode and the scenario display options — so the output
module receives no settings struct. The registry module receives no settings at
all. Neither module reads process sources nor handles a configuration error;
every such failure stops at dispatch and is rendered by the application
boundary.

### 3.7 Initial scenario macro implementation

The first implementation of the `#[scenario]` macro kept the scope narrow to
validate the overall approach. It accepted only a `path` argument pointing to a
`*.feature` file and always executed the first `Scenario` found. The macro also
accepts an optional `index` argument. When provided, the macro selects the
scenario at that zero-based position. If omitted, it defaults to `0`, matching
the behaviour of the earlier version. The `path` argument may be provided as a
bare string literal for convenience (e.g.
`#[scenario("tests/example.feature")]`) or using the explicit `path =` form
when combined with `index`. The generated test is annotated with `#[rstest]`
and at runtime iterates over the selected scenario's steps, finding matching
step definitions by exact string comparison. Argument parsing and fixture
handling remain unimplemented to minimize complexity while proving the
orchestration works.

#### 3.7.1 Scenario selection by title

Binding scenarios by zero-based index is brittle in active feature files,
because inserting a new scenario silently retargets existing tests. The macro
therefore accepts an alternative `name` argument, so call sites can reference a
scenario by its title. The string literal is matched case-sensitively against
every `Scenario` and `Scenario Outline` heading in the parsed feature,
including scenarios declared under a `Rule:`; indices are positions in the
flattened order described in §1.3.5. Phase 3 tightens the supporting
diagnostics so title-based bindings stay deterministic.

- The argument parser enforces mutual exclusion between `name` and `index`.
  When both are present the macro emits paired spans explaining that callers
  must choose a single selector.
- When a unique title matches, the macro resolves the corresponding index and
  reuses the existing code generation path, so downstream behaviour remains
  unchanged.
- When no title matches, the macro emits a `compile_error!` that quotes the
  requested title and lists all available scenario headings, or clarifies that
  the feature contains no scenarios at all. This keeps bindings resilient to
  feature refactors.
- When multiple scenarios share a title, the macro reports the ambiguity,
  enumerates matching indexes and 1-based line numbers, and instructs callers
  to drop the `name` selector in favour of the explicit `index` fallback. This
  preserves deterministic bindings for teams that intentionally reuse titles.

This implementation relies on a single pass over the parsed feature to collect
matching scenarios. Unit and trybuild tests cover the happy path, missing
title, and ambiguous cases, so the diagnostics remain stable as the macro
evolves.

### 3.8 Fixture integration implementation

The second phase extends the macro system to support fixtures. Step definition
macros parse the pattern's `{name}` placeholders up front and inspect the
parameters of the attached function. Parameters that match a placeholder become
step arguments; any remaining parameters are treated as fixture requests, with
an optional `#[from(name)]` attribute allowing the argument name to differ from
the fixture's. Each step argument reads the capture and type hint belonging to
the placeholder it matched, so parameter declaration order affects only the
call order and never selects a capture. The macro generates a wrapper function
taking a `StepContext` and registers this wrapper in the step registry. The
wrapper retrieves the required fixtures from the context and calls the original
step function.

```mermaid
sequenceDiagram
    participant MacroExpander
    participant StepFunction
    participant PatternParser
    participant ArgExtractor
    participant ErrorReporter
    MacroExpander->>PatternParser: Extract placeholder names from pattern
    PatternParser-->>MacroExpander: Return set of placeholders
    MacroExpander->>ArgExtractor: Pass function signature and placeholders
    ArgExtractor->>StepFunction: Inspect parameters
    ArgExtractor->>ArgExtractor: Classify parameters
    Note over ArgExtractor: If parameter matches placeholder, classify as step arg
    Note over ArgExtractor: If parameter does not match placeholder, classify as fixture
    ArgExtractor->>ErrorReporter: Report missing placeholders or fixture errors
    ErrorReporter-->>MacroExpander: Emit compile-time error if needed
    ArgExtractor-->>MacroExpander: Return argument classification
    MacroExpander->>StepFunction: Generate wrapper code with inferred fixtures
```

The `#[scenario]` macro populates a `StepContext` at runtime. It gathers all
fixtures provided to the generated test function and inserts references into
the context before executing each step via the registered wrapper. This
preserves `rstest`'s fixture injection semantics while enabling steps to share
state.

For harness-backed scenarios, code generation inserts `HarnessAdapter::Context`
into `StepContext` under the reserved fixture key `rstest_bdd_harness_context`.
Step functions request that fixture with `Harness<T>`/`HarnessMut<T>`, the
`#[harness_context]` marker, or a legacy spelling, and then use a
domain-specific parameter name in the function signature. This keeps extraction
type-safe via the same fixture borrowing path used by ordinary scenario
fixtures.

Phase 2 adopts `StepContext` helper APIs (`insert_harness_context` and
`insert_owned_harness_context`) instead of adding a separate extension trait.
The helper approach keeps harness context injection on the existing context API
surface while avoiding extra trait indirection in generated code.

To support more functional flows, steps may return a value. The scenario runner
inspects the registered fixtures for matching `TypeId`s and, when exactly one
fixture uses that type, records the override under that fixture’s name (last
write wins). Ambiguous matches or missing fixtures leave the map untouched so
steps cannot silently target multiple fixtures. Although `#[when]` steps are
the intended producers, wrappers accept returns from any step kind.

Errors return through wrapper code generated by the step macros. The macros
still recognize literal unit returns and explicit `result` or `value` hints.
For other non-unit returns, the generated wrapper asks the hidden runtime
bridge to select between a concrete `Result<T, E>` and an ordinary value. This
makes a local alias behave as its underlying type without treating wrappers
such as `Box<Result<..>>` or `Option<Result<..>>` as fallible.

Syntactic classification previously turned a fallible step into a false green.
The gauss v0.6.0-beta3 trial demonstrated the unsafe case: a local
`TestSupportResult<()>` alias returned `Err`, the macro classified it as a
value, and the scenario passed after boxing the error as an unused payload.
Spelling `Result<(), E>` or using `StepResult` failed correctly, independent of
whether the scenario function returned `()` or `Result<(), E>`. Because a named
return type can also be a legitimate value alias, the macro cannot simply
classify every unresolved path as a result. ADR-0019 therefore selects through
inherent-method precedence at the concrete type, with regression coverage for
both fallible and genuine-value aliases.

The following diagrams illustrate how the wrapper captures step outputs and how
later steps consume overrides from the context.

For screen readers: The following sequence diagram shows a scenario runner
calling a step wrapper. Unit steps take a macro-generated unit path. Other
returns are tagged by the runtime dispatch bridge before the selected tag
normalizes either a payload or a scenario failure.

```mermaid
sequenceDiagram
  autonumber
  participant Test as Test Function
  participant Scenario as Scenario Runner
  participant Ctx as StepContext
  participant Wrap as Step Wrapper
  participant Step as Step Function
  participant Dispatch as Runtime Dispatch

  Test->>Scenario: run()
  Scenario->>Ctx: build(fixtures)
  loop For each step
    Scenario->>Wrap: call(ctx, text, doc, table)
    Wrap->>Step: invoke(...)
    Step-->>Wrap: returns value
    alt macro-classified unit
      Wrap-->>Scenario: Ok(None)
    else type-directed return
      Wrap->>Dispatch: probe returned value
      Dispatch-->>Wrap: Result tag or value tag
      Wrap->>Dispatch: normalize tag and value
      Dispatch-->>Wrap: payload or error
    end
    alt Ok(Some(payload))
      Wrap-->>Scenario: Ok(Some(Box<dyn Any>))
      Scenario->>Ctx: insert_step_return(payload)
      Ctx-->>Scenario: InsertOutcome — Inserted, NoMatch or AmbiguousIgnored
    else Ok(None)
      Wrap-->>Scenario: Ok(None)
      Scenario->>Scenario: no context change
    else Err(err)
      Wrap-->>Scenario: Err(StepError)
      Scenario->>Scenario: panic with step details
    end
  end
```

Figure: Macro-generated unit handling and type-directed runtime dispatch
normalize each return value so successful payloads override fixtures and errors
abort the scenario. Offering a payload does not guarantee it is recorded:
`insert_value` returns an `InsertOutcome` naming whether the override took
effect, or was dropped because no fixture had that type (`NoMatch`) or several
did (`AmbiguousIgnored`). The insert is a pure command; the runner calls
`insert_step_return`, which wraps it and emits the ambiguity warning. See
[ADR-0015](adrs/adr-0015-insert-outcome-for-step-return-overrides.md). Once
recorded, an override is visible through `try_borrow` and `try_borrow_mut` and
takes precedence over the original fixture. `get::<T>` deliberately ignores
override storage and serves shared fixtures only.

For screen readers: The following sequence diagram shows the Then step
requesting a typed fixture from `StepContext`. The context returns a shared
reference only when a shared fixture with the requested name and type exists;
otherwise it returns `None`.

```mermaid
sequenceDiagram
  autonumber
  participant Then as Then Step
  participant Ctx as StepContext

  Note over Ctx: fixtures: {name->(&Any, TypeId)}<br/>values: ignored by get
  Then->>Ctx: get::<T>("name")
  alt shared fixture exists and type matches
    Ctx-->>Then: &T from fixture
  else missing, owned, or type mismatch
    Ctx-->>Then: None
  end
```

Figure: `get::<T>` reads shared fixture storage only. It ignores step-return
overrides and returns `None` for missing, owned, or type-mismatched fixtures;
guard-based borrowing is the override-aware access path.

Every wrapper function is given a unique symbol name derived from the source
function and an atomic counter. This avoids collisions when similarly named
steps appear in different modules. The macro also emits a compile-time array
length assertion to ensure the generated fixture list matches the wrapper
signature. Any mismatch is reported during compilation rather than at runtime.

### 3.9 Step-argument parsing implementation

The third phase introduces typed placeholders to step patterns. The runtime
library exposes an `extract_placeholders` helper that converts a pattern with
`{name:Type}` segments into a regular expression and returns the captured
strings or a `PlaceholderError` detailing why extraction failed. This error
covers pattern mismatches and placeholder or regex compilation failures.

PlaceholderError: API shape and examples

- Purpose: human‑readable diagnostics surfaced to callers and test failures.
- Stability: message text is intended for human display, not machine parsing.
  Programs should branch on the enum variant rather than parsing strings.
- Shape: a Rust enum with the following variants and display formats:

```rust,no_run
enum PlaceholderError {
  // Display: "pattern mismatch"
  PatternMismatch,

  // Display: "invalid placeholder syntax: <reason>"
  InvalidPlaceholder(String),

  // Display: "invalid step pattern: <regex_error>"
  InvalidPattern(String),
}
```

- Fields and metadata:
  - PatternMismatch: no fields; indicates the text did not satisfy the
    pattern. There is no separate “missing capture” error; a missing or extra
    capture manifests as a mismatch because the entire text must match the
    compiled regular expression for the pattern.
  - InvalidPlaceholder(String): the pattern contained malformed placeholder
    syntax and could not be parsed. The message includes the zero-based byte
    offset and, when available, the offending placeholder name.
  - InvalidPattern(String): carries the underlying `regex::Error` string coming
    from the regular expression engine during compilation of the pattern. No
    additional metadata (placeholder name, position, or line info) is captured.

- Example error strings (exact `Display` output):
  - Pattern mismatch: `"pattern mismatch"`
  - Invalid placeholder:

    ```text
    "invalid placeholder syntax: invalid placeholder in step pattern at byte 6 (zero-based) for placeholder 'n'"
    ```

  - Invalid pattern: `"invalid step pattern: regex parse error: error message"`

  The localized display strings wrap interpolated arguments with Unicode
  directional isolate markers (`U+2066`–`U+2069`) to ensure values render
  correctly in right-to-left locales. Consumers comparing the text should
  normalize messages by removing these control characters.

  - Example JSON mapping (for consumers that serialize errors). Note: this is
    not emitted by the library; it suggests a shape for mapping the enum to
    JSON at an API boundary:

```json
{
  "code": "pattern_mismatch",
  "message": "pattern mismatch"
}

{
  "code": "invalid_placeholder",
  "message": "invalid placeholder syntax: invalid placeholder in step pattern at byte 6 (zero-based) for placeholder 'n'"
}

{
  "code": "invalid_pattern",
  "message": "invalid step pattern: <regex_error>"
}
```

Note: `code` values are stable identifiers intended for programmatic use.

Step wrapper functions parse the returned strings and convert them with
`FromStr` before calling the original step. Scenario execution searches the
selected closed library scope with `find_step_with_metadata_in_scope`, which
falls back to placeholder matching when no exact pattern is present. Equally
specific matches return `StepLookupError` rather than using registration or
library order. This approach keeps the macros lightweight while supporting
type‑safe parameters in steps. The parser handles escaped braces, nested brace
pairs, and treats other backslash escapes literally, preventing greedy captures
while still requiring well‑formed placeholders.

Scoped metadata lookup is read-only: it does not mark a definition as used.
Execution marks the successfully resolved step at its command boundary, so
usage reports reflect executed steps rather than inspection or preflight
queries. The unscoped metadata pair, `find_step_with_metadata` and
`lookup_step_with_metadata`, is the usage-recording counterpart: it wraps the
resolved `&'static Step` in `ResolvedStep`, whose constructor performs the
marking.

When available, if a table parameter implements `TryFrom<Vec<Vec<String>>>`,
the wrapper will run the conversion after materializing the nested vectors. The
`datatable::Rows<T>` path will map any `DataTableError` into `StepError`,
preserving formatted row and column context.

The runner forwards the raw doc string as `Option<&str>` and the wrapper
converts it into an owned `String` before invoking the step function. The
sequence below summarizes how the runner locates and executes steps when
placeholders are present:

For screen readers: The diagram shows `ScenarioRunner` asking `StepRegistry`
for an exact match, then a placeholder match; equally specific matches return
`StepLookupError` before the wrapper runs.

```mermaid
sequenceDiagram
    participant ScenarioRunner
    participant StepRegistry
    participant StepWrapper
    participant StepFunction

    ScenarioRunner->>StepRegistry: find_step_with_metadata_in_scope(scope, keyword, text)
    alt exact match
        StepRegistry-->>ScenarioRunner: &'static Step
    else placeholder match
        StepRegistry->>StepRegistry: extract_placeholders(pattern, text)
        StepRegistry-->>ScenarioRunner: &'static Step
    else equally specific matches
        StepRegistry-->>ScenarioRunner: StepLookupError
    end
    ScenarioRunner->>StepWrapper: call resolved.run(ctx, text, docstring, table)
    StepWrapper->>StepWrapper: extract_placeholders(pattern, text)
    StepWrapper->>StepWrapper: parse captures with FromStr
    StepWrapper->>StepFunction: call with typed args (docstring: String, datatable: T)
    StepFunction-->>StepWrapper: returns
    StepWrapper-->>ScenarioRunner: returns
```

#### 3.9.1 Registry lookup and usage tracking

The registry exposes one canonical lookup pair. `lookup_step_with_metadata`
matches a registered pattern exactly, and `find_step_with_metadata` matches
step text, falling back to placeholder matching. Both return
`Result<Option<ResolvedStep>, StepLookupError>`, because a tie between equally
specific definitions is a scoped-vocabulary error that must reach the caller
rather than resolve to one candidate.

`ResolvedStep` is the usage-tracking boundary. Its constructor records the step
in the process-local used set that `unused_steps()` reads, so a resolved step
cannot be obtained without being recorded. The wrapper dereferences to `Step`
and exposes `as_step()` for an explicit `&'static Step`.

The seven projection helpers (`lookup_step`, `find_step`, `lookup_step_async`,
`find_step_async`, `lookup_step_async_with_mode`, `find_step_async_with_mode`,
and `find_step_with_mode`) are the field-projection API. Each delegates to the
metadata pair, projects one field, and preserves `StepLookupError`, so it
inherits both the usage-marking behaviour and the ambiguity reporting.
`find_step_with_mode` returns `Result<Option<&'static Step>, StepLookupError>`
by projecting `as_step()`.

`find_step_with_metadata_in_scope` is the third lookup: the pure, scoped query
used by scenario execution. It returns
`Result<Option<&'static Step>, StepLookupError>` and deliberately does not
construct a `ResolvedStep`, so execution can inspect the match before deciding
to record it. Execution marks the step itself at its command boundary.

The ownership boundary and permitted call sites are recorded in the developer's
guide under "Registry lookup and usage-marking invariants", and the decision is
recorded in
[ADR-0024](adrs/adr-0024-structural-usage-tracking-in-registry-lookups.md).

#### 3.9.2 Docstring media-type normalization

`gherkin` 0.16 does not recognize a media type after the opening docstring
delimiter. It keeps the token as the first content line and, because the token
usually sits at column zero, its dedent removes little or nothing (padding
before the token changes the common prefix), so steps receive the annotation
followed by the body with much of its source indentation.

Rstest-bdd therefore reads the feature source through the shared bounded reader
in `rstest_bdd_patterns::source` under `FEATURE_SOURCE_LIMITS` (an inclusive
raw cap of 1 MiB, with no normalized ceiling), appends a terminal line feed in
place with `ensure_feature_terminal_lf` when one is missing, and keeps the
authored length for diagnostics over the original source. The reader reports
distinct `AdmissionError` outcomes for raw excess, malformed UTF-8, and I/O
failures and never parses a truncated prefix. The loader parses the prepared
source once, rewrites it to remove a media-type annotation when one is located,
and parses the rewritten text again only when a rewrite happened (see the
loader description below). The shared `rstest_bdd_patterns::docstring` utility
owns the source decision both adapters use: `locate(source, search)` accepts a
half-open byte range derived from the parsed AST for the owning step and
returns the fence family, opener/closer token ranges, raw body range, complete
block, indentation, opening suffix and optional annotation range, all in
original-source byte coordinates. The closing rule mirrors the pinned `gherkin`
0.16 parser: the first occurrence of the same fence after the opener closes the
block, even after body text or on the opener line, provided the rest of its
line is spaces or tabs, an optional `#` comment and a line ending (or the
source end); a fence inside a comment or blank line is body text. The parser's
`nl_eof()` also consumes spaces or tabs with no line ending, so a closing tail
of only spaces or tabs at a mid-source range end is complete and the next step
or table can start on the closing line; the block ends at that follower.
`content` is the raw slice between the fence runs, the exact input to
`textwrap::dedent`; `block` covers the opening line through the end of the
closing line's body, excluding its line ending. The scan never leaves the
range, so a missing closer inside the step's parsed AST range is reported
(`MissingClosingFence`) rather than recovered from a fence outside it, and a
first fence with other trailing text is reported as `InvalidClosingFence`
rather than skipped. The guarantee is bounded by the parsed range, not by
author intent: the pinned parser may absorb a directive-looking line into the
DocString body until it finds a closing fence, in which case that fence is
inside the parsed AST range and closes the block. `step_search` and
`step_searches` derive each step's range from the pinned `gherkin` spans:
`Step::span` covers the directive through the end of the step line, excluding
its line ending, while the next step's `span.start`, an attached table's
`span.start`, the owning scenario's first `Examples` `span.start`
(`scenario_step_limit`) and the enclosing container's `span.end` bound the
following block. A tag list on the closing line before `Examples:` is part of
the closing line's follower, not the block. The arithmetic kernel
(`range_bounds`, `ranges_disjoint`, `spliced_len`) is verified by Verus in
`verus/docstring_location/`; the kernel takes no source text, so
`splice_removals` keeps the source-bound and UTF-8 boundary checks itself.

In the macro loader, `parse_and_load_feature` parses the prepared source once
to locate the annotated openers, so invalid original Gherkin fails there,
before any rewrite, and the rewrite cannot repair it. Through
`parsing::feature::docstring::rewrite_source_if_needed` it then removes the
annotation from a docstring delimiter line when the text after the delimiter is
a single media-type token (starting with an ASCII alphanumeric, then ASCII
alphanumerics plus `.+-_/`, optionally followed by `;` parameters; everything
after the first `;` is removed without validating the parameters). `gherkin`
then parses the same input it would see for a bare delimiter and applies its
own dedent to the original body whitespace, so the result is byte-identical,
including whitespace-only lines whose content influenced that dedent. Only the
delimiter line of a multiline docstring is rewritten: a token on its own body
line remains content, and a same-line docstring such as `"""json"""` is content
as well (`json`), matching `gherkin`'s parse of the same-line form.

Normalizing the already-parsed value is not equivalent: `gherkin` has already
emptied whitespace-only lines, so a second dedent cannot reproduce the prefix
the parser computed from their original content. A parse failure before or
after a rewrite maps to the diagnostic that names the feature file, after
running the Examples validation over the original authored source. When that
validation fails, the loader returns the validation error instead of the
path-bearing parse diagnostic, so the more specific message wins. The
validation is compiled only under the `compile-time-validation` feature, which
the crate's development dependency enables for the macro test suite.

The loader resolves the requested path before reading it and opens the resolved
file's parent as a `cap_std::fs_utf8::Dir` capability, so a symlink whose
target lies outside the link's own directory remains readable; diagnostics keep
the requested path. `Feature::parse_path` is no longer used: the rewritten
source is parsed with `Feature::parse`. A source/AST disagreement about a
step's DocString (a range out of bounds, no opener, a bounded-scan error, or a
refused splice) is a typed `StripError` reported as a compile error naming the
feature path, never silently treated as unannotated.

`parse_and_load_feature` keeps the first parse when no annotation is removed;
only a genuine rewrite collects the annotation deletion ranges, splices them
into one buffer (`docstring::splice_removals`) and parses that buffer once
more. Parsed features are cached as `Arc<FeatureEntry>` under both the
canonical and requested paths, with the source snapshot and the `Arc<Feature>`
AST together, so a cache hit reuses the same snapshot without parsing. Cache
lookups take only the read lock; `parse_and_load_feature` calls the explicit
`register_feature_aliases` command after a hit or parse to record any missing
alias key, so alias lookups share one snapshot without a lookup writing to the
cache. The loader tests count parser calls (1 for an ordinary feature, 2 for an
annotated one, 0 for a cache hit). The language server indexes with the same
locator: its DocString block span covers the opening fence line through the
closing line's fence (including any trailing comment on that line), excludes
the closing line ending, and is reported in UTF-16 protocol coordinates over
the unmodified source snapshot.

The alternative — fixing `gherkin` upstream — is preferable, but it cannot
correct the parser version this workspace pins. The workaround is deliberately
local: one private module, one call site, and no public API. Remove the module
when the pinned `gherkin` release parses media-type annotations itself; until
then, do not extend the token grammar beyond the forms documented in the users'
guide.

### 3.10 Implicit fixture injection implementation

To streamline step definitions, the macro system infers fixtures by analysing
the step pattern during expansion. Placeholder names are extracted from the
pattern string, and any function parameter whose identifier matches a
placeholder is treated as a typed step argument. The wrapper resolves each
typed step argument's capture position and type hint from the placeholder name
it matched, so declaration order does not select a capture. A parameter that
matches no placeholder, and whose implicit or explicit name therefore claims no
capture, is not given a positional fallback: it stays a fixture. This follows
the RFC 0002 decision to reject silent positional fallback for derived structs
and applies the same rule to plain parameters (issue `#935`). Remaining
parameters are assumed to be fixtures and are looked up in the [`StepContext`]
at runtime.

When a scenario or step parameter name is converted into an implicit fixture
key, macro expansion applies the same single-leading-underscore normalization
rule used by placeholder matching. That keeps `_world` aligned with `world`
while preserving `__world` as `_world`. Explicit `#[from(...)]` names remain
authoritative and are not normalized.

Generated step registrations also publish typed fixture requirement metadata
for runtime diagnostics. Name-only fixture requirements remain in
`Step::fixtures` for compatibility, while generated wrappers submit
`FixtureRequirement { name, ty }` records through a hidden inventory sidecar.
Manual `step!` registrations that provide only fixture names continue to work;
when no typed sidecar exists, diagnostics render the requested type as
`<unknown>`.

For screen readers: The following sequence diagram shows how step execution
validates required fixtures, queries the typed requirement sidecar registry,
and builds a structured missing-fixtures error.

```mermaid
sequenceDiagram
    participant Client as execute_step
    participant Validator as validate_required_fixtures
    participant Registry as fixture_requirements_for_step
    participant Error as ExecutionError::MissingFixtures
    Client->>Validator: validate_required_fixtures(step, ctx, request)
    Validator->>Registry: lookup typed FixtureRequirement sidecar
    Registry-->>Validator: &'static [FixtureRequirement] or None
    Validator->>Error: build MissingFixturesDetails
    Validator-->>Client: return ExecutionError::MissingFixtures
```

*Figure: Missing-fixture diagnostics use typed sidecar metadata when generated
requirements are available.*

For early feedback, each inferred fixture name is referenced in the generated
wrapper. If no fixture with that name is in scope, the wrapper fails to
compile, surfacing the missing dependency before tests run. Conversely, if the
pattern declares placeholders without matching parameters, macro expansion
aborts with a clear diagnostic listing the missing arguments.

### 3.11 Runtime module layout (for contributors)

To keep responsibilities cohesive, the runtime is split into focused modules.
Public APIs are re‑exported from `lib.rs`, so consumers continue to import from
`rstest_bdd::*` as before.

- `types.rs` — Core types and errors:
  - `PatternStr`
  - `StepText`
  - `StepKeyword`
  - `StepKeywordParseError`
  - `PlaceholderError`
  - `StepFn`

- `pattern.rs` — Step pattern wrapper and re-exports:
  - `StepPattern::new`
  - `compile`
  - `regex`

- `pattern::compiler` — Token-to-regex translation:
  - `build_regex_from_pattern`

- `pattern::lexer` — Token stream generation:
  - `Token`
  - `lex_pattern`

- `pattern::placeholder` — Placeholder parsing helpers:
  - `PlaceholderSpec`
  - `parse_placeholder`

- `context.rs` — Fixture context:
  - `StepContext`

- `state.rs` — Scenario state helpers:
  - `Slot<T>`
  - `ScenarioState`

- `registry.rs` — Registration and lookup:
  - `step!` macro
  - global registry map
  - `lookup_step_with_metadata`
  - `find_step_with_metadata`
  - `find_step_with_metadata_in_scope`
  - `ResolvedStep`
  - `StepLookupError`
  - projection helpers.

- `lib.rs` — Public API facade:
  - Re-exports public items
  - `greet` example function

All modules use en‑GB spelling and include `//!` module‑level documentation.

#### 3.11.1 The parser-neutral runner modules

`runner/` follows the same convention. Its layout is what keeps the two runners
comparable without sharing a loop:

- `runner/mod.rs` — the public surface and the two entry points:
  - `run_scenario`
  - `run_scenario_async`
  - re-exports of `outcome`, `plan`, `scope`, and `source`

- `runner/source.rs` — frontend-supplied source identity:
  - `SourcePath`
  - `SourceLocation`
  - `ScenarioIdentity` (crate-private: a path and an optional scenario line)

- `runner/plan.rs` — the plan and its step invocations:
  - `ScenarioPlan`
  - `StepInvocation`

- `runner/plan/builder.rs` — the single construction path:
  - `ScenarioPlanBuilder`

- `runner/outcome/mod.rs` — the terminal outcome:
  - `ScenarioOutcome`
  - `ScenarioStatus`
  - re-exports of the skip types from `outcome/skip.rs`

- `runner/outcome/skip.rs` — the terminal skip records:
  - `SkipPolicyRecord`
  - `SkipRecord`
  - `ScenarioSkip`

- `runner/outcome/step.rs` — per-invocation records:
  - `StepOutcome`
  - `StepStatus`
  - `ValueFate`

- `runner/outcome/failure.rs` — the single failure channel:
  - `ScenarioFailure`
  - `FailureSite`
  - `FailureKind`

- `runner/scope.rs` — the context and skip-policy inputs:
  - `ScenarioScope`
  - `NoHooks`

- `runner/engine/policy.rs` — every decision a run makes, and no I/O:
  - `absorb`
  - `classify`
  - `assemble`

- `runner/engine/drive.rs` — what both drivers would otherwise decide twice:
  - the request view
  - `record_step`

- `runner/engine/drive_sync.rs` / `runner/engine/drive_async.rs` — the two
  drivers: a `for` loop, an executor call, and a `break`, differing only in
  whether the call is awaited.

Every item in `engine/` is `pub(crate)` or `pub(super)`, and the module is
private to `runner`. Publishing `classify`, `assemble`, `StepDecision`,
`Terminal`, `SkipPolicy` or `Absorbed` would freeze a shape that exists to be
refactored behind `run_scenario`, and none of it is adopted API.

Two test modules are private to the crate's own build and must not be promoted
to a public path: `runner/tests/` (the type-level obligations, which reach no
registry) and `runner/engine/policy_tests/` (the policy obligations, which
build a plan directly and need neither a `StepContext`, a registry, nor an
`async` signature). Any test that calls `run_scenario` or `run_scenario_async`
is an integration test under `crates/rstest-bdd/tests/`, however little it
needs, because the first registry lookup trips a deliberate duplicate-step
`assert!` that makes the unit-test binary unable to reach the registry at all.
The reason is D21, and `docs/developers-guide.md` states it for contributors.

### 3.12 Harness adapters and attribute plugins (ADR-0027)

The harness adapter architecture is now delivered as a small core harness
crate, macro integration for selecting harnesses and attribute policies, and
opt-in adapter crates for Tokio and GPUI.

Delivered behaviour:

- `rstest-bdd-harness` owns the shared `HarnessAdapter`,
  `ScenarioRunner<'a, C, T>`, `ScenarioRunRequest<'a, C, T>`,
  `AttributePolicy`, and `DefaultAttributePolicy` contracts.
- `HarnessAdapter::Context` provides the typed fixture-injection boundary
  selected by ADR-0007. Harness-backed scenarios store that context in
  `StepContext` under the reserved fixture key `rstest_bdd_harness_context`.
- `ScenarioRunRequest::run_async` and `RunMode` let a harness that owns an
  async runtime await the scenario body, so `TokioHarness` runs `async fn`
  steps to completion through the native async step path (ADR-0033).
- `rstest-bdd-harness` also owns the shared Fluent catalogue, the localized
  `panic_message` renderer, and the loader state behind the optional
  `localization` feature. `rstest-bdd` re-exports them at their existing paths,
  and `rstest-bdd-harness-gpui` enables the feature rather than depending on
  the runtime crate (ADR-0027 amendment).
- `rstest-bdd-macros` resolves first-party attribute policies by canonical
  path. Tokio and GPUI integrations therefore stay in opt-in crates while the
  core macros remain dependency-light.
- `runtime = "tokio-current-thread"` remains supported as deprecated
  compatibility syntax for `scenarios!`, but explicit harness-led configuration
  is the canonical user-facing model. First-party Tokio and GPUI scenarios
  should lead with `harness = ...` alone. Explicit `attributes = ...` remains
  the override and third-party escape hatch.

The [v0.6.0 migration guide](v0-6-0-migration-guide.md) is the canonical
user-facing upgrade path for these delivered changes. It translates the
fallible scenario, fixture-name normalization, harness adapter, and harness
context decisions into concrete migration checks.

The roadmap continues to track follow-on work such as additional cookbook
material and harness-led attribute-policy defaults; see
[Phase 9](roadmap.md#9-harness-adapters-and-attribute-plugins) for the
remaining items and acceptance criteria.

### 3.13 Test-spawned Cargo runs offline (ADR-0030)

Tests in this workspace start their own `cargo`: fixture builds, trybuild
cases, the UI-lint Clippy run, and `cargo-bdd`'s nested metadata and test
commands. Each one shares the host's package-cache lock, so an unnoticed
registry lookup can stall an unrelated repository's gate for minutes. ADR-0030
records the three-layer contract:

- **Prefetch.** `make prefetch-fixture-deps` fetches every manifest a test
  route spawns Cargo against, with `--locked`, and Nextest runs one setup
  script per manifest before any test binary starts. A cold cache therefore
  fails at the start of the run, naming the command, instead of becoming a
  network request mid-test. One `make test` invocation validates that cache
  once and hands its four Nextest runs an invocation-scoped receipt, so the
  nine offline checks do not repeat in each run
  ([ADR-0034](adrs/adr-0034-invocation-scoped-fixture-cache-validation.md)).
- **Evidence at every repository-owned spawn.** Each command is built by a
  pure function whose argument list and environment a test asserts, so
  `--offline` (with `--locked` where the invocation compiles) and
  `CARGO_NET_OFFLINE` are reviewable rather than incidental. The nested-Cargo
  harness pushes its own value last, because the last write is the one Cargo
  reads.
- **A default for everything else.** `.cargo/config.toml` sets
  `CARGO_NET_OFFLINE = "true"` under `[env]`, without `force`, which reaches
  build scripts and third-party crates this repository cannot edit while
  leaving ordinary builds and dependency updates online.

The Linux coverage lanes add a fourth element: they select
`profile.offline-proof` in `.config/nextest.toml`, whose one wrapper rule runs
every Nextest-executed test through `unshare --net --map-current-user`. Offline
mode makes Cargo refuse the network; the namespace makes it absent. A green run
under that profile therefore demonstrates the suite needs no network, which no
amount of offline flags alone can show. The coverage action runs doc tests
separately, with plain `cargo test --doc` after the wrapped run, so they are
covered by the prefetch and the `[env]` default but not by the namespace; the
claim is bounded accordingly rather than overstated.

The timed CLI suite's cached fixture graph does not weaken this contract. The
record is produced by the same repository-owned spawns, and the suite asserts
that their argument lists carry `--frozen` or `--locked --offline`. A timed
reader on a record spawns neither query, so it introduces no unasserted spawn;
a cache miss under plain `cargo test` resolves through those asserted commands
rather than through an unflagged shortcut. The cache decision is recorded in
[ADR-0037](adrs/adr-0037-cache-the-cli-fixture-graph-for-timed-tests.md).

[ADR-0030](adrs/adr-0030-offline-nested-cargo-test-contract.md) carries the
full rationale, including why each layer is insufficient alone.

The test-support helper `run_bounded_with_timeout_and_output_limit` is additive
and opt-in. It caps what the drain retains per stream while it keeps reading
and discarding excess bytes; `run_bounded` and `run_bounded_with_timeout` keep
whole streams, because a caller that parses structured output cannot recover a
discarded record. An abandoned capped reader stops at its next read through a
drop flag, so a surviving descendant cannot keep it draining. The change alters
no existing public behaviour; the ExecPlan records the decision as D10.

### 3.14 Canonical poison-recovery lock helpers

Mutex and read-write lock poison recovery is centralized in
`crates/rstest-bdd-patterns/src/sync.rs`, so no other module names
`PoisonError::into_inner` and the recovery policy cannot drift between crates.
The module exposes `MutexExt::lock_ignoring_poison`,
`RwLockExt::read_ignoring_poison`, `RwLockExt::write_ignoring_poison`, and the
free function `recover_poison`. Call sites that must observe poisoning keep
using the standard-library lock API instead. The ownership, permitted
call-sites, and composition rules are documented in the
[developers' guide](developers-guide.md#canonical-poison-recovery-lock-helper).

For screen readers: The following flowchart starts from a lock acquisition or
an owned `into_inner` result and asks whether poisoning must propagate. When it
must, the caller uses the standard-library lock API. Otherwise the flow splits
by lock kind: a mutex goes to `lock_ignoring_poison`, an `RwLock` read to
`read_ignoring_poison`, an `RwLock` write to `write_ignoring_poison`, and an
owned value to `recover_poison`. Every recovery branch ends at the same point,
continuing with the recovered state.

```mermaid
flowchart TD
    LockResult[Lock acquisition or owned into_inner result] --> Decision{Must poisoning propagate?}
    Decision -->|Yes| Standard[Use standard-library lock API]
    Decision -->|No| Borrowed{Borrowed lock?}
    Borrowed -->|Mutex| MutexHelper[lock_ignoring_poison]
    Borrowed -->|RwLock read| ReadHelper[read_ignoring_poison]
    Borrowed -->|RwLock write| WriteHelper[write_ignoring_poison]
    Borrowed -->|Owned value| OwnedHelper[recover_poison]
    MutexHelper --> Continue[Continue with recovered state]
    ReadHelper --> Continue
    WriteHelper --> Continue
    OwnedHelper --> Continue
```

Figure: A lock result is routed either to the standard-library API when
poisoning must propagate, or to the helper matching its lock kind, and every
recovery branch continues with the recovered state.

### 3.15 Unified workspace release invariant

The publishable crates release as one version. When a crate adds, removes, or
changes a public API that another publishable crate consumes, the unified
workspace version moves and the dependents declare a lower bound at least that
new version; dependencies publish before their dependents. `make publish-check`
enforces the bound: `check-published-workspace-dependencies` reads Cargo's
generated package manifest for every package in the `lading.toml` release train
and rejects an internal dependency lower bound older than the workspace
release, before Lading's dry run compiles the packaged crates. The procedure is
documented in the
[release guide](releasing-crates.md#unified-release-invariant).

### Scenario state management design (2025-03-16)

- Added a dedicated `state` module exposing `Slot<T>` to encapsulate shared
  mutable values without repeating `RefCell<Option<T>>` boilerplate. The type
  offers focused helpers (`set`, `replace`, `take`, `get_or_insert_with`,
  `with_ref`, `with_mut`) plus predicates to inspect whether a slot currently
  holds a value.
- Introduced the `ScenarioState` trait, so state containers can declare a
  canonical reset operation. The trait requires `Default`, aligning with the
  fixture story in `rstest`.
- Implemented a `#[derive(ScenarioState)]` macro in `rstest-bdd-macros`. The
  derive validates that every field is a `Slot<T>` and emits a `reset` method
  delegating to `Slot::clear`. Structs therefore act as ordinary fixtures while
  exposing a deterministic cleanup hook for scenarios that need to reuse the
  state within the same test body.

  **Warning:** The derive *always* synthesizes a `Default` implementation that
  initializes each slot as empty. Adding a manual `Default` derive or `impl`
  alongside the macro triggers a duplicate-implementation error, so callers
  must not do so unless they first disable the generated impl. A future
  `#[scenario_state(no_default)]` flag (or equivalent) will opt out of the
  auto-generated `Default`, so bespoke initialization logic can be supplied
  when required.
- Rejected a single global “world” object to keep the API congruent with
  `rstest` fixtures and avoid obscuring data flow. `Slot<T>` composes naturally
  with existing fixtures and keeps ownership explicit.

## Assertion helper macros

To streamline tests for step functions returning `Result`, the crate exposes
two helper macros:

- `assert_step_ok!(expr)` unwraps an `Ok` value and panics with the error when
  `expr` yields `Err`.
- `assert_step_err!(expr, msg?)` unwraps the error and optionally checks that
  its display contains `msg`.

These macros keep test code succinct while still surfacing detailed diagnostics.

### Skipped outcome assertions (2025-11-15)

- Added `assert_step_skipped!(expr, message = ..?)`, so unit tests can unwrap a
  `StepExecution::Skipped` outcome without handwritten `match` expressions. An
  optional `message_absent = true` guard asserts that no skip reason was
  provided, whilst the string forms accept any type implementing `Into<String>`
  and check for substring matches.
- Added
  `assert_scenario_skipped!(status, message/allow_skipped/forced_failure = ..)`
  to assert that `ScenarioStatus` or `&ScenarioStatus` values represent skips.
  The macro clones and returns the `SkippedScenario` payload, so tests may make
  stronger assertions after the helper validates message and flag invariants.
- Both macros share diagnostic helpers that emit localized error messages for
  missing messages or mismatched flags, ensuring failure output mirrors the
  `assert_step_ok!` ergonomics.

## Part 4: Internationalization and localization roadmap

### 4.1 Phase 1: foundational Gherkin internationalization (target v0.4)

- **Language detection:** Update the macro parser to honour the optional
  `# language: <lang>` declaration in feature files. The parser creates a
  language‑aware `gherkin::GherkinEnv` and defaults to English when the
  declaration is absent to preserve backwards compatibility.
- **Language‑aware keyword parsing:** Refactor `StepKeyword` parsing to rely on
  `gherkin::StepType`, allowing localized keywords such as `Étant donné` and
  `Gegeben sei` to map to the correct step types.
- **Testing and validation:** Introduce multilingual feature files, including
  French, German, and Spanish, to validate that `Given`, `When`, `Then`, `And`,
  and `But` are correctly recognized in each language. These scenarios will run
  in CI to maintain coverage as new languages are added.

#### Implemented multilingual regression suite (2025-09-19)

- Added dedicated feature files for French, German, Spanish, Russian,
  Japanese, and Arabic under `tests/features/i18n/` to exercise the
  localization catalogue shipped with `gherkin`.
- Reused a shared `RefCell<i32>` accumulator fixture so Given/And/When steps
  manipulate the same state without introducing asynchronous complexity.
- Asserted both positive and negative outcomes to verify that conjunction
  keywords normalize onto the preceding semantic keyword and continue to
  dispatch correctly.

#### Japanese household ledger example crate (2025-10-11)

- Created the `examples/japanese-ledger` crate to document an end-to-end BDD
  workflow in Japanese, covering feature files, step definitions, and fixtures.
- Modelled the domain with a `HouseholdLedger` wrapper that uses `Cell<i32>`,
  so steps can borrow the ledger immutably, keeping the example idiomatic and
  avoiding mutable references in feature modules.
- Demonstrated language-specific keywords and Unicode step patterns in
  `tests/features/household_ledger.feature`, ensuring the example doubles as a
  regression test for non-American Standard Code for Information Interchange
  (ASCII) step text.

### 4.2 Phase 2: Localization of library messages with Fluent (target v0.5)

- **Dependency integration:** Add `i18n-embed`, `rust-embed`, and `fluent` as
  dependencies to supply localization infrastructure.

  ```toml
  [dependencies]
  i18n-embed = { version = "0.16", features = ["fluent-system", "desktop-requester"] }
  rust-embed = "8"
  fluent = "0.17"
  ```

- **Localization resource creation:** Create an `i18n/<locale>/` hierarchy in
  the `rstest-bdd` crate containing Fluent translation files with identifiers
  such as `error-missing-step`. If the macros crate also emits messages,
  maintain a separate `i18n/` in `rstest-bdd-macros` or introduce a shared
  `rstest-bdd-i18n` crate to host common assets.
- **Resource embedding and loading:** Embed the `i18n` directory using
  `rust-embed` and expose it through a `Localizations` struct implementing
  `I18nAssets`, so the Fluent loader can discover translations. Missing keys or
  unsupported locales fall back to English.
- **Refactor diagnostic messages:** Keep proc‑macro diagnostics stable and in
  English for deterministic builds. Localize user‑facing runtime messages in the
  `rstest-bdd` crate using `FluentLanguageLoader` and `i18n-embed`'s locale
  requesters. Avoid compile‑time locale switches in macros.

#### Implemented localization harness

- Added an `i18n.toml` describing the Fluent domain and bundled the
  `i18n/<locale>/rstest-bdd.ftl` catalogue via `rust-embed`. The derived
  `Localizations` struct implements `I18nAssets`, allowing applications to load
  the crate’s messages into their own `FluentLanguageLoader` or reuse the
  built-in loader.
- Exposed `select_localizations` and `current_languages` helpers around the
  shared loader, so applications can request locales at runtime whilst
  retaining the caller-supplied preference order. The loader initializes with
  English and falls back to it when a requested language is unavailable.
- Added a thread-local `ScopedLocalization` guard, so unit and behaviour tests
  can swap locales without serializing the entire test suite. When active, the
  guard shadows the global loader, ensuring concurrent tests remain isolated.
- Introduced helper macros for mapping `StepError` variants to Fluent messages
  and for emitting localized panic strings, eliminating duplicated argument
  plumbing across assertion macros and display implementations.
- Updated `StepError`, `PlaceholderSyntaxError`, `PlaceholderError`, and the
  step assertion macros to source their display strings from Fluent entries,
  ensuring runtime diagnostics respect the active locale while proc-macro
  messages remain deterministic.
- The catalogue and its loader state now live in `rstest-bdd-harness` behind
  the optional `localization` feature (ADR-0027 amendment, 2026-12-08). The
  runtime re-exports `localization`, `panic_message`, and `panic_localized!`,
  so existing runtime paths and localized diagnostics are unchanged; harness
  adapters that render panic payloads enable the feature instead of depending
  on the runtime. This follows issue #953 and
  `docs/execplans/issue-953-sever-rstest-bdd-harness-gpui-s-dependency-on-rstest-bdd.md`.

### Struct-based step arguments

- Added a `StepArgs` trait plus `StepArgsError` type in the runtime crate.
  The derive macro (`#[derive(StepArgs)]`) implements both the trait and
  `TryFrom<Vec<String>>`, ensuring each field declares the necessary `FromStr`
  bound. Derived aggregates bind captures by placeholder name rather than field
  declaration order; RFC 0002
  ([named step-argument binding](rfcs/rfc-0002-named-step-argument-binding.md))
  defines the mapping, conversion, and migration contract.
- The wrapper honours a `#[step_args]` marker on exactly one parameter.
  The attribute is required because procedural macros cannot discover whether
  an arbitrary type derives `StepArgs` without extra user input.[^12][^13] The
  marker is stripped from the signature before compilation, so the final code
  does not depend on unstable custom attributes.
- All placeholders defined in the step pattern are parsed into the derived
  struct. A const assertion binds `<T as StepArgs>::FIELD_COUNT` to the number
  of placeholders, producing a clear compile-time error when the struct and
  pattern diverge. The wrapper falls back to ordinary argument parsing when no
  `#[step_args]` attribute is present.
- Safety checks: references and `#[from]` annotations are rejected on
  `#[step_args]` parameters, and only one such parameter may appear in a step.
  Parse failures surface as `StepArgsError` values that bubble up as
  `StepError::ExecutionError` at runtime.

### 4.3 Phase 3: Documentation and user guidance (target v0.6)

- **Update user documentation:** Extend `README.md` and `docs/users-guide.md`
  with guidance on writing non‑English feature files and selecting locales for
  runtime diagnostics.
- **Provide multilingual examples:** Add a new example test suite under
  `/examples` showcasing a non‑English Gherkin file and its localized
  diagnostics.
- **Update contributor guidelines:** Amend `CONTRIBUTING.md` with instructions
  for updating translations when new user‑facing messages are introduced.

## **Works cited**

[^1]: A Complete Guide to Behaviour-Driven Testing With Pytest BDD, accessed on
    20 July 2025, <https://pytest-with-eric.com/bdd/pytest-bdd/>.
[^2]: rstest - [crates.io](http://crates.io): Rust Package Registry, accessed on
    20 July 2025, <https://crates.io/crates/rstest/0.12.0>.
[^3]: Pytest-BDD: the BDD framework for pytest — pytest-bdd 8.1.0 documentation,
    accessed on 20 July 2025, <https://pytest-bdd.readthedocs.io/>.
[^4]: Behaviour-Driven Python with pytest-bdd - Test Automation University -
    Applitools, accessed on 20 July 2025,
    <https://testautomationu.applitools.com/behaviour-driven-python-with-pytest-bdd/>.
[^5]: Python Testing 101: pytest-bdd - Automation Panda, accessed on 20 July
    2025,
    <https://automationpanda.com/2018/10/22/python-testing-101-pytest-bdd/>.
[^6]: Introduction - Cucumber Rust Book, accessed on 20 July 2025,
    <https://cucumber-rs.github.io/cucumber/main/>.
[^7]: Behaviour-Driven Development: Python with Pytest BDD -
    [Testomat.io](http://Testomat.io), accessed on 20 July 2025,
    <https://testomat.io/blog/pytest-bdd/>.
[^8]: Scenario Outline in PyTest – BDD - QA Automation Expert, accessed on
    20 July 2025,
    <https://qaautomation.expert/2024/04/11/scenario-outline-in-pytest-bdd/>.
    See also chapter 5 of Behaviour-Driven Python with pytest-bdd,
    <https://testautomationu.applitools.com/behaviour-driven-python-with-pytest-bdd/chapter5.html>.
[^9]: How can developers create parameterized tests in Rust? - Stack Overflow,
    accessed on 20 July 2025,
    <https://stackoverflow.com/questions/34662713/how-can-i-create-parameterized-tests-in-rust>.
[^10]: pytest-bdd - Read the Docs, accessed on 20 July 2025,
    <https://readthedocs.org/projects/pytest-bdd/downloads/pdf/latest/>.
[^11]: pytest-bdd - PyPI, accessed on 20 July 2025,
    <https://pypi.org/project/pytest-bdd/>. Discussion on sharing state between
    tests,
    <https://www.reddit.com/r/rust/comments/1hwx3tn/what_is_a_good_pattern_to_share_state_between/>.
     Rust issue tracking shared state,
    <https://github.com/rust-lang/rust/issues/44034>.
[^12]: Rust Reference: procedural macros operate without shared state, accessed
    on 20 July 2025,
    <https://doc.rust-lang.org/reference/procedural-macros.html>.
[^13]: Why macros cannot discover other macros, discussion on
    users.rust-lang.org, accessed on 20 July 2025,
    <https://users.rust-lang.org/t/why-cant-macros-discover-other-macros/3574>.
[^14]: inventory - Rust - [Docs.rs](http://Docs.rs), accessed on 20 July 2025,
    <https://docs.rs/inventory>. Shared steps and hooks with pytest-bdd,
    <https://www.luizdeaguiar.com.br/2022/08/shared-steps-and-hooks-with-pytest-bdd/>.
[^15]: gherkin crate on crates.io, accessed on 20 July 2025,
    <https://crates.io/crates/gherkin>.
[^16]: quote crate macros, accessed on 20 July 2025,
    <https://docs.rs/quote>.
[^17]: Guide to Rust procedural macros | [developerlife.com], accessed on 20
    July 2025, <https://developerlife.com/2022/03/30/rust-proc-macro/>. The
    Rust macro system part 1, accessed on 20 July 2025,
    <https://medium.com/@alfred.weirich/the-rust-macro-system-part-1-an-introduction-to-attribute-macros-73c963fd63ea>.
     cucumber-rs repository, <https://github.com/cucumber-rs/cucumber>.
    Cucumber in Rust beginner's tutorial,
    <https://www.florianreinhard.de/cucumber-in-rust-beginners-tutorial/>.
[^18]: la10736/rstest: Fixture-based test framework for Rust - GitHub, accessed
    on 20 July 2025, <https://github.com/la10736/rstest>.

[^19]: cucumber crate documentation for `World::run`, accessed on 20 July 2025,
    <https://docs.rs/cucumber>.
[^20]: cucumber crate step collection API, accessed on 20 July 2025,
    <https://docs.rs/cucumber/latest/cucumber/struct.World.html#method.steps>.
[^21]: rstest crate documentation for `#[case]` parameterization, accessed on
    20 July 2025, <https://docs.rs/rstest/latest/rstest/attr.case.html>.
