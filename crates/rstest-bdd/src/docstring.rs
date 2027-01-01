//! Attributed step doc strings and borrowed views of them.
//!
//! A Gherkin `DocString` is a step argument that carries an optional opaque
//! annotation (often a media type) after its opening fence plus an optional
//! source location. The framework never interprets the annotation, chooses a
//! decoder, or parses the body; frontends supply attribution and applications
//! decide what it means.
//!
//! [`DocString`] owns (or borrows static) content, annotation, and source;
//! [`DocStringRef`] is a copyable borrowed view. Both types are opaque: their
//! fields are private so the representation can evolve without breaking the
//! accessor contract.

use std::borrow::Cow;

use crate::runner::SourceLocation;

/// An owned attributed doc string carried by a step invocation.
///
/// # Examples
///
/// ```
/// use rstest_bdd::{DocString, runner::SourceLocation};
///
/// let doc = DocString::new("{\"id\": 7}")
///     .with_media_type("application/json")
///     .at(SourceLocation::new_static(
///         "specs/payload.feature",
///         12,
///         Some(7),
///     ));
/// assert_eq!(doc.content(), "{\"id\": 7}");
/// assert_eq!(doc.media_type(), Some("application/json"));
/// assert_eq!(doc.source().map(SourceLocation::line), Some(12));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DocString {
    /// Normalized, case-specific body text.
    content: Cow<'static, str>,
    /// Opaque opening annotation, preserved exactly as the frontend trimmed it.
    media_type: Option<Cow<'static, str>>,
    /// Where the frontend found the opening fence.
    source: Option<SourceLocation>,
}

impl DocString {
    /// Construct a doc string with the given body and no annotation or source.
    ///
    /// An empty body is still a present doc string; absence is represented by
    /// `None` at the invocation boundary, never by an empty `DocString`.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::DocString;
    ///
    /// let doc = DocString::new("");
    /// assert_eq!(doc.content(), "");
    /// assert_eq!(doc.media_type(), None);
    /// assert_eq!(doc.source(), None);
    /// ```
    #[must_use]
    pub fn new(content: impl Into<Cow<'static, str>>) -> Self {
        Self {
            content: content.into(),
            media_type: None,
            source: None,
        }
    }

    /// Attach an opaque annotation, without parsing or normalizing it.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::DocString;
    ///
    /// let doc = DocString::new("[]").with_media_type("application/json; charset=utf-8");
    /// assert_eq!(doc.media_type(), Some("application/json; charset=utf-8"));
    /// ```
    #[must_use]
    pub fn with_media_type(mut self, value: impl Into<Cow<'static, str>>) -> Self {
        self.media_type = Some(value.into());
        self
    }

    /// Attach the opening-fence source location supplied by the frontend.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::{DocString, runner::SourceLocation};
    ///
    /// let location = SourceLocation::new_static("notes/request.md", 4, Some(7));
    /// let doc = DocString::new("[]").at(location.clone());
    /// assert_eq!(doc.source().cloned(), Some(location));
    /// ```
    #[must_use]
    pub fn at(mut self, source: SourceLocation) -> Self {
        self.source = Some(source);
        self
    }

    /// Borrow the normalized, case-specific body.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::DocString;
    ///
    /// assert_eq!(DocString::new("payload").content(), "payload");
    /// ```
    #[must_use]
    pub fn content(&self) -> &str { self.content.as_ref() }

    /// Borrow the optional, case-specific annotation.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::DocString;
    ///
    /// let doc = DocString::new("[]").with_media_type("json");
    /// assert_eq!(doc.media_type(), Some("json"));
    /// ```
    #[must_use]
    pub fn media_type(&self) -> Option<&str> { self.media_type.as_deref() }

    /// Borrow the optional opening-fence source location.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::DocString;
    ///
    /// assert!(DocString::new("[]").source().is_none());
    /// ```
    #[must_use]
    pub const fn source(&self) -> Option<&SourceLocation> { self.source.as_ref() }

    /// Borrow this value as a [`DocStringRef`].
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::{DocString, DocStringRef};
    ///
    /// let doc = DocString::new("body").with_media_type("text/plain");
    /// let view: DocStringRef<'_> = doc.as_ref();
    /// assert_eq!(view.content(), "body");
    /// ```
    #[must_use]
    pub fn as_ref(&self) -> DocStringRef<'_> {
        DocStringRef {
            content: self.content.as_ref(),
            media_type: self.media_type.as_deref(),
            source: self.source.as_ref(),
        }
    }
}

/// A copyable borrowed view of an attributed doc string.
///
/// This is the low-level handler argument type and the input to a
/// `#[docstring(with = decode)]` callable.
///
/// # Examples
///
/// ```
/// use rstest_bdd::{DocString, DocStringRef};
///
/// let owned = DocString::new("[]").with_media_type("json");
/// let view: DocStringRef<'_> = owned.as_ref();
/// let copied = view;
/// assert_eq!(view.content(), copied.content());
/// assert_eq!(copied.media_type(), Some("json"));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DocStringRef<'a> {
    /// Normalized body text.
    content: &'a str,
    /// Opaque opening annotation, when present.
    media_type: Option<&'a str>,
    /// Opening-fence source location, when the frontend supplied one.
    source: Option<&'a SourceLocation>,
}

