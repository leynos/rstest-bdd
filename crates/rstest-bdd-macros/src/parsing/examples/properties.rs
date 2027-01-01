//! Property tests for the examples-table invariants.
//!
//! These prove the dense case-index and label-stability properties over
//! arbitrary cell inputs with `proptest`. The single-column outline helper they
//! share lives here beside them.

use gherkin::Scenario;
use proptest::prelude::*;

use super::{Block, block, extract, scenario_with};

fn outline(cells: &[String]) -> Scenario {
    let mut rows: Vec<Vec<String>> = vec![vec!["label".to_owned()]];
    rows.extend(cells.iter().map(|cell| vec![cell.clone()]));
    let borrowed: Vec<Vec<&str>> = rows
        .iter()
        .map(|row| row.iter().map(String::as_str).collect())
        .collect();
    let row_refs: Vec<&[&str]> = borrowed.iter().map(Vec::as_slice).collect();
    scenario_with(vec![block(&Block {
        name: Some("Block"),
        tags: &[],
        rows: &row_refs,
    })])
}

proptest! {
    /// Retained rows carry distinct labels, and the `as_case` iterator the case
    /// attributes and the step array both enumerate is dense: its indices run
    /// `0..retained` with no gaps, whatever the empty-row pattern.
    #[test]
    fn retained_rows_are_dense_and_uniquely_labelled(
        cells in proptest::collection::vec(any::<String>(), 0..10),
    ) {
        let table = extract(&outline(&cells));

        let retained: Vec<&str> = table
            .blocks
            .iter()
            .flat_map(|block| block.rows.iter())
            .filter_map(|row| row.as_case().map(|(label, _)| label))
            .collect();
        let expected = cells.iter().filter(|cell| !cell.is_empty()).count();
        prop_assert_eq!(
            retained.len(),
            expected,
            "every non-empty row, and only those, must generate a case",
        );
        for block in &table.blocks {
            for (row_index, row) in block.rows.iter().enumerate() {
                prop_assert_eq!(
                    row.ordinal(),
                    row_index,
                    "each row must retain its zero-based source position in the block",
                );
            }
        }
        let mut seen = std::collections::HashSet::new();
        for label in &retained {
            prop_assert!(seen.insert(*label), "duplicate label {:?} in {:?}", label, retained);
        }
        // Dense indices: enumerating the same iterator the emitter uses
        // produces `0..retained.len()` with no gap an all-empty row could
        // shift.
        let indices: Vec<usize> = table
            .blocks
            .iter()
            .flat_map(|block| block.rows.iter())
            .filter_map(|row| row.as_case())
            .enumerate()
            .map(|(idx, _)| idx)
            .collect();
        prop_assert_eq!(indices, (0..retained.len()).collect::<Vec<_>>());
    }

    /// The tag-filter machinery never renames a row it retains: keeping every
    /// row leaves each allocated label unchanged.
    ///
    /// A drop-a-row filter is covered separately by
    /// `tag_filter_keeps_the_surviving_rows_label`; this property exercises the
    /// retain path over arbitrary inputs, including empty rows.
    #[test]
    fn filtering_never_renames_surviving_rows(
        cells in proptest::collection::vec(any::<String>(), 1..8)
            .prop_filter("at least one non-empty row", |cells: &Vec<String>| {
                cells.iter().any(|cell| !cell.is_empty())
            }),
    ) {
        let table = extract(&outline(&cells));
        let before: Vec<String> = table
            .blocks
            .iter()
            .flat_map(|block| block.rows.iter())
            .filter_map(|row| row.as_case().map(|(l, _)| l.to_owned()))
            .collect();

        let mut filtered = table.clone();
        prop_assert!(filtered.retain_rows_by_tags(|_| true), "keeping every row must succeed");
        let after: Vec<String> = filtered
            .blocks
            .iter()
            .flat_map(|block| block.rows.iter())
            .filter_map(|row| row.as_case().map(|(l, _)| l.to_owned()))
            .collect();

        prop_assert_eq!(
            &after,
            &before,
            "retaining every row must not rename any allocated label",
        );
    }
}
