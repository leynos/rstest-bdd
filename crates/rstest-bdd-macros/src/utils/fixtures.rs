//! Utilities for handling fixtures in generated tests.
//!
//! Scenario signatures are processed in two phases. [`bind_wildcard_fixtures`]
//! performs the only mutation: it rewrites a wildcard fixture pattern to a
//! generated identifier when `#[from(...)]` supplies the fixture source.
//! [`extract_function_fixtures`] then reads the bound signature without
//! mutating it and produces the fixture name, prelude, insertion, and
//! restoration code. Keeping the rewrite separate makes the ordering explicit
//! at both call sites instead of hiding it inside the extractor.

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};

use crate::utils::result_type::{
    is_referenced_result_type,
    try_extract_result_inner_type,
    ungroup_type,
};

/// Generated code for wiring scenario fixture parameters into `StepContext`.
pub(crate) struct FixtureBindingCode {
    /// Generated statements that prepare fixture values.
    pub prelude: Vec<TokenStream2>,
    /// Generated statements that insert fixtures into the scenario context.
    pub ctx_inserts: Vec<TokenStream2>,
    /// Generated statements that restore owned fixture bindings.
    pub postlude: Vec<TokenStream2>,
    /// `true` when at least one fixture parameter has a result-like type
    /// (`Result<T, E>` or `StepResult<T, E>`), meaning the scenario must
    /// return a fallible type so the generated `?` operator can propagate
    /// initialization errors.
    pub has_result_fixtures: bool,
}

/// Fixture processing outcome for a single parameter.
enum FixtureProcessing {
    /// Fixture is a reference and should be inserted by-reference.
    Reference,
    /// Fixture is a `Result<T, E>` or `StepResult<T, E>` and must be unwrapped.
    ResultType {
        /// The value type obtained after unwrapping the result-like fixture.
        inner_ty: Box<syn::Type>,
    },
    /// Fixture is an owned value and should be boxed in a `RefCell`.
    Owned,
}

/// Classify a fixture parameter type into its processing category.
fn classify_fixture_type(ty: &syn::Type) -> syn::Result<FixtureProcessing> {
    // Normalize the type by removing paren/group wrappers first
    let normalized_ty = ungroup_type(ty);

    if matches!(normalized_ty, syn::Type::Reference(_)) {
        if is_referenced_result_type(normalized_ty) {
            return Err(syn::Error::new_spanned(
                ty,
                concat!(
                    "fixture parameter borrows a result-like type ",
                    "(`Result<T, E>` or `StepResult<T, E>`); ",
                    "use an owned value instead so the scenario can unwrap it with `?`",
                ),
            ));
        }
        Ok(FixtureProcessing::Reference)
    } else if let Some(inner_ty) = try_extract_result_inner_type(normalized_ty) {
        Ok(FixtureProcessing::ResultType {
            inner_ty: Box::new(inner_ty),
        })
    } else {
        Ok(FixtureProcessing::Owned)
    }
}

/// Bind wildcard fixture patterns to generated identifiers.
///
/// A scenario may write `_` for a fixture it does not name, provided
/// `#[from(...)]` supplies the source. The rewrite happens before
/// [`extract_function_fixtures`], which reads each binding and therefore needs
/// an identifier. Calling this on a signature whose parameters already bind
/// identifiers is a no-op.
///
/// The generated name uses the same per-typed-parameter index as the insert and
/// cell identifiers, so diagnostics point at the same fixture position.
///
/// # Errors
///
/// - A wildcard without `#[from(...)]` has no fixture source.
/// - A pattern that is neither an identifier nor a wildcard cannot name a binding for the generated
///   code.
pub(crate) fn bind_wildcard_fixtures(sig: &mut syn::Signature) -> syn::Result<()> {
    let mut counter = 0usize;

    for input in &mut sig.inputs {
        let syn::FnArg::Typed(pat_ty) = input else {
            continue;
        };

        // Resolve the fixture source first so an unbound `_` without
        // `#[from(...)]` keeps its historical diagnostic.
        resolve_fixture_name(pat_ty)?;
        bind_fixture_pattern(pat_ty, counter)?;
        counter += 1;
    }

    Ok(())
}

/// Rewrite one wildcard fixture pattern to a generated identifier.
fn bind_fixture_pattern(pat_ty: &mut syn::PatType, counter: usize) -> syn::Result<()> {
    match &mut *pat_ty.pat {
        syn::Pat::Ident(_) => Ok(()),
        syn::Pat::Wild(_) => {
            let ident = syn::Ident::new(
                &format!("__rstest_bdd_fixture_{counter}"),
                proc_macro2::Span::call_site(),
            );
            *pat_ty.pat = syn::Pat::Ident(syn::PatIdent {
                attrs: Vec::new(),
                by_ref: None,
                mutability: None,
                ident,
                subpat: None,
            });
            Ok(())
        }
        pat => Err(syn::Error::new_spanned(
            pat,
            "scenario fixtures must bind to an identifier; use `_` with #[from(...)] to ignore it",
        )),
    }
}

