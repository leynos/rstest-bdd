//! Entry-point property tests for Scenario Outline case-name allocation.
//!
//! `extract_examples` is the production entry point that turns Examples blocks
//! into labelled [`super::OutlineRow`] records. These properties generate
//! blocks with keyword, numeric, non-ASCII and colliding first cells, then
//! compare the complete emitted label sequence against a slow first-free oracle
//! that implements the documented outline rules independently. A second
//! property checks that tag filtering never renames a surviving row.

use std::collections::HashSet;

use gherkin::Examples;
use proptest::prelude::*;

use super::{
    extract_examples,
    tests::{Block, block, scenario_with},
};
use crate::{
    parsing::tags::TagExpression,
    utils::ident::{is_rust_keyword, sanitize_ident},
};

/// One generated Examples row: its first cell.
type GeneratedRow = String;

/// One generated Examples block: its name, tags, and rows.
type GeneratedBlock = (Option<String>, Vec<String>, Vec<GeneratedRow>);

/// A slow first-free allocator whose search restarts at suffix `2` each call.
#[derive(Default)]
struct FirstFreeOracle {
    /// Names handed out so far.
    used: HashSet<String>,
}

impl FirstFreeOracle {
    /// Allocate the first free row label for `raw`, applying the outline rules.
    fn allocate(&mut self, raw: &str) -> String {
        if self.used.insert(raw.to_owned()) {
            return raw.to_owned();
        }
        let stem = raw.trim_end_matches('_');
        let mut suffix = 2usize;
        loop {
            let candidate = format!("{stem}_{suffix}");
            if self.used.insert(candidate.clone()) {
                return candidate;
            }
            suffix += 1;
        }
    }
}

/// Derive a row label from the Examples block name and first cell using the
/// documented sanitization, numeric-prefix and keyword rules independently.
fn oracle_label(block_name: Option<&str>, first_cell: &str) -> String {
    let raw = block_name.map_or_else(
        || first_cell.to_owned(),
        |prefix| format!("{prefix} {first_cell}"),
    );
    let sanitized = sanitize_ident(&raw);
    let trimmed = sanitized.trim_start_matches('_');
    if trimmed.is_empty() {
        return "row".to_owned();
    }
    if trimmed.starts_with(|c: char| c.is_ascii_digit()) {
        return format!("v_{trimmed}");
    }
    if is_rust_keyword(trimmed) || trimmed == "gen" {
        return format!("{trimmed}_");
    }
    trimmed.to_owned()
}

/// Generate one first cell that exercises keywords, suffixes and non-ASCII.
fn cell_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        Just(String::new()),
        Just("same".to_owned()),
        Just("same_2".to_owned()),
        Just("same_3".to_owned()),
        Just("type".to_owned()),
        Just("gen".to_owned()),
        Just("5".to_owned()),
        Just("Alice".to_owned()),
        Just("a-b c!".to_owned()),
        Just("🙈".to_owned()),
        "[a-z0-9_]{0,4}".prop_map(|text| text),
    ]
}

/// Generate one optional Examples block name.
fn block_name_strategy() -> impl Strategy<Value = Option<String>> {
    prop_oneof![
        Just(None),
        Just(Some("Block".to_owned())),
        Just(Some("Edge cases".to_owned())),
        Just(Some("type".to_owned())),
        Just(Some("Repeated".to_owned())),
    ]
}

/// Generate one Examples block with tags and rows.
fn block_strategy() -> impl Strategy<Value = GeneratedBlock> {
    (
        block_name_strategy(),
        proptest::collection::vec(
            prop_oneof![Just("@keep".to_owned()), Just("@drop".to_owned())],
            0..3,
        ),
        proptest::collection::vec(cell_strategy(), 0..6),
    )
}

/// Generate a non-empty list of Examples blocks.
fn blocks_strategy() -> impl Strategy<Value = Vec<GeneratedBlock>> {
    proptest::collection::vec(block_strategy(), 1..4)
}

