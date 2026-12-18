//! The `attributes` argument's three distinct parser states.
//!
//! Omission preserves the ADR-0008 resolver, a policy path selects an explicit
//! test attribute set, and the empty list opts into a plain callable function
//! that carries no test attributes at all. Only the empty bracket pair is a
//! list form; a non-empty list is rejected rather than silently ignored.

use proc_macro2::Span;
use syn::parse::ParseStream;

/// How the `attributes` argument selects scenario emission.
pub(crate) enum AttributeSelection {
    /// The argument was not supplied.
    Omitted,
    /// `attributes = path` selects an explicit attribute policy.
    Policy(syn::Path),
    /// `attributes = []` selects callable emission.
    Callable {
        /// Source span of the `attributes` keyword.
        span: Span,
    },
}

/// Parse `attributes = path` or the callable opt-in `attributes = []`.
///
/// `keyword_span` is the `attributes` identifier's span. Both the callable
/// selection and the non-empty list error anchor on it: a parse-stream span at
/// a bracketed group is a zero-width group-open span whose underlined width
/// differs between platforms, so a snapshot taken on Linux would not match
/// Windows. A single identifier token renders the same span everywhere.
pub(super) fn parse_attribute_selection(
    input: ParseStream<'_>,
    keyword_span: Span,
) -> syn::Result<AttributeSelection> {
    if !input.peek(syn::token::Bracket) {
        return input.parse::<syn::Path>().map(AttributeSelection::Policy);
    }

    let content;
    syn::bracketed!(content in input);
    if content.is_empty() {
        Ok(AttributeSelection::Callable { span: keyword_span })
    } else {
        Err(syn::Error::new(
            keyword_span,
            concat!(
                "only an empty attribute list (`attributes = []`) is supported; ",
                "supply an attribute policy path such as ",
                "`attributes = rstest_bdd_harness::DefaultAttributePolicy`",
            ),
        ))
    }
}
