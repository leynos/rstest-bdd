//! Refusal and diagnostic tests for the shared outline substitution plan.

use super::{
    support::{cells, headers, render_text, repeated_cells, unregistered_slot},
    *,
};

/// A byte range whose start follows its end.
///
/// Written field by field so the reversed bounds are a runtime value rather
/// than a literal empty range.
struct ReversedRange;

impl ReversedRange {
    fn range() -> std::ops::Range<usize> {
        let start = 2_usize;
        let end = 1_usize;
        start..end
    }
}

#[test]
fn absent_row_renders_a_width_error_naming_the_field() {
    let failure = render_text(&["count", "item"], "I have <count> and <item>", &["5"]);
    let Err(failure) = failure else {
        panic!("a row narrower than its headers must not render");
    };
    let tokens = failure.into_tokens().to_string();
    assert!(
        tokens.contains("step text in Examples block 1 (line 1), row 2"),
        "the width diagnostic must name the field, block, line, and row: {tokens}",
    );
    assert!(
        tokens.contains("missing value for referenced column `item`"),
        "the width diagnostic must name the referenced column without a cell: {tokens}",
    );
    assert!(
        tokens.contains("row has 1 columns, expected 2"),
        "the width diagnostic must state both widths: {tokens}",
    );
}

#[test]
fn wide_row_without_a_missing_referenced_column_names_no_column() {
    let failure = render_text(&["count"], "uses <count>", &["1", "extra"]);
    let Err(failure) = failure else {
        panic!("a row wider than its headers must not render");
    };
    let message = failure.message();
    assert_eq!(
        message, "step text in Examples block 1 (line 1), row 2: row has 2 columns, expected 1",
        "a surplus-cell refusal must state the width mismatch without inventing a missing column",
    );
}

#[test]
fn kernel_rejects_a_reversed_reference_range() {
    let template = "abc";
    let references = [OutlinePlaceholder {
        range: ReversedRange::range(),
        header_index: 0,
    }];
    let row = cells(&["x"]);
    let Err(error) = super::kernel::render_active(template, &references, &row, 1) else {
        panic!("a reversed reference range must not render");
    };
    assert_eq!(
        super::kernel::describe(&error),
        "reference range is reversed",
        "the kernel must name the malformed reference",
    );
}

#[test]
fn kernel_refusals_are_embedded_in_one_contextual_message() {
    let header_storage = headers(&["label"]);
    let mut plan = SubstitutionPlan::for_headers(&header_storage, 0, 7);
    // A reversed range registered directly passes the plan's width gate, so
    // the kernel's `emitted_length` is the first to refuse. The message must
    // still carry the field, block, and row.
    let reversed = OutlinePlaceholder {
        range: ReversedRange::range(),
        header_index: 0,
    };
    let slot = plan.push_active_for_test("value <label>", vec![reversed]);
    let spec = TemplateSpec::new("value <label>", "step 3 text");
    let row = cells(&["a"]);
    let Err(failure) = plan.render(slot, &spec, RowView::new(&row, 4)) else {
        panic!("a reversed reference range must be refused by the kernel");
    };
    assert_eq!(
        failure.message(),
        "reference range is reversed: step 3 text in Examples block 1 (line 7), row 4",
        "the kernel description must precede the field, block, and row context",
    );
}

#[test]
fn render_refuses_a_slot_paired_with_a_different_template() {
    let header_storage = headers(&["name"]);
    let mut plan = SubstitutionPlan::for_headers(&header_storage, 0, 1);
    let registered = TemplateSpec::new("hello <name>", "step text");
    let other = TemplateSpec::new("bye <name>", "step text");
    let slot = plan.register(&registered);
    let row = cells(&["ada"]);
    let Err(failure) = plan.render(slot, &other, RowView::new(&row, 2)) else {
        panic!("a slot must not render a template it was not registered for");
    };
    assert!(
        failure
            .message()
            .contains("was registered for a different template"),
        "the refusal must name the slot/template pairing defect: {}",
        failure.message(),
    );
}

