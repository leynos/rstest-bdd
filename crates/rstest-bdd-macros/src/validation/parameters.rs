//! Validation for function parameters against block-local Examples headers.
//!
//! A handwritten `#[scenario]` binds its Rust parameters by name. Generated
//! `#[case(...)]` cells follow the signature's declaration order, so a block
//! may reorder its columns or add an unused column without disturbing the
//! user's parameters.
//!
//! The rules are:
//!
//! - Every column common to all emitting blocks needs a matching parameter, preserving the
//!   diagnostic uniform tables always had.
//! - A parameter that matches a column anywhere must find that column in every emitting block;
//!   otherwise some rows would have no value for it.
//! - Columns declared by only some blocks, and not requested by any parameter, are ignored. They
//!   still participate in step substitution.
//! - Parameters unrelated to the Examples table stay on the fixture path.
//! - Underscore-prefixed parameter names bind after stripping one underscore.

use std::collections::HashMap;

use proc_macro2::TokenStream;

use crate::{
    parsing::examples::{ExampleBlock, ExampleTable},
    utils::{
        errors::error_to_tokens,
        pattern::{has_case_attribute, ident_matches_normalized},
    },
    validation::examples::validate_emitting_block_headers,
};

/// A typed, identifier-bound argument that may receive an Examples cell.
struct CaseParam {
    /// Position in `sig.inputs`, used to add the `#[case]` marker.
    index: usize,
    /// Name matched against block headers.
    ident: syn::Ident,
    /// Whether the user already marked the parameter with `#[case]`.
    is_explicit: bool,
}

/// Adds rstest's `case` attribute to an argument when needed.
fn add_case_attribute_if_missing(arg: &mut syn::FnArg) {
    if let syn::FnArg::Typed(p) = arg
        && !has_case_attribute(p)
    {
        p.attrs.push(syn::parse_quote!(#[case]));
    }
}

/// Process scenario outline examples and modify function parameters.
pub(crate) fn process_scenario_outline_examples(
    sig: &mut syn::Signature,
    examples: Option<&ExampleTable>,
) -> Result<(), TokenStream> {
    // A table with no surviving rows generates no cases, so the regular
    // single-test shape must not require a parameter for each header.
    let Some(examples) = examples.filter(|examples| examples.has_cases()) else {
        return Ok(());
    };
    validate_emitting_block_headers(examples, syn::spanned::Spanned::span(sig))?;
    let blocks: Vec<&ExampleBlock> = examples
        .blocks
        .iter()
        .filter(|block| block.rows.iter().any(|row| row.as_case().is_some()))
        .collect();
    if blocks.is_empty() {
        return Ok(());
    }

    let params = collect_case_params(sig)?;
    let (bound, case_indices) = bind_columns_to_params(&params, &blocks)?;

    ensure_common_headers_bound(sig, &blocks, &bound)?;
    mark_case_args(sig, &case_indices);
    Ok(())
}

/// Reject a column that every emitting block declares but no parameter binds.
///
/// Preserves the diagnostic uniform tables always had for a missing parameter.
fn ensure_common_headers_bound(
    sig: &syn::Signature,
    blocks: &[&ExampleBlock],
    bound: &HashMap<String, syn::Ident>,
) -> Result<(), TokenStream> {
    for header in common_headers(blocks) {
        if !bound.contains_key(&header) {
            return Err(create_parameter_mismatch_error(sig, &header));
        }
    }
    Ok(())
}

/// Add `#[case]` to each signature argument that binds an Examples column.
fn mark_case_args(sig: &mut syn::Signature, case_indices: &[usize]) {
    for &index in case_indices {
        if let Some(arg) = sig.inputs.iter_mut().nth(index) {
            add_case_attribute_if_missing(arg);
        }
    }
}

/// Resolve which column each candidate parameter binds, rejecting conflicts.
///
/// A parameter joins the case set when it is explicitly marked or when its
/// name matches a column somewhere. Resolution then requires that column to
/// exist exactly once in every emitting block, so no row can be left without a
/// value or with two.
fn bind_columns_to_params(
    params: &[CaseParam],
    blocks: &[&ExampleBlock],
) -> Result<(HashMap<String, syn::Ident>, Vec<usize>), TokenStream> {
    let mut bound = HashMap::new();
    let mut case_indices = Vec::new();

    for param in params {
        let matches_by_block = blocks
            .iter()
            .map(|block| matching_headers(&param.ident, block))
            .collect::<Vec<_>>();
        let is_bound = matches_by_block.iter().any(|headers| !headers.is_empty());
        if !(param.is_explicit || is_bound) {
            continue;
        }

        let header = resolve_bound_header(&param.ident, &matches_by_block, blocks)?;
        if let Some(previous) = bound.insert(header.clone(), param.ident.clone()) {
            return Err(duplicate_binding_error(&header, &previous, &param.ident));
        }
        case_indices.push(param.index);
    }

    Ok((bound, case_indices))
}

/// Collect the typed arguments that could receive a case value.
fn collect_case_params(sig: &syn::Signature) -> Result<Vec<CaseParam>, TokenStream> {
    let mut params = Vec::new();
    for (index, arg) in sig.inputs.iter().enumerate() {
        let syn::FnArg::Typed(pat_ty) = arg else {
            continue;
        };
        let is_explicit = has_case_attribute(pat_ty);
        match &*pat_ty.pat {
            syn::Pat::Ident(ident) => params.push(CaseParam {
                index,
                ident: ident.ident.clone(),
                is_explicit,
            }),
            _ if is_explicit => return Err(non_identifier_case_param_error(pat_ty)),
            _ => {}
        }
    }
    Ok(params)
}

/// Return the headers in `block` that bind an argument named `ident`.
fn matching_headers<'a>(ident: &syn::Ident, block: &'a ExampleBlock) -> Vec<&'a String> {
    block
        .headers
        .iter()
        .filter(|header| ident_matches_normalized(ident, header))
        .collect()
}

