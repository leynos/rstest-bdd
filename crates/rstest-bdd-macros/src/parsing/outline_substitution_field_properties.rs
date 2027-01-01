//! Property coverage for every rendered field of a filtered outline.
//!
//! The plan-level properties compare generic templates with an oracle. This
//! property builds a Scenario Outline whose title, step text, `DocString`, and
//! data-table cells all reference declared headers, lowers and filters its two
//! tagged Examples blocks through the production paths, and checks that every
//! surviving field matches the independent interpreter for that row's cells.
//! The emitted byte length of each rendered literal must equal the oracle's.

use gherkin::{Feature, GherkinEnv};
use proc_macro2::TokenStream as TokenStream2;
use proptest::prelude::*;

use super::{aligned_row, cell_strategy, header_strategy, naive_render};
use crate::{
    codegen::scenario::{ProcessedStepTokens, process_outline_steps},
    parsing::{
        feature::{ParsedStep, extract_scenario_steps},
        outline_substitution::SubstitutionPlan,
        tags::TagExpression,
    },
};

/// One authored step: text, optional `DocString`, and optional data table.
type StepSpec = (String, Option<String>, Option<Vec<Vec<String>>>);

/// One generated outline with its headers, templates, and two row sets.
struct OutlineCase<'a> {
    headers: &'a [String],
    title: &'a str,
    steps: &'a [StepSpec],
    dropped_rows: &'a [Vec<String>],
    kept_rows: &'a [Vec<String>],
}

/// A tagged Examples block rendered into the generated feature.
struct TaggedRows<'a> {
    name: &'a str,
    tag: &'a str,
    rows: &'a [Vec<String>],
}

/// Names the rendered field and carries the source for failure diagnostics.
struct FieldReport<'a> {
    label: String,
    source: &'a str,
}

/// Row inputs and generated source shared by one step-field comparison.
struct FieldContext<'a> {
    headers: &'a [String],
    cells: &'a [String],
    source: &'a str,
}

/// Generate unique non-empty headers from the shared header alphabet.
fn unique_headers_strategy() -> impl Strategy<Value = Vec<String>> {
    prop::collection::vec(header_strategy(), 1..4).prop_map(|headers| {
        let mut unique = Vec::new();
        for header in headers {
            if !unique.contains(&header) {
                unique.push(header);
            }
        }
        unique
    })
}

/// Generate one non-whitespace template piece for authored outline text.
fn template_piece_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("<a>".to_owned()),
        Just("<b>".to_owned()),
        Just("<ab>".to_owned()),
        Just("<c>".to_owned()),
        Just("x".to_owned()),
        Just("é".to_owned()),
        Just("<undeclared>".to_owned()),
        Just("<a>>".to_owned()),
        Just("<a><b></a></b>".to_owned()),
        Just("<item><a></item>".to_owned()),
    ]
}

/// Generate a non-empty template without surrounding whitespace.
fn trimmed_template_strategy() -> impl Strategy<Value = String> {
    prop::collection::vec(template_piece_strategy(), 1..5).prop_map(|pieces| pieces.join(" "))
}

/// Generate a step whose table rows are aligned later to the header width.
fn step_strategy() -> impl Strategy<Value = StepSpec> {
    (
        trimmed_template_strategy(),
        prop::option::of(trimmed_template_strategy()),
        prop::option::of(prop::collection::vec(
            prop::collection::vec(trimmed_template_strategy(), 1..3),
            1..3,
        )),
    )
}

/// Generate a row whose first cell is non-empty so aligned rows yield cases.
fn non_empty_row_strategy() -> impl Strategy<Value = Vec<String>> {
    prop::collection::vec(cell_strategy(), 1..3).prop_map(|mut cells| {
        if let Some(first) = cells.first_mut()
            && first.is_empty()
        {
            *first = "v".to_owned();
        }
        cells
    })
}

/// Append one pipe-delimited table row.
fn write_table_row(text: &mut String, indent: &str, cells: &[String]) {
    use std::fmt::Write as _;

    let _ = write!(text, "{indent}|");
    for cell in cells {
        let _ = write!(text, " {cell} |");
    }
    let _ = writeln!(text);
}

