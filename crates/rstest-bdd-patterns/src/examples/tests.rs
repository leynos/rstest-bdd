//! Property and unit tests for the escape-aware Examples row scanner.
//!
//! The property tests compare [`scan_row`] against two independent oracles:
//!
//! - a reference scan written directly from the Gherkin grammar, which checks separator positions,
//!   framing and cell spans without sharing any helper with the production scanner; and
//! - the pinned `gherkin` parser, whose reported Examples cell values must equal the slices of the
//!   source row taken at the scanner's cell spans for framed rows the header does not truncate.
//!
//! Generators render logical cells through an independent escaper (only `\\`,
//! `\|`, and `\n` are escapes), optional padding and comments, and LF or CRLF
//! line endings. Mutations delete or add a real separator to produce malformed
//! rows. Any shrunk failure the suite discovers is written to
//! `proptest-regressions/examples/tests.txt` beside the crate manifest.

use gherkin::{Feature, GherkinEnv};
use proptest::prelude::*;

use super::{is_cell_padding, is_escape, logical_width, scan_row, Bounds};

/// One logical cell the generator can render.
#[derive(Debug, Clone)]
struct Cell {
    /// Cell text before escaping.
    text: String,
    /// Whether the cell is surrounded by ASCII padding inside its separator
    /// pair.
    padded: bool,
}

/// One generated table row.
#[derive(Debug, Clone)]
struct Row {
    /// Logical cells in order, before escaping.
    cells: Vec<Cell>,
    /// Whether the row starts with the opening separator.
    has_opening: bool,
    /// Whether the row ends with the closing separator.
    has_closing: bool,
    /// Optional trailing comment text, without its `#`.
    comment: Option<String>,
    /// Whether the row is followed by CRLF rather than LF in the fixture file.
    crlf: bool,
}

/// Characters allowed in generated cell text.
///
/// The set covers the characters Gherkin escaping distinguishes (`\`, `|`,
/// `n`), ASCII padding, multibyte scalars and an empty text, so the empty-cell
/// convention is exercised.
fn cell_text() -> impl Strategy<Value = String> {
    let atom = prop_oneof![
        Just("a".to_owned()),
        Just("b".to_owned()),
        Just(" ".to_owned()),
        Just("\t".to_owned()),
        Just("|".to_owned()),
        Just("\\".to_owned()),
        Just("n".to_owned()),
        Just("é".to_owned()),
        Just("界".to_owned()),
        Just("🚿".to_owned()),
    ];
    prop::collection::vec(atom, 0..6).prop_map(|parts| parts.concat())
}

fn cell() -> impl Strategy<Value = Cell> {
    (cell_text(), any::<bool>()).prop_map(|(text, padded)| Cell { text, padded })
}

fn comment() -> impl Strategy<Value = Option<String>> {
    prop::option::of(prop_oneof![
        Just(" note".to_owned()),
        Just(" note | with pipe".to_owned()),
        Just(String::new()),
        Just(" # nested".to_owned()),
    ])
}

fn row() -> impl Strategy<Value = Row> {
    (
        prop::collection::vec(cell(), 0..5),
        any::<bool>(),
        any::<bool>(),
        comment(),
        any::<bool>(),
    )
        .prop_map(|(cells, has_opening, has_closing, comment, crlf)| Row {
            cells,
            has_opening,
            has_closing,
            comment,
            crlf,
        })
}

/// Three-cell rows that are framed without a comment, so the parser and the
/// scanner can agree on each cell without a truncation or framing difference.
fn clean_three_cell_row() -> impl Strategy<Value = Row> {
    prop::collection::vec(cell(), 3).prop_map(|cells| Row {
        cells,
        has_opening: true,
        has_closing: true,
        comment: None,
        crlf: false,
    })
}

