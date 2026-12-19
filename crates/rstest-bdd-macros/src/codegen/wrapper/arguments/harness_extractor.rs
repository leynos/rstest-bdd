//! Declaration code generation for typed harness-context extractors.
//!
//! A `Harness<T>` or `HarnessMut<T>` parameter reuses the marker path's guard
//! acquisition exactly: `borrow_ref::<T>` with the `&'static T` fallback, or
//! `borrow_mut::<T>`. The only difference is what the declaration binds: a
//! hidden `&T`/`&mut T` that the sealed `HarnessView` construction wraps, and
//! an error type that reports the written extractor type rather than the inner
//! context type (D19).

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};

use super::fixtures::{FixtureDeclContext, gen_mut_ref_fixture_decl, gen_sized_ref_fixture_decl};
use crate::codegen::{rstest_bdd_path, wrapper::args::harness_borrow::HarnessAccess};

/// Generate the guard, hidden borrow, and view construction for one extractor.
///
/// The user's binding receives the view; the guard and the hidden reference
/// both live until the wrapper returns, so the ADR-0012 borrow is held for the
/// whole call. The `MissingFixture` error reports the context's `ty`, the
/// written extractor type with its outer lifetime normalized to `'_`.
pub(super) fn gen_harness_extractor_decl(
    ctx: FixtureDeclContext<'_>,
    context: &syn::Type,
    access: HarnessAccess,
) -> TokenStream2 {
    let binding = ctx.binding;
    let hidden = format_ident!("__rstest_bdd_harness_ref_{binding}");
    let hidden_ty: syn::Type = match access {
        HarnessAccess::Shared => syn::parse_quote! { &#context },
        HarnessAccess::Exclusive => syn::parse_quote! { &mut #context },
    };
    // Only the hidden borrow's binding and type differ from the caller's
    // context, so the rest of the declaration context is reused as written.
    let hidden_ctx = FixtureDeclContext {
        binding: &hidden,
        ty: &hidden_ty,
        ..ctx
    };
    let declaration = match access {
        HarnessAccess::Shared => gen_sized_ref_fixture_decl(hidden_ctx, context, ctx.ty),
        HarnessAccess::Exclusive => gen_mut_ref_fixture_decl(hidden_ctx, context, ctx.ty),
    };
    let path = rstest_bdd_path();
    let wrapper_ty = ctx.ty;
    quote! {
        #declaration
        let #binding: #wrapper_ty =
            <#wrapper_ty as #path::__macro_support::HarnessView>::from_borrow(#hidden);
    }
}
