//! Property tests for typed wrapper-argument views and bindings.
//!
//! The example tests cover representative signatures. These properties vary
//! the full argument sequence to ensure filtering and binding preserve the
//! associations established by the wrapper generator for every arrangement.

use proptest::prelude::*;
use syn::{Ident, parse_quote};

use super::helpers::{PlaceholderPattern, bind_args, bind_fixture_args, parse_declared_args};
use crate::codegen::wrapper::args::{Arg, ExtractedArgs, classify::harness_extractor::ParamLabel};

/// Kinds represented in the generated argument sequence.
#[derive(Clone, Copy, Debug)]
enum ArgKind {
    /// A fixture parameter.
    Fixture,
    /// A captured step parameter.
    Step,
    /// A `#[step_args]` parameter.
    StepStruct,
    /// A data-table parameter.
    DataTable,
    /// A docstring parameter.
    DocString,
}

/// Produce the argument kind represented by a bounded test value.
fn arg_kind(value: u8) -> ArgKind {
    match value {
        0 => ArgKind::Fixture,
        1 => ArgKind::Step,
        2 => ArgKind::StepStruct,
        3 => ArgKind::DataTable,
        _ => ArgKind::DocString,
    }
}

/// Build an argument whose names are unique and encode its source position.
fn argument_at(kind: ArgKind, index: usize) -> Arg {
    let ident = |prefix| Ident::new(&format!("{prefix}_{index}"), proc_macro2::Span::call_site());
    match kind {
        ArgKind::Fixture => Arg::Fixture {
            pat: ParamLabel::Named(ident("fixture_pat")),
            name: ident("fixture"),
            ty: parse_quote!(String),
            harness: None,
        },
        ArgKind::Step => Arg::Step {
            pat: ident("step"),
            placeholder: format!("step_{index}"),
            ty: parse_quote!(usize),
        },
        ArgKind::StepStruct => Arg::StepStruct {
            pat: ident("step_struct"),
            ty: parse_quote!(Args),
        },
        ArgKind::DataTable => Arg::DataTable {
            pat: ident("datatable"),
            ty: parse_quote!(Vec<Vec<String>>),
        },
        ArgKind::DocString => Arg::DocString {
            pat: ident("docstring"),
            binding: crate::codegen::wrapper::args::DocStringBinding::Legacy,
        },
    }
}

/// Build the argument sequence used by one generated test case.
fn arguments(kinds: &[u8]) -> Vec<Arg> {
    kinds
        .iter()
        .enumerate()
        .map(|(index, kind)| argument_at(arg_kind(*kind), index))
        .collect()
}

/// Return fixture names in their source order.
fn fixture_names(args: &[Arg]) -> Vec<String> {
    args.iter()
        .filter_map(Arg::as_fixture)
        .map(|fixture| fixture.name.to_string())
        .collect()
}

/// Return step names in their source order.
fn step_names(args: &[Arg]) -> Vec<String> {
    args.iter()
        .filter_map(Arg::as_step)
        .map(|step| step.pat.to_string())
        .collect()
}

/// Build unique bindings whose values encode their matching filtered position.
fn bindings(prefix: &str, count: usize) -> Vec<Ident> {
    (0..count)
        .map(|index| Ident::new(&format!("{prefix}_{index}"), proc_macro2::Span::call_site()))
        .collect()
}

/// Assert that bindings remain paired with their originating arguments.
fn assert_bindings<T>(
    bound: &[T],
    expected_names: &[String],
    binding_prefix: &str,
    project: impl Fn(&T) -> (String, String),
) {
    let actual = bound
        .iter()
        .enumerate()
        .map(|(index, binding)| {
            let (source_name, binding_name) = project(binding);
            (source_name, binding_name, index)
        })
        .collect::<Vec<_>>();
    let expected = expected_names
        .iter()
        .enumerate()
        .map(|(index, name)| (name.clone(), format!("{binding_prefix}_{index}"), index))
        .collect::<Vec<_>>();
    assert_eq!(actual, expected, "bindings must retain source associations");
}