/// Escape one logical cell with Gherkin's escape rules.
///
/// The renderer is independent of the scanner: backslashes, pipes and
/// newlines are the only characters that need escaping, and every backslash
/// is doubled so no bare escape reaches the parser.
fn render_cell(text: &str) -> String {
    let mut rendered = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\\' => rendered.push_str("\\\\"),
            '|' => rendered.push_str("\\|"),
            '\n' => rendered.push_str("\\n"),
            other => rendered.push(other),
        }
    }
    rendered
}

/// Render a generated row without its line ending.
fn render_row(row: &Row) -> String {
    let mut rendered = String::new();
    if row.has_opening {
        rendered.push('|');
    }
    for (index, cell) in row.cells.iter().enumerate() {
        if index > 0 || row.has_opening {
            rendered.push(' ');
        }
        let body = render_cell(&cell.text);
        if cell.padded {
            rendered.push_str("  ");
            rendered.push_str(&body);
            rendered.push_str("\t ");
        } else {
            rendered.push_str(body.as_str());
        }
        if index + 1 < row.cells.len() || row.has_closing {
            rendered.push('|');
        }
    }
    if row.cells.is_empty() && row.has_closing {
        rendered.push('|');
    }
    if let Some(comment) = &row.comment {
        if !rendered.is_empty() && !rendered.ends_with([' ', '\t']) {
            rendered.push(' ');
        }
        rendered.push('#');
        rendered.push_str(comment);
    }
    rendered
}

/// Whether the byte at `index` is a real separator under the reference rule.
///
/// A `|` is real when the run of backslashes immediately before it is even.
/// The check walks left for each pipe, which is quadratic but independent of
/// the scanner's single-pass state machine.
fn is_real_separator(bytes: &[u8], index: usize) -> bool {
    if bytes.get(index) != Some(&b'|') {
        return false;
    }
    let mut cursor = index;
    let mut backslashes = 0usize;
    while cursor > 0 && bytes.get(cursor.saturating_sub(1)) == Some(&b'\\') {
        cursor = cursor.saturating_sub(1);
        backslashes = backslashes.saturating_add(1);
    }
    backslashes.is_multiple_of(2)
}

/// Reference separator offsets for `row`.
fn reference_separators(row: &str) -> Vec<usize> {
    let bytes = row.as_bytes();
    (0..bytes.len())
        .filter(|index| is_real_separator(bytes, *index))
        .collect()
}

/// Reference ASCII-space-and-tab trim of `start..end`.
fn reference_trim(bytes: &[u8], start: usize, end: usize) -> Bounds {
    let mut left = start;
    let mut right = end;
    while left < right && matches!(bytes.get(left), Some(b' ' | b'\t')) {
        left = left.saturating_add(1);
    }
    while right > left && matches!(bytes.get(right.saturating_sub(1)), Some(b' ' | b'\t')) {
        right = right.saturating_sub(1);
    }
    Bounds::new(left, right)
}

/// Reference closing separator index for `row` and its separators.
///
/// The row must open with padding and a separator. It closes at the last
/// separator whose tail, after padding, is empty or starts a `#` comment,
/// because a comment may itself contain unescaped pipes.
fn reference_closing(row: &str, separators: &[usize]) -> Option<usize> {
    let first = *separators.first()?;
    let prefix = row.get(..first)?;
    if !prefix.bytes().all(|byte| matches!(byte, b' ' | b'\t')) {
        return None;
    }
    separators
        .iter()
        .enumerate()
        .rev()
        .find_map(|(position, &index)| {
            let rest = row.get(index.saturating_add(1)..).unwrap_or_default();
            let rest = rest.trim_start_matches([' ', '\t']);
            (rest.is_empty() || rest.starts_with('#')).then_some(position)
        })
        .filter(|&position| position >= 1)
}

