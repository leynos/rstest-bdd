//! Regression tests for background and nested-case indexing.
//!
//! Each case asserts both the indexed order and the one-based source line of
//! every step. A duplicate traversal double-counts a step; a dropped traversal
//! removes one; a mis-scoped background gives an outline the wrong background
//! index list. Name-based deduplication would collapse the two rules whose
//! scenarios share a display name, which the span assertions reject.

use std::path::PathBuf;

use super::index_feature_source;
use crate::indexing::FeatureFileIndex;

/// Index one feature source, failing with the parser or scanner error.
fn index(source: &str) -> FeatureFileIndex {
    match index_feature_source(PathBuf::from("background.feature"), source) {
        Ok(index) => index,
        Err(error) => panic!("feature source should index: {error}"),
    }
}

/// Return the one-based line containing `byte`.
fn line_of(index: &FeatureFileIndex, byte: usize) -> usize {
    let Some(prefix) = index.source.get(..byte) else {
        panic!("byte offset {byte} is outside the indexed source");
    };
    prefix.bytes().filter(|byte| *byte == b'\n').count() + 1
}

/// Return the source line of the unique step whose text matches.
fn step_line(index: &FeatureFileIndex, text: &str) -> usize {
    let Some(step) = index.steps.iter().find(|step| step.text == text) else {
        panic!("step `{text}` should be indexed exactly once");
    };
    line_of(index, step.span.start)
}

const MIXED: &str = concat!(
    "Feature: ledgers\n",
    "  Background:\n",
    "    Given the journal contains \"feature\"\n",
    "\n",
    "  Scenario: feature control\n",
    "    Then the journal contains exactly \"feature\"\n",
    "\n",
    "  Rule: late payments\n",
    "    Background:\n",
    "      Given I append \"late-rule\" to the journal\n",
    "\n",
    "    Scenario: rule case\n",
    "      Then the journal contains exactly \"feature,late-rule\"\n",
    "\n",
    "    Scenario Outline: rule outline\n",
    "      When I append \"<row>\" to the journal\n",
    "      Then the journal contains exactly \"feature,late-rule,<row>\"\n",
    "\n",
    "      Examples:\n",
    "        | row   |\n",
    "        | first |\n",
    "\n",
    "  Rule: early payments\n",
    "    Background:\n",
    "      Given I append \"early-rule\" to the journal\n",
    "\n",
    "    Scenario: rule case\n",
    "      Then the journal contains exactly \"feature,early-rule\"\n",
);

#[test]
fn indexes_each_background_and_nested_case_once_at_its_own_line() {
    let index = index(MIXED);
    let texts: Vec<&str> = index.steps.iter().map(|step| step.text.as_str()).collect();
    assert_eq!(
        texts,
        vec![
            "the journal contains \"feature\"",
            "the journal contains exactly \"feature\"",
            "I append \"late-rule\" to the journal",
            "the journal contains exactly \"feature,late-rule\"",
            "I append \"<row>\" to the journal",
            "the journal contains exactly \"feature,late-rule,<row>\"",
            "I append \"early-rule\" to the journal",
            "the journal contains exactly \"feature,early-rule\"",
        ],
        "every background and nested step must be indexed once in source order",
    );
    let expected_lines = [
        ("the journal contains \"feature\"", 3),
        ("the journal contains exactly \"feature\"", 6),
        ("I append \"late-rule\" to the journal", 10),
        ("the journal contains exactly \"feature,late-rule\"", 13),
        ("I append \"<row>\" to the journal", 16),
        (
            "the journal contains exactly \"feature,late-rule,<row>\"",
            17,
        ),
        ("I append \"early-rule\" to the journal", 25),
        ("the journal contains exactly \"feature,early-rule\"", 28),
    ];
    for (text, expected_line) in expected_lines {
        assert_eq!(
            step_line(&index, text),
            expected_line,
            "step `{text}` must be indexed at its own source line",
        );
    }
}

#[test]
fn outline_background_indices_stay_scoped_to_the_owning_rule() {
    let index = index(MIXED);
    assert_eq!(
        index.scenario_outlines.len(),
        1,
        "only the late rule owns an outline",
    );
    let outline = index
        .scenario_outlines
        .first()
        .expect("the late rule outline should be indexed");
    assert_eq!(outline.name, "rule outline", "the outline keeps its title");
    assert_eq!(
        outline.step_indices,
        vec![4, 5],
        "the outline's own steps start after both backgrounds",
    );
    assert_eq!(
        outline.background_step_indices,
        vec![0, 2],
        "the outline must see the feature background and its own rule background only",
    );
}

