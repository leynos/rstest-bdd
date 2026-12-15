//! Generation of per-argument capture parsing.
//!
//! Each plain step argument reads the capture and type hint of the placeholder
//! it claimed by name, so the argument's declaration order affects only the
//! call order. This module owns that pairing and the resulting token streams.

use proc_macro2::TokenStream as TokenStream2;
use rstest_bdd_patterns::requires_quote_stripping;

use super::{
    super::args::StepArg,
    StepMeta,
    bindings::BoundStepArg,
    placeholder_binding::{self, PlaceholderSite},
    step_parse::{ArgParseContext, gen_single_step_parse},
};

/// Resolve the capture site for one step argument.
///
/// # Errors
///
/// Returns an error when the claimed placeholder is absent from `names`. That
/// can only follow from mismatched pattern metadata; the error keeps the macro
/// from panicking on an internal invariant violation.
fn resolve_placeholder_site<'a>(
    arg: StepArg<'_>,
    names: &[syn::LitStr],
    hints: &'a [Option<String>],
    pattern: &syn::LitStr,
) -> syn::Result<PlaceholderSite<'a>> {
    let StepArg {
        pat, placeholder, ..
    } = arg;
    placeholder_binding::resolve_site(placeholder, names, hints).ok_or_else(|| {
        syn::Error::new(
            pat.span(),
            format!(
                "internal error: placeholder `{{{}}}` was claimed but is missing from pattern `{}`",
                placeholder,
                pattern.value()
            ),
        )
    })
}

/// Generated step argument parses and quote-stripping indicator.
///
/// Visible at crate scope because [`gen_step_parses`] is re-exported there for
/// the generated-parser unit tests; a narrower type would leave that function
/// reachable with a type its callers cannot name.
pub(crate) struct StepArgParseResult {
    /// One generated parser per step argument, in declaration order.
    pub(crate) step_arg_parses: Vec<TokenStream2>,
    /// Whether any applied hint strips quoted-string delimiters.
    pub(crate) has_step_arg_quote_strip: bool,
}

/// Ordered arguments paired with the capture accessors they read from.
///
/// `args` runs in declaration order; `captures` runs in pattern order. The
/// placeholder lookup is what maps between the two, so neither slice's
/// position selects a value on its own.
#[derive(Copy, Clone)]
pub(crate) struct StepArgSources<'a, 'b> {
    /// One bound step argument per parameter, in declaration order.
    pub(crate) args: &'a [BoundStepArg<'b>],
    /// One capture accessor per placeholder occurrence, in pattern order.
    pub(crate) captures: &'a [TokenStream2],
}

/// Pattern metadata that names and hints each placeholder occurrence.
///
/// `names` and `hints` are parallel slices in pattern order; `meta` carries
/// the pattern literal and function identifier used in diagnostics.
#[derive(Copy, Clone)]
pub(crate) struct PlaceholderMetadata<'a> {
    /// Placeholder names in pattern order, parallel to `hints`.
    pub(crate) names: &'a [syn::LitStr],
    /// Optional type hints, aligned with `names`.
    pub(crate) hints: &'a [Option<String>],
    /// The declaring step, used to anchor error spans and messages.
    pub(crate) meta: StepMeta<'a>,
}

/// Generate code to parse step arguments from regex captures.
///
/// For borrowed `&str` parameters, the captured string slice is used directly
/// without parsing. For all other types, the standard `.parse()` path is used
/// which requires the target type to implement [`core::str::FromStr`].
///
/// When a placeholder has the `:string` type hint, the surrounding quotes are
/// stripped from the captured value before assignment or parsing.
///
/// Each argument reads the capture and hint of the placeholder it claimed by
/// name, so the argument's position in `sources.args` affects only the call
/// order.
///
/// # Errors
///
/// Returns an error for any argument whose claimed placeholder is absent from
/// `placement.names`; see [`resolve_placeholder_site`].
pub(crate) fn gen_step_parses(
    sources: StepArgSources<'_, '_>,
    placement: PlaceholderMetadata<'_>,
) -> syn::Result<StepArgParseResult> {
    let StepArgSources { args, captures } = sources;
    let PlaceholderMetadata { names, hints, meta } = placement;
    let mut parses = Vec::with_capacity(args.len());
    let mut has_step_arg_quote_strip = false;
    for arg in args {
        let site = resolve_placeholder_site(arg.arg, names, hints, meta.pattern)?;
        let capture = captures.get(site.index).ok_or_else(|| {
            syn::Error::new(
                meta.pattern.span(),
                format!(
                    concat!(
                        "step argument `{}` resolved to capture {}, ",
                        "but only {} captures were generated",
                    ),
                    arg.arg.pat,
                    site.index,
                    captures.len()
                ),
            )
        })?;
        // Read the lint from the hint these parsers actually apply, so a hint
        // on an unclaimed placeholder cannot add a `shadow_reuse` expectation
        // the wrapper does not need.
        has_step_arg_quote_strip |= requires_quote_stripping(site.hint);
        parses.push(gen_single_step_parse(
            ArgParseContext {
                arg: arg.arg,
                binding: arg.binding,
                idx: site.index,
                capture,
                hint: site.hint,
            },
            meta,
        ));
    }
    Ok(StepArgParseResult {
        step_arg_parses: parses,
        has_step_arg_quote_strip,
    })
}

/// Input data for building step argument parse expressions.
#[derive(Copy, Clone)]
pub(super) struct StepArgParseInputs<'a> {
    /// One bound step argument per parameter, in declaration order.
    pub(super) step_args: &'a [BoundStepArg<'a>],
    /// One capture accessor per placeholder occurrence, in pattern order.
    pub(super) all_captures: &'a [TokenStream2],
    /// Placeholder names in pattern order, parallel to the hints.
    pub(super) placeholder_names: &'a [syn::LitStr],
    /// Optional type hints, aligned with `placeholder_names`.
    pub(super) placeholder_hints: &'a [Option<String>],
}

/// Build parsers for step arguments from [`StepArgParseInputs`] and [`StepMeta`].
///
/// When `step_struct_present` is true, the step struct handles argument parsing,
/// so this returns an empty result with no quote-stripping.
///
/// # Errors
///
/// Returns an error when `step_args` outnumbers the generated captures, and
/// propagates any unresolved claimed placeholder from [`gen_step_parses`].
pub(super) fn build_step_arg_parses(
    inputs: StepArgParseInputs<'_>,
    step_meta: StepMeta<'_>,
    step_struct_present: bool,
) -> syn::Result<StepArgParseResult> {
    let StepArgParseInputs {
        step_args,
        all_captures,
        placeholder_names,
        placeholder_hints,
    } = inputs;
    if step_struct_present {
        return Ok(StepArgParseResult {
            step_arg_parses: Vec::new(),
            has_step_arg_quote_strip: false,
        });
    }

    if step_args.len() > all_captures.len() {
        return Err(syn::Error::new(
            step_meta.pattern.span(),
            format!(
                "step arguments ({}) cannot exceed capture count ({})",
                step_args.len(),
                all_captures.len()
            ),
        ));
    }
    gen_step_parses(
        StepArgSources {
            args: step_args,
            captures: all_captures,
        },
        PlaceholderMetadata {
            names: placeholder_names,
            hints: placeholder_hints,
            meta: step_meta,
        },
    )
}
