//! Argument code generation utilities shared by wrapper emission logic.

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};

use super::args::{Arg, DocStringBinding};

mod bindings;
mod declarations;

mod datatable;
mod fixtures;
mod placeholder_binding;
mod step_arg_parses;
mod step_parse;
mod step_struct;

#[cfg(test)]
use bindings::BoundStepArg;
use bindings::{
    BoundArguments,
    BoundDataTableArg,
    BoundDocStringArg,
    BoundFixtureArg,
    BoundStepStructArg,
    bind_arguments,
    wrapper_binding_idents,
};
use datatable::{CacheIdents, gen_datatable_decl};
pub(super) use declarations::{PreparedArgs, StepMeta};
use fixtures::gen_fixture_decls;
#[cfg(test)]
pub(super) use step_arg_parses::{PlaceholderMetadata, StepArgSources, gen_step_parses};
use step_arg_parses::{StepArgParseInputs, StepArgParseResult, build_step_arg_parses};
use step_struct::{PlaceholderInfo, gen_step_struct_decl};

/// Check if a type is a reference to str (i.e., `&str` or `&'a str`).
///
/// This function examines the type structure to determine if it represents
/// a borrowed string slice. It handles both simple `&str` and lifetime-annotated
/// variants like `&'a str`. Mutable references (`&mut str`) are not considered
/// valid for step arguments since captured values are immutable.
fn is_str_reference(ty: &syn::Type) -> bool {
    if let syn::Type::Reference(type_ref) = ty {
        if type_ref.mutability.is_some() {
            return false;
        }
        matches!(
            &*type_ref.elem,
            syn::Type::Path(path) if path.qself.is_none() && path.path.is_ident("str")
        )
    } else {
        false
    }
}

/// Quote construction for [`StepError`] variants sharing `pattern`,
/// `function` and `message` fields.
pub(super) fn step_error_tokens(
    variant: &syn::Ident,
    pattern: &syn::LitStr,
    ident: &syn::Ident,
    message: &TokenStream2,
) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    quote! {
        #path::StepError::#variant {
            pattern: #pattern.to_string(),
            function: stringify!(#ident).to_string(),
            message: #message,
        }
    }
}

