//! Argument parsing for `#[scenario]` covering required `path`, mutually
//! exclusive `index`/`name` selectors, optional tag filters, optional harness
//! adapter and attribute policy paths, and an optional `skip_unless`
//! precondition. Reports duplicates and conflicts with combined `syn::Error`s.
use proc_macro2::Span;
use quote::{format_ident, quote};
use syn::{
    LitInt,
    LitStr,
    parse::{Parse, ParseStream},
    punctuated::Punctuated,
    spanned::Spanned,
    token::Comma,
};

use crate::macros::args::set_once_arg;

mod attributes;
mod selector;

pub(super) use attributes::AttributeSelection;
use attributes::parse_attribute_selection;
pub(super) use selector::ScenarioSelector;
use selector::{SelectorArg, set_selector};

impl AttributeSelection {
    /// The explicit attribute-policy path, when one was supplied.
    pub(super) fn policy_path(&self) -> Option<&syn::Path> {
        match self {
            Self::Policy(path) => Some(path),
            Self::Omitted | Self::Callable { .. } => None,
        }
    }

    /// Whether the empty list selected callable emission.
    pub(super) fn is_callable(&self) -> bool { matches!(self, Self::Callable { .. }) }

    /// The source span used for diagnostics about this selection.
    pub(super) fn span(&self) -> Span {
        match self {
            Self::Omitted => Span::call_site(),
            Self::Policy(path) => path.span(),
            Self::Callable { span } => *span,
        }
    }
}

/// Internal data used by the macros implementation.
pub(super) struct ScenarioArgs {
    /// Stores the internal `path` value.
    pub(super) path: LitStr,
    /// Stores the internal `selector` value.
    pub(super) selector: Option<ScenarioSelector>,
    /// Stores the internal `tag_filter` value.
    pub(super) tag_filter: Option<LitStr>,
    /// Stores the internal `harness` value.
    pub(super) harness: Option<syn::Path>,
    /// How the explicit `attributes` argument selects emission.
    pub(super) attributes: AttributeSelection,
    /// Explicitly selected step libraries.
    pub(super) libraries: Option<Vec<syn::Path>>,
    /// Optional `fn() -> Result<(), E>` guard evaluated before the first step.
    pub(super) skip_unless: Option<syn::Path>,
}

/// Documents the internal `ScenarioArg` item.
enum ScenarioArg {
    /// Represents the internal validation outcome.
    Path(LitStr),
    /// Represents the internal validation outcome.
    Index(LitInt),
    /// Represents the internal validation outcome.
    Name(LitStr),
    /// Represents the internal validation outcome.
    Tags(LitStr),
    /// Represents the internal validation outcome.
    Harness(syn::Path),
    /// How the explicit `attributes` argument selects emission, with the
    /// keyword span so a repeat can point at its own token.
    Attributes(AttributeSelection, Span),
    /// Closed list of selected step libraries.
    Libraries(Vec<syn::Path>),
    /// Precondition evaluated before the first step.
    SkipUnless(syn::Path),
}
impl Parse for ScenarioArg {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        if input.peek(LitStr) {
            Ok(Self::Path(input.parse()?))
        } else {
            Self::parse_named(input)
        }
    }
}
impl ScenarioArg {
    /// Parse a named `#[scenario]` argument.
    fn parse_named(input: ParseStream<'_>) -> syn::Result<Self> {
        let ident: syn::Ident = input.parse()?;
        input.parse::<syn::token::Eq>()?;
        let name = ident.to_string();
        let keyword_span = ident.span();
        match name.as_str() {
            "path" => Ok(Self::Path(input.parse()?)),
            "index" => Ok(Self::Index(input.parse()?)),
            "name" => Ok(Self::Name(input.parse()?)),
            "tags" => Ok(Self::Tags(input.parse()?)),
            "harness" => Ok(Self::Harness(input.parse()?)),
            "attributes" => Self::attributes(input, keyword_span),
            "libraries" => Ok(Self::Libraries(parse_libraries(input)?)),
            "skip_unless" => Ok(Self::SkipUnless(input.parse()?)),
            _ => Err(input.error(concat!(
                "expected `path`, `index`, `name`, `tags`, `harness`, `attributes`, ",
                "`libraries`, or `skip_unless`",
            ))),
        }
    }

    /// Parse the `attributes` value, anchored on the keyword's span.
    fn attributes(input: ParseStream<'_>, keyword_span: Span) -> syn::Result<Self> {
        let selection = parse_attribute_selection(input, keyword_span)?;
        Ok(Self::Attributes(selection, keyword_span))
    }
}
/// Parse the closed list supplied to `libraries = [path, ...]`.
fn parse_libraries(input: ParseStream<'_>) -> syn::Result<Vec<syn::Path>> {
    let content;
    syn::bracketed!(content in input);
    Ok(Punctuated::<syn::Path, Comma>::parse_terminated(&content)?
        .into_iter()
        .collect())
}

