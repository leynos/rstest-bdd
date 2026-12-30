//! Unit tests for binding Rust parameters to block-local headers.

use rstest::rstest;

use super::process_scenario_outline_examples;
use crate::parsing::examples::{BlockRow, ExampleBlock, ExampleTable};

fn block(ordinal: usize, headers: &[&str], rows: &[&[&str]]) -> ExampleBlock {
    ExampleBlock {
        headers: headers.iter().map(|header| (*header).to_owned()).collect(),
        rows: rows
            .iter()
            .enumerate()
            .map(|(row_ordinal, values)| {
                let cells: Vec<String> = values.iter().map(|value| (*value).to_owned()).collect();
                BlockRow::new(
                    cells,
                    Some(format!("r{row_ordinal}")),
                    String::new(),
                    row_ordinal,
                )
            })
            .collect(),
        tags: Vec::new(),
        ordinal,
        line: ordinal + 5,
        name: None,
    }
}

fn table(blocks: Vec<ExampleBlock>) -> ExampleTable { ExampleTable { blocks } }

/// Two blocks that declare the shared columns in opposite orders, with the
/// second block adding a column only it uses.
///
/// This is the shape that a table-wide header model could not represent, so
/// the cases built on it exercise reordering and block-specific columns at
/// once.
fn reordered_blocks() -> ExampleTable {
    table(vec![
        block(0, &["item", "count"], &[&["apples", "2"]]),
        block(1, &["count", "item", "note"], &[&["3", "pears", "bulk"]]),
    ])
}

fn error_message(sig: &mut syn::Signature, examples: &ExampleTable) -> String {
    match process_scenario_outline_examples(sig, Some(examples)) {
        Ok(()) => panic!("expected parameter validation to fail"),
        Err(err) => err.to_string(),
    }
}

/// Validate `sig` against `examples`, asserting the rejection names the
/// offending binding.
fn assert_rejected(mut sig: syn::Signature, examples: &ExampleTable, expected: &str) {
    let message = error_message(&mut sig, examples);
    assert!(
        message.contains(expected),
        "diagnostic should contain {expected:?}: {message}"
    );
}

fn case_count(sig: &syn::Signature) -> usize {
    sig.inputs
        .iter()
        .filter(|arg| {
            matches!(arg, syn::FnArg::Typed(pat_ty) if pat_ty
                .attrs
                .iter()
                .any(|attr| attr.path().is_ident("case")))
        })
        .count()
}

/// Names of parameters carrying a `#[case]` marker, in signature order.
fn case_params(sig: &syn::Signature) -> Vec<String> {
    sig.inputs
        .iter()
        .filter_map(|arg| {
            let syn::FnArg::Typed(pat_ty) = arg else {
                return None;
            };
            let has_case = pat_ty.attrs.iter().any(|attr| attr.path().is_ident("case"));
            let syn::Pat::Ident(ident) = &*pat_ty.pat else {
                return None;
            };
            has_case.then(|| ident.ident.to_string())
        })
        .collect()
}

#[test]
fn an_empty_table_requires_no_parameters() {
    let mut sig: syn::Signature = syn::parse_quote!(fn empty_examples());
    let examples = ExampleTable { blocks: Vec::new() };

    let result = process_scenario_outline_examples(&mut sig, Some(&examples));

    assert!(
        result.is_ok(),
        "a table with no surviving rows must not require case parameters",
    );
    assert!(
        sig.inputs.is_empty(),
        "no case parameter should be added for an empty table",
    );
}

#[test]
fn binds_reordered_and_block_specific_columns_by_name() {
    let mut sig: syn::Signature = syn::parse_quote! { fn receive(count: String, item: String) };
    let examples = reordered_blocks();

    process_scenario_outline_examples(&mut sig, Some(&examples))
        .expect("block-local columns should bind by name");

    assert_eq!(case_count(&sig), 2, "both example parameters are cases");
}

#[test]
fn ignores_block_specific_columns_without_a_parameter() {
    let mut sig: syn::Signature = syn::parse_quote! { fn receive(count: String, item: String) };
    let examples = reordered_blocks();

    process_scenario_outline_examples(&mut sig, Some(&examples))
        .expect("an unused block-specific column must not fail validation");
}

#[test]
fn rejects_parameter_for_a_block_specific_column() {
    let mut sig: syn::Signature =
        syn::parse_quote! { fn receive(count: String, item: String, note: String) };
    let examples = reordered_blocks();

    let message = error_message(&mut sig, &examples);
    assert!(
        message.contains("`note`"),
        "diagnostic should name the offending parameter: {message}"
    );
    assert!(
        message.contains("Examples block 1"),
        "diagnostic should name the block missing the column: {message}"
    );
    assert!(
        message.contains("Available columns there: [item, count]"),
        "diagnostic should list the block's available columns: {message}"
    );
}

