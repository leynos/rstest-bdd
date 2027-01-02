//! Property tests for compact Examples row alignment.
//!
//! Generated Examples blocks vary row counts, empty rows and tag filters; the
//! case index, display name, case attributes, substituted steps, step sources
//! and example pairs must all select the same retained row.

use proc_macro2::Span;
use proptest::prelude::*;
use quote::quote;

use super::tests::{Block, block, extract, scenario_with};
use crate::{
    StepKeyword,
    codegen::scenario::{generate_indexed_case_attrs, process_outline_steps},
    parsing::{
        examples::{ExampleTable, format_example_pairs},
        feature::{ParsedStep, StepSource},
        outline_substitution::SubstitutionPlan,
    },
};

/// One generated Examples row as `(label, value)` cells.
type GeneratedRow = (String, String);

/// One generated Examples block as its tags and data rows.
type GeneratedBlock = (Vec<String>, Vec<GeneratedRow>);

/// Generate one Examples row, including deliberate all-empty rows.
fn generated_row_strategy() -> impl Strategy<Value = GeneratedRow> {
    prop_oneof![
        Just((String::new(), String::new())),
        (any::<String>(), any::<String>()),
    ]
}

/// Generate block tags from the finite tag vocabulary used by the filter.
fn generated_tag_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("@keep".to_owned()),
        Just("@drop".to_owned()),
        Just("@other".to_owned()),
    ]
}

/// Generate one Examples block's tags and data rows.
fn generated_block_strategy() -> impl Strategy<Value = GeneratedBlock> {
    (
        proptest::collection::vec(generated_tag_strategy(), 0..3),
        proptest::collection::vec(generated_row_strategy(), 0..5),
    )
}

/// Generate a list of Examples blocks.
fn generated_blocks_strategy() -> impl Strategy<Value = Vec<GeneratedBlock>> {
    proptest::collection::vec(generated_block_strategy(), 1..4)
}

/// Generate an optional tag filter.
fn tag_filter_strategy() -> impl Strategy<Value = Option<String>> {
    prop_oneof![
        Just(None),
        Just(Some("@keep".to_owned())),
        Just(Some("@drop".to_owned())),
        Just(Some("@other".to_owned())),
    ]
}

/// One row the table is expected to retain after filtering.
#[derive(Debug)]
struct RetainedRow {
    label: String,
    value: String,
    tags: Vec<String>,
}

/// Build an Examples table from generated blocks, applying an optional filter.
fn build_generated_table(blocks: &[GeneratedBlock], filter: Option<&str>) -> ExampleTable {
    let block_tags: Vec<Vec<String>> = blocks.iter().map(|(tags, _)| tags.clone()).collect();
    let block_rows: Vec<Vec<Vec<String>>> = blocks
        .iter()
        .map(|(_, rows)| {
            let mut table_rows = vec![vec!["label".to_owned(), "value".to_owned()]];
            table_rows.extend(
                rows.iter()
                    .map(|(label, value)| vec![label.clone(), value.clone()]),
            );
            table_rows
        })
        .collect();
    let borrowed_rows: Vec<Vec<Vec<&str>>> = block_rows
        .iter()
        .map(|rows| {
            rows.iter()
                .map(|row| row.iter().map(String::as_str).collect())
                .collect()
        })
        .collect();
    let row_refs: Vec<Vec<&[&str]>> = borrowed_rows
        .iter()
        .map(|rows| rows.iter().map(Vec::as_slice).collect())
        .collect();
    let tag_refs: Vec<Vec<&str>> = block_tags
        .iter()
        .map(|tags| tags.iter().map(String::as_str).collect())
        .collect();
    let examples: Vec<gherkin::Examples> = row_refs
        .iter()
        .zip(&tag_refs)
        .map(|(rows, tags)| {
            block(&Block {
                name: Some("generated"),
                tags,
                rows,
            })
        })
        .collect();
    let mut scenario = scenario_with(examples);
    scenario.name = "outline <label>/<value>".to_owned();
    let mut table = extract(&scenario);
    if let Some(tag) = filter {
        table.retain_rows_by_tags(|row_tags| row_tags.iter().any(|candidate| candidate == tag));
    }
    table
}

/// Compute the non-empty rows expected to survive extraction and filtering.
fn expected_retained_rows(blocks: &[GeneratedBlock], filter: Option<&str>) -> Vec<RetainedRow> {
    let all_rows: Vec<RetainedRow> = blocks
        .iter()
        .flat_map(|(tags, rows)| {
            let normalized_tags = crate::parsing::tags::merge_tag_sets(&[], tags);
            rows.iter().map(move |(label, value)| RetainedRow {
                label: label.clone(),
                value: value.clone(),
                tags: normalized_tags.clone(),
            })
        })
        .collect();
    let filter_matches_any = filter.is_some_and(|tag| {
        all_rows
            .iter()
            .any(|row| row.tags.iter().any(|candidate| candidate == tag))
    });
    all_rows
        .into_iter()
        .filter(|row| {
            let has_values = !row.label.is_empty() || !row.value.is_empty();
            let kept_by_filter = match filter {
                Some(tag) if filter_matches_any => {
                    row.tags.iter().any(|candidate| candidate == tag)
                }
                _ => true,
            };
            has_values && kept_by_filter
        })
        .collect()
}

