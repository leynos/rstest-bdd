//! Compile-time step validation for the staged `#[scenario]` expansion.
//!
//! The three `step_validation_error` arms are mutually exclusive build-time
//! choices selected by the validation feature; keeping them in one module means
//! the feature selection cannot drift between the staged and `scenarios!`
//! paths.

use proc_macro2::TokenStream as TokenStream2;

use crate::macros::scenario::args::library_validation_names;

/// Validate steps at compile time, optionally against a closed library list.
///
/// Scoped and unscoped validation differ only in which validator runs; the
/// strictness flag is a build-time choice, and a build with neither validation
/// feature skips the check rather than failing it. Keeping both paths in one
/// function means the feature selection cannot drift between them.
pub(super) fn validate_steps_compile_time(
    steps: &[crate::parsing::feature::ParsedStep],
    libraries: Option<&[syn::Path]>,
) -> Option<TokenStream2> {
    let libraries = libraries.map(library_validation_names);
    step_validation_error(steps, libraries.as_deref()).map(syn::Error::into_compile_error)
}

/// Return the validation error selected by this build's validation feature.
///
/// The three arms are mutually exclusive build-time choices rather than
/// runtime branches: `strict-compile-time-validation` treats missing steps as
/// errors, `compile-time-validation` reports them as warnings (returning
/// `None`), and a build with neither feature reports nothing. Each arm has its
/// own predicate, so no arm wraps an always-successful `Result`.
#[cfg(feature = "strict-compile-time-validation")]
fn step_validation_error(
    steps: &[crate::parsing::feature::ParsedStep],
    libraries: Option<&[Box<str>]>,
) -> Option<syn::Error> {
    run_step_validator(steps, libraries, true).err()
}

/// See the strict-mode arm for the feature-selection rationale.
#[cfg(all(
    feature = "compile-time-validation",
    not(feature = "strict-compile-time-validation")
))]
fn step_validation_error(
    steps: &[crate::parsing::feature::ParsedStep],
    libraries: Option<&[Box<str>]>,
) -> Option<syn::Error> {
    run_step_validator(steps, libraries, false).err()
}

/// No-validation fallback: step resolution happens entirely at runtime.
#[cfg(not(feature = "compile-time-validation"))]
fn step_validation_error(
    steps: &[crate::parsing::feature::ParsedStep],
    libraries: Option<&[Box<str>]>,
) -> Option<syn::Error> {
    let _ = (steps, libraries);
    None
}

/// Dispatch to the scoped or unscoped validator for this build.
///
/// Only compiled when a validation feature is enabled: the `validation::steps`
/// module is itself feature-gated, so referencing it unconditionally here would
/// break builds that opt out of compile-time validation.
#[cfg(any(
    feature = "compile-time-validation",
    feature = "strict-compile-time-validation"
))]
fn run_step_validator(
    steps: &[crate::parsing::feature::ParsedStep],
    libraries: Option<&[Box<str>]>,
    strict: bool,
) -> Result<(), syn::Error> {
    libraries.map_or_else(
        || crate::validation::steps::validate_steps_exist(steps, strict),
        |libraries| {
            crate::validation::steps::validate_steps_exist_in_scope(steps, libraries, strict)
        },
    )
}
