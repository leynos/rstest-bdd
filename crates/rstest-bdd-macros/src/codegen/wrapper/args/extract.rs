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
        classify_fixture_or_step,
        classify_harness_context,
        classify_step_struct,
        extract_step_struct_attribute,
        harness_extractor::{self, ParamLabel},
    },
    harness_borrow,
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
) -> syn::Result<()> {
    let (arg, pattern, ty) = next_typed_argument(input)?;
    if !harness_extractor::reads_opt_out(arg)
        && let Some(request) = harness_extractor::extractor_shape(&ty)
    {
        let label = match pattern {
            ArgPattern::Ident(ident) => ParamLabel::Named(ident),
            ArgPattern::Wildcard(span) => ParamLabel::Wildcard {
                position: state.args.len() + 1,
                span,
            },
        };
        return harness_extractor::classify_harness_extractor(
            state,
            arg,
            label,
            placeholders,
            request,
        );
    }
    let pat = match pattern {
        ArgPattern::Ident(ident) => ident,
        ArgPattern::Wildcard(span) => {
            return Err(syn::Error::new(
                span,
                "unsupported parameter pattern `_`; use a simple identifier (e.g., `arg: T`)",
            ));
        }
    };
    if extract_step_struct_attribute(arg)? {
        return classify_step_struct(state, arg, placeholders);
    }
    if classify_harness_context(state, arg, placeholders)? {
        return Ok(());
    }
    let is_placeholder = placeholders.contains(&pat.to_string());
    if !is_placeholder && classify_special_argument(state, arg, &pat, &ty)? {
        return Ok(());
    }
    let mut ctx = ClassificationContext::new(state, placeholders);
    classify_step_or_fixture(&mut ctx, arg)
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

    for input in &mut func.sig.inputs {
        classify_argument(&mut state, input, placeholders)?;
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
mod tests {
    //! Unit tests for extracting wrapper argument metadata.

    use syn::parse_quote;

    use super::*;

    fn parse_fn(src: &str) -> syn::ItemFn {
        match syn::parse_str(src) {
            Ok(func) => func,
            Err(err) => panic!("test input should parse: {err}"),
        }
    }

    fn first_input(func: syn::ItemFn) -> syn::FnArg {
        let Some(input) = func.sig.inputs.into_iter().next() else {
            panic!("test input should contain one argument");
        };
        input
    }

    #[test]
    fn classify_step_or_fixture_reports_pattern_in_error() {
        let mut extracted = ExtractedArgs::default();
        let mut placeholders = HashSet::new();
        let mut ctx = ClassificationContext::new(&mut extracted, &mut placeholders);
        let mut arg: syn::PatType = parse_quote!((value, other): usize);

        let Err(err) = classify_step_or_fixture(&mut ctx, &mut arg) else {
            panic!("non-identifier patterns must error");
        };
        let msg = err.to_string();
        assert!(msg.contains("unsupported parameter pattern"));
        assert!(msg.contains("value"));
        assert!(msg.contains("other"));
    }

    #[test]
    fn next_typed_argument_reports_pattern_in_error() {
        let src = "fn step((a, b): (i32, i32)) {}";
        let func = parse_fn(src);
        let mut input = first_input(func);

        let err = next_typed_argument(&mut input).expect_err("tuple patterns must error");

        let msg = err.to_string();
        assert!(
            msg.contains("unsupported parameter pattern"),
            "unexpected: {msg}"
        );
        assert!(msg.contains('a'), "unexpected: {msg}");
        assert!(msg.contains('b'), "unexpected: {msg}");

        let Some(expected_start) = src.find("(a, b)") else {
            panic!("test input should contain tuple pattern");
        };
        assert_eq!(err.span().start().line, 1);
        assert_eq!(err.span().start().column, expected_start);
    }

    /// Helper to assert that `span_for_pattern` covers the expected region in source.
    fn assert_span_covers_pattern(src: &str, expected_pattern: &str, pattern_description: &str) {
        let func = parse_fn(src);
        let arg = first_input(func);
        let syn::FnArg::Typed(pat_ty) = arg else {
            panic!("test input should contain a typed argument");
        };

        let span = span_for_pattern(&pat_ty.pat);
        let Some(expected_start) = src.find(expected_pattern) else {
            panic!("test input should contain {pattern_description}");
        };
        assert_eq!(span.start().line, 1);
        assert_eq!(span.end().line, 1);
        assert_eq!(span.start().column, expected_start);
        assert!(
            span.end().column > span.start().column,
            "unexpected span end: {:?}",
            span.end()
        );
    }

    #[test]
    fn span_for_pattern_handles_single_and_multi_token_patterns() {
        assert_span_covers_pattern("fn step(value: i32) {}", "value", "identifier");
        assert_span_covers_pattern(
            "fn step((value, other): (i32, i32)) {}",
            "(value, other)",
            "tuple pattern",
        );
    }

    #[test]
    fn span_for_pattern_points_to_full_destructuring_pattern() {
        let src = "fn step(User { name }: User) {}";
        let func = parse_fn(src);
        let mut input = first_input(func);

        let err =
            next_typed_argument(&mut input).expect_err("struct destructuring patterns must error");

        let Some(pattern_start) = src.find("{ name }") else {
            panic!("test input should contain struct destructuring group");
        };
        assert_eq!(err.span().start().line, 1);
        assert_eq!(err.span().start().column, pattern_start);
        assert!(
            err.span().end().column >= pattern_start + "{ name }".len(),
            "expected span to cover the destructuring group, got {:?}",
            err.span()
        );
        assert!(
            err.span().end().column > err.span().start().column,
            "expected span to cover at least one token"
        );
    }
}
