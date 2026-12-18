//! Tag and label extraction tests for block-local Examples.
//!
//! These assert that tags and case labels stay attached to the row's own
//! block: labels are allocated across blocks in source order, and tag
//! filtering retains or drops whole blocks without renaming a survivor.

use super::{Block, block, extract, labels, row_tags, scenario_with};
use crate::parsing::{examples::BlockRow, tags::TagExpression};

#[test]
fn rule_tags_merge_into_examples_row_tags() {
    let source = concat!(
        "@feature\n",
        "Feature: tags\n",
        "  @rule\n",
        "  Rule: late\n",
        "    @scenario\n",
        "    Scenario Outline: outline\n",
        "      Given a step <value>\n",
        "      @examples\n",
        "      Examples:\n",
        "        | value |\n",
        "        | one   |\n",
    );
    let feature = gherkin::Feature::parse(source, gherkin::GherkinEnv::default())
        .expect("tag fixture should parse");
    let data = crate::parsing::feature::extract_scenario_steps(&feature, Some(0))
        .expect("rule outline should extract");
    let examples = data.examples.expect("rule outline should carry examples");
    let row_tags = row_tags(&examples);
    assert_eq!(
        row_tags,
        vec![vec![
            "@feature".to_owned(),
            "@rule".to_owned(),
            "@scenario".to_owned(),
            "@examples".to_owned(),
        ]],
        "row tags must merge feature, rule, scenario, and Examples tags in order",
    );
}

#[test]
fn labels_retained_rows_across_blocks_and_skips_empty_rows() {
    let scenario = scenario_with(vec![
        block(&Block {
            name: Some("Alpha"),
            tags: &[],
            rows: &[&["label"], &["basic"], &[""], &["pro"]],
        }),
        block(&Block {
            name: Some("Repeated"),
            tags: &["@slow"],
            rows: &[&["label"], &["same"]],
        }),
        block(&Block {
            name: Some("Repeated"),
            tags: &["@fast"],
            rows: &[&["label"], &["same"]],
        }),
    ]);

    let table = extract(&scenario);

    assert_eq!(
        labels(&table),
        [
            Some("alpha_basic"),
            None,
            Some("alpha_pro"),
            Some("repeated_same"),
            Some("repeated_same_2"),
        ],
        "labels should be allocated in source order and skip all-empty rows",
    );
}

#[test]
fn tag_filter_keeps_the_surviving_rows_label() {
    let scenario = scenario_with(vec![
        block(&Block {
            name: Some("Repeated"),
            tags: &["@slow"],
            rows: &[&["label"], &["same"]],
        }),
        block(&Block {
            name: Some("Repeated"),
            tags: &["@fast"],
            rows: &[&["label"], &["same"]],
        }),
    ]);
    let mut table = extract(&scenario);
    let filter = TagExpression::parse("@fast").expect("tag expression should parse");

    assert!(
        table.retain_rows_by_tags(|tags| filter.evaluate(tags.iter().map(String::as_str))),
        "the @fast row should be retained",
    );
    assert_eq!(
        labels(&table),
        [Some("repeated_same_2")],
        "filtering must not rename the surviving row",
    );
}

#[test]
fn tag_filter_preserves_the_table_when_nothing_matches() {
    let scenario = scenario_with(vec![block(&Block {
        name: Some("Only"),
        tags: &["@fast"],
        rows: &[&["label"], &["same"]],
    })]);
    let mut table = extract(&scenario);
    assert!(
        !table.retain_rows_by_tags(|_| false),
        "a no-match filter should report failure",
    );
    assert_eq!(
        labels(&table),
        [Some("only_same")],
        "a no-match filter must leave the table untouched for diagnostics",
    );
}

#[test]
fn tag_filter_preserves_original_block_and_row_ordinals() {
    let scenario = scenario_with(vec![
        block(&Block {
            name: Some("Dropped"),
            tags: &["@slow"],
            rows: &[&["label"], &["slow-row"]],
        }),
        block(&Block {
            name: Some("Kept"),
            tags: &["@fast"],
            rows: &[&["label"], &["first"], &[""], &["third"]],
        }),
    ]);
    let mut table = extract(&scenario);
    let filter = TagExpression::parse("@fast").expect("tag expression should parse");

    assert!(
        table.retain_rows_by_tags(|tags| filter.evaluate(tags.iter().map(String::as_str))),
        "the @fast block should survive filtering",
    );
    let block = table
        .blocks
        .first()
        .expect("the surviving block should remain in the table");
    assert_eq!(
        block.ordinal, 1,
        "a surviving block must keep its original source ordinal",
    );
    assert_eq!(
        block.tags,
        vec!["@fast".to_owned()],
        "a surviving block must keep only its own tags after filtering",
    );
    let ordinals: Vec<usize> = block.rows.iter().map(BlockRow::ordinal).collect();
    assert_eq!(
        ordinals,
        vec![0, 1, 2],
        "rows must keep their ordinals within the original block, including empty rows",
    );
    assert_eq!(
        labels(&table),
        [Some("kept_first"), None, Some("kept_third")],
        "original row identity must travel with the surviving labels",
    );
}
