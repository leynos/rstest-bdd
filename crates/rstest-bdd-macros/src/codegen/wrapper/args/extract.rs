//! Parameter extraction pipeline turning step function signatures into [`Arg`] sequences.
//!
//! The module owns the orchestration of placeholder-aware classifiers, ensuring every
//! argument is processed consistently before wrapper codegen starts. Keeping this
//! summary in the header satisfies the project guideline that requires each module to
//! describe its purpose and makes the extraction flow discoverable for contributors.

use std::collections::HashSet;

use proc_macro2::TokenTree;
use quote::ToTokens;
use syn::spanned::Spanned;

use super::{
    ExtractedArgs,
    classify::{
        ClassificationContext,
        classify_datatable,
        classify_docstring,
        classify_docstring_binding,
        classify_fixture_or_step,
        classify_harness_context,
        classify_step_struct,
        extract_step_struct_attribute,
        harness_extractor::{self, ParamLabel},
        has_docstring_marker,
    },
    harness_borrow,
    normalize_param_name,
    ungroup_type,
};

/// Compute a best-effort span for a parameter pattern.
///
/// We prefer producing a span that covers the whole pattern so rustc can
/// underline the full destructuring region. On stable toolchains, procedural
/// macro spans cannot always be joined across tokens, so we fall back to a
/// reasonably informative token span (e.g. the group containing the tuple or
/// struct fields).
fn span_for_pattern(pat: &syn::Pat) -> proc_macro2::Span {
    let tokens: Vec<_> = pat.to_token_stream().into_iter().collect();
    debug_assert!(
        !tokens.is_empty(),
        "syn::Pat should not produce an empty token stream"
    );

    // Prefer highlighting the token group (e.g. tuple/struct destructuring),
    // which tends to underline more of the unsupported syntax than the leading
    // identifier span alone.
    if let Some(group) = tokens.iter().find_map(|token| match token {
        TokenTree::Group(group) => Some(group),
        _ => None,
    }) {
        return group.span();
    }

    tokens
        .first()
        .map_or_else(proc_macro2::Span::call_site, span_for_token_tree)
}

/// Extract the span from a single token tree node.
fn span_for_token_tree(token: &TokenTree) -> proc_macro2::Span {
    match token {
        TokenTree::Group(group) => group.span(),
        TokenTree::Ident(ident) => ident.span(),
        TokenTree::Punct(punct) => punct.span(),
        TokenTree::Literal(literal) => literal.span(),
    }
}

/// The admitted shape of one typed parameter's pattern.
///
/// `Debug` is derived so tests can call `expect_err` on the parser result; the
/// value only matters for its span or identifier, never for its formatting.
#[derive(Debug)]
enum ArgPattern {
    /// A simple identifier, with or without `mut` or `ref`.
    Ident(syn::Ident),
    /// A wildcard, which only the extractor stage may claim.
    Wildcard(proc_macro2::Span),
}

/// Reject a pattern the pipeline cannot classify.
fn unsupported_pattern(pattern: &syn::Pat) -> syn::Error {
    let rendered = pattern.to_token_stream().to_string();
    syn::Error::new(
        span_for_pattern(pattern),
        format!(
            "unsupported parameter pattern `{rendered}`; use a simple identifier (e.g., `arg: T`)"
        ),
    )
}

/// Split one parameter into its type, span information, and admitted pattern.
///
/// Receivers are rejected here. Identifiers are admitted as before. A wildcard
/// is admitted tentatively and rejected by the caller unless the extractor
/// stage claims it (D17); every other pattern keeps today's diagnostic.
fn next_typed_argument(
    input: &mut syn::FnArg,
) -> syn::Result<(&mut syn::PatType, ArgPattern, syn::Type)> {
    let syn::FnArg::Typed(arg) = input else {
        return Err(syn::Error::new_spanned(
            input,
            "methods are not supported; remove `self` from step functions",
        ));
    };
    let pattern = match &*arg.pat {
        syn::Pat::Ident(pat_ident) => ArgPattern::Ident(pat_ident.ident.clone()),
        syn::Pat::Wild(wild) => ArgPattern::Wildcard(wild.span()),
        other => return Err(unsupported_pattern(other)),
    };
    let ty = (*arg.ty).clone();
    Ok((arg, pattern, ty))
}

/// Classifies an argument as a special argument (datatable or docstring) before
/// the pipeline falls back to fixtures/placeholders. Returns `Ok(true)` if one
/// of the special classifiers consumed the argument.
fn classify_special_argument(
    state: &mut ExtractedArgs,
    arg: &mut syn::PatType,
    pat: &syn::Ident,
    ty: &syn::Type,
) -> syn::Result<bool> {
    if classify_datatable(state, arg, pat, ty)? {
        return Ok(true);
    }
    if classify_docstring(state, arg, pat, ty)? {
        return Ok(true);
    }
    Ok(false)
}