/// Reference cell spans up to `closing` inclusive.
fn reference_cell_spans(row: &str, separators: &[usize], closing: usize) -> Vec<Bounds> {
    let bytes = row.as_bytes();
    let mut spans = Vec::new();
    for pair in separators.get(..=closing).unwrap_or_default().windows(2) {
        let [left, right] = *pair else {
            continue;
        };
        if right <= left.saturating_add(1) {
            spans.push(Bounds::new(right, right));
        } else {
            spans.push(reference_trim(bytes, left + 1, right));
        }
    }
    spans
}

/// Compare the scanner with the independent reference on `row`.
fn assert_matches_reference(row: &str) {
    let scan = scan_row(row);
    let separators = reference_separators(row);
    assert_eq!(
        scan.separators(),
        separators.as_slice(),
        "separator offsets disagree with the reference for {row:?}",
    );
    assert_eq!(
        scan.row(),
        row,
        "the scan must retain the scanned row for {row:?}",
    );
    let closing = reference_closing(row, &separators);
    assert_eq!(
        scan.cell_count(),
        closing,
        "cell count disagrees with the reference for {row:?}",
    );
    if let Some(closing) = closing {
        assert_eq!(
            scan.cell_spans(),
            Some(reference_cell_spans(row, &separators, closing)),
            "cell spans disagree with the reference for {row:?}",
        );
    } else {
        assert_eq!(
            scan.cell_spans(),
            None,
            "an unframed row must not report cell spans: {row:?}",
        );
    }
}

/// Build a feature file whose Examples table has three columns and `rows`.
fn feature_with_rows(rows: &[&Row], ending: &str) -> String {
    let mut source = String::from(
        "Feature: generated\n  Scenario Outline: outline\n    Given a value <a>\n    Examples:\n",
    );
    source.push_str("      | a | b | c |\n");
    for row in rows {
        source.push_str("      ");
        source.push_str(&render_row(row));
        source.push_str(ending);
    }
    source
}

/// Decode Gherkin escapes in one raw cell slice.
///
/// Only `\n`, `\|` and `\\` are escapes; any other backslash sequence is
/// left untouched. This mirrors the parser's `escaped_cell_char` rule and is
/// independent of the scanner, which never decodes cell content.
fn decode_cell(raw: &str) -> String {
    let mut decoded = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(character) = chars.next() {
        if character != '\\' {
            decoded.push(character);
            continue;
        }
        match chars.peek() {
            Some('n') => {
                chars.next();
                decoded.push('\n');
            }
            Some('|') => {
                chars.next();
                decoded.push('|');
            }
            Some('\\') => {
                chars.next();
                decoded.push('\\');
            }
            _ => decoded.push(character),
        }
    }
    decoded
}

/// The last parsed Examples row for the outline in `source`.
fn parsed_cells(source: &str) -> Option<Vec<String>> {
    let feature = Feature::parse(source, GherkinEnv::default()).ok()?;
    let table = feature
        .scenarios
        .first()?
        .examples
        .first()?
        .table
        .as_ref()?;
    table.rows.last().cloned()
}