/// Build an outline scenario from generated blocks.
fn build_scenario(blocks: &[GeneratedBlock]) -> gherkin::Scenario {
    let built_rows: Vec<Vec<Vec<String>>> = blocks
        .iter()
        .map(|(_, _, rows)| {
            let mut table_rows = vec![vec!["label".to_owned(), "value".to_owned()]];
            table_rows.extend(rows.iter().map(|cell| vec![cell.clone(), String::new()]));
            table_rows
        })
        .collect();
    let borrowed_rows: Vec<Vec<Vec<&str>>> = built_rows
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
    let tag_refs: Vec<Vec<&str>> = blocks
        .iter()
        .map(|(_, tags, _)| tags.iter().map(String::as_str).collect())
        .collect();
    let examples: Vec<Examples> = blocks
        .iter()
        .zip(&row_refs)
        .zip(&tag_refs)
        .map(|(((name, ..), rows), tags)| {
            block(&Block {
                name: name.as_deref(),
                tags,
                rows,
            })
        })
        .collect();
    scenario_with(examples)
}

/// The labels the oracle expects, with `None` for all-empty rows.
fn expected_labels(blocks: &[GeneratedBlock]) -> Vec<Option<String>> {
    let mut allocator = FirstFreeOracle::default();
    let mut labels = Vec::new();
    for (name, _, rows) in blocks {
        for cell in rows {
            if cell.is_empty() {
                labels.push(None);
                continue;
            }
            let label = oracle_label(name.as_deref(), cell);
            labels.push(Some(allocator.allocate(&label)));
        }
    }
    labels
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Extraction matches the independent first-free oracle on every row,
    /// including keyword stems, numeric suffixes and repeated raw inputs.
    #[test]
    fn extraction_matches_the_slow_first_free_oracle(
        blocks in blocks_strategy(),
    ) {
        let scenario = build_scenario(&blocks);
        let table = extract_examples(&scenario, &[])
            .expect("valid generated rows must extract")
            .expect("an outline scenario always has a table");
        let actual: Vec<Option<String>> = table
            .rows
            .iter()
            .map(|row| row.as_case().map(|(label, _)| label.to_owned()))
            .collect();
        prop_assert_eq!(
            actual.clone(),
            expected_labels(&blocks),
            "extracted labels must match the slow first-free oracle",
        );
        let mut seen = HashSet::new();
        for label in actual.into_iter().flatten() {
            prop_assert!(seen.insert(label.clone()), "duplicate label {:?}", label);
        }
    }

    /// Tag filtering keeps every surviving row's original label and leaves a
    /// no-match table untouched.
    #[test]
    fn filtering_never_renames_surviving_rows(
        blocks in blocks_strategy(),
        filter in prop_oneof![Just("@keep".to_owned()), Just("@drop".to_owned())],
    ) {
        let scenario = build_scenario(&blocks);
        let table = extract_examples(&scenario, &[])
            .expect("valid generated rows must extract")
            .expect("an outline scenario always has a table");
        let before: Vec<Option<String>> = table
            .rows
            .iter()
            .map(|row| row.as_case().map(|(label, _)| label.to_owned()))
            .collect();
        let expr = TagExpression::parse(&filter).expect("filter is a valid tag expression");
        let mut filtered = table.clone();
        let retained = filtered.retain_rows_by_tags(|tags| {
            expr.evaluate(tags.iter().map(String::as_str))
        });
        let after: Vec<Option<String>> = filtered
            .rows
            .iter()
            .map(|row| row.as_case().map(|(label, _)| label.to_owned()))
            .collect();
        let expects_match = table
            .rows
            .iter()
            .any(|row| expr.evaluate(row.tags().iter().map(String::as_str)));
        prop_assert_eq!(
            retained,
            expects_match,
            "retain_rows_by_tags must report whether any row matched",
        );
        if retained {
            let surviving: Vec<Option<String>> = table
                .rows
                .iter()
                .filter(|row| expr.evaluate(row.tags().iter().map(String::as_str)))
                .map(|row| row.as_case().map(|(label, _)| label.to_owned()))
                .collect();
            prop_assert_eq!(
                after,
                surviving,
                "surviving rows must keep the labels allocated before filtering",
            );
        } else {
            prop_assert_eq!(
                after,
                before,
                "a filter matching no row must leave the table unchanged",
            );
        }
    }
}