/// Classify one function parameter, updating `state` in place.
///
/// The classifiers that consume a parameter are tried in order, and the first
/// that claims it ends the work for that parameter. Ordering matters for
/// `#[harness_context]`: it runs before the placeholder short-circuit so the
/// marker is always consumed. It strips the attribute even when the parameter
/// name matches a step placeholder, and rejects that combination with a
/// targeted diagnostic. Were it placed after the `is_placeholder` check, a
/// placeholder-named parameter would skip it and the marker would leak into
/// generated code as `cannot find attribute`.
fn classify_argument(
    state: &mut ExtractedArgs,
    input: &mut syn::FnArg,
    placeholders: &mut HashSet<String>,
    declared: &HashSet<String>,
) -> syn::Result<()> {
    let (arg, pattern, ty) = next_typed_argument(input)?;
    // An explicit `#[docstring]` marker claims the parameter before the
    // extractor stage: a decoder may legitimately produce a foreign target
    // type whose final path segment reads like an extractor (`app::Harness<T>`),
    // and a conflicting marker must still produce the DocString diagnostic.
    if has_docstring_marker(arg) {
        let pat = simple_ident(pattern)?;
        // `has_docstring_marker` proved the attribute is present, so the
        // classifier either records the binding or returns the diagnostic;
        // it cannot fall through to another stage.
        classify_docstring_binding(state, arg, &pat, placeholders)?;
        return Ok(());
    }
    if let Some(request) = extractor_request(arg, &ty) {
        return harness_extractor::classify_harness_extractor(
            state,
            arg,
            harness_extractor::ExtractorRequest {
                label: parameter_label(pattern, state.args.len()),
                request,
                declared,
            },
        );
    }
    let pat = simple_ident(pattern)?;
    if extract_step_struct_attribute(arg)? {
        return classify_step_struct(state, arg, placeholders);
    }
    if classify_harness_context(state, arg, placeholders)? {
        return Ok(());
    }
    if classify_docstring_binding(state, arg, &pat, placeholders)? {
        return Ok(());
    }
    let is_placeholder = placeholders.contains(&pat.to_string());
    if !is_placeholder && classify_special_argument(state, arg, &pat, &ty)? {
        return Ok(());
    }
    let mut ctx = ClassificationContext::new(state, placeholders);
    classify_step_or_fixture(&mut ctx, arg)
}

/// The borrow request `ty` expresses, unless the parameter opts out.
///
/// A bare `#[from]` or `#[from(other)]` keeps an ordinary fixture whose type
/// merely looks like an extractor; only the reserved name stays in the
/// extractor stage, where it is rejected with a targeted diagnostic. All three
/// reserved-key spellings on a reference type likewise win over the type
/// shape: a legacy `#[harness_context] cx: &app::Harness<u32>`,
/// `#[from(rstest_bdd_harness_context)] cx: &app::Harness<u32>`, or
/// `rstest_bdd_harness_context: &app::Harness<u32>` names an ordinary context,
/// even though `app::Harness`'s final segment looks like an extractor, so the
/// marker or terminal classifier must see it rather than the reference-shape
/// rejection. The owned lookalike exception (D40) is deliberate: an owned
/// reserved-key parameter remains in the extractor stage, and migration uses a
/// non-extractor-shaped alias for the lookalike type.
fn extractor_request(
    arg: &syn::PatType,
    ty: &syn::Type,
) -> Option<harness_extractor::HarnessRequest> {
    if harness_extractor::reads_opt_out(arg) || reserved_key_on_reference(arg, ty) {
        return None;
    }
    harness_extractor::extractor_shape(ty)
}

/// Whether `arg` names the harness context through a reserved-key spelling on
/// a reference type.
///
/// A reference whose referent happens to end in `Harness` or `HarnessMut` is
/// indistinguishable, at macro expansion, from an unrelated context type of
/// that name, so a reserved-key spelling (`#[harness_context]`,
/// `#[from(rstest_bdd_harness_context)]`, or the parameter named
/// `rstest_bdd_harness_context`) keeps its legacy meaning and defers to the
/// classifier that owns that spelling. A bare `&Harness<Ctx>` without one is
/// still an extractor behind a reference and keeps the D5 rejection; a bare
/// owned `#[harness_context] cx: Harness<Ctx>` or
/// `#[from(rstest_bdd_harness_context)] cx: Harness<Ctx>` stays an extractor
/// misuse, because no legacy reference spelling is present. The owned lookalike
/// exception is recorded as D40, with a non-extractor-shaped alias as its
/// migration path.
fn reserved_key_on_reference(arg: &syn::PatType, ty: &syn::Type) -> bool {
    if !matches!(ungroup_type(ty), syn::Type::Reference(_)) {
        return false;
    }
    let has_marker = arg
        .attrs
        .iter()
        .any(|attribute| attribute.path().is_ident("harness_context"));
    let has_reserved_from = arg
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("from"))
        .any(|attribute| {
            matches!(&attribute.meta, syn::Meta::List(_))
                && attribute
                    .parse_args::<syn::Ident>()
                    .is_ok_and(|name| name == rstest_bdd_policy::HARNESS_CONTEXT_FIXTURE)
        });
    let named_reserved = matches!(
        &*arg.pat,
        syn::Pat::Ident(pattern)
            if normalize_param_name(&pattern.ident.to_string())
                == rstest_bdd_policy::HARNESS_CONTEXT_FIXTURE
    );
    has_marker || has_reserved_from || named_reserved
}

