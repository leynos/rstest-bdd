//! Descriptive rstest case names for Scenario Outline rows.
//!
//! Upstream emits anonymous `#[case(...)]` attributes, so rstest names the
//! generated tests `case_1` to `case_N`, which says nothing about the row or
//! the Examples block that failed. Each retained row is therefore named after
//! its first cell, prefixed with the Examples block name when the block has
//! one, and emitted in rstest's named form `#[case::<name>(...)]`; rstest then
//! reports the test as `case_<n>_<name>`.
//!
//! Because rstest joins the name onto `case_<n>_`, a label must never start
//! with an underscore: `case_1__5` would trip the `non_snake_case` lint in
//! crates that deny warnings. Labels that begin with a digit therefore gain a
//! `v_` prefix (`5` becomes `v_5`), Rust keywords gain a trailing underscore
//! (`type` becomes `type_`), and a label that sanitizes to nothing becomes
//! `row`.
//!
//! Names are allocated once, before tag filtering, so a surviving row keeps
//! its descriptive suffix even when rstest renumbers the `case_<n>` prefix.

use crate::utils::{
    ident::{is_rust_keyword, sanitize_ident},
    name_allocation::{NameAllocationError, OutlineRowNameAllocator},
};

/// Fallback name for a row whose label sanitizes to nothing.
const UNNAMED_ROW: &str = "row";

/// Edition-specific keywords that the shared catalogue predates.
///
/// `gen` is reserved from edition 2024. Keeping the list here leaves the
/// shared `sanitize_ident` helper's output unchanged for every other caller.
const EDITION_SPECIFIC_KEYWORDS: &[&str] = &["gen"];

/// Allocates unique case names across every Examples block of one outline.
///
/// Layout state lives in the shared name allocator; this type only applies
/// the outline naming rules (block prefix, sanitization, digit and keyword
/// affixes) before delegating allocation to the row namespace.
#[derive(Debug, Default)]
pub(crate) struct CaseNamer {
    /// Shared first-free allocator in the outline-row namespace.
    names: OutlineRowNameAllocator,
}

impl CaseNamer {
    /// Return the unique case name for a row of the named Examples block.
    ///
    /// # Errors
    ///
    /// Returns [`NameAllocationError::Exhausted`] when every suffix for the
    /// row's collision stem through `usize::MAX` is already used.
    ///
    /// # Examples
    ///
    /// ```rust,ignore
    /// let mut namer = CaseNamer::default();
    /// assert_eq!(
    ///     namer.name(None, &["Alice".to_owned()]).expect("free"),
    ///     "alice",
    ///     "a label is lowercased",
    /// );
    /// assert_eq!(
    ///     namer.name(None, &["alice".to_owned()]).expect("free"),
    ///     "alice_2",
    ///     "a repeated label gains the first free numeric suffix",
    /// );
    /// assert_eq!(
    ///     namer
    ///         .name(Some("Edge cases"), &[String::new()])
    ///         .expect("free"),
    ///     "edge_cases",
    ///     "an empty cell falls back to the Examples block name",
    /// );
    /// ```
    pub(crate) fn name(
        &mut self,
        examples_name: Option<&str>,
        row: &[String],
    ) -> Result<String, NameAllocationError> {
        self.names.allocate(&row_label(examples_name, row))
    }
}

/// Sanitize the Examples block name and first cell into one identifier.
fn row_label(examples_name: Option<&str>, row: &[String]) -> String {
    let first_cell = row.first().map_or("", String::as_str);
    let raw = examples_name.map_or_else(
        || first_cell.to_owned(),
        |prefix| format!("{prefix} {first_cell}"),
    );
    label_from(&sanitize_ident(&raw))
}

/// Convert a sanitized identifier into a label rstest can append to `case_<n>_`.
fn label_from(sanitized: &str) -> String {
    let trimmed = sanitized.trim_start_matches('_');
    if trimmed.is_empty() {
        return UNNAMED_ROW.to_owned();
    }
    if trimmed.starts_with(|c: char| c.is_ascii_digit()) {
        return format!("v_{trimmed}");
    }
    if is_reserved_word(trimmed) {
        return format!("{trimmed}_");
    }
    trimmed.to_owned()
}

/// Returns true when `word` cannot be used as a bare identifier.
fn is_reserved_word(word: &str) -> bool {
    is_rust_keyword(word) || EDITION_SPECIFIC_KEYWORDS.contains(&word)
}

#[cfg(test)]
mod tests {
    //! Unit tests for outline case naming.

    use proptest::prelude::*;
    use rstest::rstest;

    use super::*;

    /// Build one Examples row from string cells.
    fn row(cells: &[&str]) -> Vec<String> { cells.iter().copied().map(str::to_owned).collect() }

