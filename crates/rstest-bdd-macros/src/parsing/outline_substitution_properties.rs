//! Property tests for the shared outline substitution plan.
//!
//! An independent, deliberately naive interpreter of the declared-header rule
//! renders each template by splitting it on the literal `<header>` tokens it
//! recognizes. The plan must agree with that interpreter on every field, must
//! allocate exactly the emitted byte length, and must leave inserted material
//! un-scanned.
//!
//! A second property covers block-local header permutations and extra unused
//! columns: each Examples block renders against its own header order, while a
//! block that adds a column no template references still resolves every
//! reference to the right cell.

use proptest::prelude::*;

use super::{RowView, SubstitutionPlan, TemplateSpec};

#[cfg(test)]
#[path = "outline_substitution_field_properties.rs"]
mod field_properties;

/// Generate headers over a small alphabet so templates and headers overlap.
fn header_strategy() -> impl Strategy<Value = String> {
    prop_oneof![Just("a"), Just("b"), Just("ab"), Just("a>"), Just("c")].prop_map(str::to_owned)
}

/// Generate templates from literals and angle-bracket tokens.
fn template_strategy() -> impl Strategy<Value = String> {
    proptest::collection::vec(
        prop_oneof![
            Just("<a>".to_owned()),
            Just("<b>".to_owned()),
            Just("<ab>".to_owned()),
            Just("<c>".to_owned()),
            Just(" ".to_owned()),
            Just("x".to_owned()),
            Just("é".to_owned()),
            Just("<undeclared>".to_owned()),
            Just("<a>>".to_owned()),
            Just("<a><b></a></b>".to_owned()),
            Just("<item><a></item>".to_owned()),
        ],
        0..8,
    )
    .prop_map(|parts| parts.concat())
}

/// Generate cell values, including values that themselves look like tokens.
fn cell_strategy() -> impl Strategy<Value = String> {
    proptest::collection::vec(
        prop_oneof![
            Just("1".to_owned()),
            Just("<a>".to_owned()),
            Just("<b>".to_owned()),
            Just("<ab>".to_owned()),
            Just("λ".to_owned()),
            Just(String::new()),
            Just("word".to_owned()),
            Just("<item>".to_owned()),
        ],
        0..4,
    )
    .prop_map(|parts| parts.concat())
}

/// The longest `<header>` token that starts `tail`, with its header index.
///
/// Ties stay with the first equal header, matching the declared-header rule.
fn longest_match(tail: &str, headers: &[String]) -> Option<(usize, usize)> {
    let mut matched: Option<(usize, usize)> = None;
    for (index, header) in headers.iter().enumerate() {
        let token = format!("<{header}>");
        let is_longer = matched.is_none_or(|(length, _)| token.len() > length);
        if tail.starts_with(&token) && is_longer {
            matched = Some((token.len(), index));
        }
    }
    matched
}

/// The literal token the independent interpreter should substitute at each
/// angle-bracket run of `template`.
///
/// This intentionally reimplements the declared-header rule in the simplest
/// form: scan for `<`, try every header for the longest `<header>` prefix,
/// and otherwise treat the `<` as literal.
fn naive_render(template: &str, headers: &[String], cells: &[String]) -> String {
    let mut output = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('<') {
        let Some((literal, tail)) = rest.split_at_checked(open) else {
            panic!("`find` returned an in-bounds offset");
        };
        output.push_str(literal);
        let Some((length, index)) = longest_match(tail, headers) else {
            output.push('<');
            let Some(after_angle) = tail.get(1..) else {
                panic!("a `<` is one ASCII byte");
            };
            rest = after_angle;
            continue;
        };
        let Some(cell) = cells.get(index) else {
            panic!("matched header index must be in bounds");
        };
        output.push_str(cell);
        let Some(after_token) = tail.get(length..) else {
            panic!("matched token length must be in bounds");
        };
        rest = after_token;
    }
    output.push_str(rest);
    output
}

/// Row of cell values whose width equals the block's header count.
fn aligned_row(cells: &[String], width: usize) -> Vec<String> {
    cells
        .iter()
        .cycle()
        .take(width)
        .cloned()
        .collect::<Vec<_>>()
}

