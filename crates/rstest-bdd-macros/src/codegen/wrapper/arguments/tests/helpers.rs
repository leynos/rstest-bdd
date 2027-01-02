//! Test helper functions for argument preparation tests.

use quote::quote;
use syn::parse_quote;

use super::super::{bindings, *};
use crate::codegen::wrapper::args::{Arg, classify::harness_extractor::ParamLabel};

/// Create a sample `StepMeta` for testing.
pub fn sample_meta<'a>(pattern: &'a syn::LitStr, ident: &'a syn::Ident) -> StepMeta<'a> {
    StepMeta { pattern, ident }
}

/// Generate step parse code for a single argument with the given type and optional hint.
///
/// This helper encapsulates the common setup for testing `gen_step_parses`:
/// pattern creation, meta creation, argument/capture construction, and
/// token extraction. Returns the generated code as a string for assertions.
pub fn generate_step_parse_for_single_arg(ty: syn::Type) -> String {
    generate_step_parse_with_hint(ty, None)
}

/// Generate step parse code for a single argument with the given type and hint.
pub fn generate_step_parse_with_hint(ty: syn::Type, hint: Option<String>) -> String {
    let pattern: syn::LitStr = parse_quote!("test {name}");
    let ident: syn::Ident = parse_quote!(test_step);
    let meta = sample_meta(&pattern, &ident);

    let arg = Arg::Step {
        pat: parse_quote!(name),
        placeholder: String::from("name"),
        ty,
    };
    let bindings = build_bindings(1);
    let args = bind_args(&[&arg], &bindings);
    let captures = vec![quote! { captures.get(0).map(|m| m.as_str()) }];
    let names = vec![syn::LitStr::new("name", proc_macro2::Span::call_site())];
    let hints = vec![hint];

    let Ok(tokens) = gen_step_parses(
        StepArgSources {
            args: &args,
            captures: &captures,
        },
        PlaceholderMetadata {
            names: &names,
            hints: &hints,
            meta,
        },
    ) else {
        panic!("single-argument parse should generate");
    };
    // One argument produces one parse, and one quote-strip decision.
    let [token] = tokens.step_arg_parses.as_slice() else {
        panic!(
            "expected exactly one token stream, got {}",
            tokens.step_arg_parses.len()
        );
    };
    token.to_string()
}

/// Build a standard set of test arguments covering all argument types.
pub fn build_arguments() -> Vec<Arg> {
    vec![
        Arg::Fixture {
            pat: ParamLabel::Named(parse_quote!(db)),
            name: parse_quote!(db),
            ty: parse_quote!(String),
            harness: None,
        },
        Arg::Step {
            pat: parse_quote!(count),
            placeholder: String::from("count"),
            ty: parse_quote!(usize),
        },
        Arg::DataTable {
            pat: parse_quote!(table),
            ty: parse_quote!(Vec<Vec<String>>),
        },
        Arg::DocString {
            pat: parse_quote!(doc),
            binding: crate::codegen::wrapper::args::DocStringBinding::Legacy,
        },
    ]
}

/// Generate wrapper-local binding identifiers for tests.
///
/// Bindings follow the `rstest_bdd_arg_N` format to mirror wrapper output.
pub fn build_bindings(count: usize) -> Vec<syn::Ident> {
    (0..count).map(bindings::wrapper_binding_ident).collect()
}

/// Pair each argument with its wrapper-local binding via `bind`.
///
/// The kind-specific wrappers below differ only in how they narrow an [`Arg`],
/// so the count check and the zip live here.
fn bind_arguments<'a, T>(
    args: &[&'a Arg],
    bindings: &'a [syn::Ident],
    bind: impl Fn(&'a Arg, &'a syn::Ident) -> T,
) -> Vec<T> {
    assert_binding_count(args.len(), bindings.len());
    args.iter()
        .zip(bindings.iter())
        .map(|(arg, binding)| bind(arg, binding))
        .collect()
}

/// Pair extracted fixture arguments with wrapper-local bindings for tests.
///
/// # Panics
/// Panics when the counts differ or an argument is not a fixture.
pub fn bind_fixture_args<'a>(
    args: &[&'a Arg],
    bindings: &'a [syn::Ident],
) -> Vec<BoundFixtureArg<'a>> {
    bind_arguments(args, bindings, |arg, binding| {
        let Some(fixture) = arg.as_fixture() else {
            panic!("bind_fixture_args expects fixture arguments, got {arg:?}");
        };
        BoundFixtureArg {
            arg: fixture,
            binding,
        }
    })
}

fn assert_binding_count(args: usize, bindings: usize) {
    assert!(
        args == bindings,
        "expected {args} bindings, got {bindings} bindings"
    );
}

/// Pair extracted step arguments with wrapper-local bindings for tests.
///
/// # Panics
/// Panics when the counts differ or an argument is not a step argument.
pub fn bind_args<'a>(args: &[&'a Arg], bindings: &'a [syn::Ident]) -> Vec<BoundStepArg<'a>> {
    bind_arguments(args, bindings, |arg, binding| {
        let Some(step) = arg.as_step() else {
            panic!("bind_args expects step arguments, got {arg:?}");
        };
        BoundStepArg { arg: step, binding }
    })
}

/// Parallel pattern metadata, one entry per placeholder occurrence.
///
/// Tests that exercise name-based selection build names and hints together so
/// the two slices cannot drift out of alignment.
pub struct PlaceholderPattern {
    /// Placeholder names in pattern order.
    pub names: Vec<syn::LitStr>,
    /// Optional hints, aligned with `names`.
    pub hints: Vec<Option<String>>,
}

impl PlaceholderPattern {
    /// Build metadata from `(name, hint)` pairs in pattern order.
    pub fn new(entries: &[(&str, Option<&str>)]) -> Self {
        let span = proc_macro2::Span::call_site();
        Self {
            names: entries
                .iter()
                .map(|(name, _)| syn::LitStr::new(name, span))
                .collect(),
            hints: entries
                .iter()
                .map(|(_, hint)| hint.map(ToString::to_string))
                .collect(),
        }
    }
}

/// One capture accessor per placeholder occurrence, in pattern order.
pub fn capture_accessors(count: usize) -> Vec<proc_macro2::TokenStream> {
    (0..count)
        .map(|idx| quote! { captures.get(#idx).map(|m| m.as_str()) })
        .collect()
}

/// Run `gen_step_parses` over declared step arguments and a pattern.
///
/// `args` and `bindings` run in declaration order; `pattern` runs in pattern
/// order. Returns the per-argument parsers plus the quote-stripping flag.
pub fn parse_declared_args(
    args: &[&Arg],
    pattern: &PlaceholderPattern,
    ident: &syn::Ident,
    meta_pattern: &syn::LitStr,
) -> StepArgParseResult {
    let bindings = build_bindings(args.len());
    let bound = bind_args(args, &bindings);
    let captures = capture_accessors(pattern.names.len());
    let Ok(parsed) = gen_step_parses(
        StepArgSources {
            args: &bound,
            captures: &captures,
        },
        PlaceholderMetadata {
            names: &pattern.names,
            hints: &pattern.hints,
            meta: sample_meta(meta_pattern, ident),
        },
    ) else {
        panic!("step argument parse should generate");
    };
    parsed
}
