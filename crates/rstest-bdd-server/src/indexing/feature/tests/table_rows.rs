//! Span coverage for Examples tables with parser-permitted layout.
//!
//! The pinned parser accepts blank and comment lines between table rows, and
//! escaped pipes inside cells. These tests pin exact data-row spans so a
//! comment pipe cannot extend a row and a skipped line cannot drop a row.

use super::*;
use crate::indexing::IndexedExamplesTable;

#[test]
fn data_row_spans_skip_blank_and_comment_lines() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("layout.feature");
    let feature = concat!(
        "Feature: examples layout\n",
        "  Scenario Outline: laid out rows\n",
        "    Given a value <value>\n",
        "    Examples:\n",
        "      | value |\n",
        "      | one   |\n",
        "      # explanation | with pipe\n",
        "\n",
        "      | two   |\n",
    );
    let index = index_feature(&path, feature);
    let examples = first_examples_table(&index);

    let spans = examples.data_row_spans(index.source());
    assert_eq!(
        spans,
        expected_row_spans(index.source(), &["| one   |", "| two   |"]),
        "blank and comment lines must not drop later rows",
    );
    let texts: Vec<&str> = spans.iter().map(|span| source_at(&index, *span)).collect();
    assert_eq!(
        texts,
        vec!["| one   |", "| two   |"],
        "a comment pipe must not extend the row before it",
    );
}

#[test]
fn data_row_spans_ignore_escaped_pipes() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("escaped.feature");
    let feature = concat!(
        "Feature: examples layout\n",
        "  Scenario Outline: escaped rows\n",
        "    Given a value <value>\n",
        "    Examples:\n",
        "      | value  |\n",
        "      | a \\| b |\n",
    );
    let index = index_feature(&path, feature);
    let examples = first_examples_table(&index);

    let column = examples.columns.first().expect("header column");
    assert_eq!(
        column.name, "value",
        "the only header column must be the parsed placeholder",
    );
    assert_eq!(
        source_at(&index, column.span),
        "value",
        "the header span must cover only the cell content",
    );

    let spans = examples.data_row_spans(index.source());
    assert_eq!(
        spans,
        expected_row_spans(index.source(), &[r"| a \| b |"]),
        "an escaped pipe must stay inside the row span",
    );
    let span = spans.first().expect("one data row");
    assert_eq!(
        source_at(&index, *span),
        r"| a \| b |",
        "the span must cover the whole row including the escaped pipe",
    );
}

#[test]
fn data_row_spans_cover_truncated_extra_cells() {
    let dir = TempDir::new().expect("temp dir");
    let path = dir.path().join("extra.feature");
    let feature = concat!(
        "Feature: examples layout\n",
        "  Scenario Outline: extra cells\n",
        "    Given a value <value>\n",
        "    Examples:\n",
        "      | value |\n",
        "      | one   | extra |\n",
    );
    let index = index_feature(&path, feature);
    let examples = first_examples_table(&index);

    let spans = examples.data_row_spans(index.source());
    assert_eq!(
        spans,
        expected_row_spans(index.source(), &["| one   | extra |"]),
        "the span must cover the full source row, not the truncated parsed row",
    );
    let span = spans.first().expect("one data row");
    assert_eq!(
        source_at(&index, *span),
        "| one   | extra |",
        "extra cells must remain inside the row span",
    );
}

/// The single Examples table of the indexed feature's first outline.
fn first_examples_table(index: &FeatureFileIndex) -> &IndexedExamplesTable {
    let Some(outline) = index.scenario_outlines.first() else {
        panic!("the fixture must index one scenario outline");
    };
    let Some(examples) = outline.examples.first() else {
        panic!("the outline must index one Examples table");
    };
    examples
}