proptest! {
    /// The plan agrees with the independent interpreter on every value and
    /// allocates exactly the emitted byte length.
    #[test]
    fn plan_matches_naive_interpreter(
        headers in proptest::collection::vec(header_strategy(), 1..3),
        templates in proptest::collection::vec(template_strategy(), 1..4),
        rows in proptest::collection::vec(
            prop::collection::vec(cell_strategy(), 1..3),
            1..3,
        ),
    ) {
        // Keep declared headers unique to model one block's header row.
        let mut unique_headers: Vec<String> = Vec::new();
        for header in &headers {
            if !unique_headers.contains(header) {
                unique_headers.push(header.clone());
            }
        }
        let mut plan = SubstitutionPlan::for_headers(&unique_headers, 0, 1);
        let specs: Vec<TemplateSpec<'_>> = templates
            .iter()
            .map(|template| TemplateSpec::new(template, "field"))
            .collect();
        let slots: Vec<_> = specs.iter().map(|spec| plan.register(spec)).collect();
        for (row_index, raw_cells) in rows.iter().enumerate() {
            let cells = aligned_row(raw_cells, unique_headers.len());
            for (spec, slot) in specs.iter().zip(&slots) {
                let rendered = plan
                    .render(*slot, spec, RowView::new(&cells, row_index + 2))
                    .map_err(|failure| TestCaseError::fail(failure.message().to_owned()))?;
                let expected = naive_render(spec.template, &unique_headers, &cells);
                prop_assert_eq!(
                    rendered.as_ref(),
                    expected.as_str(),
                    "plan must match the independent interpreter for template {:?}",
                    spec.template,
                );
                prop_assert_eq!(
                    rendered.len(),
                    expected.len(),
                    "the accepted byte length must equal the emitted byte count",
                );
            }
        }
    }

    /// Blocks with reordered headers and extra unused columns each render
    /// against their own header binding, and a column no template references
    /// does not change any substitution.
    #[test]
    fn block_local_permutations_and_unused_columns_match_oracle(
        headers in proptest::collection::vec(
            proptest::collection::vec(header_strategy(), 1..4),
            1..4,
        ),
        templates in proptest::collection::vec(template_strategy(), 1..4),
        rows in proptest::collection::vec(
            prop::collection::vec(cell_strategy(), 1..4),
            1..4,
        ),
    ) {
        let base_headers: Vec<String> = {
            let mut unique = Vec::new();
            for group in &headers {
                for header in group {
                    if !unique.contains(header) {
                        unique.push(header.clone());
                    }
                }
            }
            unique
        };
        let specs: Vec<TemplateSpec<'_>> = templates
            .iter()
            .map(|template| TemplateSpec::new(template, "field"))
            .collect();
        // Every block reorders the shared headers and may add one unused column.
        // Its rows are aligned to its own width, so each block's render must
        // match the oracle for that block's header order.
        for (block_index, group) in headers.iter().enumerate() {
            let mut block_headers: Vec<String> = group.clone();
            for header in &base_headers {
                if !block_headers.contains(header) {
                    block_headers.push(header.clone());
                }
            }
            if block_index.is_multiple_of(2) {
                block_headers.push("unused".to_owned());
            }
            let mut plan = SubstitutionPlan::for_headers(&block_headers, block_index, 1);
            let slots: Vec<_> = specs.iter().map(|spec| plan.register(spec)).collect();
            for (row_index, raw_cells) in rows.iter().enumerate() {
                let cells = aligned_row(raw_cells, block_headers.len());
                for (spec, slot) in specs.iter().zip(&slots) {
                    let rendered = plan
                        .render(*slot, spec, RowView::new(&cells, row_index + 2))
                        .map_err(|failure| TestCaseError::fail(failure.message().to_owned()))?;
                    let expected = naive_render(spec.template, &block_headers, &cells);
                    prop_assert_eq!(
                        rendered.as_ref(),
                        expected.as_str(),
                        "block {} must resolve references against its own header order",
                        block_index,
                    );
                    prop_assert_eq!(
                        rendered.len(),
                        expected.len(),
                        "block {} byte count must equal the emitted bytes",
                        block_index,
                    );
                }
            }
        }
    }
}
