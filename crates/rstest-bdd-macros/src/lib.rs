//! Attribute macros enabling Behaviour-Driven testing with `rstest`.
//!
//! # Feature flags
//! - `compile-time-validation`: registers steps at compile time and attaches spans for diagnostics.
//! - `strict-compile-time-validation`: escalates missing or ambiguous steps to compile errors;
//!   implies `compile-time-validation`.
//!
//! Both features are disabled by default.
#![cfg_attr(all(rstest_bdd_nightly, not(test)), feature(proc_macro_diagnostic))]

mod codegen;
mod datatable;
mod macros;
mod named_fields;
mod parsing;
mod pattern;
mod return_classifier;
mod scenario_state;
mod step_args;
mod step_keyword;
#[path = "macros/step_library.rs"]
mod step_library;
mod utils;
mod validation;

use std::panic::UnwindSafe;

use proc_macro::TokenStream;
use proc_macro_error3::{entry_point, proc_macro_error};
pub(crate) use step_keyword::StepKeyword;

/// Test-only counting global allocator for the isolated allocation
/// measurements. Registered at the crate root so the test harness links it
/// as the global allocator; inert unless a measurement scope is active.
#[cfg(test)]
#[global_allocator]
static COUNTING_ALLOCATOR: crate::utils::name_allocation::alloc_counter::CountingAllocator =
    crate::utils::name_allocation::alloc_counter::CountingAllocator;

/// Run a procedural macro while mapping panics into `proc_macro_error`
/// diagnostics.
///
/// The supplied closure should return the generated tokens. Any `abort!` or
/// emitted `Diagnostic` is forwarded to the compiler, matching the behaviour of
/// the `#[proc_macro_error]` attribute without tripping the workspace
/// `missing_docs` lint.
///
/// # Examples
/// ```ignore
/// use proc_macro::TokenStream;
///
/// fn expand(tokens: TokenStream) -> TokenStream { tokens }
///
/// let input = TokenStream::new();
/// run_with_macro_errors(|| expand(input));
/// ```
fn run_with_macro_errors<F>(expand: F) -> TokenStream
where
    F: FnOnce() -> TokenStream + UnwindSafe,
{
    entry_point(expand, false)
}

/// Attribute macro registering a step definition for the `Given` keyword.
///
/// # Examples
///
/// Direct pattern (preferred):
/// ```ignore
/// use rstest_bdd_macros::given;
///
/// #[given("a configured database")]
/// fn a_configured_database() {}
/// ```
///
/// Named argument (cucumber-rs compatibility):
/// ```ignore
/// use rstest_bdd_macros::given;
///
/// #[given(expr = "a configured database")]
/// fn a_configured_database() {}
/// ```
///
/// # Parameter attributes
///
/// Mark one parameter with `#[harness_context]` to receive the scenario's
/// harness context, the value shared by every step of the scenario:
///
/// ```ignore
/// use rstest_bdd_macros::given;
///
/// #[given("a counter starts at zero")]
/// fn a_counter_starts_at_zero(#[harness_context] counter: &mut u32) {
///     *counter = 0;
/// }
/// ```
///
/// `#[harness_context]` is an inert marker: the step attribute consumes it, so
/// it needs no `use` declaration and names no item in this crate or in
/// `rstest-bdd`. It is valid only on a step function, and it cannot be
/// combined with `#[from]`, `#[datatable]`, or `#[step_args]`.
#[proc_macro_attribute]
pub fn given(attr: TokenStream, item: TokenStream) -> TokenStream {
    run_with_macro_errors(|| macros::given(attr, item))
}

/// Attribute macro registering a step definition for the `When` keyword.
///
/// # Examples
///
/// Direct pattern (preferred):
/// ```ignore
/// use rstest_bdd_macros::when;
///
/// #[when("the user logs in")]
/// fn the_user_logs_in() {}
/// ```
///
/// Named argument (cucumber-rs compatibility):
/// ```ignore
/// use rstest_bdd_macros::when;
///
/// #[when(expr = "the user logs in")]
/// fn the_user_logs_in() {}
/// ```
///
/// # Parameter attributes
///
/// Mark one parameter with `#[harness_context]` to receive the scenario's
/// harness context, the value shared by every step of the scenario:
///
/// ```ignore
/// use rstest_bdd_macros::when;
///
/// #[when("the counter is incremented")]
/// fn the_counter_is_incremented(#[harness_context] counter: &mut u32) {
///     *counter += 1;
/// }
/// ```
///
/// `#[harness_context]` is an inert marker: the step attribute consumes it, so
/// it needs no `use` declaration and names no item in this crate or in
/// `rstest-bdd`. It is valid only on a step function, and it cannot be
/// combined with `#[from]`, `#[datatable]`, or `#[step_args]`.
#[proc_macro_attribute]
pub fn when(attr: TokenStream, item: TokenStream) -> TokenStream {
    run_with_macro_errors(|| macros::when(attr, item))
}

/// Attribute macro registering a step definition for the `Then` keyword.
///
/// # Examples
///
/// Direct pattern (preferred):
/// ```ignore
/// use rstest_bdd_macros::then;
///
/// #[then("a success message is shown")]
/// fn a_success_message_is_shown() {}
/// ```
///
/// Named argument (cucumber-rs compatibility):
/// ```ignore
/// use rstest_bdd_macros::then;
///
/// #[then(expr = "a success message is shown")]
/// fn a_success_message_is_shown() {}
/// ```
///
/// # Parameter attributes
///
/// Mark one parameter with `#[harness_context]` to receive the scenario's
/// harness context, the value shared by every step of the scenario:
///
/// ```ignore
/// use rstest_bdd_macros::then;
///
/// #[then("the counter reads one")]
/// fn the_counter_reads_one(#[harness_context] counter: &u32) {
///     assert_eq!(*counter, 1);
/// }
/// ```
///
/// `#[harness_context]` is an inert marker: the step attribute consumes it, so
/// it needs no `use` declaration and names no item in this crate or in
/// `rstest-bdd`. It is valid only on a step function, and it cannot be
/// combined with `#[from]`, `#[datatable]`, or `#[step_args]`.
#[proc_macro_attribute]
pub fn then(attr: TokenStream, item: TokenStream) -> TokenStream {
    run_with_macro_errors(|| macros::then(attr, item))
}