/// The diagnostic label for a classified parameter.
fn parameter_label(pattern: ArgPattern, preceding: usize) -> ParamLabel {
    match pattern {
        ArgPattern::Ident(ident) => ParamLabel::Named(ident),
        ArgPattern::Wildcard(span) => ParamLabel::Wildcard {
            position: preceding + 1,
            span,
        },
    }
}

/// Require a simple identifier pattern, rejecting a wildcard.
fn simple_ident(pattern: ArgPattern) -> syn::Result<syn::Ident> {
    match pattern {
        ArgPattern::Ident(ident) => Ok(ident),
        ArgPattern::Wildcard(span) => Err(syn::Error::new(
            span,
            "unsupported parameter pattern `_`; use a simple identifier (e.g., `arg: T`)",
        )),
    }
}

/// Classifies an argument as either a fixture or step argument after all
/// special cases have been evaluated.
fn classify_step_or_fixture(
    ctx: &mut ClassificationContext,
    arg: &mut syn::PatType,
) -> syn::Result<()> {
    let pat = match &*arg.pat {
        syn::Pat::Ident(pat_ident) => pat_ident.ident.clone(),
        other => {
            let pattern = other.to_token_stream().to_string();
            return Err(syn::Error::new(
                span_for_pattern(other),
                format!(
                    "unsupported parameter pattern `{pattern}`; use a simple identifier (e.g., `arg: T`)"
                ),
            ));
        }
    };
    let ty = (*arg.ty).clone();
    classify_fixture_or_step(ctx, arg, pat, ty).map(|_| ())
}

/// Extract fixture, step, data table, and doc string arguments from a function signature.
///
/// # Errors
///
/// Returns a `syn::Error` when a parameter uses `self` or a pattern other than
/// a simple identifier, when a special argument is misnamed or mistyped, when
/// more than one data-table or docstring parameter is present, when a step
/// placeholder has no matching parameter, when an argument cannot be
/// classified, or when harness-context parameters request conflicting borrows
/// (two exclusive borrows, or an exclusive borrow alongside a shared one).
///
/// # Examples
/// ```rust,ignore
/// use syn::parse_quote;
///
/// let mut func: syn::ItemFn = parse_quote! {
///     fn step(#[from] a: usize, datatable: Vec<Vec<String>>, docstring: String, b: i32) {}
/// };
/// let mut placeholders = std::collections::HashSet::new();
/// placeholders.insert("b".into());
/// let args = extract_args(&mut func, &mut placeholders).unwrap();
/// assert_eq!(args.args.len(), 4);
/// let has_datatable = args
///     .args
///     .iter()
///     .any(|arg| matches!(arg, super::Arg::DataTable { .. }));
/// assert!(has_datatable);
/// let has_docstring = args
///     .args
///     .iter()
///     .any(|arg| matches!(arg, super::Arg::DocString { .. }));
/// assert!(has_docstring);
/// ```
///
/// Note: special arguments must use the canonical names:
/// - data table parameter must be annotated with `#[datatable]` or be named `datatable` and have
///   type `Vec<Vec<String>>`
/// - doc string parameter must be named `docstring` and have type `String`
///
/// At most one `datatable` and one `docstring` parameter are permitted.
// FIXME: https://github.com/leynos/rstest-bdd/issues/54
pub fn extract_args(
    func: &mut syn::ItemFn,
    placeholders: &mut HashSet<String>,
) -> syn::Result<ExtractedArgs> {
    let mut state = ExtractedArgs::default();
    // The extractor stage validates names against every placeholder the step
    // pattern declared, not the shrinking set earlier parameters consume.
    let declared = placeholders.clone();

    for input in &mut func.sig.inputs {
        classify_argument(&mut state, input, placeholders, &declared)?;
    }
    harness_borrow::check_harness_borrows(&state.args)?;
    if !placeholders.is_empty() {
        let mut missing: Vec<_> = placeholders.iter().cloned().collect();
        missing.sort();
        let missing = missing.join(", ");
        return Err(syn::Error::new(
            func.sig.ident.span(),
            format!("missing step arguments for placeholders: {missing}"),
        ));
    }
    Ok(state)
}

#[cfg(test)]
#[path = "extract_tests.rs"]
mod tests;
