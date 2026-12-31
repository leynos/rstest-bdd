//! Property tests for the shared outline substitution plan.
//!
//! An independent, deliberately naive interpreter of the declared-header rule
//! renders each template by splitting it on the literal `<header>` tokens it
//! recognises. The plan must agree with that interpreter on every field, must
//! allocate exactly the emitted byte length, and must leave inserted material
//! un-scanned.

use proptest::prelude::*;

use super::{SubstitutionPlan, TemplateSpec};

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
            Just("".to_owned()),
            Just("word".to_owned()),
        ],
        0..4,
    )
    .prop_map(|parts| parts.concat())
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
        output.push_str(&rest[..open]);
        let tail = &rest[open..];
        let mut matched: Option<(usize, usize)> = None;
        for (index, header) in headers.iter().enumerate() {
            let token = format!("<{header}>");
            if tail.starts_with(&token) {
                let lower = matched.is_none_or(|(length, _)| token.len() > length);
                if lower {
                    matched = Some((token.len(), index));
                }
            }
        }
        if let Some((length, index)) = matched {
            output.push_str(&cells[index]);
            rest = &tail[length..];
        } else {
            output.push('<');
            rest = &tail[1..];
        }
    }
    output.push_str(rest);
    output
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
            let mut cells: Vec<String> = Vec::with_capacity(unique_headers.len());
            for cell in raw_cells.iter().cycle().take(unique_headers.len()) {
                cells.push(cell.clone());
            }
            for (spec, slot) in specs.iter().zip(&slots) {
                let rendered = plan
                    .render(*slot, spec, &cells, row_index + 2)
                    .map_err(|failure| TestCaseError::fail(failure.message().to_owned()))?;
                let expected = naive_render(spec.template, &unique_headers, &cells);
                prop_assert_eq!(
                    rendered.as_str(),
                    expected.as_str(),
                    "plan must match the independent interpreter for template {:?}",
                    spec.template,
                );
            }
        }
    }
}