/// Append an optional `DocString` block for one step.
fn write_docstring(text: &mut String, docstring: Option<&str>) {
    use std::fmt::Write as _;

    if let Some(docstring) = docstring {
        let _ = writeln!(text, "      \"\"\"");
        let _ = writeln!(text, "      {docstring}");
        let _ = writeln!(text, "      \"\"\"");
    }
}

/// Append every row of one step's data table.
fn write_table(text: &mut String, rows: &[Vec<String>]) {
    for row in rows {
        write_table_row(text, "      ", row);
    }
}

/// Append one authored step with its optional `DocString` or data table.
fn write_step(text: &mut String, step: &StepSpec) {
    use std::fmt::Write as _;

    let (step_text, docstring, table) = step;
    let _ = writeln!(text, "    Given {step_text}");
    write_docstring(text, docstring.as_deref());
    if let Some(rows) = table {
        write_table(text, rows);
    }
}

/// Append one tagged Examples block with its header and data rows.
fn write_examples(text: &mut String, headers: &[String], block: &TaggedRows<'_>) {
    use std::fmt::Write as _;

    let _ = writeln!(text, "    {}", block.tag);
    let _ = writeln!(text, "    Examples: {}", block.name);
    write_table_row(text, "      ", headers);
    for row in block.rows {
        write_table_row(text, "      ", row);
    }
}

/// Build a feature with one dropped and one kept tagged Examples block.
fn feature_source(case: &OutlineCase<'_>) -> String {
    use std::fmt::Write as _;

    let mut text = String::from("Feature: filtered fields\n");
    let _ = writeln!(text, "  Scenario Outline: {}", case.title);
    for step in case.steps {
        write_step(&mut text, step);
    }
    for (name, tag, rows) in [
        ("dropped", "@drop", case.dropped_rows),
        ("kept", "@keep", case.kept_rows),
    ] {
        write_examples(&mut text, case.headers, &TaggedRows { name, tag, rows });
    }
    text
}

/// Collect every string literal in `tokens`, in source order.
fn string_literals(tokens: TokenStream2) -> Vec<String> {
    let mut literals = Vec::new();
    collect_literals(tokens, &mut literals);
    literals
}

/// Walk a token stream and decode its string literals.
fn collect_literals(tokens: TokenStream2, out: &mut Vec<String>) {
    for tree in tokens {
        match tree {
            proc_macro2::TokenTree::Group(group) => collect_literals(group.stream(), out),
            proc_macro2::TokenTree::Literal(literal) => {
                let stream = TokenStream2::from(proc_macro2::TokenTree::Literal(literal));
                if let Ok(text) = syn::parse2::<syn::LitStr>(stream) {
                    out.push(text.value());
                }
            }
            _ => {}
        }
    }
}

/// Assert one literal list equals the oracle and keeps the same byte lengths.
fn assert_literals(
    rendered: &[String],
    expected: &[String],
    report: &FieldReport<'_>,
) -> Result<(), TestCaseError> {
    prop_assert_eq!(
        rendered,
        expected,
        "{} mismatch:\n{}",
        report.label,
        report.source,
    );
    for (actual, oracle) in rendered.iter().zip(expected) {
        prop_assert_eq!(
            actual.len(),
            oracle.len(),
            "{} byte count mismatch:\n{}",
            report.label,
            report.source,
        );
    }
    Ok(())
}

/// Compare one row's rendered step tokens with the independent interpreter.
fn assert_processed_fields(
    processed: &ProcessedStepTokens,
    steps: &[ParsedStep],
    context: &FieldContext<'_>,
) -> Result<(), TestCaseError> {
    prop_assert_eq!(processed.values.len(), steps.len(), "one value per step");
    prop_assert_eq!(
        processed.docstrings.len(),
        steps.len(),
        "one docstring per step"
    );
    prop_assert_eq!(processed.tables.len(), steps.len(), "one table per step");
    let rendered = steps
        .iter()
        .zip(&processed.values)
        .zip(&processed.docstrings)
        .zip(&processed.tables);
    for (index, (((step, value), docstring), table)) in rendered.enumerate() {
        let label = format!("step {}", index + 1);
        let expected_text = naive_render(&step.text, context.headers, context.cells);
        assert_literals(
            &string_literals(value.clone()),
            std::slice::from_ref(&expected_text),
            &FieldReport {
                label: format!("{label} text"),
                source: context.source,
            },
        )?;
        let expected_docstring: Vec<String> = step
            .docstring
            .iter()
            .map(|content| naive_render(content, context.headers, context.cells))
            .collect();
        assert_literals(
            &string_literals(docstring.clone()),
            &expected_docstring,
            &FieldReport {
                label: format!("{label} docstring"),
                source: context.source,
            },
        )?;
        let expected_table: Vec<String> = step
            .table
            .iter()
            .flat_map(|rows| rows.iter())
            .flatten()
            .map(|cell| naive_render(cell, context.headers, context.cells))
            .collect();
        assert_literals(
            &string_literals(table.clone()),
            &expected_table,
            &FieldReport {
                label: format!("{label} table"),
                source: context.source,
            },
        )?;
    }
    Ok(())
}