const DUPLICATE_NAMES: &str = concat!(
    "Feature: duplicated\n",
    "  Background:\n",
    "    Given the feature background ran\n",
    "\n",
    "  Rule: late payments\n",
    "    Background:\n",
    "      Given the late rule background ran\n",
    "\n",
    "    Scenario: shared name\n",
    "      Then the late rule case ran\n",
    "\n",
    "    Scenario Outline: shared outline\n",
    "      Then the late outline ran with <value>\n",
    "      Examples:\n",
    "        | late |\n",
    "        | one  |\n",
    "\n",
    "  Rule: early payments\n",
    "    Background:\n",
    "      Given the early rule background ran\n",
    "\n",
    "    Scenario: shared name\n",
    "      Then the early rule case ran\n",
    "\n",
    "    Scenario Outline: shared outline\n",
    "      Then the early outline ran with <value>\n",
    "      Examples:\n",
    "        | early |\n",
    "        | two   |\n",
);

#[test]
fn duplicate_display_names_keep_their_own_rule_spans_and_backgrounds() {
    let index = index(DUPLICATE_NAMES);
    assert_eq!(
        index.scenario_outlines.len(),
        2,
        "both rules' identically named outlines must be indexed",
    );

    let late_outline = index
        .scenario_outlines
        .first()
        .expect("the late outline should be first");
    let early_outline = index
        .scenario_outlines
        .get(1)
        .expect("the early outline should be second");
    assert_eq!(
        (late_outline.name.as_str(), early_outline.name.as_str()),
        ("shared outline", "shared outline"),
        "the two outlines intentionally share a display name",
    );
    assert_eq!(
        (
            line_of(&index, late_outline.span.start),
            line_of(&index, early_outline.span.start),
        ),
        (12, 25),
        "each outline span must start at its own declaration",
    );
    assert_eq!(
        late_outline.background_step_indices,
        vec![0, 1],
        "the late outline must not inherit the early rule background",
    );
    assert_eq!(
        early_outline.background_step_indices,
        vec![0, 4],
        "the early outline must not inherit the late rule background",
    );
    assert_eq!(
        late_outline.step_indices,
        vec![3],
        "the late outline owns only its own step",
    );
    assert_eq!(
        early_outline.step_indices,
        vec![6],
        "the early outline owns only its own step",
    );

    let columns: Vec<&str> = index
        .example_columns
        .iter()
        .map(|column| column.name.as_str())
        .collect();
    assert_eq!(
        columns,
        vec!["late", "early"],
        "each rule outline's Examples header must be indexed exactly once",
    );
    let lines: Vec<usize> = index
        .example_columns
        .iter()
        .map(|column| line_of(&index, column.span.start))
        .collect();
    assert_eq!(
        lines,
        vec![15, 28],
        "each Examples header span must cover its own source line",
    );
}

const RULE_ONLY: &str = concat!(
    "Feature: rule only\n",
    "  Rule: late payments\n",
    "    Background:\n",
    "      Given the late rule background ran\n",
    "\n",
    "    Scenario Outline: rule only outline\n",
    "      Then the rule only step ran with <value>\n",
    "      Examples:\n",
    "        | value |\n",
    "        | one   |\n",
);

#[test]
fn rule_only_feature_without_a_feature_background_indexes_once() {
    let index = index(RULE_ONLY);
    let texts: Vec<&str> = index.steps.iter().map(|step| step.text.as_str()).collect();
    assert_eq!(
        texts,
        vec![
            "the late rule background ran",
            "the rule only step ran with <value>",
        ],
        "a rule-only feature indexes its rule background and outline step once",
    );
    assert_eq!(
        index.scenario_outlines.len(),
        1,
        "the rule-only outline must be indexed",
    );
    let outline = index
        .scenario_outlines
        .first()
        .expect("the rule-only outline should be indexed");
    assert_eq!(
        outline.background_step_indices,
        vec![0],
        "with no feature background the outline sees only the rule background",
    );
    assert_eq!(
        outline.step_indices,
        vec![1],
        "the outline's own step follows the rule background",
    );
}

const EMPTY_BACKGROUNDS: &str = concat!(
    "Feature: empty backgrounds\n",
    "  Background:\n",
    "\n",
    "  Scenario: Empty feature background control\n",
    "    Then the journal is empty\n",
    "\n",
    "  Rule: Empty rule background\n",
    "    Background:\n",
    "\n",
    "    Scenario: Empty rule background case\n",
    "      When I append \"scenario\" to the journal\n",
    "      Then the journal contains exactly \"scenario\"\n",
);

#[test]
fn empty_background_blocks_contribute_no_indexed_steps() {
    let index = index(EMPTY_BACKGROUNDS);
    assert_eq!(
        index.steps.len(),
        3,
        "empty feature and rule backgrounds must not produce placeholder steps",
    );
    assert_eq!(
        step_line(&index, "the journal is empty"),
        5,
        "the feature-level control keeps its own source line",
    );
    assert_eq!(
        step_line(&index, "I append \"scenario\" to the journal"),
        11,
        "the rule-owned step follows the empty rule background directly",
    );
    assert_eq!(
        step_line(&index, "the journal contains exactly \"scenario\""),
        12,
        "the rule-owned assertion keeps its own source line",
    );
    assert!(
        index.scenario_outlines.is_empty(),
        "a regular scenario is not an outline",
    );
}
