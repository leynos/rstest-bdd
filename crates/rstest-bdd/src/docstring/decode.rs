//! Caller-provided `DocString` decoder invocation for generated step wrappers.
//!
//! Generated wrappers call [`decode_doc_string`] once per executed step with
//! the caller's decoder and the step identity needed for a conversion
//! diagnostic. Keeping this bridge in its own module keeps the public runtime
//! `DocString` value module focused on the value types.

use super::DocStringRef;

/// Step and decoder identity for [`decode_doc_string`] diagnostics.
#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct DocStringDecodeContext<'a> {
    /// Callable path as written in the `#[docstring(with = ...)]` marker.
    pub decoder: &'a str,
    /// Step pattern text.
    pub pattern: &'a str,
    /// Step function name.
    pub function: &'a str,
}

/// Invoke a caller-provided `DocString` decoder, mapping its failure to a step
/// error without adding the `DocString` body to the failure.
///
/// Generated wrappers call this once per executed step. The callable contract
/// is higher-ranked over the view lifetime with a fixed owned output type
/// `T`; an `Err` maps to [`StepError::DocStringDecode`](crate::StepError::DocStringDecode)
/// and a panic follows the same panic-to-error policy as a panicking step
/// body. The decoder's `Display` output is copied verbatim, so an application's
/// decoder controls its own error text.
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
/// use rstest_bdd::{
///     DocStringRef,
///     docstring::{DocStringDecodeContext, decode_doc_string},
/// };
///
/// fn digits(document: DocStringRef<'_>) -> Result<u32, String> {
///     document
///         .content()
///         .trim()
///         .parse()
///         .map_err(|error| format!("{error}"))
/// }
///
/// let context = DocStringDecodeContext {
///     decoder: "digits",
///     pattern: "a number",
///     function: "step",
/// };
/// let decoded =
///     decode_doc_string(digits, context, DocStringRef::new(" 42 ")).expect("digits should parse");
/// assert_eq!(decoded, 42, "the decoder output is returned");
/// let error = decode_doc_string(digits, context, DocStringRef::new("nope"))
///     .expect_err("non-numeric text should fail");
/// assert!(error.to_string().contains("invalid digit"), "got: {error}");
/// ```
#[doc(hidden)]
pub fn decode_doc_string<'a, F, T, E>(
    decoder: F,
    context: DocStringDecodeContext<'_>,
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
            pattern: context.pattern.to_owned(),
            function: context.function.to_owned(),
            decoder: context.decoder.to_owned(),
            message: error.to_string(),
        }),
        Err(payload) => Err(crate::StepError::PanicError {
            pattern: context.pattern.to_owned(),
            function: context.function.to_owned(),
            message: crate::panic_support::panic_message(payload.as_ref()),
        }),
    }
}
