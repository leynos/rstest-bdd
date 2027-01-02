//! Step failure diagnostics and the crate's step error type.
//!
//! Step failures interpolate their pattern, function and detail into a
//! localized message. This module keeps that context, the rendering helper,
//! and [`StepError`] together, leaving the crate root focused on its public
//! surface.

use crate::{FluentLanguageLoader, localization};

/// Error type produced by step wrappers.
///
/// The variants categorize the possible failure modes when invoking a step.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum StepError {
    /// Raised when a required fixture is absent from the
    /// [`StepContext`](crate::StepContext).
    MissingFixture {
        /// Name of the missing fixture.
        name: String,
        /// Type of the missing fixture.
        ty: String,
        /// Step function that requested the fixture.
        step: String,
    },
    /// Raised when the invoked step function returns an [`Err`] variant.
    ExecutionError {
        /// Pattern text used when invoking the step.
        pattern: String,
        /// Name of the step function.
        function: String,
        /// Error message produced by the step function.
        message: String,
    },
    /// Raised when the step function panics during execution.
    PanicError {
        /// Pattern text used when invoking the step.
        pattern: String,
        /// Name of the step function.
        function: String,
        /// Panic payload converted to a string.
        message: String,
    },
    /// Raised when a caller-provided `DocString` decoder rejects the argument.
    ///
    /// The framework never interprets the annotation or body; the application
    /// owns the decoder and its error text. This variant carries the identity
    /// of the failing step and decoder and the decoder's `Display` message
    /// verbatim; the framework adds no body text, so a decoder that embeds the
    /// body in its error message places it here.
    DocStringDecode {
        /// Pattern text used when invoking the step.
        pattern: String,
        /// Name of the step function.
        function: String,
        /// Callable path used to decode the `DocString`.
        decoder: String,
        /// The decoder's `Display` error message.
        message: String,
    },
    /// Returned when a step asks the scenario to be skipped without unwinding.
    ///
    /// A step declared to return [`StepResult<T>`](crate::StepResult) can
    /// return [`skipped`](crate::skipped) from anywhere in its body. The
    /// generated wrapper maps this variant to a skipped scenario, so it also
    /// works in builds compiled with `panic = "abort"` or the Cranelift
    /// backend. It is never a step failure.
    Skipped {
        /// Optional reason describing why execution stopped.
        message: Option<String>,
    },
}

impl StepError {
    /// Render the error message using the provided Fluent loader.
    ///
    /// [`Skipped`](Self::Skipped) carries a caller-supplied reason rather than
    /// a localized diagnostic, so it renders verbatim. Every other variant
    /// resolves a Fluent identifier and interpolates its fields.
    ///
    /// # Examples
    /// ```
    /// # use rstest_bdd::StepError;
    /// # use rstest_bdd::localization::{Localizations, language_loader};
    /// # use i18n_embed::fluent::FluentLanguageLoader;
    /// # use unic_langid::langid;
    /// let loader: FluentLanguageLoader = {
    ///     let loader = language_loader();
    ///     i18n_embed::select(&loader, &Localizations, &[langid!("en-US")]).unwrap();
    ///     loader
    /// };
    /// let error = StepError::MissingFixture {
    ///     name: "db".into(),
    ///     ty: "Pool".into(),
    ///     step: "Given a database".into(),
    /// };
    /// let message = error.format_with_loader(&loader);
    /// // Check the key components (name, type, step) rather than exact format.
    /// assert!(
    ///     message.contains("db"),
    ///     "expected fixture name `db` in {message:?}"
    /// );
    /// assert!(
    ///     message.contains("Pool"),
    ///     "expected fixture type `Pool` in {message:?}"
    /// );
    /// assert!(
    ///     message.contains("Given a database"),
    ///     "expected requesting step `Given a database` in {message:?}"
    /// );
    /// ```
    #[must_use]
    pub fn format_with_loader(&self, loader: &FluentLanguageLoader) -> String {
        match self {
            Self::MissingFixture { name, ty, step } => {
                localization::message_with_loader(loader, "step-error-missing-fixture", |args| {
                    args.set("name", name.clone());
                    args.set("ty", ty.clone());
                    args.set("step", step.clone());
                })
            }
            Self::ExecutionError {
                pattern,
                function,
                message,
            } => rendered_step_context(
                loader,
                &StepFailureContext {
                    id: "step-error-execution",
                    pattern,
                    function,
                    message,
                },
            ),
            Self::PanicError {
                pattern,
                function,
                message,
            } => rendered_step_context(
                loader,
                &StepFailureContext {
                    id: "step-error-panic",
                    pattern,
                    function,
                    message,
                },
            ),
            Self::DocStringDecode {
                pattern,
                function,
                decoder,
                message,
            } => localization::message_with_loader(loader, "step-error-docstring-decode", |args| {
                args.set("pattern", pattern.clone());
                args.set("function", function.clone());
                args.set("decoder", decoder.clone());
                args.set("message", message.clone());
            }),
            Self::Skipped { message } => message
                .clone()
                .unwrap_or_else(|| "scenario skipped".to_owned()),
        }
    }
}

impl std::fmt::Display for StepError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = localization::render_or_fallback(|loader| self.format_with_loader(loader));
        f.write_str(&message)
    }
}

impl std::error::Error for StepError {}

/// Context interpolated into a localized step failure message.
pub(crate) struct StepFailureContext<'a> {
    /// Fluent identifier for the diagnostic.
    pub(crate) id: &'a str,
    /// Pattern text used when invoking the step.
    pub(crate) pattern: &'a str,
    /// Name of the step function.
    pub(crate) function: &'a str,
    /// Detail rendered for the failure.
    pub(crate) message: &'a str,
}

/// Render a Fluent message interpolating a step's pattern, function and detail.
pub(crate) fn rendered_step_context(
    loader: &FluentLanguageLoader,
    context: &StepFailureContext<'_>,
) -> String {
    localization::message_with_loader(loader, context.id, |args| {
        args.set("pattern", context.pattern.to_owned());
        args.set("function", context.function.to_owned());
        args.set("message", context.message.to_owned());
    })
}
