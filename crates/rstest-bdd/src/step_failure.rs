//! Formatting context for step failure diagnostics.
//!
//! Step failures interpolate their pattern, function and detail into a
//! localized message. This module keeps that context and the rendering helper
//! together, leaving the crate root focused on its public surface.

use crate::{FluentLanguageLoader, localization};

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