/// Provides the internal `gen_optional_decl` operation.
fn gen_optional_decl<T, F>(
    arg: Option<T>,
    meta: StepMeta<'_>,
    error_msg: &str,
    generator: F,
) -> Option<TokenStream2>
where
    F: FnOnce(T) -> (syn::Ident, TokenStream2, TokenStream2),
{
    arg.map(|arg_value| {
        let (pat, ty, expr) = generator(arg_value);
        let StepMeta { pattern, ident } = meta;
        let missing_err = step_error_tokens(
            &format_ident!("ExecutionError"),
            pattern,
            ident,
            &quote! { format!("Step '{}' {}", #pattern, #error_msg) },
        );
        let convert_err = step_error_tokens(
            &format_ident!("ExecutionError"),
            pattern,
            ident,
            &quote! { format!("failed to convert auxiliary argument for step '{}': {}", #pattern, e) },
        );
        quote! {
            let #pat: #ty = #expr
                .ok_or_else(|| #missing_err)?
                .try_into()
                .map_err(|e| #convert_err)?;
        }
    })
}

/// Generate declaration for a doc string argument.
///
/// The binding kind chooses how the wrapper materializes the value:
///
/// - [`DocStringBinding::Legacy`] copies the body into the caller's `String`.
/// - [`DocStringBinding::Owned`] detaches the borrowed view into an owned `DocString`.
/// - [`DocStringBinding::Decoded`] calls the caller-provided decoder once with the borrowed view
///   and binds its `Ok` output, mapping `Err` to
///   [`StepError::DocStringDecode`](rstest_bdd::StepError::DocStringDecode).
///
/// Decoder overrides such as `type_name` are deliberately not generated here;
/// the caller's own parameter type names the binding.
pub(super) fn gen_docstring_decl(
    docstring: Option<BoundDocStringArg<'_>>,
    pattern: &syn::LitStr,
    ident: &syn::Ident,
) -> Option<TokenStream2> {
    let arg = docstring?;
    let pat = arg.binding.clone();
    let path = crate::codegen::rstest_bdd_path();
    let missing_err = step_error_tokens(
        &format_ident!("ExecutionError"),
        pattern,
        ident,
        &quote! { format!("Step '{}' requires a doc string", #pattern) },
    );
    match arg.kind {
        DocStringBinding::Legacy => gen_optional_decl(
            Some(arg),
            StepMeta { pattern, ident },
            "requires a doc string",
            |arg| {
                let pat = arg.binding.clone();
                let ty = quote! { String };
                let expr = quote! { docstring.map(|document| document.content().to_owned()) };
                (pat, ty, expr)
            },
        ),
        DocStringBinding::Owned => Some(quote! {
            let #pat: #path::DocString = docstring
                .ok_or_else(|| #missing_err)?
                .to_owned();
        }),
        DocStringBinding::Decoded { decoder } => Some(quote! {
            let #pat = match docstring {
                ::core::option::Option::Some(__rstest_bdd_document) => {
                    #path::__rstest_bdd_decode_doc_string(
                        #decoder,
                        #path::docstring::DocStringDecodeContext {
                            decoder: stringify!(#decoder),
                            pattern: #pattern,
                            function: stringify!(#ident),
                        },
                        __rstest_bdd_document,
                    )?
                }
                ::core::option::Option::None => {
                    return ::core::result::Result::Err(#missing_err);
                }
            };
        }),
    }
}

/// Placeholder metadata and generated identifiers a wrapper needs.
#[derive(Copy, Clone)]
pub(super) struct ArgumentProcessingInputs<'a> {
    /// Identifier bound to the step context inside the wrapper.
    pub(super) ctx_ident: &'a proc_macro2::Ident,
    /// Placeholder names in pattern order.
    pub(super) placeholder_names: &'a [syn::LitStr],
    /// Optional type hints, aligned with `placeholder_names`.
    pub(super) placeholder_hints: &'a [Option<String>],
    /// Key and cache identifiers for the data table, when one is present.
    pub(super) datatable_idents: Option<(&'a proc_macro2::Ident, &'a proc_macro2::Ident)>,
}

/// Build the capture accessors used by generated step-argument parsers.
fn capture_accessors(count: usize) -> Vec<TokenStream2> {
    (0..count)
        .map(|idx| {
            let index = syn::Index::from(idx);
            quote! { captures.get(#index).map(|m| m.as_str()) }
        })
        .collect()
}

/// Generate the data table declaration when both the argument and the cache
/// identifiers are present.
fn datatable_declaration(
    datatable: Option<BoundDataTableArg<'_>>,
    datatable_idents: Option<(&proc_macro2::Ident, &proc_macro2::Ident)>,
    step_meta: StepMeta<'_>,
) -> Option<TokenStream2> {
    let (arg, (key, cache)) = (datatable?, datatable_idents?);
    gen_datatable_decl(Some(arg), step_meta, &CacheIdents { key, cache })
}

/// Generate declarations and parsing logic for wrapper arguments.
pub(super) fn prepare_argument_processing(
    args: &[Arg],
    step_meta: StepMeta<'_>,
    inputs: ArgumentProcessingInputs<'_>,
) -> PreparedArgs {
    let ArgumentProcessingInputs {
        ctx_ident,
        placeholder_names,
        placeholder_hints,
        datatable_idents,
    } = inputs;
    let StepMeta { pattern, ident } = step_meta;
    let binding_idents = wrapper_binding_idents(args);
    debug_assert_eq!(
        binding_idents.len(),
        args.len(),
        "expected one wrapper binding per argument"
    );
    let BoundArguments {
        fixtures,
        step_args,
        step_struct,
        datatable,
        docstring,
    } = bind_arguments(args, &binding_idents);

    let declares = gen_fixture_decls(&fixtures, ident, ctx_ident);
    let all_captures = capture_accessors(placeholder_names.len());
    let step_struct_present = step_struct.is_some();
    let StepArgParseResult {
        step_arg_parses,
        has_step_arg_quote_strip,
    } = build_step_arg_parses(
        StepArgParseInputs {
            step_args: &step_args,
            all_captures: &all_captures,
            placeholder_names,
            placeholder_hints,
        },
        step_meta,
        step_struct_present,
    )
    .unwrap_or_else(|err| StepArgParseResult {
        step_arg_parses: vec![err.to_compile_error()],
        has_step_arg_quote_strip: false,
    });
    let step_struct_decl = gen_step_struct_decl(
        step_struct,
        &PlaceholderInfo {
            captures: &all_captures,
            names: placeholder_names,
            hints: placeholder_hints,
        },
        step_meta,
    );
    let datatable_decl = datatable_declaration(datatable, datatable_idents, step_meta);
    let docstring_decl = gen_docstring_decl(docstring, pattern, ident);
    PreparedArgs {
        declares,
        step_arg_parses,
        step_struct_decl,
        datatable_decl,
        docstring_decl,
        expect_lints: Vec::new(),
        has_step_arg_quote_strip,
    }
}

/// Collect wrapper-local argument bindings in the order declared by the step function.
pub(super) fn collect_ordered_arguments(args: &[Arg]) -> Vec<syn::Ident> {
    wrapper_binding_idents(args)
}

mod harness_extractor {
    //! Declaration code generation for typed harness-context extractors.
    //!
    //! A `Harness<T>` or `HarnessMut<T>` parameter reuses the marker path's
    //! guard acquisition exactly: `borrow_ref::<T>` with the `&'static T`
    //! fallback, or `borrow_mut::<T>`. The only difference is what the
    //! declaration binds: a hidden `&T`/`&mut T` that the sealed `HarnessView`
    //! construction wraps, and an error type that reports the written extractor
    //! type rather than the inner context type (D19).

    use proc_macro2::TokenStream as TokenStream2;
    use quote::{format_ident, quote};

    use super::fixtures::{
        FixtureDeclContext,
        gen_mut_ref_fixture_decl,
        gen_sized_ref_fixture_decl,
    };
    use crate::codegen::{rstest_bdd_path, wrapper::args::harness_borrow::HarnessAccess};

    /// Generate the guard, hidden borrow, and view construction for one extractor.
    ///
    /// The user's binding receives the view; the guard and the hidden reference
    /// both live until the wrapper returns, so the ADR-0012 borrow is held for
    /// the whole call. The `MissingFixture` error reports the context's `ty`,
    /// the written extractor type with its outer lifetime normalized to `'_`.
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
}

#[cfg(test)]
mod tests;
