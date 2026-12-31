//! Function-parameter parsing for Rust step indexing.
//!
//! Converts `syn` function signatures into [`IndexedStepParameter`] records,
//! classifying each parameter as a data table, doc string, or step-struct
//! argument using the same conventions as the `rstest-bdd` macros. Type
//! rendering is delegated to the sibling [`type_render`](super::type_render)
//! module.

use super::{IndexedStepParameter, type_render};

/// Parse function parameters into indexed step parameters.
pub(super) fn parse_function_parameters(
    sig_inputs: &syn::punctuated::Punctuated<syn::FnArg, syn::token::Comma>,
) -> Vec<IndexedStepParameter> {
    sig_inputs
        .iter()
        .map(|input| match input {
            syn::FnArg::Receiver(_) => IndexedStepParameter {
                name: Some("self".to_owned()),
                ty: "Self".to_owned(),
                is_datatable: false,
                is_docstring: false,
                is_step_struct: false,
            },
            syn::FnArg::Typed(pat_type) => {
                let name = param_name(&pat_type.pat);
                let ty = type_render::render_type(&pat_type.ty);
                let is_datatable = parameter_is_datatable(pat_type, name.as_deref());
                let is_docstring = parameter_is_docstring(pat_type, name.as_deref());
                let is_step_struct = parameter_is_step_struct(pat_type);
                IndexedStepParameter {
                    name,
                    ty,
                    is_datatable,
                    is_docstring,
                    is_step_struct,
                }
            }
        })
        .collect()
}

/// Extract an identifier name from a parameter pattern.
fn param_name(pat: &syn::Pat) -> Option<String> {
    match pat {
        syn::Pat::Ident(pat_ident) => Some(pat_ident.ident.to_string()),
        _ => None,
    }
}

/// Determine whether a parameter represents a Gherkin data table.
fn parameter_is_datatable(pat_type: &syn::PatType, name: Option<&str>) -> bool {
    if name.is_some_and(|value| value == "datatable") {
        return true;
    }

    pat_type.attrs.iter().any(|attr| {
        attr.path()
            .segments
            .last()
            .is_some_and(|seg| seg.ident == "datatable")
    })
}

/// Check if a parameter has the `#[step_args]` attribute.
///
/// Step struct parameters bundle all placeholders into a single struct,
/// so they should be counted as step arguments regardless of their name.
fn parameter_is_step_struct(pat_type: &syn::PatType) -> bool {
    pat_type.attrs.iter().any(|attr| {
        attr.path()
            .segments
            .last()
            .is_some_and(|seg| seg.ident == "step_args")
    })
}

/// Determine whether a parameter represents a Gherkin doc string.
///
/// A parameter is a doc string when it carries the explicit `#[docstring]`
/// marker (with or without `with = decoder`), when it is named `docstring`
/// with a plain `String` type (the legacy shape), or when its type is the
/// canonical `DocString` value.
fn parameter_is_docstring(pat_type: &syn::PatType, name: Option<&str>) -> bool {
    if has_docstring_attribute(pat_type) {
        return true;
    }
    if type_is_docstring(&pat_type.ty) {
        return true;
    }
    name.is_some_and(|value| value == "docstring") && type_is_string(&pat_type.ty)
}

/// Whether the parameter carries a `#[docstring]` or `#[docstring(...)]`
/// attribute, including when written with a crate-qualified path.
fn has_docstring_attribute(pat_type: &syn::PatType) -> bool {
    pat_type.attrs.iter().any(|attr| {
        attr.path()
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "docstring")
    })
}

/// Whether a type names the canonical `DocString` value, bare or qualified.
fn type_is_docstring(ty: &syn::Type) -> bool {
    let syn::Type::Path(type_path) = ty else {
        return false;
    };
    if type_path.qself.is_some() {
        return false;
    }
    type_path
        .path
        .segments
        .last()
        .is_some_and(|segment| path_segment_is(segment, "DocString"))
}

/// Whether a type names the standard `String`, either bare (`String`) or
/// fully qualified through its owning module (`std::string::String` /
/// `alloc::string::String`).
fn type_is_string(ty: &syn::Type) -> bool {
    let syn::Type::Path(type_path) = ty else {
        return false;
    };
    if type_path.qself.is_some() || type_path.path.leading_colon.is_some() {
        return false;
    }

    let mut segments = type_path.path.segments.iter();
    match (
        segments.next(),
        segments.next(),
        segments.next(),
        segments.next(),
    ) {
        (Some(name), None, None, None) => path_segment_is(name, "String"),
        (Some(root), Some(module), Some(name), None) => {
            (path_segment_is(root, "std") || path_segment_is(root, "alloc"))
                && path_segment_is(module, "string")
                && path_segment_is(name, "String")
        }
        _ => false,
    }
}

/// Whether a path segment names `expected` without generic arguments.
fn path_segment_is(segment: &syn::PathSegment, expected: &str) -> bool {
    segment.ident == expected && matches!(segment.arguments, syn::PathArguments::None)
}
