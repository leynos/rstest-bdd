//! Classifier for the explicit `#[docstring]` and `#[docstring(with = ...)]`
//! parameter markers.
//!
//! The legacy `docstring: String` shape is still recognized implicitly by
//! [`super::classify_docstring`]. This module owns the explicit forms, which
//! accept any parameter name and type and bind either an owned `DocString` or
//! the output of a fallible caller-provided decoder.

use syn::parse::Parser;

use super::{super::DocStringBinding, Arg, ExtractedArgs, normalize_param_name};

/// Diagnostic for more than one `DocString` parameter in one signature.
const DUPLICATE_DOCSTRING_ERROR: &str =
    "only one docstring parameter is permitted per step function";
/// Diagnostic for combining `#[docstring]` with `#[from]`.
const DOCSTRING_WITH_FROM_ERROR: &str = "`#[docstring]` cannot be combined with `#[from]`";
/// Diagnostic for combining `#[docstring]` with `#[datatable]`.
const DOCSTRING_WITH_DATATABLE_ERROR: &str =
    "`#[docstring]` cannot be combined with `#[datatable]`";
/// Diagnostic for combining `#[docstring]` with `#[step_args]`.
const DOCSTRING_WITH_STEP_ARGS_ERROR: &str =
    "`#[docstring]` cannot be combined with `#[step_args]`";
/// Diagnostic for combining `#[docstring]` with `#[harness_context]`.
const DOCSTRING_WITH_HARNESS_CONTEXT_ERROR: &str =
    "`#[docstring]` cannot be combined with `#[harness_context]`";
/// Diagnostic for an unknown key in the `#[docstring(...)]` list.
const DOCSTRING_UNKNOWN_KEY_ERROR: &str = "`#[docstring(...)]` accepts only `with = <callable>`";

/// Parsed contents of one `#[docstring]` attribute.
#[derive(Clone)]
enum DocStringMarker {
    /// A bare `#[docstring]` marker.
    Bare,
    /// `#[docstring(with = path)]`.
    With(syn::Path),
}

/// Parse one `#[docstring]` attribute's meta.
fn parse_marker(attr: &syn::Attribute) -> syn::Result<DocStringMarker> {
    match &attr.meta {
        syn::Meta::Path(_) => Ok(DocStringMarker::Bare),
        syn::Meta::List(list) => parse_marker_list(attr, list),
        syn::Meta::NameValue(_) => Err(syn::Error::new_spanned(
            attr,
            "`#[docstring]` takes either no arguments or `with = <callable>`",
        )),
    }
}

/// Parse the parenthesized `with = path` form, rejecting any other key.
fn parse_marker_list(attr: &syn::Attribute, list: &syn::MetaList) -> syn::Result<DocStringMarker> {
    let mut found = None;
    let mut duplicate = false;
    let parser = syn::meta::parser(|meta| {
        if !meta.path.is_ident("with") {
            return Err(meta.error(DOCSTRING_UNKNOWN_KEY_ERROR));
        }
        let decoder: syn::Path = meta.value()?.parse()?;
        if found.replace(decoder).is_some() {
            duplicate = true;
        }
        Ok(())
    });
    parser.parse2(list.tokens.clone())?;
    let decoder = found.ok_or_else(|| {
        syn::Error::new_spanned(attr, "`#[docstring()]` requires `with = <callable>`")
    })?;
    if duplicate {
        return Err(syn::Error::new_spanned(attr, DOCSTRING_UNKNOWN_KEY_ERROR));
    }
    Ok(DocStringMarker::With(decoder))
}

/// Whether `arg` carries an explicit `#[docstring]` marker.
///
/// The marker claims the parameter before the harness-extractor stage, so an
/// extractor-shaped decoder output such as `app::Harness<T>` is classified as
/// a `DocString` binding rather than a harness extractor. A malformed or
/// duplicate marker still reaches [`classify_docstring_binding`] and receives
/// its own diagnostic.
pub(crate) fn has_docstring_marker(arg: &syn::PatType) -> bool {
    arg.attrs
        .iter()
        .any(|attribute| attribute.path().is_ident("docstring"))
}

/// Extract a `#[docstring]` marker, validating conflicts and returning the
/// chosen binding when the marker is present.
///
/// The marker attribute is removed from `arg` in place so it cannot leak into
/// generated code.
fn extract_binding(
    st: &ExtractedArgs,
    arg: &mut syn::PatType,
    pat: &syn::Ident,
    placeholders: &std::collections::HashSet<String>,
) -> syn::Result<Option<DocStringBinding>> {
    let matching: Vec<syn::Attribute> = arg
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("docstring"))
        .cloned()
        .collect();
    let mut matching = matching.iter();
    let Some(first) = matching.next() else {
        return Ok(None);
    };
    if let Some(second) = matching.next() {
        return Err(syn::Error::new_spanned(
            second,
            "duplicate `#[docstring]` attribute",
        ));
    }
    let marker = parse_marker(first)?;
    arg.attrs
        .retain(|attribute| !attribute.path().is_ident("docstring"));

    validate_docstring_conflicts(st, arg, pat, placeholders)?;
    if st.docstring_idx.is_some() {
        return Err(syn::Error::new_spanned(arg, DUPLICATE_DOCSTRING_ERROR));
    }
    Ok(Some(match marker {
        DocStringMarker::Bare => DocStringBinding::Owned,
        DocStringMarker::With(decoder) => DocStringBinding::Decoded { decoder },
    }))
}

/// Reject combinations that cannot be honoured alongside `#[docstring]`.
fn validate_docstring_conflicts(
    st: &ExtractedArgs,
    arg: &syn::PatType,
    pat: &syn::Ident,
    placeholders: &std::collections::HashSet<String>,
) -> syn::Result<()> {
    for (attr_name, message) in [
        ("from", DOCSTRING_WITH_FROM_ERROR),
        ("datatable", DOCSTRING_WITH_DATATABLE_ERROR),
        ("step_args", DOCSTRING_WITH_STEP_ARGS_ERROR),
        ("harness_context", DOCSTRING_WITH_HARNESS_CONTEXT_ERROR),
    ] {
        if arg
            .attrs
            .iter()
            .any(|attribute| attribute.path().is_ident(attr_name))
        {
            return Err(syn::Error::new_spanned(arg, message));
        }
    }
    let rendered = pat.to_string();
    let normalized = normalize_param_name(&rendered);
    if placeholders.contains(normalized) || st.blocked_placeholders.contains(normalized) {
        return Err(syn::Error::new_spanned(
            arg,
            format!("`#[docstring]` parameter `{pat}` conflicts with a step placeholder"),
        ));
    }
    Ok(())
}

/// Classify a parameter carrying the explicit `#[docstring]` marker.
pub(crate) fn classify_docstring_binding(
    st: &mut ExtractedArgs,
    arg: &mut syn::PatType,
    pat: &syn::Ident,
    placeholders: &std::collections::HashSet<String>,
) -> syn::Result<bool> {
    let Some(binding) = extract_binding(st, arg, pat, placeholders)? else {
        return Ok(false);
    };
    let idx = st.push(Arg::DocString {
        pat: pat.clone(),
        binding,
    });
    st.docstring_idx = Some(idx);
    Ok(true)
}
