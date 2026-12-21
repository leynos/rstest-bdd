//! Fixture declaration code emitted into generated step wrappers.
use proc_macro2::TokenStream as TokenStream2;
use quote::format_ident;

use super::{
    super::args::{
        FixtureArg,
        classify::harness_extractor::{extractor_inner, lifetimes::elide_non_static_lifetimes},
        ungroup_type,
    },
    BoundFixtureArg,
    harness_extractor::gen_harness_extractor_decl,
};
use crate::codegen::rstest_bdd_path;

/// Context for generating fixture declarations in step wrappers.
#[derive(Copy, Clone)]
pub(super) struct FixtureDeclContext<'a> {
    /// The generated binding the declaration binds.
    pub(super) binding: &'a syn::Ident,
    /// The fixture key requested from the context.
    pub(super) name: &'a syn::Ident,
    /// The type the generated binding is declared with.
    pub(super) ty: &'a syn::Type,
    /// The user's step function identifier.
    pub(super) ident: &'a syn::Ident,
    /// The identifier bound to the step context inside the wrapper.
    pub(super) ctx_ident: &'a proc_macro2::Ident,
}

/// Generate error for missing fixture.
fn gen_missing_fixture_error(ctx: &FixtureDeclContext<'_>, fixture_ty: &syn::Type) -> TokenStream2 {
    let path = rstest_bdd_path();
    let FixtureDeclContext { name, ident, .. } = ctx;
    quote::quote! {
        #path::StepError::MissingFixture {
            name: stringify!(#name).to_string(),
            ty: stringify!(#fixture_ty).to_string(),
            step: stringify!(#ident).to_string(),
        }
    }
}

#[derive(Copy, Clone)]
/// Documents the internal `BorrowKind` item.
enum BorrowKind {
    /// Represents the internal validation outcome.
    Mutable,
    /// Represents the internal validation outcome.
    Immutable,
}

#[derive(Copy, Clone)]
/// Documents the internal `ValueExtraction` item.
enum ValueExtraction {
    /// Represents the internal validation outcome.
    MutRef,
    /// Represents the internal validation outcome.
    DerefValue,
    /// Represents the internal validation outcome.
    ClonedValue,
}

#[derive(Copy, Clone)]
/// Internal data used by the macros implementation.
struct FixtureDeclConfig<'a> {
    /// Stores the internal `borrow_ty` value.
    borrow_ty: &'a syn::Type,
    /// Stores the internal `error_ty` value.
    error_ty: &'a syn::Type,
    /// Stores the internal `borrow_kind` value.
    borrow_kind: BorrowKind,
    /// Stores the internal `value_extraction` value.
    value_extraction: ValueExtraction,
}

impl<'a> FixtureDeclConfig<'a> {
    /// Documents the internal `fn` item.
    const fn new(
        borrow_ty: &'a syn::Type,
        error_ty: &'a syn::Type,
        borrow_kind: BorrowKind,
        value_extraction: ValueExtraction,
    ) -> Self {
        Self {
            borrow_ty,
            error_ty,
            borrow_kind,
            value_extraction,
        }
    }
}

/// Provides the internal `gen_fixture_decl_inner` operation.
fn gen_fixture_decl_inner(
    ctx: FixtureDeclContext<'_>,
    config: FixtureDeclConfig<'_>,
) -> TokenStream2 {
    let missing_err = gen_missing_fixture_error(&ctx, config.error_ty);
    let FixtureDeclContext {
        binding,
        name,
        ty,
        ctx_ident,
        ..
    } = ctx;
    let guard_ident = format_ident!("__rstest_bdd_guard_{}", binding);

    let (guard_binding, borrow_method) = match config.borrow_kind {
        BorrowKind::Mutable => (quote::quote! { mut }, quote::quote! { borrow_mut }),
        BorrowKind::Immutable => (quote::quote! {}, quote::quote! { borrow_ref }),
    };

    let borrow_ty = config.borrow_ty;

    // The wrapper borrows the fixture locally, so it cannot name a lifetime the
    // author declared on the step function; elide any such lifetime here and
    // keep the written signature untouched elsewhere.
    let binding_ty = elide_non_static_lifetimes(ty);

    let value_expr = match config.value_extraction {
        ValueExtraction::MutRef => quote::quote! { #guard_ident.value_mut() },
        ValueExtraction::DerefValue => quote::quote! { *#guard_ident.value() },
        ValueExtraction::ClonedValue => quote::quote! { #guard_ident.value().clone() },
    };

    quote::quote! {
        let #guard_binding #guard_ident = #ctx_ident
            .#borrow_method::<#borrow_ty>(stringify!(#name))
            .ok_or_else(|| #missing_err)?;
        let #binding: #binding_ty = #value_expr;
    }
}

/// Provides the internal `gen_mut_ref_fixture_decl` operation.
pub(super) fn gen_mut_ref_fixture_decl(
    ctx: FixtureDeclContext<'_>,
    elem: &syn::Type,
    error_ty: &syn::Type,
) -> TokenStream2 {
    let config =
        FixtureDeclConfig::new(elem, error_ty, BorrowKind::Mutable, ValueExtraction::MutRef);
    gen_fixture_decl_inner(ctx, config)
}

/// Provides the internal `gen_unsized_ref_fixture_decl` operation.
fn gen_unsized_ref_fixture_decl(ctx: FixtureDeclContext<'_>, _elem: &syn::Type) -> TokenStream2 {
    let config = FixtureDeclConfig::new(
        ctx.ty,
        ctx.ty,
        BorrowKind::Immutable,
        ValueExtraction::DerefValue,
    );
    gen_fixture_decl_inner(ctx, config)
}

/// Provides the internal `gen_sized_ref_fixture_decl` operation.
pub(super) fn gen_sized_ref_fixture_decl(
    ctx: FixtureDeclContext<'_>,
    elem: &syn::Type,
    error_ty: &syn::Type,
) -> TokenStream2 {
    let missing_err = gen_missing_fixture_error(&ctx, error_ty);
    let FixtureDeclContext {
        binding,
        name,
        ty,
        ctx_ident,
        ..
    } = ctx;
    let path = rstest_bdd_path();
    let guard_ident = format_ident!("__rstest_bdd_guard_{}", binding);
    let guard_enum_ident = format_ident!("__rstest_bdd_guard_enum_{}", binding);
    let elem_ref_ty = quote::quote! { &'static #elem };
    // The wrapper cannot name the author's lifetimes; eliding them here keeps
    // `&'a T` fixtures from copying `'a` into wrapper-local code.
    let binding_ty = elide_non_static_lifetimes(ty);

    quote::quote! {
        #[expect(
            non_camel_case_types,
            reason = "generated guard name follows the hygienic fixture-binding namespace"
        )]
        enum #guard_enum_ident<'a> {
            Owned(#path::FixtureRef<'a, #elem>),
            Shared(#path::FixtureRef<'a, #elem_ref_ty>),
        }

        let #guard_ident = if let Some(guard) = #ctx_ident.borrow_ref::<#elem>(stringify!(#name)) {
            #guard_enum_ident::Owned(guard)
        } else {
            #guard_enum_ident::Shared(
                #ctx_ident
                    .borrow_ref::<#elem_ref_ty>(stringify!(#name))
                    .ok_or_else(|| #missing_err)?
            )
        };

        let #binding: #binding_ty = match &#guard_ident {
            #guard_enum_ident::Owned(g) => g.value(),
            #guard_enum_ident::Shared(g) => *g.value(),
        };
    }
}

/// Provides the internal `gen_owned_fixture_decl` operation.
fn gen_owned_fixture_decl(ctx: FixtureDeclContext<'_>) -> TokenStream2 {
    let config = FixtureDeclConfig::new(
        ctx.ty,
        ctx.ty,
        BorrowKind::Immutable,
        ValueExtraction::ClonedValue,
    );
    gen_fixture_decl_inner(ctx, config)
}

/// Generate declarations for fixture values.
///
/// Owned (non-reference) fixtures must implement [`Clone`] because wrappers
/// clone them to hand ownership to the step function. Reference-typed fixtures
/// (for example `&T` or `&mut T`) are borrowed from the context and are not
/// cloned.
pub(super) fn gen_fixture_decls(
    fixtures: &[BoundFixtureArg<'_>],
    ident: &syn::Ident,
    ctx_ident: &proc_macro2::Ident,
) -> Vec<TokenStream2> {
    fixtures
        .iter()
        .map(|fixture| {
            let BoundFixtureArg {
                arg: FixtureArg {
                    name, ty, harness, ..
                },
                binding,
            } = *fixture;
            let ty = ungroup_type(ty);
            let ctx = FixtureDeclContext {
                binding,
                name,
                ty,
                ident,
                ctx_ident,
            };
            if let Some(request) = harness
                && let Some(inner) = extractor_inner(request)
            {
                return gen_harness_extractor_decl(ctx, inner, request.access);
            }
            match ty {
                syn::Type::Reference(reference) if reference.mutability.is_some() => {
                    let elem = &*reference.elem;
                    gen_mut_ref_fixture_decl(ctx, elem, elem)
                }
                syn::Type::Reference(reference) => {
                    let elem = &*reference.elem;
                    if is_unsized_reference_target(elem) {
                        gen_unsized_ref_fixture_decl(ctx, elem)
                    } else {
                        gen_sized_ref_fixture_decl(ctx, elem, elem)
                    }
                }
                _ => gen_owned_fixture_decl(ctx),
            }
        })
        .collect()
}

/// Provides the internal `is_unsized_reference_target` operation.
fn is_unsized_reference_target(ty: &syn::Type) -> bool {
    let ty = ungroup_type(ty);
    matches!(
        ty,
        syn::Type::Slice(_) | syn::Type::TraitObject(_) | syn::Type::ImplTrait(_)
    ) || matches!(
        ty,
        syn::Type::Path(path) if path.qself.is_none() && path.path.is_ident("str")
    )
}
