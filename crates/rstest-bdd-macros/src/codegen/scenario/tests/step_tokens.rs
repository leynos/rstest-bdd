//! Pinning tests for the shared step-to-token builder.
//!
//! `process_steps` (regular scenarios) and `process_outline_steps`
//! (scenario outlines) must agree on the token shape of a step's value,
//! docstring, and data table. These tests fix that shape so the two paths
//! cannot drift while the literal construction is shared.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use super::{ParsedStep, blank, process_steps};
use crate::{
    codegen::scenario::helpers::{process_outline_steps, process_step_lines},
    parsing::{
        examples::{ExampleBlock, single_block_table},
        outline_substitution::SubstitutionPlan,
    },
};

/// Build a one-block Examples fixture over `headers`.
fn block_for(headers: &[&str]) -> ExampleBlock { single_block_table(headers, &[]).blocks.remove(0) }

/// Render outline steps through the shared plan, panicking on failure.
fn outline_steps(
    steps: &[ParsedStep],
    block: &ExampleBlock,
    cells: &[&str],
) -> crate::codegen::scenario::helpers::ProcessedStepTokens {
    let cell_values: Vec<String> = cells.iter().map(|cell| (*cell).to_owned()).collect();
    let mut plan = SubstitutionPlan::for_block(block);
    let Ok(processed) = process_outline_steps(steps, &mut plan, &cell_values, 2) else {
        panic!("outline steps should render");
    };
    processed
}

/// Build a step with the supplied content, keeping the shared blank defaults.
fn step_with_content(
    text: &str,
    docstring: Option<&str>,
    table: Option<Vec<Vec<String>>>,
) -> ParsedStep {
    ParsedStep {
        text: text.to_owned(),
        docstring: docstring.map(str::to_owned),
        table,
        ..blank()
    }
}

/// Compare two token streams through the same deterministic rendering.
fn assert_tokens(actual: &TokenStream2, expected: &TokenStream2, context: &str) {
    assert_eq!(
        actual.to_string(),
        expected.to_string(),
        "unexpected token shape: {context}"
    );
}

/// Assert two token slices render to the same sequence.
fn assert_same_tokens(actual: &[TokenStream2], expected: &[TokenStream2], context: &str) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "unexpected token count: {context}"
    );
    let actual_rendered: Vec<String> = actual.iter().map(TokenStream2::to_string).collect();
    let expected_rendered: Vec<String> = expected.iter().map(TokenStream2::to_string).collect();
    assert_eq!(
        actual_rendered, expected_rendered,
        "unexpected token sequence: {context}"
    );
}

#[test]
fn substituted_step_populates_value_docstring_and_table_tokens() {
    let step = step_with_content(
        "I have <count> <item>",
        Some("subtotal: <count>"),
        Some(vec![vec!["<item>".to_owned(), "<count>".to_owned()]]),
    );
    let block = block_for(&["count", "item"]);
    let processed = outline_steps(&[step], &block, &["5", "apples"]);

    assert_eq!(
        processed.keyword_tokens.len(),
        1,
        "a one-step scenario yields one keyword"
    );
    let value = processed
        .values
        .first()
        .expect("one value token for one step");
    let docstring = processed
        .docstrings
        .first()
        .expect("one docstring token for one step");
    let table = processed
        .tables
        .first()
        .expect("one table token for one step");
    assert_tokens(
        value,
        &quote! { "I have 5 apples" },
        "value tokens carry the substituted step text",
    );
    assert_tokens(
        docstring,
        &quote! { Some("subtotal: 5") },
        "docstring tokens carry the substituted docstring",
    );
    assert_tokens(
        table,
        &quote! { Some(&[&["apples", "5"] as &[&str]] as &[&[&str]]) },
        "table tokens carry the substituted cells",
    );
}

#[test]
fn placeholder_free_steps_share_tokens_across_both_processors() {
    let step = step_with_content(
        "I have apples",
        Some("note: apples"),
        Some(vec![vec!["apples".to_owned(), "5".to_owned()]]),
    );
    let block = block_for(&["count", "item"]);
    let plain = process_steps(std::slice::from_ref(&step));
    let substituted = outline_steps(&[step], &block, &["5", "apples"]);

    assert_eq!(
        plain.keyword_tokens.len(),
        1,
        "a placeholder-free step yields one keyword token"
    );
    assert_same_tokens(
        &plain.keyword_tokens,
        &substituted.keyword_tokens,
        "a placeholder-free step keeps its keyword through substitution",
    );
    assert_same_tokens(
        &plain.values,
        &substituted.values,
        "a placeholder-free step keeps its value tokens through substitution",
    );
    assert_same_tokens(
        &plain.docstrings,
        &substituted.docstrings,
        "a placeholder-free step keeps its docstring tokens through substitution",
    );
    assert_same_tokens(
        &plain.tables,
        &substituted.tables,
        "a placeholder-free step keeps its table tokens through substitution",
    );
}