    #[rstest]
    #[case::case_folding(None, &["Alice", "x"], "alice")]
    #[case::punctuation(None, &["a-b c!", "x"], "a_b_c")]
    #[case::json_cell(None, &[r#"{"voter":1}"#], "voter_1")]
    #[case::repeated_separators(None, &["a--b__c"], "a_b_c")]
    #[case::digit_led(None, &["5"], "v_5")]
    #[case::digit_led_phrase(None, &["5 apples"], "v_5_apples")]
    #[case::keyword(None, &["type"], "type_")]
    #[case::edition_2024_keyword(None, &["gen"], "gen_")]
    #[case::keyword_case_insensitive(None, &["Type"], "type_")]
    #[case::empty(None, &[""], "row")]
    #[case::punctuation_only(None, &["!!!"], "row")]
    #[case::non_ascii_only(None, &["🙈🙉🙊"], "row")]
    #[case::block_prefix(Some("Edge cases"), &["5"], "edge_cases_5")]
    #[case::block_prefix_empty_cell(Some("Edge cases"), &[""], "edge_cases")]
    fn names_rows(
        #[case] examples_name: Option<&str>,
        #[case] cells: &[&str],
        #[case] expected: &str,
    ) {
        assert_eq!(
            CaseNamer::default().name(examples_name, &row(cells)),
            Ok(expected.to_owned()),
            "case label did not match the naming rule",
        );
    }

    #[test]
    fn dedupes_labels_and_skips_allocated_suffixes() {
        let mut namer = CaseNamer::default();
        let allocated: Vec<_> = [&["same"][..], &["Same"], &[""], &[""], &["same_2"]]
            .iter()
            .copied()
            .map(|cells| namer.name(None, &row(cells)))
            .collect::<Result<Vec<_>, _>>()
            .expect("short label runs never exhaust");
        assert_eq!(
            allocated,
            ["same", "same_2", "row", "row_2", "same_2_2"],
            "duplicate labels must gain the first unused numeric suffix",
        );
    }

    #[test]
    fn dedupes_keywords_without_doubling_underscores() {
        let mut namer = CaseNamer::default();
        let allocated: Vec<_> = ["type", "Type", "gen", "gen"]
            .iter()
            .copied()
            .map(|cell| namer.name(None, &row(&[cell])))
            .collect::<Result<Vec<_>, _>>()
            .expect("short label runs never exhaust");
        assert_eq!(
            allocated,
            ["type_", "type_2", "gen_", "gen_2"],
            "keyword labels must not gain a second underscore before the suffix",
        );
    }

    #[test]
    fn suffix_search_skips_a_naturally_allocated_label() {
        // A row whose cell is literally `same_3` takes that label first, so the
        // third `same` row must still find a free suffix even though the
        // remembered cursor for `same` has only reached 2.
        let mut namer = CaseNamer::default();
        let allocated: Vec<_> = ["same_3", "same", "same", "same"]
            .iter()
            .copied()
            .map(|cell| namer.name(None, &row(&[cell])))
            .collect::<Result<Vec<_>, _>>()
            .expect("short label runs never exhaust");
        assert_eq!(
            allocated,
            ["same_3", "same", "same_2", "same_4"],
            "the search must skip labels another row already took",
        );
    }

    #[test]
    fn dedupes_across_blocks_with_the_same_name() {
        let mut namer = CaseNamer::default();
        let allocated: Vec<_> = ["same", "same"]
            .iter()
            .copied()
            .map(|cell| namer.name(Some("Repeated"), &row(&[cell])))
            .collect::<Result<Vec<_>, _>>()
            .expect("short label runs never exhaust");
        assert_eq!(
            allocated,
            ["repeated_same", "repeated_same_2"],
            "collisions must be resolved across every Examples block of the outline",
        );
    }

    /// Whether a label is safe to append to rstest's `case_<n>_` prefix.
    ///
    /// A label may not start with `_` (rstest would form `case_1__…`, tripping
    /// `non_snake_case`), may not be empty, and may not be a Rust or edition
    /// 2024 keyword emitted bare.
    fn is_valid_label(label: &str) -> bool {
        !label.is_empty()
            && !label.starts_with('_')
            && !label.contains("__")
            && !is_reserved_word(label)
            && label
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    }

    proptest! {
        /// Any first cell, with or without an Examples block name, yields a
        /// label rstest can append without a `non_snake_case` finding. The cell
        /// is an arbitrary `String`, so this covers punctuation, digits,
        /// keywords, and non-ASCII text in one property.
        #[test]
        fn labels_are_always_rstest_safe(
            block in proptest::option::of(any::<String>()),
            cell in any::<String>(),
        ) {
            let label = CaseNamer::default()
                .name(block.as_deref(), std::slice::from_ref(&cell))
                .expect("short label runs never exhaust");
            prop_assert!(
                is_valid_label(&label),
                "label {:?} from block {:?} cell {:?} is not rstest-safe",
                label,
                block,
                cell,
            );
        }

        /// Any sequence of rows yields pairwise-distinct labels, and replaying
        /// the same sequence yields the same labels.
        #[test]
        fn labels_are_unique_and_deterministic(cells in proptest::collection::vec(any::<String>(), 0..12)) {
            let allocate = || {
                let mut namer = CaseNamer::default();
                cells
                    .iter()
                    .map(|cell| {
                        namer
                            .name(None, std::slice::from_ref(cell))
                            .expect("short label runs never exhaust")
                    })
                    .collect::<Vec<_>>()
            };
            let first = allocate();
            let mut seen = std::collections::HashSet::new();
            for label in &first {
                prop_assert!(seen.insert(label.clone()), "duplicate label {:?} in {:?}", label, first);
            }
            prop_assert_eq!(first, allocate(), "replaying the same rows must reproduce the labels");
        }
    }
}
