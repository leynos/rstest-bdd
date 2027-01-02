//! Behavioural tests for the shared outline substitution plan.

use super::*;

#[path = "outline_substitution_test_support.rs"]
mod support;
use support::{cells, headers, render_text};

#[path = "outline_substitution_refusal_tests.rs"]
mod refusals;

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
        title.ok().as_deref(),
        Some("I have 5 apples"),
        "the shared renderer must produce the same text for title and step templates",
    );
    assert_eq!(
        step.ok().as_deref(),
        Some("I have 5 apples"),
        "the step path must use the same splice as the title path",
    );
}

#[test]
fn inert_template_ignores_row_width_and_retains_no_references() {
    let header_storage = headers(&["count", "item"]);
    let mut plan = SubstitutionPlan::for_headers(&header_storage, 0, 1);
    let spec = TemplateSpec::new("no placeholders", "step text");
    let slot = plan.register(&spec);
    let narrow = cells(&["5"]);
    let Ok(rendered) = plan.render(slot, &spec, RowView::new(&narrow, 2)) else {
        panic!("inert text must render");
    };
    assert_eq!(
        rendered.as_ref(),
        "no placeholders",
        "inert text is borrowed verbatim",
    );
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
        .filter_map(|row| {
            plan.render(slot, &spec, RowView::new(row, 2))
                .ok()
                .map(std::borrow::Cow::into_owned)
        })
        .collect();
    assert_eq!(
        rendered,
        ["hello ada", "hello grace"],
        "every row of a block renders against the same plan slot",
    );
}

#[test]
fn rendered_buffer_reserves_exactly_the_accepted_length_once() {
    let header_storage = headers(&["a", "bb", "c"]);
    let mut plan = SubstitutionPlan::for_headers(&header_storage, 0, 1);
    let spec = TemplateSpec::new("x <a> y <bb> z", "step text");
    let slot = plan.register(&spec);
    let row = cells(&["1", "22", ""]);
    let rendered = match plan.render(slot, &spec, RowView::new(&row, 2)) {
        Ok(rendered) => rendered.into_owned(),
        Err(failure) => panic!("rendering must succeed: {}", failure.message()),
    };
    let expected = "x 1 y 22 z";
    let accepted = expected.len();
    assert_eq!(
        rendered, expected,
        "the ordered splice must emit gaps and cells in source order",
    );
    assert_eq!(
        rendered.len(),
        accepted,
        "the accepted checked length must equal the emitted byte count",
    );
    assert_eq!(
        rendered.capacity(),
        accepted,
        "the buffer must be reserved once at the accepted length with no growth",
    );
}

/// The plan, its registered templates, and the row to repeat.
struct LargeOutline<'a> {
    plan: &'a SubstitutionPlan<'a>,
    specs: &'a [TemplateSpec<'a>],
    slots: &'a [PlanSlot],
    row: &'a [String],
}

impl LargeOutline<'_> {
    /// Render every shared template for `rows` rows and return emitted bytes.
    fn rendered_bytes_for(&self, rows: usize) -> Result<usize, String> {
        let view = RowView::new(self.row, 2);
        (0..rows)
            .flat_map(|_| self.specs.iter().zip(self.slots))
            .map(|(spec, slot)| {
                self.plan
                    .render(*slot, spec, view)
                    .map(|rendered| rendered.len())
                    .map_err(|failure| failure.message().to_owned())
            })
            .try_fold(0usize, |total, rendered| rendered.map(|len| total + len))
    }
}

#[test]
fn shared_plan_builds_each_match_list_once_across_a_large_outline() {
    let header_storage = headers(&["plan", "item", "count"]);
    let templates = [
        ("Accept the <plan> plan", "scenario title"),
        ("a <plan> order for <item>", "step 1 text"),
        ("<plan> <item> x <count>", "step 2 text"),
        ("no references here", "step 3 text"),
    ];
    let specs: Vec<TemplateSpec<'_>> = templates
        .iter()
        .map(|(template, field)| TemplateSpec::new(template, field))
        .collect();
    let mut plan = SubstitutionPlan::for_headers(&header_storage, 0, 1);
    let slots: Vec<_> = specs.iter().map(|spec| plan.register(spec)).collect();
    // Registering the same four templates for every row must reuse the slots.
    let rows = 500;
    for _ in 0..rows {
        for spec in &specs {
            let slot = plan.register(spec);
            assert!(
                slots.contains(&slot),
                "a repeated registration must return an existing slot",
            );
        }
    }
    let row = cells(&["pro", "apple", "5"]);
    let outline = LargeOutline {
        plan: &plan,
        specs: &specs,
        slots: &slots,
        row: &row,
    };
    let rendered_total = outline
        .rendered_bytes_for(rows)
        .unwrap_or_else(|message| panic!("large outline row must render: {message}"));
    assert_eq!(
        plan.match_list_builds(),
        4,
        "the declared-header matcher must run once per distinct template, not per row",
    );
    assert_eq!(
        plan.slot_count(),
        4,
        "one slot per distinct template must be retained",
    );
    assert_eq!(
        plan.retained_reference_count(),
        6,
        "the plan must retain only each template's own references",
    );
    let expected_total: usize = rows
        * (("Accept the pro plan".len())
            + ("a pro order for apple".len())
            + ("pro apple x 5".len())
            + ("no references here".len()));
    assert_eq!(
        rendered_total, expected_total,
        "every row must emit exactly the shared templates' accepted lengths",
    );
}