/// A generated row inside a valid table: a framed row of three cells must
/// parse, and its parsed cells must equal the scanner's slices.
fn assert_parser_agrees(row: &Row) {
    let rendered = render_row(row);
    let ending = if row.crlf { "\r\n" } else { "\n" };
    let source = feature_with_rows(&[row], ending);
    let scan = scan_row(&rendered);
    let cells = parsed_cells(&source);
    match (scan.cell_count(), cells.as_deref()) {
        (Some(3), Some([a, b, c])) => {
            let spans = scan.cell_spans().expect("a framed row reports spans");
            let slices: Vec<String> = spans
                .iter()
                .map(|span| {
                    let raw = rendered
                        .get(span.start..span.end)
                        .expect("spans are in range");
                    decode_cell(raw)
                })
                .collect();
            assert_eq!(
                slices,
                vec![a.clone(), b.clone(), c.clone()],
                "scanner cell slices disagree with the parser for {rendered:?}",
            );
        }
        (Some(_), _) => {
            panic!("a three-cell framed row should parse with three cells: {rendered:?}");
        }
        (None, _) => panic!("a framed row must not be unframed: {rendered:?}"),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2048))]

    /// The scanner agrees with the reference on every generated row.
    #[test]
    fn scanner_agrees_with_reference_on_generated_rows(row in row()) {
        assert_matches_reference(&render_row(&row));
    }

    /// The scanner agrees with the reference on arbitrary ASCII mixes of
    /// separators, backslashes, padding and text.
    #[test]
    fn scanner_agrees_with_reference_on_arbitrary_ascii(rawness in "[|\\\\ a\t]*") {
        assert_matches_reference(&rawness);
    }

    /// Prefix truncation of a generated row still agrees with the reference, so
    /// partial rows and rows ending inside a backslash run are covered.
    #[test]
    fn scanner_agrees_with_reference_on_prefixes(row in row(), cut in 0usize..48) {
        let rendered = render_row(&row);
        let limit = cut.min(rendered.len());
        let mut boundary = 0usize;
        for (index, _) in rendered.char_indices() {
            if index <= limit {
                boundary = index;
            }
        }
        let prefix = rendered.get(..boundary).expect("boundary is a char boundary");
        assert_matches_reference(prefix);
    }

    /// Every separator offset lands on a UTF-8 boundary of a multibyte row.
    #[test]
    fn scanner_separator_offsets_are_char_boundaries(row in row()) {
        let rendered = render_row(&row);
        for offset in scan_row(&rendered).separators() {
            prop_assert!(
                rendered.is_char_boundary(*offset),
                "separator offset {} is not a UTF-8 boundary in {:?}",
                offset,
                rendered,
            );
        }
    }

    /// A generated three-cell row parses with the scanner's cell slices.
    #[test]
    fn parser_agrees_with_scanner_cells(row in clean_three_cell_row()) {
        assert_parser_agrees(&row);
    }

    /// Deleting a real separator yields a short row the reference and parser
    /// both reject as a width mismatch, and the scanner still agrees with the
    /// reference on the mutated row.
    #[test]
    fn deleting_a_real_separator_yields_a_short_row(
        row in clean_three_cell_row(),
        which in 0usize..4,
        crlf in any::<bool>(),
    ) {
        let rendered = render_row(&row);
        let separators = reference_separators(&rendered);
        prop_assert_eq!(separators.len(), 4, "three framed cells have four separators");
        let offset = *separators
            .get(which)
            .expect("the index is taken modulo the separator count");
        let mut mutated = rendered.clone().into_bytes();
        mutated.remove(offset);
        let mutated = String::from_utf8(mutated).expect("ASCII deletion keeps UTF-8");
        assert_matches_reference(&mutated);
        let ending = if crlf { "\r\n" } else { "\n" };
        let source = feature_with_rows(&[&row], ending);
        let malformed = source.replace(
            &format!("      {rendered}{ending}"),
            &format!("      {mutated}{ending}"),
        );
        prop_assert!(malformed != source, "the mutation must change the source");
        prop_assert_eq!(
            parsed_cells(&malformed),
            None,
            "a short row must fail the parser: {:?}",
            malformed,
        );
    }

    /// Adding a real separator next to the closing one yields an overlong row.
    /// The parser truncates it silently, which is why source scanning is
    /// required, and the scanner must report one more cell than the header.
    #[test]
    fn adding_a_real_separator_yields_a_truncated_row(row in clean_three_cell_row()) {
        let rendered = render_row(&row);
        let inserted = format!("{rendered} extra |");
        let scan = scan_row(&inserted);
        prop_assert_eq!(scan.cell_count(), Some(4));
        assert_matches_reference(&inserted);
        let source = feature_with_rows(&[&row], "\n");
        let overlong = source.replace(
            &format!("      {rendered}\n"),
            &format!("      {inserted}\n"),
        );
        prop_assert!(overlong != source, "the mutation must change the source");
        let parsed = parsed_cells(&overlong);
        prop_assert_eq!(
            parsed.map(|cells| cells.len()),
            Some(3),
            "the parser truncates the overlong row to the header width",
        );
    }
}

