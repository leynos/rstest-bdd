//! Scenario Outline reference matching.
//!
//! Gherkin Scenario Outlines substitute tokens of the form `<column>` with
//! values from an Examples table. The pinned Cucumber pickle compiler treats a
//! token as a reference only when its interior exactly equals a declared
//! header; every other angle-bracket sequence is literal text. That rule is
//! what lets XML or HTML payloads, attributes, and generic-type-like text pass
//! through an outline without escaping.
//!
//! This module owns the rule for outline content. It has a deliberately narrow
//! scope: Rust step definitions use the `{name}` grammar in the same crate,
//! which has a different contract and must not route through this matcher.

use std::ops::Range;

/// A reference to a declared Examples header inside outline content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlinePlaceholder {
    /// Byte range of the full `<header>` token in the source text.
    ///
    /// The range always starts and ends on UTF-8 character boundaries.
    pub range: Range<usize>,
    /// Index of the referenced header in the slice supplied to the finder.
    pub header_index: usize,
}

/// Finds references to declared Examples headers in `text`.
///
/// A reference is a literal `<header>` token whose interior exactly equals one
/// of `headers`. Matching is case-sensitive and yields references in source
/// order. When two declared headers both match at the same offset, the longest
/// token wins, so a header containing `>` cannot be truncated into a shorter
/// one.
///
/// Undeclared angle-bracket sequences, including XML closing tags, attributes,
/// and generic parameters, produce no reference.
///
/// # Examples
///
/// ```rust
/// use rstest_bdd_patterns::find_outline_placeholders;
///
/// let headers = ["label".to_owned()];
/// let found = find_outline_placeholders("<message><item><label></item></message>", &headers);
/// assert_eq!(
///     found.len(),
///     1,
///     "only the declared <label> token is a reference"
/// );
/// assert_eq!(found[0].range, 15..22, "the range covers <label> exactly");
/// assert_eq!(
///     found[0].header_index, 0,
///     "it indexes the sole declared header"
/// );
/// ```
#[must_use]
pub fn find_outline_placeholders<H: AsRef<str>>(
    text: &str,
    headers: &[H],
) -> Vec<OutlinePlaceholder> {
    let mut found = Vec::new();
    let mut search_from = 0;

    while let Some(start) = next_opening_angle(text, search_from) {
        if let Some((end, header_index)) = match_at(text, start, headers) {
            found.push(OutlinePlaceholder {
                range: start..end,
                header_index,
            });
            search_from = end;
        } else {
            // This `<` is not a declared reference, so continue with the next
            // one. A match can start inside another angle-bracket sequence.
            search_from = start + 1;
        }
    }

    found
}

/// Returns the byte offset of the next `<` at or after `from`.
fn next_opening_angle(text: &str, from: usize) -> Option<usize> {
    text.get(from..)?.find('<').map(|offset| from + offset)
}

/// Matches a declared header token whose opening `<` is at `start`.
///
/// Returns the exclusive end offset and the header index. The longest match
/// wins; equal-length duplicates keep the earliest header.
fn match_at<H: AsRef<str>>(text: &str, start: usize, headers: &[H]) -> Option<(usize, usize)> {
    let body_start = start.checked_add(1)?;
    let body = text.get(body_start..)?;
    let mut best: Option<(usize, usize)> = None;

    for (header_index, header) in headers.iter().enumerate() {
        let header = header.as_ref();
        let Some(rest) = body.strip_prefix(header) else {
            continue;
        };
        if !rest.starts_with('>') {
            continue;
        }

        let after_header = body_start.checked_add(header.len())?;
        let end = after_header.checked_add(1)?;
        if best.is_none_or(|(best_end, _)| end > best_end) {
            best = Some((end, header_index));
        }
    }

    best
}

#[cfg(test)]
mod tests {
    //! Unit tests for declared-header matching.

    use std::ops::Range;

    use rstest::rstest;

    use super::*;

    /// Wraps string literals as the owned headers the macros pass in.
    fn headers(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    /// Renders references as comparable range/index pairs.
    fn pairs(text: &str, headers: &[&str]) -> Vec<(Range<usize>, usize)> {
        find_outline_placeholders(text, headers)
            .into_iter()
            .map(|placeholder| (placeholder.range, placeholder.header_index))
            .collect()
    }

    #[rstest]
    #[case::xml_tags(
        "<message><item><label></item></message>",
        &["label"],
        vec![(15..22, 0)]
    )]
    #[case::attributes(
        r#"<item id="<id>" name="literal">"#,
        &["id"],
        vec![(10..14, 0)]
    )]
    #[case::generic_like_text(
        "Vec<HashMap<String>> and <item>",
        &["item"],
        vec![(25..31, 0)]
    )]
    #[case::mixed_literal_and_reference(
        "Send <label> to <message><item>apples</item></message>",
        &["label"],
        vec![(5..12, 0)]
    )]
    #[case::repeated_reference(
        "<label> and <label>",
        &["label"],
        vec![(0..7, 0), (12..19, 0)]
    )]
    #[case::spaces_and_punctuation(
        "The <start count> and <item-id>.",
        &["start count", "item-id"],
        vec![(4..17, 0), (22..31, 1)]
    )]
    #[case::nested_angles("<outer<inner>> and <valid>", &["valid"], vec![(19..26, 0)])]
    fn finds_only_declared_references(
        #[case] text: &str,
        #[case] header_values: &[&str],
        #[case] expected: Vec<(Range<usize>, usize)>,
    ) {
        assert_eq!(
            pairs(text, header_values),
            expected,
            "declared references should match exactly: {text}"
        );
    }

    #[rstest]
    #[case::case_sensitive("<Label>", &["label"])]
    #[case::partial_header("<counter>", &["count"])]
    #[case::closing_tag("</item>", &["item"])]
    #[case::missing_closing("<label", &["label"])]
    #[case::missing_opening("label>", &["label"])]
    #[case::empty_token("<>", &["label"])]
    #[case::space_only("< >", &["label"])]
    fn ignores_undeclared_or_malformed_sequences(
        #[case] text: &str,
        #[case] header_values: &[&str],
    ) {
        assert_eq!(
            pairs(text, header_values),
            Vec::new(),
            "no reference should be found in {text}"
        );
    }

    #[test]
    fn longest_token_wins_on_overlap() {
        assert_eq!(
            pairs("<a>>", &["a", "a>"]),
            vec![(0..4, 1)],
            "the longer declared token should be preferred"
        );
    }

    #[test]
    fn earliest_header_wins_for_duplicate_headers() {
        assert_eq!(
            pairs("<label>", &["label", "label"]),
            vec![(0..7, 0)],
            "duplicate headers should resolve to the first index"
        );
    }

    #[test]
    fn unicode_headers_match_on_byte_ranges() {
        let text = "café <étiquette>";
        let token = "<étiquette>";
        let start = text.find(token).expect("token should be present");
        let expected = vec![(start..start + token.len(), 0)];

        assert_eq!(
            pairs(text, &["étiquette"]),
            expected,
            "Unicode headers should match without splitting a character"
        );
    }

    #[test]
    fn accepts_owned_headers() {
        let owned = headers(&["label"]);

        assert_eq!(
            find_outline_placeholders("<label>", &owned),
            vec![OutlinePlaceholder {
                range: 0..7,
                header_index: 0,
            }],
            "the owned-header path the macros use should match"
        );
    }

    #[test]
    fn empty_headers_never_match_angle_text() {
        assert_eq!(
            find_outline_placeholders("<label>", &[] as &[&str]),
            Vec::new(),
            "an empty header slice cannot produce references"
        );
    }
}