/// Assert the generated case attributes use compact indices for retained rows.
fn assert_indexed_case_attrs(
    table: &ExampleTable,
    retained: &[RetainedRow],
) -> Result<(), TestCaseError> {
    let columns = table
        .blocks
        .first()
        .map_or_else(Vec::new, |block| block.headers.clone());
    let attrs = generate_indexed_case_attrs(table, &columns).map_err(|error| {
        TestCaseError::fail(format!("case attributes should generate: {error}"))
    })?;
    prop_assert_eq!(
        attrs.len(),
        retained.len(),
        "every retained row must emit exactly one indexed case attribute"
    );
    for (index, attr) in attrs.iter().enumerate() {
        let rendered = attr.to_string();
        let marker = format!("({index}usize");
        prop_assert!(
            rendered.contains(&marker),
            "case attribute {} must carry compact index {}: {}",
            index,
            index,
            rendered
        );
    }
    Ok(())
}

/// Assert a retained row's steps, sources and example pairs describe that row.
fn assert_row_payload(
    table: &ExampleTable,
    index: usize,
    row: &RetainedRow,
) -> Result<(), TestCaseError> {
    let step = ParsedStep {
        keyword: StepKeyword::When,
        source: StepSource {
            keyword: "And".to_owned(),
            line: Some(7),
        },
        text: "row <label> and <value>".to_owned(),
        docstring: None,
        table: None,
        #[cfg(feature = "compile-time-validation")]
        span: Span::call_site(),
    };
    let Some((block, block_row)) = table.cases_with_headers().nth(index) else {
        return Err(TestCaseError::fail(format!(
            "case {index} should resolve to an Examples block"
        )));
    };
    let local_row = block
        .rows
        .iter()
        .position(|candidate| std::ptr::eq(candidate, block_row))
        .map_or(2, |position| position + 2);
    let cells = vec![row.label.clone(), row.value.clone()];
    let mut plan = SubstitutionPlan::for_block(block);
    let processed =
        process_outline_steps(std::slice::from_ref(&step), &mut plan, &cells, local_row)
            .map_err(|error| TestCaseError::fail(format!("case {index} should render: {error}")))?;
    let expected_text = format!("row {} and {}", row.label, row.value);
    let expected_value = syn::LitStr::new(&expected_text, Span::call_site());
    prop_assert_eq!(
        processed.values.first().map(ToString::to_string),
        Some(quote! { #expected_value }.to_string()),
        "case {} must execute substituted text built from its own row",
        index
    );
    let keyword_lit = syn::LitStr::new("And", Span::call_site());
    prop_assert_eq!(
        processed.step_sources.first().map(ToString::to_string),
        Some(quote! { (#keyword_lit, #expected_value) }.to_string()),
        "case {} source pair must carry the authored keyword and the same executed text",
        index
    );
    let expected_pairs = format!("label = {:?}, value = {:?}", row.label, row.value);
    prop_assert_eq!(
        format_example_pairs(&block.headers, &cells),
        expected_pairs,
        "case {} example pairs must describe the same row",
        index
    );
    Ok(())
}

proptest! {
    /// Case indices, display names, indexed attributes, substituted steps,
    /// diagnostic sources and example pairs all select the same retained row.
    #[test]
    fn retained_row_payloads_stay_aligned(
        blocks in generated_blocks_strategy(),
        filter in tag_filter_strategy(),
    ) {
        let table = build_generated_table(&blocks, filter.as_deref());
        let expected = expected_retained_rows(&blocks, filter.as_deref());
        let headers = vec!["label".to_owned(), "value".to_owned()];
        for block in &table.blocks {
            prop_assert_eq!(
                &block.headers,
                &headers,
                "generated headers must match on every block"
            );
        }
        let named: Vec<(Vec<String>, Vec<String>, String)> = table
            .cases_with_names()
            .map(|(cells, tags, display_name)| {
                (cells.to_vec(), tags.to_vec(), display_name.to_owned())
            })
            .collect();
        let cases: Vec<(Vec<String>, Vec<String>)> = table
            .cases()
            .map(|(cells, tags)| (cells.to_vec(), tags.to_vec()))
            .collect();
        prop_assert_eq!(
            named.len(),
            expected.len(),
            "retained rows must produce exactly one named case each"
        );
        prop_assert_eq!(
            cases,
            named
                .iter()
                .map(|(cells, tags, _)| (cells.clone(), tags.clone()))
                .collect::<Vec<_>>(),
            "cases() and cases_with_names() must share one compact sequence"
        );
        for (index, (row, (cells, tags, display_name))) in
            expected.iter().zip(&named).enumerate()
        {
            let expected_cells = vec![row.label.clone(), row.value.clone()];
            prop_assert_eq!(cells, &expected_cells, "case {} cells", index);
            prop_assert_eq!(tags, &row.tags, "case {} tags", index);
            let expected_name = format!("outline {}/{}", row.label, row.value);
            prop_assert_eq!(display_name, &expected_name, "case {} display name", index);
            assert_row_payload(&table, index, row)?;
        }
        assert_indexed_case_attrs(&table, &expected)?;
    }
}
