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
                BlockRow::new(cells, Some(format!("r{row_ordinal}")), String::new())
            })
            .collect(),
        tags: Vec::new(),
        ordinal,
        line: ordinal + 5,
        name: None,
    }
}

fn table(blocks: Vec<ExampleBlock>) -> ExampleTable { ExampleTable { blocks } }

fn error_message(sig: &mut syn::Signature, examples: &ExampleTable) -> String {
    match process_scenario_outline_examples(sig, Some(examples)) {
        Ok(()) => panic!("expected parameter validation to fail"),
        Err(err) => err.to_string(),
    }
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
    let examples = table(vec![
        block(0, &["item", "count"], &[&["apples", "2"]]),
        block(1, &["count", "item", "note"], &[&["3", "pears", "bulk"]]),
    ]);

    process_scenario_outline_examples(&mut sig, Some(&examples))
        .expect("block-local columns should bind by name");

    assert_eq!(case_count(&sig), 2, "both example parameters are cases");
}

#[test]
fn ignores_block_specific_columns_without_a_parameter() {
    let mut sig: syn::Signature = syn::parse_quote! { fn receive(count: String, item: String) };
    let examples = table(vec![
        block(0, &["item", "count"], &[&["apples", "2"]]),
        block(1, &["count", "item", "note"], &[&["3", "pears", "bulk"]]),
    ]);

    process_scenario_outline_examples(&mut sig, Some(&examples))
        .expect("an unused block-specific column must not fail validation");
}

#[test]
fn rejects_parameter_for_a_block_specific_column() {
    let mut sig: syn::Signature =
        syn::parse_quote! { fn receive(count: String, item: String, note: String) };
    let examples = table(vec![
        block(0, &["item", "count"], &[&["apples", "2"]]),
        block(1, &["count", "item", "note"], &[&["3", "pears", "bulk"]]),
    ]);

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
    let mut sig: syn::Signature =
        syn::parse_quote! { fn receive(count: String, #[case] extra: String) };
    let examples = table(vec![block(0, &["count"], &[&["2"]])]);

    let message = error_message(&mut sig, &examples);
    assert!(
        message.contains("`extra` is marked with #[case] but matches no Examples column"),
        "diagnostic should explain the explicit case marker: {message}"
    );
}

#[test]
fn rejects_ambiguous_duplicate_headers() {
    let mut sig: syn::Signature = syn::parse_quote! { fn receive(count: String) };
    let examples = table(vec![block(0, &["count", "count"], &[&["2", "3"]])]);

    let message = error_message(&mut sig, &examples);
    assert!(
        message.contains("matches multiple Examples columns"),
        "diagnostic should explain the ambiguity: {message}"
    );
}

#[test]
fn rejects_two_parameters_for_one_column() {
    let mut sig: syn::Signature = syn::parse_quote! { fn receive(count: String, _count: String) };
    let examples = table(vec![block(0, &["count"], &[&["2"]])]);

    let message = error_message(&mut sig, &examples);
    assert!(
        message.contains("is bound by more than one parameter"),
        "diagnostic should name the duplicated binding: {message}"
    );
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
        case_count(&sig),
        1,
        "only the header-bound parameter is a case"
    );
}