#[test]
fn rejects_missing_parameter_for_a_common_column() {
    let mut sig: syn::Signature = syn::parse_quote! { fn receive(count: String) };
    let examples = table(vec![
        block(0, &["item", "count"], &[&["apples", "2"]]),
        block(1, &["count", "item"], &[&["3", "pears"]]),
    ]);

    let message = error_message(&mut sig, &examples);
    assert!(
        message.contains("parameter `item` not found for scenario outline column"),
        "diagnostic should match the uniform-table message: {message}"
    );
}

#[test]
fn rejects_an_explicit_case_parameter_without_a_column() {
    let sig: syn::Signature =
        syn::parse_quote! { fn receive(count: String, #[case] extra: String) };
    let examples = table(vec![block(0, &["count"], &[&["2"]])]);

    assert_rejected(
        sig,
        &examples,
        "`extra` is marked with #[case] but matches no Examples column",
    );
}

#[test]
fn rejects_duplicate_headers_in_an_emitting_block() {
    let mut sig: syn::Signature = syn::parse_quote! { fn receive(count: String) };
    let examples = table(vec![block(0, &["count", "count"], &[&["2", "3"]])]);

    let message = error_message(&mut sig, &examples);
    assert!(
        message.contains("Duplicate Examples header `count`"),
        "diagnostic should name the duplicate header: {message}"
    );
    assert!(
        message.contains("Examples block 1") && message.contains("Columns: [count, count]"),
        "diagnostic should name the failing block and its columns: {message}"
    );
}

#[test]
fn rejects_an_unrequested_block_specific_duplicate_header() {
    let mut sig: syn::Signature = syn::parse_quote! { fn receive(count: String) };
    let examples = table(vec![
        block(0, &["count"], &[&["2"]]),
        block(1, &["count", "note", "note"], &[&["3", "a", "b"]]),
    ]);

    let message = error_message(&mut sig, &examples);
    assert!(
        message.contains("Duplicate Examples header `note`")
            && message.contains("Examples block 2"),
        "an unrequested duplicate in an emitting block must still be rejected: {message}",
    );
}

#[test]
fn ignores_duplicate_headers_in_a_non_emitting_block() {
    let mut sig: syn::Signature = syn::parse_quote! { fn receive(count: String) };
    let definitions = table(vec![
        block(0, &["count", "count"], &[&["2", "3"]]),
        block(1, &["count"], &[&["4"]]),
    ]);
    // Rebuild block 0 as an all-blank block, which generates no case.
    let mut examples = definitions;
    let blank = String::new();
    let Some(first) = examples.blocks.first_mut() else {
        panic!("the fixture should declare at least one Examples block");
    };
    first.rows = vec![BlockRow::new(
        vec![blank.clone(), blank],
        None,
        String::new(),
        0,
    )];

    process_scenario_outline_examples(&mut sig, Some(&examples))
        .expect("a non-emitting block with duplicate headers must not be rejected");
}

#[test]
fn rejects_two_parameters_for_one_column() {
    let sig: syn::Signature = syn::parse_quote! { fn receive(count: String, _count: String) };
    let examples = table(vec![block(0, &["count"], &[&["2"]])]);

    assert_rejected(sig, &examples, "is bound by more than one parameter");
}

#[rstest]
#[case::single_underscore("_count", true)]
#[case::double_underscore("__count", false)]
fn underscore_prefixes_bind_after_one_strip(#[case] param: &str, #[case] expected: bool) {
    let ident = syn::Ident::new(param, proc_macro2::Span::call_site());
    let mut sig: syn::Signature = syn::parse_quote! { fn receive(#ident: String) };
    let examples = table(vec![block(0, &["count"], &[&["2"]])]);

    let result = process_scenario_outline_examples(&mut sig, Some(&examples));
    assert_eq!(
        result.is_ok(),
        expected,
        "parameter {param} binding result did not match the normalized header"
    );
}

#[test]
fn leaves_fixture_parameters_unmarked() {
    let mut sig: syn::Signature = syn::parse_quote! { fn receive(world: World, count: String) };
    let examples = table(vec![block(0, &["count"], &[&["2"]])]);

    process_scenario_outline_examples(&mut sig, Some(&examples))
        .expect("fixture parameters should not fail validation");

    assert_eq!(
        case_params(&sig),
        vec!["count".to_owned()],
        "only the header-bound parameter is a case",
    );
    assert_eq!(
        case_count(&sig),
        1,
        "exactly one parameter must carry the case marker"
    );
}