/// Declare a module whose steps form one explicitly selectable library.
///
/// The generated marker follows the module's visibility, so selecting a
/// private library outside its parent module fails through normal Rust privacy
/// checking.
#[proc_macro_attribute]
pub fn step_library(attr: TokenStream, item: TokenStream) -> TokenStream {
    run_with_macro_errors(|| step_library::step_library(attr, item))
}

/// Attribute macro binding a test function to a single Gherkin scenario.
///
/// Selector semantics:
/// - Supply either `index = N` (zero-based) or `name = "Scenario title"` to disambiguate when the
///   feature defines multiple scenarios.
/// - When omitted, the macro targets the first scenario in the feature file.
///
/// Tag filtering:
/// - Provide `tags = "expr"` to keep only scenarios whose tag sets satisfy the expression before
///   applying selectors.
/// - Expressions accept case-sensitive tag names combined with `not`, `and`, and `or`, following
///   the precedence `not` > `and` > `or`. Parentheses may be used to override the default binding.
///
/// Callable examples:
/// - Provide `attributes = []` to emit a plain synchronous function with no generated test
///   attribute. A rustdoc doctest can then call the function by name, which ordinary test emission
///   cannot support because rustdoc removes `#[test]` items. Callable emission takes no parameters
///   and cannot select a scenario outline, and the annotated function must not carry a test
///   attribute or test helper such as `#[test]`, `#[tokio::test]`, `#[gpui::test]`, `#[rstest]`,
///   `#[test_case]`, `#[case]`, `#[should_panic]`, or `#[ignore]`. Conditional or custom attributes
///   that expand to a test attribute cannot be evaluated during macro expansion, so avoid them on a
///   callable scenario. The users' guide documents the full contract.
///
/// Example:
/// ```ignore
/// use rstest_bdd_macros::scenario;
///
/// #[scenario(
///     "tests/features/filtering.feature",
///     tags = "@fast and not (@wip or @flaky)"
/// )]
/// fn fast_stable_cases() {}
/// ```
///
/// Callable example:
/// ```ignore
/// use rstest_bdd_macros::scenario;
///
/// #[scenario(
///     "tests/features/filtering.feature",
///     attributes = []
/// )]
/// fn published_example() {}
/// ```
#[proc_macro_attribute]
pub fn scenario(attr: TokenStream, item: TokenStream) -> TokenStream {
    run_with_macro_errors(|| macros::scenario(attr, item))
}

/// Derive `ScenarioState` for a type that shares context across steps.
///
/// # Examples
/// ```ignore
/// use rstest_bdd_macros::ScenarioState;
///
/// #[derive(ScenarioState)]
/// struct SharedState {
///     pub counter: u32,
/// }
/// ```
#[proc_macro_error]
#[proc_macro_derive(ScenarioState)]
pub fn derive_scenario_state(input: TokenStream) -> TokenStream { scenario_state::derive(input) }

/// Derive
/// [`rstest_bdd::StepArgs`](https://docs.rs/rstest-bdd/latest/rstest_bdd/trait.StepArgs.html)
/// for a struct whose fields map to pattern placeholders.
#[proc_macro_error]
#[proc_macro_derive(StepArgs, attributes(step_args))]
pub fn derive_step_args(input: TokenStream) -> TokenStream { step_args::derive(input) }

/// Discover all `.feature` files under the given directory and generate one
/// test per Gherkin `Scenario`.
///
/// Path semantics:
/// - The `dir` argument must be a string literal.
/// - It is resolved relative to `CARGO_MANIFEST_DIR` at macro-expansion time.
///
/// Expansion:
/// - Emits a module named after `dir` (sanitized) containing one test function per discovered
///   scenario.
/// - Each generated test executes the matched steps via the registered `#[given]`, `#[when]`, and
///   `#[then]` functions.
///
/// Example:
/// ```rust,ignore
/// use rstest_bdd_macros::{given, when, then, scenarios};
///
/// # #[given("a precondition")] fn precondition() {}
/// # #[when("an action occurs")] fn action() {}
/// # #[then("events are recorded")] fn events_recorded() {}
/// scenarios!("tests/features/auto");
/// ```
///
/// Errors:
/// - Emits a compile error if the directory does not exist, contains no `.feature` files, or if
///   parsing fails.
#[proc_macro]
pub fn scenarios(input: TokenStream) -> TokenStream {
    run_with_macro_errors(|| macros::scenarios(input))
}

/// Derive `DataTableRow` for structs that should parse Gherkin rows.
///
/// The macro honours field-level overrides via `#[datatable(...)]` attributes
/// documented in the user guide.
#[proc_macro_derive(DataTableRow, attributes(datatable))]
pub fn derive_data_table_row(input: TokenStream) -> TokenStream {
    run_with_macro_errors(|| datatable::derive_data_table_row(input))
}

/// Derive `DataTable` for tuple structs wrapping collections of rows.
///
/// The macro supports optional mapping hooks and row type inference as
/// described in the user guide.
#[proc_macro_derive(DataTable, attributes(datatable))]
pub fn derive_data_table(input: TokenStream) -> TokenStream {
    run_with_macro_errors(|| datatable::derive_data_table(input))
}
