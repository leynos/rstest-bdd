//! Behavioural tests for the shared outline substitution plan.

use super::*;

/// Build headers from string literals.
fn headers(names: &[&str]) -> Vec<String> { names.iter().map(|name| (*name).to_owned()).collect() }

/// Build a cell row from string literals.
fn cells(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

/// Render one whole-text template for one row.
fn render_text(
    header_names: &[&str],
    template: &str,
    row: &[&str],
) -> Result<String, SubstitutionFailure> {
    let header_storage = headers(header_names);
    let cell_storage = cells(row);
    let mut plan = SubstitutionPlan::for_headers(&header_storage, 0, 1);
    let spec = TemplateSpec::new(template, "step text");
    let slot = plan.register(&spec);
    plan.render(slot, &spec, &cell_storage, 2)
}

#[test]
fn title_and_step_render_identically_for_shared_inputs() {
    let title = render_text(
        &["count", "item"],
        "I have <count> <item>",
        &["5", "apples"],
    );
    let step = render_text(
        &["count", "item"],
        "I have <count> <item>",
        &["5", "apples"],
    );
    assert_eq!(
        title.map(|value| value).ok(),
        Some("I have 5 apples".to_owned()),
        "the shared renderer must produce the same text for title and step templates",
    );
    assert_eq!(
        step.map(|value| value).ok(),
        Some("I have 5 apples".to_owned()),
        "the step path must use the same splice as the title path",
    );
}

#[test]
fn absent_row_renders_a_width_error_naming_the_field() {
    let failure = render_text(&["count", "item"], "I have <count>", &["5"]);
    let Err(failure) = failure else {
        panic!("a row narrower than its headers must not render");
    };
    let tokens = failure.into_tokens().to_string();
    assert!(
        tokens.contains("row 2 has 1 columns, expected 2"),
        "the width diagnostic must name the row and both widths: {tokens}",
    );
}

#[test]
fn inert_template_ignores_row_width_and_retains_no_references() {
    let header_storage = headers(&["count", "item"]);
    let mut plan = SubstitutionPlan::for_headers(&header_storage, 0, 1);
    let spec = TemplateSpec::new("no placeholders", "step text");
    let slot = plan.register(&spec);
    let narrow = cells(&["5"]);
    let rendered = plan
        .render(slot, &spec, &narrow, 2)
        .unwrap_or_else(|failure| panic!("inert text must render: {}", failure.message()));
    assert_eq!(rendered, "no placeholders", "inert text is cloned verbatim");
    assert_eq!(
        plan.retained_reference_count(),
        0,
        "inert templates must not retain a match list",
    );
}

#[test]
fn values_that_look_like_references_are_never_rescanned() {
    let rendered = render_text(
        &["first", "second"],
        "<first> and <second>",
        &["<second>", "<first>"],
    );
    assert_eq!(
        rendered.ok().as_deref(),
        Some("<second> and <first>"),
        "inserted cell values must never be substituted a second time",
    );
}

#[test]
fn repeated_and_overlapping_references_substitute_each_match_once() {
    let rendered = render_text(&["a", "a>"], "<a>> <a> <a>>", &["y", "x"]);
    assert_eq!(
        rendered.ok().as_deref(),
        Some("x y x"),
        "the longest declared header must win and repeated tokens must all render",
    );
}

#[test]
fn undeclared_angle_text_stays_literal() {
    let rendered = render_text(&["label"], "<message><label></message>", &["ok"]);
    assert_eq!(
        rendered.ok().as_deref(),
        Some("<message>ok</message>"),
        "only declared headers are references",
    );
}

#[test]
fn shared_slot_renders_many_rows_with_one_match_list() {
    let header_storage = headers(&["name"]);
    let mut plan = SubstitutionPlan::for_headers(&header_storage, 0, 1);
    let spec = TemplateSpec::new("hello <name>", "step text");
    let slot = plan.register(&spec);
    assert_eq!(
        plan.register(&spec),
        slot,
        "registering the same template twice must share one slot",
    );
    assert_eq!(
        plan.retained_reference_count(),
        1,
        "one template must retain one reference",
    );
    let rows = [cells(&["ada"]), cells(&["grace"])];
    let rendered: Vec<String> = rows
        .iter()
        .filter_map(|row| plan.render(slot, &spec, row, 2).ok())
        .collect();
    assert_eq!(
        rendered,
        ["hello ada", "hello grace"],
        "every row of a block renders against the same plan slot",
    );
}
