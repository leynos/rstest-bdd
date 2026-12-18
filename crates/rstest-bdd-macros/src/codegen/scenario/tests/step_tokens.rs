//! Pinning tests for the shared step-to-token builder.
//!
//! `process_steps` (regular scenarios) and `process_steps_substituted`
//! (scenario outlines) must agree on the token shape of a step's value,
//! docstring, and data table. These tests fix that shape so the two paths
//! cannot drift while the literal construction is shared.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use super::{ParsedStep, blank, process_steps};
use crate::codegen::scenario::{
    domain::{ExampleHeaders, ExampleRow},
    helpers::{process_step_lines, process_steps_substituted},
};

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

#[test]
fn substituted_step_populates_value_docstring_and_table_tokens() {
    let step = step_with_content(
        "I have <count> <item>",
        Some("subtotal: <count>"),
        Some(vec![vec!["<item>".to_owned(), "<count>".to_owned()]]),
    );
    let headers = ExampleHeaders::new(vec!["count".to_owned(), "item".to_owned()]);
    let row = ExampleRow::new(vec!["5".to_owned(), "apples".to_owned()]);

    let processed = process_steps_substituted(&[step], &headers, &row);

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
    let headers = ExampleHeaders::new(vec!["count".to_owned(), "item".to_owned()]);
    let row = ExampleRow::new(vec!["5".to_owned(), "apples".to_owned()]);

    let plain = process_steps(std::slice::from_ref(&step));
    let substituted = process_steps_substituted(&[step], &headers, &row);
    let (plain_keywords, plain_values, plain_docstrings, plain_tables) = (
        &plain.keyword_tokens,
        &plain.values,
        &plain.docstrings,
        &plain.tables,
    );
    let (sub_keywords, sub_values, sub_docstrings, sub_tables) = (
        &substituted.keyword_tokens,
        &substituted.values,
        &substituted.docstrings,
        &substituted.tables,
    );

    assert_eq!(
        plain_keywords.len(),
        sub_keywords.len(),
        "both paths emit one keyword per step"
    );
    assert_eq!(
        plain_keywords
            .iter()
            .map(TokenStream2::to_string)
            .collect::<Vec<_>>(),
        sub_keywords
            .iter()
            .map(TokenStream2::to_string)
            .collect::<Vec<_>>(),
        "a placeholder-free step keeps its keyword through substitution"
    );
    assert_eq!(
        plain_values
            .iter()
            .map(TokenStream2::to_string)
            .collect::<Vec<_>>(),
        sub_values
            .iter()
            .map(TokenStream2::to_string)
            .collect::<Vec<_>>(),
        "a placeholder-free step keeps its value tokens through substitution"
    );
    assert_eq!(
        plain_docstrings
            .iter()
            .map(TokenStream2::to_string)
            .collect::<Vec<_>>(),
        sub_docstrings
            .iter()
            .map(TokenStream2::to_string)
            .collect::<Vec<_>>(),
        "a placeholder-free step keeps its docstring tokens through substitution"
    );
    assert_eq!(
        plain_tables
            .iter()
            .map(TokenStream2::to_string)
            .collect::<Vec<_>>(),
        sub_tables
            .iter()
            .map(TokenStream2::to_string)
            .collect::<Vec<_>>(),
        "a placeholder-free step keeps its table tokens through substitution"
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
    let headers = ExampleHeaders::new(vec!["label".to_owned()]);
    let row = ExampleRow::new(vec!["apples".to_owned()]);

    let processed = process_steps_substituted(&[step], &headers, &row);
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
    let headers = ExampleHeaders::new(vec!["label".to_owned()]);
    let row = ExampleRow::new(vec!["x".to_owned()]);

    let processed = process_steps_substituted(&[step], &headers, &row);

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
    let headers = ExampleHeaders::new(vec!["first".to_owned(), "second".to_owned()]);
    let row = ExampleRow::new(vec!["<second>".to_owned(), "x".to_owned()]);

    let processed = process_steps_substituted(&[step], &headers, &row);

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
    let headers = ExampleHeaders::new(vec!["count".to_owned()]);
    let row = ExampleRow::new(vec!["5".to_owned()]);

    let processed = process_steps_substituted(&[first, second], &headers, &row);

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