proptest! {
    /// After tag filtering, every field of the surviving block renders the
    /// surviving row's values and emits the oracle's byte length.
    #[test]
    fn filtered_outline_fields_match_oracle_and_byte_counts(
        headers in unique_headers_strategy(),
        title in trimmed_template_strategy(),
        steps in prop::collection::vec(step_strategy(), 1..3),
        dropped_raw in prop::collection::vec(non_empty_row_strategy(), 1..3),
        kept_raw in prop::collection::vec(non_empty_row_strategy(), 1..3),
    ) {
        let width = headers.len();
        let align_rows = |rows: &[Vec<String>]| -> Vec<Vec<String>> {
            rows.iter().map(|row| aligned_row(row, width)).collect()
        };
        let dropped = align_rows(&dropped_raw);
        let kept = align_rows(&kept_raw);
        let aligned_steps: Vec<StepSpec> = steps
            .into_iter()
            .map(|(text, docstring, table)| {
                let table = table.map(|rows| align_rows(&rows));
                (text, docstring, table)
            })
            .collect();
        let case = OutlineCase {
            headers: &headers,
            title: &title,
            steps: &aligned_steps,
            dropped_rows: &dropped,
            kept_rows: &kept,
        };
        let source = feature_source(&case);
        let feature = Feature::parse(&source, GherkinEnv::default()).map_err(|error| {
            TestCaseError::fail(format!("generated feature must parse: {error}\n{source}"))
        })?;
        let mut data = extract_scenario_steps(&feature, Some(0)).map_err(|tokens| {
            TestCaseError::fail(format!("scenario extraction failed: {tokens}\n{source}"))
        })?;
        let Ok(expression) = TagExpression::parse("@keep") else {
            panic!("the literal @keep tag expression must parse");
        };
        prop_assert!(
            data.filter_by_tags(&expression),
            "the kept block must survive filtering:\n{}",
            source
        );
        let examples = data
            .examples
            .as_ref()
            .ok_or_else(|| TestCaseError::fail("outline must keep its examples"))?;
        prop_assert_eq!(examples.blocks.len(), 1, "only the kept block survives");
        let block = examples
            .blocks
            .first()
            .ok_or_else(|| TestCaseError::fail("kept block must exist"))?;
        prop_assert_eq!(block.ordinal, 1, "the kept block keeps its source ordinal");
        prop_assert!(block.tags.iter().any(|tag| tag == "@keep"));
        prop_assert!(!block.tags.iter().any(|tag| tag == "@drop"));
        let mut plan = SubstitutionPlan::for_block(block);
        let mut case_rows = 0_usize;
        for (index, row) in block.rows.iter().enumerate() {
            prop_assert_eq!(row.ordinal(), index, "row ordinal survives filtering");
            let Some((_name, cells)) = row.as_case() else {
                continue;
            };
            case_rows += 1;
            let expected_title = naive_render(&title, &block.headers, cells);
            prop_assert_eq!(
                row.display_name(),
                expected_title.as_str(),
                "title mismatch:\n{}",
                source
            );
            prop_assert_eq!(
                row.display_name().len(),
                expected_title.len(),
                "title byte count mismatch:\n{}",
                source
            );
            let processed = process_outline_steps(&data.steps, &mut plan, cells, index + 2)
                .map_err(|tokens| {
                    TestCaseError::fail(format!("step rendering failed: {tokens}\n{source}"))
                })?;
            let context = FieldContext {
                headers: &block.headers,
                cells,
                source: &source,
            };
            assert_processed_fields(&processed, &data.steps, &context)?;
        }
        prop_assert_eq!(case_rows, kept.len(), "every kept row renders one case");
    }
}