impl Parse for ScenarioArgs {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let args = Punctuated::<ScenarioArg, Comma>::parse_terminated(input)?;
        let mut path = None;
        let mut selector = None;
        let mut tag_filter = None;
        let mut harness = None;
        let mut attributes = AttributeSelection::Omitted;
        let mut libraries = None;
        let mut skip_unless = None;

        for arg in args {
            match arg {
                ScenarioArg::Path(lit) => set_once_arg(&mut path, lit, "path", input)?,
                ScenarioArg::Index(i) => set_selector(&mut selector, SelectorArg::Index(&i))?,
                ScenarioArg::Name(lit) => set_selector(&mut selector, SelectorArg::Name(&lit))?,
                ScenarioArg::Tags(lit) => set_once_arg(&mut tag_filter, lit, "tags", input)?,
                ScenarioArg::Harness(p) => {
                    set_once_arg(&mut harness, p, "harness", input)?;
                }
                ScenarioArg::Attributes(selection, keyword_span) => {
                    set_attribute_selection(&mut attributes, selection, keyword_span)?;
                }
                ScenarioArg::Libraries(paths) => {
                    validate_unique_libraries(&paths)?;
                    set_once_arg(&mut libraries, paths, "libraries", input)?;
                }
                ScenarioArg::SkipUnless(path) => {
                    set_once_arg(&mut skip_unless, path, "skip_unless", input)?;
                }
            }
        }

        let path = path.ok_or_else(|| input.error("`path` argument is required"))?;

        Ok(Self {
            path,
            selector,
            tag_filter,
            harness,
            attributes,
            libraries,
            skip_unless,
        })
    }
}

/// Store the first `attributes` selection, rejecting a repeat.
///
/// `AttributeSelection` is not an `Option`, so the shared `set_once_arg`
/// helper cannot express the absent state. The repeat is reported on the
/// repeated keyword's own span: `ParseStream::error` would describe the end of
/// the argument list and underline the whole invocation, which is misleading
/// for a duplicate that appears before the end.
fn set_attribute_selection(
    slot: &mut AttributeSelection,
    selection: AttributeSelection,
    keyword_span: Span,
) -> syn::Result<()> {
    if !matches!(slot, AttributeSelection::Omitted) {
        return Err(syn::Error::new(
            keyword_span,
            "duplicate `attributes` argument",
        ));
    }
    *slot = selection;
    Ok(())
}

/// Reject a repeated library path before it can create duplicate candidates.
fn validate_unique_libraries(libraries: &[syn::Path]) -> syn::Result<()> {
    let mut seen = std::collections::HashSet::new();
    for library in libraries {
        let rendered = quote::quote!(#library).to_string();
        if !seen.insert(rendered) {
            return Err(syn::Error::new_spanned(
                library,
                "duplicate step library in `libraries` argument",
            ));
        }
    }
    Ok(())
}
/// Generate the runtime scope expression for the selected module paths.
pub(super) fn library_scope_tokens(libraries: Option<&[syn::Path]>) -> proc_macro2::TokenStream {
    let runtime = crate::codegen::rstest_bdd_path();
    let Some(libraries) = libraries else {
        return quote! { #runtime::StepScope::global() };
    };
    let markers: Vec<_> = libraries.iter().map(library_marker_path).collect();
    quote! { #runtime::StepScope::new(&[#(#markers),*]) }
}

/// Convert selected Rust library paths into local validation identities.
///
/// These names are intentionally used only for definitions visible to the
/// current macro process. Cross-crate and out-of-line definitions remain
/// runtime-authoritative.
pub(super) fn library_validation_names(libraries: &[syn::Path]) -> Vec<Box<str>> {
    libraries
        .iter()
        .map(|path| {
            path.segments
                .iter()
                .filter(|segment| {
                    !matches!(
                        segment.ident.to_string().as_str(),
                        "crate" | "self" | "super"
                    )
                })
                .map(|segment| segment.ident.to_string())
                .collect::<Vec<_>>()
                .join("::")
                .into_boxed_str()
        })
        .collect()
}
/// Convert one selected library module path into its generated marker path.
fn library_marker_path(path: &syn::Path) -> proc_macro2::TokenStream {
    if is_builtin_global_library(path) {
        return quote! { #path::STEP_LIBRARY };
    }
    let mut parent = path.clone();
    let Some(last) = parent.segments.pop() else {
        return quote! { compile_error!("step library path cannot be empty") };
    };
    let marker = format_ident!("__RSTEST_BDD_STEP_LIBRARY_{}", last.ident);
    if parent.segments.is_empty() {
        quote! { #marker }
    } else {
        quote! { #parent::#marker }
    }
}

/// Recognize only the built-in global library for the resolved runtime crate.
fn is_builtin_global_library(path: &syn::Path) -> bool {
    let Ok(runtime) = syn::parse2::<syn::Path>(crate::codegen::rstest_bdd_path()) else {
        return false;
    };
    path.segments.len() == runtime.segments.len() + 1
        && path
            .segments
            .iter()
            .zip(&runtime.segments)
            .all(|(selected, expected)| selected.ident == expected.ident)
        && path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "global")
}
#[cfg(test)]
mod tests;
