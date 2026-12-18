//! Validation for callable `#[scenario(..., attributes = [])]` expansions.
//!
//! Callable emission produces a plain synchronous function with no test
//! wrapper, so the macro must reject constructs that only a test harness could
//! satisfy: an async signature, parameters (including `rstest` fixtures), a
//! scenario outline with `Examples` rows, and attributes that would turn the
//! function into a test. These checks run before fixture extraction and before
//! any native warning is emitted, so a rejected configuration never produces a
//! warning about the same expansion.

use proc_macro2::TokenStream as TokenStream2;
use syn::spanned::Spanned;

use super::args::{AttributeSelection, ScenarioArgs};
use crate::parsing::feature::ScenarioData;

/// Reject a signature that cannot be called directly by a doctest.
pub(super) fn validate_signature(sig: &syn::Signature) -> syn::Result<()> {
    if let Some(asyncness) = &sig.asyncness {
        return Err(syn::Error::new(
            asyncness.span(),
            concat!(
                "`#[scenario(..., attributes = [])]` emits a plain callable function; ",
                "an async callable scenario would require the caller to supply an executor. ",
                "Remove `async`, or restore a test attribute policy."
            ),
        ));
    }

    if let Some(parameter) = sig.inputs.first() {
        return Err(syn::Error::new(
            parameter_span(parameter),
            concat!(
                "`#[scenario(..., attributes = [])]` emits a plain callable function and cannot ",
                "take function parameters because no test harness supplies them. Remove the ",
                "parameters, or restore a test attribute policy."
            ),
        ));
    }

    Ok(())
}

/// The span of the first token naming one function parameter.
///
/// Anchoring on the parameter's name keeps the diagnostic on one identifier
/// token. A fixture parameter carrying `#[from(...)]` would otherwise start
/// its span at an attribute group, whose underlined width rustc renders
/// differently on Windows.
fn parameter_span(parameter: &syn::FnArg) -> proc_macro2::Span {
    match parameter {
        syn::FnArg::Receiver(receiver) => receiver.self_token.span,
        syn::FnArg::Typed(typed) => typed.pat.span(),
    }
}

/// Reject attributes that would make the emitted function a test item.
///
/// The predicate covers the executor-shaped attributes the attribute resolver
/// understands plus the test-helper attributes that only a test harness can
/// consume. Ordinary source attributes such as `cfg` and `doc` are preserved.
/// Conditional attributes that expand to a test attribute cannot be evaluated
/// by a procedural macro, so the documentation asks callers to avoid them.
pub(super) fn validate_attributes(attrs: &[syn::Attribute]) -> syn::Result<()> {
    for attr in attrs {
        if !is_test_wrapper_attribute(attr) {
            continue;
        }
        let written = render_path(attr);
        return Err(syn::Error::new(
            attr.path().span(),
            format!(
                concat!(
                    "`#[scenario(..., attributes = [])]` emits a plain callable function, but ",
                    "`#[{}]` turns it into a test. Remove the attribute, or restore a ",
                    "test attribute policy."
                ),
                written
            ),
        ));
    }
    Ok(())
}

/// Reject a selected scenario outline before case attributes are generated.
pub(super) fn reject_outline(
    selection: &AttributeSelection,
    has_examples: bool,
) -> syn::Result<()> {
    if selection.is_callable() && has_examples {
        return Err(syn::Error::new(
            selection.span(),
            concat!(
                "`#[scenario(..., attributes = [])]` emits no test wrapper, so a scenario ",
                "outline's Examples rows cannot be run. Select a row-free scenario by `index` ",
                "or `name`, or restore a test attribute policy."
            ),
        ));
    }
    Ok(())
}

/// Reject a callable expansion the generated function cannot satisfy.
///
/// Callable emission has no test wrapper, so an `async fn`, any function
/// parameter, and a test-wrapper attribute are all unusable. The checks run
/// before the feature is parsed and before any warning is emitted, so a
/// rejected configuration never produces a warning beside its error.
pub(super) fn validate_callable(
    args: &ScenarioArgs,
    item_fn: &syn::ItemFn,
) -> Result<(), TokenStream2> {
    if !args.attributes.is_callable() {
        return Ok(());
    }
    validate_signature(&item_fn.sig)
        .and_then(|()| validate_attributes(&item_fn.attrs))
        .map_err(syn::Error::into_compile_error)
}

/// Reject a callable expansion that selected a scenario outline.
///
/// Callable emission has no test wrapper to supply the hidden case index, so
/// an outline with `Examples` rows cannot be run. The rejection uses the
/// `attributes = []` span so the diagnostic points at the opt-in.
pub(super) fn reject_callable_outline(
    args: &ScenarioArgs,
    data: &ScenarioData,
) -> Result<(), TokenStream2> {
    reject_outline(&args.attributes, data.examples.is_some())
        .map_err(syn::Error::into_compile_error)
}

/// Whether an attribute is an executor or test helper that needs a test
/// wrapper.
fn is_test_wrapper_attribute(attr: &syn::Attribute) -> bool {
    attr.path().segments.last().is_some_and(|segment| {
        matches!(
            segment.ident.to_string().as_str(),
            "test" | "test_case" | "rstest" | "test_attr" | "case" | "should_panic" | "ignore"
        )
    })
}

/// Render an attribute's path the way the diagnostic spells it.
fn render_path(attr: &syn::Attribute) -> String {
    attr.path()
        .segments
        .iter()
        .map(|segment| segment.ident.to_string())
        .collect::<Vec<_>>()
        .join("::")
}

#[cfg(test)]
mod tests;