#[test]
fn scan_retains_row_and_separators_for_a_padded_row() {
    assert_matches_reference("|  a  |\t b \t| c |");
}

#[test]
fn padding_only_cell_collapses_onto_its_closing_separator() {
    let row = "|   \t  |  x  |";
    let scan = scan_row(row);
    let spans = scan.cell_spans().expect("framed");
    assert_eq!(
        spans.first(),
        Some(&Bounds::new(7, 7)),
        "a padding-only cell collapses onto the closing separator, got {spans:?}",
    );
    assert_eq!(
        spans.get(1),
        Some(&Bounds::new(10, 11)),
        "the second cell trims its padding, got {spans:?}",
    );
    assert_eq!(scan.row(), row, "the scan retains the row it scanned");
    assert_eq!(
        scan.separators(),
        &[0, 7, 13],
        "the scan records the three separator offsets",
    );
    assert!(
        !format!("{scan:?}").is_empty(),
        "the debug rendering is non-empty",
    );
}

#[test]
fn helper_predicates_name_their_bytes() {
    assert!(is_escape(b'\\'), "backslash starts an escape run");
    assert!(!is_escape(b'|'), "a separator is not an escape");
    assert!(is_cell_padding(b'\t'), "tab is cell padding");
    assert_eq!(logical_width("| a | b |"), Some(2));
}

/// Retained shrunk regression: an even backslash run before a pipe leaves the
/// pipe as a real separator, while an odd run escapes it.
#[test]
fn regression_even_backslash_run_keeps_the_separator() {
    let even = scan_row("| a \\\\| b |");
    assert_eq!(
        even.cell_count(),
        Some(2),
        "two backslashes escape themselves, so the pipe separates cells",
    );
    let odd = scan_row("| a \\| b |");
    assert_eq!(
        odd.cell_count(),
        Some(1),
        "one backslash escapes the pipe, so the row has one cell",
    );
}

/// Retained shrunk regression: a trailing comment with no closing pipe must
/// not open another cell even when it contains unescaped pipes.
#[test]
fn shrunk_regression_comment_pipe_without_closing_pipe_stays_outside() {
    let row = "| a | # x | y";
    let scan = scan_row(row);
    assert_eq!(
        scan.cell_count(),
        Some(1),
        "the comment pipe must not become the closing separator: {row}",
    );
    assert_eq!(
        scan.cell_spans(),
        Some(vec![Bounds::new(2, 3)]),
        "the only cell is `a`",
    );
}

/// Retained shrunk regression: a row that ends in a closing pipe counts the
/// pipes inside what looks like a comment as cells, matching Gherkin, which
/// only starts a comment after the row's final separator.
#[test]
fn shrunk_regression_hash_text_inside_a_closed_row_is_a_cell() {
    let row = "| a | # x | y |";
    let scan = scan_row(row);
    assert_eq!(
        scan.cell_count(),
        Some(3),
        "the trailing closing pipe makes `# x` and `y` cells: {row}",
    );
}

/// Proptest shrunk regression: an empty cell between adjacent separators
/// collapses to the position after the left separator, and padding-only
/// cells collapse to the start of the right separator.
#[test]
fn shrunk_regression_empty_and_padding_only_cells_collapse() {
    let scan = scan_row("|  |  a  | \t |");
    assert_eq!(
        scan.cell_count(),
        Some(3),
        "three cells including the empty and padding-only ones",
    );
    assert_eq!(
        scan.cell_spans(),
        Some(vec![
            Bounds::new(3, 3),
            Bounds::new(6, 7),
            Bounds::new(13, 13),
        ]),
        "empty cells pin to a zero-width span and padding-only cells to the closing separator",
    );
}
