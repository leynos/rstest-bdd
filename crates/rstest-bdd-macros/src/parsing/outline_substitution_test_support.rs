//! Test helpers shared by the Scenario Outline substitution suite.
//!
//! The tests keep their own small fixtures here rather than reaching into
//! production constructors, so a unit test can hand the plan a slot it never
//! registered and observe a refusal instead of a debug-only panic.

use super::*;

/// Build headers from string literals.
pub(super) fn headers(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Build a cell row from string literals.
pub(super) fn cells(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

/// Build a cell row whose every column repeats `value`.
pub(super) fn repeated_cells(value: &str, count: usize) -> Vec<String> {
    vec![value.to_owned(); count]
}

/// Return a slot handle that no plan in the test registered.
///
/// The handle is minted from a one-slot plan, then handed to a fresh plan
/// whose slot table is empty, so rendering through it exercises the
/// unregistered-slot refusal.
pub(super) fn unregistered_slot() -> PlanSlot {
    let header_storage = headers(&["name"]);
    let mut donor = SubstitutionPlan::for_headers(&header_storage, 0, 1);
    let spec = TemplateSpec::new("hello <name>", "step text");
    donor.register(&spec)
}

/// Render one whole-text template for one row.
pub(super) fn render_text(
    header_names: &[&str],
    template: &str,
    row: &[&str],
) -> Result<String, SubstitutionFailure> {
    let header_storage = headers(header_names);
    let cell_storage = cells(row);
    let mut plan = SubstitutionPlan::for_headers(&header_storage, 0, 1);
    let spec = TemplateSpec::new(template, "step text");
    let slot = plan.register(&spec);
    plan.render(slot, &spec, RowView::new(&cell_storage, 2))
        .map(std::borrow::Cow::into_owned)
}