proptest! {
    /// Typed views filter only their matching variant and preserve source order.
    #[test]
    fn typed_views_preserve_filtered_order_and_variant_boundaries(kinds in prop::collection::vec(0u8..5, 0..32)) {
        let args = arguments(&kinds);
        let extracted = ExtractedArgs {
            args: args.clone(),
            ..ExtractedArgs::default()
        };
        let expected_fixtures = fixture_names(&args);
        let expected_steps = step_names(&args);
        let actual_fixtures = extracted
            .fixtures()
            .map(|fixture| fixture.name.to_string())
            .collect::<Vec<_>>();
        let actual_steps = extracted
            .step_args()
            .map(|step| step.pat.to_string())
            .collect::<Vec<_>>();

        prop_assert_eq!(actual_fixtures, expected_fixtures);
        prop_assert_eq!(actual_steps, expected_steps);
        for (kind, arg) in kinds.iter().map(|kind| arg_kind(*kind)).zip(&args) {
            prop_assert_eq!(arg.as_fixture().is_some(), matches!(kind, ArgKind::Fixture));
            prop_assert_eq!(arg.as_step().is_some(), matches!(kind, ArgKind::Step));
        }
    }

    /// Type-specific test binders preserve each filtered argument's association.
    #[test]
    fn type_specific_binders_preserve_filtered_argument_associations(kinds in prop::collection::vec(0u8..5, 0..32)) {
        let args = arguments(&kinds);
        let fixture_args = args
            .iter()
            .filter(|arg| arg.as_fixture().is_some())
            .collect::<Vec<_>>();
        let step_args = args
            .iter()
            .filter(|arg| arg.as_step().is_some())
            .collect::<Vec<_>>();
        let fixture_names = fixture_names(&args);
        let step_names = step_names(&args);
        let fixture_bindings = bindings("fixture_binding", fixture_args.len());
        let step_bindings = bindings("step_binding", step_args.len());

        let bound_fixtures = bind_fixture_args(&fixture_args, &fixture_bindings);
        let bound_steps = bind_args(&step_args, &step_bindings);

        assert_bindings(
            &bound_fixtures,
            &fixture_names,
            "fixture_binding",
            |binding| (binding.arg.name.to_string(), binding.binding.to_string()),
        );
        assert_bindings(
            &bound_steps,
            &step_names,
            "step_binding",
            |binding| (binding.arg.pat.to_string(), binding.binding.to_string()),
        );
    }
}

proptest! {
    /// Each parameter's parser reads the capture and hint of the placeholder it
    /// names, for any permutation of declaration order.
    ///
    /// The pattern declares `p0..p{count-1}` in pattern order with a `:string`
    /// hint on each even index. `order` is a permutation of the same indices in
    /// declaration order. The `k`-th generated parser must read
    /// `captures . get (order[k]usize)` and apply the hint stored at that same
    /// pattern index, never the declaration index `k`.
    #[test]
    fn name_based_binding_reads_by_placeholder_under_any_permutation(
        count in 1usize..6,
        permutation in prop::collection::vec(0usize..6, 1..6),
    ) {
        // Build a genuine permutation of 0..count from the generated sequence:
        // take each distinct in-range value once, then append any missing ones
        // so the result is always a full permutation of the pattern's indices.
        let mut order: Vec<usize> = Vec::with_capacity(count);
        for idx in permutation {
            if idx < count && !order.contains(&idx) {
                order.push(idx);
            }
        }
        for idx in 0..count {
            if !order.contains(&idx) {
                order.push(idx);
            }
        }

        let spec: Vec<(String, Option<&str>)> = (0..count)
            .map(|i| {
                let hint = if i.is_multiple_of(2) {
                    Some("string")
                } else {
                    None
                };
                (format!("p{i}"), hint)
            })
            .collect();
        let spec_refs: Vec<(&str, Option<&str>)> =
            spec.iter().map(|(n, h)| (n.as_str(), *h)).collect();
        let pattern = PlaceholderPattern::new(&spec_refs);

        let declared: Vec<Arg> = order
            .iter()
            .map(|&i| Arg::Step {
                pat: Ident::new(&format!("p{i}"), proc_macro2::Span::call_site()),
                placeholder: format!("p{i}"),
                ty: parse_quote!(String),
            })
            .collect();
        let declared_refs: Vec<&Arg> = declared.iter().collect();

        let pattern_lit: syn::LitStr = parse_quote!("pattern");
        let ident: syn::Ident = parse_quote!(step);

        let result = parse_declared_args(&declared_refs, &pattern, &ident, &pattern_lit);
        prop_assert_eq!(result.step_arg_parses.len(), count);

        // `order` and `step_arg_parses` are both in declaration order, so the
        // zip pairs each parser with the placeholder it was declared for.
        for (parsed, &placeholder_index) in result.step_arg_parses.iter().zip(&order) {
            let code = parsed.to_string();
            let expected = format!("captures . get ({placeholder_index}usize)");
            prop_assert!(
                code.contains(&expected),
                "placeholder p{} must read {}: {}",
                placeholder_index,
                expected,
                code,
            );
            let expects_strip = placeholder_index.is_multiple_of(2);
            prop_assert_eq!(
                code.contains("len () - 1"),
                expects_strip,
                "p{} hint stripping mismatch: {}",
                placeholder_index,
                code,
            );
        }
    }
}