#[test]
fn step_lines_render_present_and_absent_positions() {
    let tokens = process_step_lines(&[Some(5), None, Some(9)]);
    let rendered: Vec<String> = tokens.iter().map(TokenStream2::to_string).collect();
    assert_eq!(
        rendered,
        vec!["Some (5)", "None", "Some (9)"],
        "each line must render as its own optional integer literal",
    );
}

#[test]
fn undeclared_angle_bracket_text_survives_substitution() {
    let step = step_with_content(
        "I send <message><item><label></item></message>",
        Some("<message><item><label></item></message>"),
        Some(vec![vec!["<message>".to_owned(), "<label>".to_owned()]]),
    );
    let block = block_for(&["label"]);
    let processed = outline_steps(&[step], &block, &["apples"]);
    let (values, docstrings, tables) =
        (&processed.values, &processed.docstrings, &processed.tables);

    let value = values.first().expect("one value token for one step");
    assert_tokens(
        value,
        &quote! { "I send <message><item>apples</item></message>" },
        "undeclared tags stay literal while the declared reference is substituted",
    );
    let docstring = docstrings
        .first()
        .expect("one docstring token for one step");
    assert_tokens(
        docstring,
        &quote! { Some("<message><item>apples</item></message>") },
        "docstring tags stay literal while the declared reference is substituted",
    );
    let table = tables.first().expect("one table token for one step");
    assert_tokens(
        table,
        &quote! { Some(&[&["<message>", "apples"] as &[&str]] as &[&[&str]]) },
        "table cells preserve undeclared tags and substitute declared references",
    );
}

#[test]
fn repeated_references_substitute_each_occurrence() {
    let step = step_with_content("<label> and <message><label>", None, None);
    let block = block_for(&["label"]);
    let processed = outline_steps(&[step], &block, &["x"]);

    let value = processed
        .values
        .first()
        .expect("one value token for one step");
    assert_tokens(
        value,
        &quote! { "x and <message>x" },
        "every occurrence of a declared reference should be substituted",
    );
}

#[test]
fn substituted_values_are_never_rescanned() {
    let step = step_with_content("<first> <second>", None, None);
    let block = block_for(&["first", "second"]);
    let processed = outline_steps(&[step], &block, &["<second>", "x"]);

    let value = processed
        .values
        .first()
        .expect("one value token for one step");
    assert_tokens(
        value,
        &quote! { "<second> x" },
        "a value that looks like a later reference stays verbatim",
    );
}

#[test]
fn diagnostic_sources_carry_authored_keywords_and_substituted_text() {
    let mut first = step_with_content("I have <count> items", None, None);
    first.source = crate::parsing::feature::StepSource {
        keyword: "And".to_owned(),
        line: Some(7),
    };
    let mut second = step_with_content("I have <count> apples", None, None);
    second.source = crate::parsing::feature::StepSource {
        keyword: "*".to_owned(),
        line: Some(8),
    };
    let block = block_for(&["count"]);
    let processed = outline_steps(&[first, second], &block, &["5"]);

    let mut rendered = processed.step_sources.iter().map(TokenStream2::to_string);
    assert_eq!(
        rendered.next().as_deref(),
        Some("(\"And\" , \"I have 5 items\")"),
        "the first source pair must keep the authored keyword and executed text",
    );
    assert_eq!(
        rendered.next().as_deref(),
        Some("(\"*\" , \"I have 5 apples\")"),
        "the second source pair must keep the authored keyword and executed text",
    );
    assert_eq!(
        rendered.next(),
        None,
        "every step must produce exactly one source pair",
    );
}

#[test]
fn outline_width_failure_names_the_failing_step_field() {
    let mut block = block_for(&["count", "item"]);
    block.line = 1;
    let cases = [
        (
            step_with_content("I have <item>", None, None),
            "step 1 text in Examples block 1 (line 1), row 2",
        ),
        (
            step_with_content("plain step", Some("subtotal: <item>"), None),
            "step 1 DocString in Examples block 1 (line 1), row 2",
        ),
        (
            step_with_content(
                "plain step",
                None,
                Some(vec![vec!["plain".to_owned(), "<item>".to_owned()]]),
            ),
            "step 1 table cell (row 1, column 2) in Examples block 1 (line 1), row 2",
        ),
    ];
    for (step, expected_field) in cases {
        let mut plan = SubstitutionPlan::for_block(&block);
        let cell_values = vec!["5".to_owned()];
        let Err(tokens) = process_outline_steps(&[step], &mut plan, &cell_values, 2) else {
            panic!("a row missing a referenced column must not render: {expected_field}");
        };
        let message = tokens.to_string();
        assert!(
            message.contains(expected_field),
            "the width diagnostic must name `{expected_field}`: {message}",
        );
    }
}

#[test]
fn diagnostic_sources_fall_back_to_the_semantic_keyword_for_synthetic_steps() {
    let step = step_with_content("a synthetic step", None, None);

    let processed = process_steps(&[step]);

    let rendered = processed.step_sources.first().map(TokenStream2::to_string);
    assert_eq!(
        rendered.as_deref(),
        Some("(\"Given\" , \"a synthetic step\")"),
        "a step without authored source data must still name its semantic keyword",
    );
}