/// Resolve the single header a parameter binds across every emitting block.
fn resolve_bound_header(
    ident: &syn::Ident,
    matches_by_block: &[Vec<&String>],
    blocks: &[&ExampleBlock],
) -> Result<String, TokenStream> {
    if matches_by_block.iter().all(Vec::is_empty) {
        return Err(unmatched_explicit_case_error(ident, blocks));
    }

    let mut resolved = None;
    for (block, headers) in blocks.iter().zip(matches_by_block) {
        match headers.as_slice() {
            [] => return Err(missing_column_in_block_error(ident, block)),
            [header] => resolved = Some((*header).clone()),
            _ => return Err(ambiguous_column_error(ident, block, headers)),
        }
    }

    resolved.ok_or_else(|| unmatched_explicit_case_error(ident, blocks))
}

/// Columns every emitting block declares, in the first block's order.
fn common_headers(blocks: &[&ExampleBlock]) -> Vec<String> {
    let Some(first) = blocks.first() else {
        return Vec::new();
    };
    first
        .headers
        .iter()
        .filter(|header| blocks.iter().all(|block| block.headers.contains(*header)))
        .cloned()
        .collect()
}

/// Builds the diagnostic for a common column without a parameter.
fn create_parameter_mismatch_error(sig: &syn::Signature, header: &str) -> TokenStream {
    let available_params: Vec<String> = sig
        .inputs
        .iter()
        .filter_map(|arg| match arg {
            syn::FnArg::Typed(p) => match &*p.pat {
                syn::Pat::Ident(id) => Some(id.ident.to_string()),
                _ => None,
            },
            syn::FnArg::Receiver(_) => None,
        })
        .collect();
    let msg = format!(
        "parameter `{header}` not found for scenario outline column. Available parameters: [{}]",
        available_params.join(", ")
    );
    error_to_tokens(&syn::Error::new_spanned(sig, msg))
}

/// Builds the diagnostic for a block missing a requested column.
fn missing_column_in_block_error(ident: &syn::Ident, block: &ExampleBlock) -> TokenStream {
    let msg = format!(
        concat!(
            "parameter `{}` matches an Examples column that is missing from {}. Every case ",
            "parameter must resolve in every Examples block. Available columns there: [{}]",
        ),
        ident,
        block.describe(),
        block.headers.join(", "),
    );
    error_to_tokens(&syn::Error::new_spanned(ident, msg))
}

/// Builds the diagnostic for a parameter that matches several headers.
fn ambiguous_column_error(
    ident: &syn::Ident,
    block: &ExampleBlock,
    headers: &[&String],
) -> TokenStream {
    let matches = headers
        .iter()
        .map(|header| format!("`{header}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let msg = format!(
        concat!(
            "parameter `{}` matches multiple Examples columns in {}: {}. ",
            "Rename the parameter or the columns so the binding is unambiguous",
        ),
        ident,
        block.describe(),
        matches,
    );
    error_to_tokens(&syn::Error::new_spanned(ident, msg))
}

/// Builds the diagnostic for an explicit `#[case]` with no column.
fn unmatched_explicit_case_error(ident: &syn::Ident, blocks: &[&ExampleBlock]) -> TokenStream {
    let available = blocks
        .iter()
        .map(|block| format!("[{}]", block.headers.join(", ")))
        .collect::<Vec<_>>()
        .join("; ");
    let msg = format!(
        concat!(
            "parameter `{}` is marked with #[case] but matches no Examples column. ",
            "Block headers: {}",
        ),
        ident, available,
    );
    error_to_tokens(&syn::Error::new_spanned(ident, msg))
}

/// Builds the diagnostic for a column bound by two parameters.
fn duplicate_binding_error(
    header: &str,
    previous: &syn::Ident,
    current: &syn::Ident,
) -> TokenStream {
    let msg = format!(
        concat!(
            "Examples column `{}` is bound by more than one parameter: ",
            "`{}` and `{}`",
        ),
        header, previous, current,
    );
    error_to_tokens(&syn::Error::new_spanned(current, msg))
}

/// Builds the diagnostic for a non-identifier `#[case]` parameter.
fn non_identifier_case_param_error(pat_ty: &syn::PatType) -> TokenStream {
    error_to_tokens(&syn::Error::new_spanned(
        pat_ty,
        "Examples case parameters must bind to an identifier so the column can be matched by name",
    ))
}

#[cfg(test)]
#[path = "parameters_tests.rs"]
mod tests;
