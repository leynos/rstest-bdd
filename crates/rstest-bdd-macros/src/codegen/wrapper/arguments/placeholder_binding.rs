//! Placeholder lookup that gives each plain step argument its capture.
//!
//! Classification records the placeholder a parameter claimed by name; this
//! module turns that name into the capture position and type hint the generated
//! wrapper reads. Keeping the lookup here keeps `arguments` focused on
//! rendering and makes the named-binding rule testable on its own.

/// The placeholder occurrence a plain step argument reads from.
///
/// `index` is the capture position in pattern order; `hint` is that same
/// occurrence's type hint. Both come from one lookup, so a parameter can never
/// take its value from one placeholder and its hint from another.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) struct PlaceholderSite<'a> {
    /// Zero-based capture index of the placeholder occurrence.
    pub(super) index: usize,
    /// The occurrence's type hint, when the pattern declares one.
    pub(super) hint: Option<&'a str>,
}

/// Resolve where a step argument reads its value from.
///
/// Searches the ordered placeholder names for the first occurrence equal to
/// `claimed`, and pairs it with that occurrence's hint. Names and hints are
/// parallel slices in pattern order, so the first occurrence is the one a
/// duplicate pattern such as `{x} and {x}` would have filled positionally
/// before named binding existed.
///
/// # Errors
///
/// Returns `None` when `claimed` is absent from `names`. Pattern metadata and
/// classification derive from the same pattern, so that can only happen if a
/// caller passes mismatched slices; the caller turns this into a compile error
/// rather than letting the macro panic on an internal invariant violation.
pub(super) fn resolve_site<'a>(
    claimed: &str,
    names: &[syn::LitStr],
    hints: &'a [Option<String>],
) -> Option<PlaceholderSite<'a>> {
    let index = names.iter().position(|name| name.value() == claimed)?;
    Some(PlaceholderSite {
        index,
        hint: hints.get(index).and_then(|hint| hint.as_deref()),
    })
}

#[cfg(test)]
mod tests {
    //! Unit tests for the named placeholder lookup.

    use proc_macro2::Span;

    use super::*;

    /// Build the parallel name and hint slices a pattern would supply.
    fn pattern<'a>(entries: &[(&'a str, Option<&str>)]) -> (Vec<syn::LitStr>, Vec<Option<String>>) {
        let span = Span::call_site();
        let names = entries
            .iter()
            .map(|(name, _)| syn::LitStr::new(name, span))
            .collect();
        let hints = entries
            .iter()
            .map(|(_, hint)| hint.map(ToString::to_string))
            .collect();
        (names, hints)
    }

    #[test]
    fn resolves_capture_position_and_hint_by_name() {
        let (names, hints) = pattern(&[
            ("word", Some("string")),
            ("count", Some("u32")),
            ("note", None),
        ]);

        let site = resolve_site("count", &names, &hints).expect("`count` is declared");
        assert_eq!(site.index, 1, "`count` is the second placeholder");
        assert_eq!(
            site.hint,
            Some("u32"),
            "the hint must follow its placeholder"
        );

        let note = resolve_site("note", &names, &hints).expect("`note` is declared");
        assert_eq!(note.index, 2, "`note` is the third placeholder");
        assert_eq!(note.hint, None, "`note` declares no hint");
    }

    #[test]
    fn reports_an_absent_name_instead_of_guessing_a_position() {
        let (names, hints) = pattern(&[("a", None), ("b", None)]);

        assert!(
            resolve_site("missing", &names, &hints).is_none(),
            "an unclaimed name must not fall back to a position"
        );
    }

    #[test]
    fn selects_the_first_occurrence_of_a_repeated_placeholder() {
        let (names, hints) = pattern(&[("x", None), ("y", None), ("x", Some("u32"))]);

        let site = resolve_site("x", &names, &hints).expect("`x` is declared");
        assert_eq!(site.index, 0, "the first occurrence wins");
        assert_eq!(
            site.hint, None,
            "the hint must come from the same occurrence as the index"
        );
    }
}