#[test]
fn inert_slot_refuses_a_different_template_before_borrowing() {
    let header_storage = headers(&["name"]);
    let mut plan = SubstitutionPlan::for_headers(&header_storage, 0, 1);
    let registered = TemplateSpec::new("plain text", "step text");
    let other = TemplateSpec::new("hello <name>", "step text");
    let slot = plan.register(&registered);
    let row = cells(&["ada"]);
    let Err(failure) = plan.render(slot, &other, RowView::new(&row, 2)) else {
        panic!("an inert slot must not borrow a template it was not registered for");
    };
    assert!(
        failure
            .message()
            .contains("was registered for a different template"),
        "the inert-slot refusal must name the slot/template pairing defect: {}",
        failure.message(),
    );
    assert!(
        matches!(
            plan.render(slot, &registered, RowView::new(&row, 2)),
            Ok(std::borrow::Cow::Borrowed("plain text")),
        ),
        "an inert slot must still borrow its own registered template without copying it",
    );
}

#[test]
fn into_tokens_renders_the_message_as_a_compile_error() {
    let failure = SubstitutionFailure {
        message: "slice failed".to_owned(),
    };
    let tokens = failure.into_tokens().to_string();
    assert!(
        tokens.contains("compile_error"),
        "a message-only failure must become a compile_error! diagnostic: {tokens}",
    );
    assert!(
        tokens.contains("slice failed"),
        "the diagnostic must carry the failure message: {tokens}",
    );
}

#[test]
fn rendering_through_an_unregistered_slot_is_refused() {
    let header_storage = headers(&["name"]);
    let plan = SubstitutionPlan::for_headers(&header_storage, 0, 1);
    let spec = TemplateSpec::new("hello <name>", "step text");
    let row = cells(&["world"]);
    let Err(failure) = plan.render(unregistered_slot(), &spec, RowView::new(&row, 2)) else {
        panic!("a slot minted by another plan must not render");
    };
    assert_eq!(
        failure.message(),
        "outline plan slot 0 is not registered",
        "the unregistered-slot refusal must name the slot",
    );
}

#[test]
fn kernel_accepts_only_exact_row_widths() {
    let refused: Vec<super::kernel::RenderError> = [0_usize, 1, 3]
        .into_iter()
        .map(|supplied| {
            let row = repeated_cells("a", supplied);
            match super::kernel::render_active("x", &[], &row, 2) {
                Err(error) => error,
                Ok(text) => {
                    panic!("row with {supplied} cells must be refused, rendered {text:?}")
                }
            }
        })
        .collect();
    let expected: Vec<super::kernel::RenderError> = [0_usize, 1, 3]
        .into_iter()
        .map(|supplied| super::kernel::RenderError::RowWidth {
            supplied,
            expected: 2,
        })
        .collect();
    assert_eq!(
        refused, expected,
        "every width differing from the declared columns must be refused",
    );
    assert_eq!(
        super::kernel::render_active("x", &[], &repeated_cells("a", 2), 2),
        Ok("x".to_owned()),
        "a row matching the declared columns must render",
    );
}

#[test]
fn checked_length_boundaries_refuse_overflow_and_underflow() {
    assert_eq!(
        super::kernel::checked_next(usize::MAX - 1, 0, 1),
        Ok(usize::MAX),
        "a sum reaching usize::MAX must be accepted",
    );
    assert_eq!(
        super::kernel::checked_next(usize::MAX, 0, 1),
        Err(super::kernel::RenderError::LengthOverflow),
        "a sum above usize::MAX must refuse instead of wrapping",
    );
    assert_eq!(
        super::kernel::checked_next(10, 4, 7),
        Ok(13),
        "a representable replacement delta must be applied",
    );
    assert_eq!(
        super::kernel::checked_next(0, 1, 0),
        Err(super::kernel::RenderError::LengthOverflow),
        "a replacement larger than the total must refuse",
    );
}

#[test]
fn kernel_describes_each_refusal() {
    let width = super::kernel::RenderError::RowWidth {
        supplied: 1,
        expected: 2,
    };
    assert_eq!(
        super::kernel::describe(&width),
        "row has 1 columns, expected 2",
        "the width refusal must name both widths",
    );
    let overflow = super::kernel::RenderError::LengthOverflow;
    assert_eq!(
        super::kernel::describe(&overflow),
        "outline substitution length overflows the addressable byte length",
        "the overflow refusal must describe the checked-length failure",
    );
}
