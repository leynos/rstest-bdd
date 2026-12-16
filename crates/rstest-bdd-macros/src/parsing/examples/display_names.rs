//! Display-name tests for Scenario Outline extraction.
//!
//! A Gherkin outline renders its title against every Examples row, so
//! extraction stores one rendered name per row. These tests pin that rendering
//! for repeated placeholders, Unicode, empty cells, multiple blocks, and an
//! unknown title column.

use super::{
    super::ExampleTable,
    Block,
    Title,
    block,
    examples,
    extract,
    scenario_named,
    scenario_with,
};

/// Rendered scenario display names, in table order.
fn display_names(table: &ExampleTable) -> Vec<&str> {
    table
        .blocks
        .iter()
        .flat_map(|block| block.rows.iter().map(super::super::BlockRow::display_name))
        .collect()
}

#[test]
fn renders_the_title_for_each_examples_row() {
    let scenario = scenario_named(
        &Title("Accept the <plan> plan"),
        vec![examples(&[&["plan"], &["basic"], &["pro"]])],
    );

    assert_eq!(
        display_names(&extract(&scenario)),
        ["Accept the basic plan", "Accept the pro plan"],
        "each row must substitute its own value into the declaration title",
    );
}

#[test]
fn renders_repeated_placeholders_and_unicode() {
    let mut scenario = scenario_with(vec![examples(&[&["salle", "plan"], &["Étoile", "pro"]])]);
    scenario.name = "Réserver <salle> pour <salle>, « <plan> » !".to_owned();

    assert_eq!(
        display_names(&extract(&scenario)),
        ["Réserver Étoile pour Étoile, « pro » !"],
        "repeated placeholders and Unicode values must render verbatim",
    );
}

#[test]
fn renders_an_empty_cell_as_empty_text() {
    let mut scenario = scenario_with(vec![examples(&[&["plan"], &[""]])]);
    scenario.name = "Accept the <plan> plan".to_owned();

    assert_eq!(
        display_names(&extract(&scenario)),
        ["Accept the  plan"],
        "an empty cell substitutes empty text, matching step policy",
    );
}

#[test]
fn a_placeholder_shaped_cell_value_is_not_rendered_again() {
    let mut scenario = scenario_with(vec![examples(&[&["plan", "note"], &["pro", "<plan>"]])]);
    scenario.name = "Accept the <plan> (<note>)".to_owned();

    assert_eq!(
        display_names(&extract(&scenario)),
        ["Accept the pro (<plan>)"],
        "a cell value that looks like a placeholder must be copied once, \
         not substituted again",
    );
}

#[test]
fn renders_each_block_against_its_own_rows() {
    let mut scenario = scenario_with(vec![
        block(&Block {
            name: None,
            tags: &["@fast"],
            rows: &[&["plan"], &["basic"]],
        }),
        block(&Block {
            name: None,
            tags: &["@slow"],
            rows: &[&["plan"], &["pro"]],
        }),
    ]);
    scenario.name = "Accept the <plan> plan".to_owned();

    let table = extract(&scenario);

    assert_eq!(
        display_names(&table),
        ["Accept the basic plan", "Accept the pro plan"],
        "a later Examples block keeps its own rendered title",
    );
}

#[test]
fn an_undeclared_angle_bracket_token_stays_literal() {
    let scenario = scenario_named(
        &Title("Accept the <missing> plan"),
        vec![examples(&[&["plan"], &["pro"]])],
    );

    // Undeclared angle-bracket text is content, not a placeholder, so it
    // survives verbatim. The block declares `plan` but the title references
    // only `missing`, so nothing is substituted.
    let table = extract(&scenario);

    assert_eq!(
        display_names(&table),
        ["Accept the <missing> plan"],
        "an undeclared token must stay literal in the rendered title",
    );
}

#[test]
fn a_title_with_no_declared_reference_renders_unchanged() {
    let scenario = scenario_named(
        &Title("Accept every plan"),
        vec![examples(&[&["plan"], &["basic"], &["pro"]])],
    );

    assert_eq!(
        display_names(&extract(&scenario)),
        ["Accept every plan", "Accept every plan"],
        "a title without placeholders is the same for every row",
    );
}
