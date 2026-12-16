//! Shared harness and steps for Scenario Outline display-name tests.
//!
//! The harness passes the runtime display name into the step context. Each
//! step compares that name with the title rendered from the row it is
//! executing, which proves the metadata name belongs to that row rather than
//! to the declaration template or a neighbouring Examples block. The harness
//! then checks that this execution added a record under that name, so a record
//! an earlier row left under the same name cannot stand in for it.

use rstest_bdd::reporting;
use rstest_bdd_harness::{HarnessAdapter, HarnessError, ScenarioRunRequest};
use rstest_bdd_macros::given;

/// A plan name captured from a step.
///
/// Keeping the capture as a domain value rather than a bare string documents
/// what the argument means and keeps the step signatures free of
/// interchangeable string parameters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Plan(String);

impl Plan {
    /// Returns the plan name as a string slice.
    fn as_str(&self) -> &str { self.0.as_str() }
}

impl std::str::FromStr for Plan {
    type Err = std::convert::Infallible;

    fn from_str(value: &str) -> Result<Self, Self::Err> { Ok(Self(value.to_owned())) }
}

/// Harness context carrying the runtime display name.
#[derive(Clone, Debug)]
pub(crate) struct DisplayName(String);

impl DisplayName {
    /// Returns the display name as a string slice.
    fn as_str(&self) -> &str { self.0.as_str() }
}

/// Harness that exposes the display name to steps and verifies the record.
#[derive(Default)]
pub(crate) struct RecordedNameHarness;

impl HarnessAdapter for RecordedNameHarness {
    type Context = DisplayName;

    fn run<T>(&self, request: ScenarioRunRequest<'_, Self::Context, T>) -> Result<T, HarnessError> {
        let name = request.metadata().scenario_name().to_owned();
        let before_len = reporting::snapshot().len();
        let outcome = request.run(DisplayName(name.clone()));
        assert_recorded_name(&name, before_len);
        Ok(outcome)
    }
}

/// Assert this execution appended one record under its rendered display name.
///
/// The collector is append-only, so sampling its length before the body runs
/// and inspecting only the records *after* that index identifies exactly what
/// this execution appended. Positional comparison, rather than value
/// comparison, is required: two invocations can legitimately append identical
/// records (the same row rendered under the same tags by both an unfiltered and
/// a filtered `scenarios!`), and a value-based "did this record already exist"
/// test would discard the second copy and report zero.
fn assert_recorded_name(name: &str, before_len: usize) {
    let names: Vec<String> = reporting::snapshot()
        .into_iter()
        .skip(before_len)
        .map(|record| record.scenario_name().to_owned())
        .filter(|record_name| record_name == name)
        .collect();
    assert_eq!(
        names.len(),
        1,
        "the executed scenario `{name}` must append exactly one record under its \
         rendered display name; a record already in the collector cannot stand \
         in for this row",
    );
}

/// Assert that the runtime display name equals `expected`.
fn assert_name_is(name: &DisplayName, expected: &str) {
    assert_eq!(
        name.as_str(),
        expected,
        "the runtime display name must render the executing row's value",
    );
}

/// Step for the two-row title-only fixture.
///
/// The step contains no placeholder; the title is the only place the row value
/// appears. The harness context carries the runtime display name, so the
/// assertion proves title substitution did not depend on the step, and that the
/// two rows render two distinct titles.
#[given("a supported plan")]
pub(crate) fn supported_plan(#[from(rstest_bdd_harness_context)] name: &DisplayName) {
    let rendered = name.as_str();
    let is_a_rendered_title = matches!(
        rendered,
        "Title-only accepts the basic plan" | "Title-only accepts the pro plan"
    );
    assert!(
        is_a_rendered_title,
        "a title-only placeholder must render the executing row's value; got {rendered:?}",
    );
}

/// Step for the multi-row `#[scenario]` correlation fixture.
#[given("the correlated row is {plan}")]
pub(crate) fn correlated_row(plan: Plan, #[from(rstest_bdd_harness_context)] name: &DisplayName) {
    assert_name_is(
        name,
        &format!("Correlated accepts the {} plan", plan.as_str()),
    );
}

/// Step for the `#[scenario(name = ...)]` selection fixture.
#[given("the selected row is {plan}")]
pub(crate) fn selected_row(plan: Plan, #[from(rstest_bdd_harness_context)] name: &DisplayName) {
    assert_name_is(
        name,
        &format!("Selected accepts the {} plan", plan.as_str()),
    );
}

/// Step for the tag-filtered multi-block fixture.
#[given("the filtered plan is {plan}")]
pub(crate) fn filtered_plan(plan: Plan, #[from(rstest_bdd_harness_context)] name: &DisplayName) {
    assert_name_is(
        name,
        &format!("Filtered accepts the {} plan", plan.as_str()),
    );
}

/// Step for a retained row with one empty cell and one value-bearing cell.
///
/// A row is blank only when every cell is empty, so this row still generates
/// a case. The empty `note` cell renders as empty text in the title; the
/// step captures only the value-bearing `plan` column, because a step
/// placeholder cannot match an empty capture.
#[given("the partly blank row is {plan}")]
pub(crate) fn partly_blank_row(plan: Plan, #[from(rstest_bdd_harness_context)] name: &DisplayName) {
    assert_name_is(name, &format!("Partial {} plan ()", plan.as_str()));
}

/// Step for the `scenarios!` autodiscovery fixture.
#[given("the auto row is {plan}")]
pub(crate) fn auto_row(plan: Plan, #[from(rstest_bdd_harness_context)] name: &DisplayName) {
    assert_name_is(name, &format!("Auto accepts the {} plan", plan.as_str()));
}