impl<'a> DocStringRef<'a> {
    /// Construct a view with the given body and no annotation or source.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::DocStringRef;
    ///
    /// let view = DocStringRef::new("body");
    /// assert_eq!(view.content(), "body");
    /// ```
    #[must_use]
    pub const fn new(content: &'a str) -> Self {
        Self {
            content,
            media_type: None,
            source: None,
        }
    }

    /// Attach an opaque annotation to this view.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::DocStringRef;
    ///
    /// let view = DocStringRef::new("[]").with_media_type("json");
    /// assert_eq!(view.media_type(), Some("json"));
    /// ```
    #[must_use]
    pub const fn with_media_type(mut self, value: &'a str) -> Self {
        self.media_type = Some(value);
        self
    }

    /// Attach a source location to this view.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::{DocStringRef, runner::SourceLocation};
    ///
    /// let location = SourceLocation::new_static("notes/request.md", 4, Some(7));
    /// let view = DocStringRef::new("[]").at(&location);
    /// assert_eq!(view.source(), Some(&location));
    /// ```
    #[must_use]
    pub const fn at(mut self, source: &'a SourceLocation) -> Self {
        self.source = Some(source);
        self
    }

    /// Borrow the normalized, case-specific body.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::DocStringRef;
    ///
    /// assert_eq!(DocStringRef::new("payload").content(), "payload");
    /// ```
    #[must_use]
    pub const fn content(&self) -> &'a str { self.content }

    /// Borrow the optional, case-specific annotation.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::DocStringRef;
    ///
    /// let view = DocStringRef::new("[]").with_media_type("json");
    /// assert_eq!(view.media_type(), Some("json"));
    /// ```
    #[must_use]
    pub const fn media_type(&self) -> Option<&'a str> { self.media_type }

    /// Borrow the optional opening-fence source location.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::DocStringRef;
    ///
    /// assert!(DocStringRef::new("[]").source().is_none());
    /// ```
    #[must_use]
    pub const fn source(&self) -> Option<&'a SourceLocation> { self.source }

    /// Detach this view into an owned [`DocString`].
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::{DocString, DocStringRef};
    ///
    /// let owned: DocString = DocStringRef::new("body").with_media_type("json").to_owned();
    /// assert_eq!(owned.content(), "body");
    /// assert_eq!(owned.media_type(), Some("json"));
    /// ```
    #[must_use]
    pub fn to_owned(&self) -> DocString {
        DocString {
            content: Cow::Owned(self.content.to_owned()),
            media_type: self.media_type.map(|value| Cow::Owned(value.to_owned())),
            source: self.source.cloned(),
        }
    }
}

impl<'a> From<&'a DocString> for DocStringRef<'a> {
    fn from(value: &'a DocString) -> Self { value.as_ref() }
}

/// Invoke a caller-provided `DocString` decoder, mapping its failure to a step
/// error without exposing the `DocString` body.
///
/// Generated wrappers call this once per executed step. The callable contract
/// is higher-ranked over the view lifetime with a fixed owned output type
/// `T`; an `Err` maps to [`StepError::DocStringDecode`](crate::StepError::DocStringDecode)
/// and a panic follows the same panic-to-error policy as a panicking step
/// body.
///
/// # Errors
///
/// Returns [`StepError::DocStringDecode`](crate::StepError::DocStringDecode)
/// when the decoder rejects the argument, and
/// [`StepError::PanicError`](crate::StepError::PanicError) when it panics.
///
/// # Examples
///
/// ```
/// use rstest_bdd::{DocStringRef, docstring::decode_doc_string};
///
/// fn digits(document: DocStringRef<'_>) -> Result<u32, String> {
///     document
///         .content()
///         .trim()
///         .parse()
///         .map_err(|error| format!("{error}"))
/// }
///
/// let decoded = decode_doc_string(
///     digits,
///     "digits",
///     "a number",
///     "step",
///     DocStringRef::new(" 42 "),
/// )
/// .expect("digits should parse");
/// assert_eq!(decoded, 42);
/// let error = decode_doc_string(
///     digits,
///     "digits",
///     "a number",
///     "step",
///     DocStringRef::new("nope"),
/// )
/// .expect_err("non-numeric text should fail");
/// assert!(error.to_string().contains("invalid digit"), "got: {error}");
/// ```
#[doc(hidden)]
pub fn decode_doc_string<'a, F, T, E>(
    decoder: F,
    decoder_name: &str,
    pattern: &str,
    function: &str,
    document: DocStringRef<'a>,
) -> Result<T, crate::StepError>
where
    F: for<'b> FnOnce(DocStringRef<'b>) -> Result<T, E>,
    E: std::fmt::Display,
{
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| decoder(document)));
    match outcome {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(crate::StepError::DocStringDecode {
            pattern: pattern.to_owned(),
            function: function.to_owned(),
            decoder: decoder_name.to_owned(),
            message: error.to_string(),
        }),
        Err(payload) => Err(crate::StepError::PanicError {
            pattern: pattern.to_owned(),
            function: function.to_owned(),
            message: crate::panic_support::panic_message(payload.as_ref()),
        }),
    }
}

#[cfg(test)]
mod tests;
