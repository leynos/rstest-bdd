//! Argument code generation utilities shared by wrapper emission logic.

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};

use super::args::{Arg, DataTableArg, FixtureArg, StepArg, StepStructArg};

mod bindings;
mod declarations;

mod datatable;
mod fixtures;
mod placeholder_binding;
mod step_arg_parses;
mod step_parse;
mod step_struct;

use bindings::{
    BoundDataTableArg,
    BoundDocStringArg,
    BoundFixtureArg,
    BoundStepArg,
    BoundStepStructArg,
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
/// Step functions require an owned `String`, so the wrapper copies the block.
pub(super) fn gen_docstring_decl(
    docstring: Option<BoundDocStringArg<'_>>,
    pattern: &syn::LitStr,
    ident: &syn::Ident,
) -> Option<TokenStream2> {
    gen_optional_decl(
        docstring,
        StepMeta { pattern, ident },
        "requires a doc string",
        |arg: BoundDocStringArg<'_>| {
            let pat = arg.binding.clone();
            let ty = quote! { String };
            let expr = quote! { docstring.map(|s| s.to_owned()) };
            (pat, ty, expr)
        },
    )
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

/// Wrapper arguments partitioned by kind, each paired with its local binding.
struct BoundArguments<'a> {
    /// Stores the internal `fixtures` value.
    fixtures: Vec<BoundFixtureArg<'a>>,
    /// Stores the internal `step_args` value.
    step_args: Vec<BoundStepArg<'a>>,
    /// Stores the internal `step_struct` value.
    step_struct: Option<BoundStepStructArg<'a>>,
    /// Stores the internal `datatable` value.
    datatable: Option<BoundDataTableArg<'a>>,
    /// Stores the internal `docstring` value.
    docstring: Option<BoundDocStringArg<'a>>,
}

/// Bind one plain step argument, pairing its typed view with its binding.
///
/// Kept out of the classification match so that arm stays a single expression;
/// the nested struct literal here is what a positional arm used to carry.
fn bind_step_arg<'a>(
    pat: &'a syn::Ident,
    placeholder: &'a str,
    ty: &'a syn::Type,
    binding: &'a syn::Ident,
) -> BoundStepArg<'a> {
    BoundStepArg {
        arg: StepArg {
            pat,
            placeholder,
            ty,
        },
        binding,
    }
}

/// Partition extracted arguments by kind, pairing each with its binding.
///
/// `wrapper_binding_idents` mirrors `args`, so a straight zip stays in sync.
fn bind_arguments<'a>(args: &'a [Arg], binding_idents: &'a [syn::Ident]) -> BoundArguments<'a> {
    let mut bound = BoundArguments {
        fixtures: Vec::new(),
        step_args: Vec::new(),
        step_struct: None,
        datatable: None,
        docstring: None,
    };
    for (arg, binding) in args.iter().zip(binding_idents.iter()) {
        record_bound_arg(&mut bound, arg, binding);
    }
    bound
}

/// Record one classified [`Arg`] and its binding on the accumulator.
///
/// The per-variant construction lives here rather than inline in
/// `bind_arguments`, so that function is a flat build-and-loop. That keeps its
/// nested complexity in one concentrated match instead of two separated bumps
/// spread across the loop, which `bumpy_road_function` flags.
fn record_bound_arg<'a>(bound: &mut BoundArguments<'a>, arg: &'a Arg, binding: &'a syn::Ident) {
    match arg {
        Arg::Fixture { name, ty, .. } => {
            let fixture = FixtureArg { name, ty };
            bound.fixtures.push(BoundFixtureArg {
                arg: fixture,
                binding,
            });
        }
        Arg::Step {
            pat,
            placeholder,
            ty,
        } => bound
            .step_args
            .push(bind_step_arg(pat, placeholder, ty, binding)),
        Arg::StepStruct { pat, ty } => {
            let view = StepStructArg { pat, ty };
            bound.step_struct = Some(BoundStepStructArg { arg: view, binding });
        }
        Arg::DataTable { ty, .. } => {
            let view = DataTableArg { ty };
            bound.datatable = Some(BoundDataTableArg { arg: view, binding });
        }
        Arg::DocString { .. } => {
            bound.docstring = Some(BoundDocStringArg { binding });
        }
    }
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

#[cfg(test)]
mod tests;