/// Extract function argument identifiers and create insert statements.
///
/// Takes a signature whose wildcard fixture patterns have already been bound
/// by [`bind_wildcard_fixtures`]; this function performs no mutation. When a
/// fixture parameter has a result-like type (`Result<T, E>` or
/// `StepResult<T, E>`), the generated prelude unwraps it with `?` and
/// registers the inner `T` in the `StepContext`. The caller must ensure the
/// scenario returns a fallible type so the `?` operator compiles.
///
/// # Errors
///
/// Returns an error when a fixture binding is not an identifier or when a
/// borrowed result-like fixture cannot be unwrapped.
pub(crate) fn extract_function_fixtures(
    sig: &syn::Signature,
) -> syn::Result<(Vec<syn::Ident>, FixtureBindingCode)> {
    let mut counter = 0usize;
    let mut arg_idents = Vec::new();
    let mut inserts = Vec::new();
    let mut prelude = Vec::new();
    let mut postlude = Vec::new();
    let mut has_result_fixtures = false;

    for input in &sig.inputs {
        let syn::FnArg::Typed(pat_ty) = input else {
            continue;
        };

        let fixture_name = resolve_fixture_name(pat_ty)?;
        let binding = binding_ident(pat_ty)?;
        let cell_index = counter;
        counter += 1;

        let name_lit = syn::LitStr::new(&fixture_name, proc_macro2::Span::call_site());
        arg_idents.push(binding.clone());
        let ty = &*pat_ty.ty;

        match classify_fixture_type(ty)? {
            FixtureProcessing::Reference => {
                inserts.push(quote! { ctx.insert(#name_lit, &#binding); });
            }
            FixtureProcessing::ResultType { inner_ty } => {
                has_result_fixtures = true;
                let unwrapped = format_ident!("__rstest_bdd_unwrapped_{cell_index}");
                prelude.push(quote! { let #unwrapped = #binding?; });
                let (pre, insert, post) =
                    build_non_ref_fixture_binding(&unwrapped, &inner_ty, &name_lit, cell_index);
                prelude.push(pre);
                inserts.push(insert);
                postlude.push(post);
            }
            FixtureProcessing::Owned => {
                let (pre, insert, post) =
                    build_non_ref_fixture_binding(binding, ty, &name_lit, cell_index);
                prelude.push(pre);
                inserts.push(insert);
                postlude.push(post);
            }
        }
    }

    Ok((
        arg_idents,
        FixtureBindingCode {
            prelude,
            ctx_inserts: inserts,
            postlude,
            has_result_fixtures,
        },
    ))
}

/// Generate setup, insertion, and teardown code for an owned fixture.
fn build_non_ref_fixture_binding(
    binding: &syn::Ident,
    ty: &syn::Type,
    name_lit: &syn::LitStr,
    cell_index: usize,
) -> (TokenStream2, TokenStream2, TokenStream2) {
    let cell_ident = format_ident!("__rstest_bdd_cell_{cell_index}");

    let prelude = quote! {
        let #cell_ident: ::std::cell::RefCell<Box<dyn ::std::any::Any>> =
            ::std::cell::RefCell::new(Box::new(#binding));
    };
    let insert = quote! {
        ctx.insert_owned::<#ty>(#name_lit, &#cell_ident);
    };
    // Take the fixture value out through the cell's interior mutability
    // instead of moving the cell out of its `RefCell`. The generated test
    // holds a `ScenarioScope` borrowing the context across its body, and the
    // context holds a shared reference to the cell, so moving the cell would
    // be rejected as a borrow conflict; `take`-style replacement through
    // `&RefCell<_>` leaves the context's reference valid and puts a unit
    // placeholder in its place.
    let postlude = quote! {
        #[expect(
            unused_mut,
            reason = "binding is declared mutable to allow user code in step implementations to mutate it, but the generated code may not perform any mutation",
        )]
        let mut #binding = *::std::mem::replace(
            &mut *#cell_ident.borrow_mut(),
            ::std::boxed::Box::new(()),
        )
        .downcast::<#ty>()
        .expect("generated fixture type must match binding");
    };

    (prelude, insert, postlude)
}

/// Borrow the identifier a bound fixture pattern declares.
fn binding_ident(pat_ty: &syn::PatType) -> syn::Result<&syn::Ident> {
    match &*pat_ty.pat {
        syn::Pat::Ident(id) => Ok(&id.ident),
        pat => Err(syn::Error::new_spanned(
            pat,
            "scenario fixtures must bind to an identifier; use `_` with #[from(...)] to ignore it",
        )),
    }
}

/// Resolve the context name associated with a fixture parameter.
fn resolve_fixture_name(pat_ty: &syn::PatType) -> syn::Result<String> {
    if let Some(path) = find_from_attr(&pat_ty.attrs)? {
        let Some(last) = path.segments.last() else {
            return Err(syn::Error::new_spanned(path, "expected fixture path"));
        };
        return Ok(last.ident.to_string());
    }
    if let syn::Pat::Ident(id) = &*pat_ty.pat {
        let ident_str = id.ident.to_string();
        return Ok(crate::utils::pattern::normalize_param_name(&ident_str).to_owned());
    }
    Err(syn::Error::new_spanned(
        &pat_ty.pat,
        "fixture patterns without an identifier must specify the source with #[from(...)]",
    ))
}

/// Find and parse a `#[from(...)]` fixture-source attribute.
fn find_from_attr(attrs: &[syn::Attribute]) -> syn::Result<Option<syn::Path>> {
    for attr in attrs {
        if attr
            .path()
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "from")
        {
            return Ok(Some(attr.parse_args::<syn::Path>()?));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests;
