//! Wrapper-local argument binding helpers.
//!
//! Step wrappers need local bindings that never start with `_` so Clippy does
//! not flag `used_underscore_binding` when generated wrappers call user steps.
//! This module centralizes the `rstest_bdd_arg_{n}` naming scheme and keeps the
//! binding metadata next to each extracted argument.

use quote::format_ident;

use super::super::args::{
    Arg,
    DataTableArg,
    DocStringBinding,
    FixtureArg,
    StepArg,
    StepStructArg,
};

/// Wrapper-local argument bindings avoid leading underscores to keep Clippy happy.
#[derive(Copy, Clone)]
pub(in crate::codegen::wrapper) struct BoundFixtureArg<'a> {
    /// Stores the internal `arg` value.
    pub(super) arg: FixtureArg<'a>,
    /// Stores the internal `binding` value.
    pub(super) binding: &'a syn::Ident,
}

/// Wrapper-local binding for a typed step argument.
#[derive(Copy, Clone)]
pub(in crate::codegen::wrapper) struct BoundStepArg<'a> {
    /// Stores the internal `arg` value.
    pub(super) arg: StepArg<'a>,
    /// Stores the internal `binding` value.
    pub(super) binding: &'a syn::Ident,
}

#[derive(Copy, Clone)]
/// Internal data used by the macros implementation.
pub(in crate::codegen::wrapper) struct BoundStepStructArg<'a> {
    /// Stores the internal `arg` value.
    pub(super) arg: StepStructArg<'a>,
    /// Stores the internal `binding` value.
    pub(super) binding: &'a syn::Ident,
}

#[derive(Copy, Clone)]
/// Internal data used by the macros implementation.
pub(in crate::codegen::wrapper) struct BoundDataTableArg<'a> {
    /// Stores the internal `arg` value.
    pub(super) arg: DataTableArg<'a>,
    /// Stores the internal `binding` value.
    pub(super) binding: &'a syn::Ident,
}

#[derive(Copy, Clone)]
/// Internal data used by the macros implementation.
pub(in crate::codegen::wrapper) struct BoundDocStringArg<'a> {
    /// Stores the internal `binding` value.
    pub(super) binding: &'a syn::Ident,
    /// How the DocString argument is bound.
    pub(super) kind: &'a DocStringBinding,
}

/// Provides the internal `wrapper_binding_ident` operation.
pub(super) fn wrapper_binding_ident(index: usize) -> syn::Ident {
    format_ident!("rstest_bdd_arg_{index}")
}

/// Provides the internal `wrapper_binding_idents` operation.
pub(super) fn wrapper_binding_idents(args: &[Arg]) -> Vec<syn::Ident> {
    args.iter()
        .enumerate()
        .map(|(idx, _)| wrapper_binding_ident(idx))
        .collect()
}

/// Wrapper arguments partitioned by kind, each paired with its local binding.
pub(super) struct BoundArguments<'a> {
    /// Stores the internal `fixtures` value.
    pub(super) fixtures: Vec<BoundFixtureArg<'a>>,
    /// Stores the internal `step_args` value.
    pub(super) step_args: Vec<BoundStepArg<'a>>,
    /// Stores the internal `step_struct` value.
    pub(super) step_struct: Option<BoundStepStructArg<'a>>,
    /// Stores the internal `datatable` value.
    pub(super) datatable: Option<BoundDataTableArg<'a>>,
    /// Stores the internal `docstring` value.
    pub(super) docstring: Option<BoundDocStringArg<'a>>,
}

/// Partition extracted arguments by kind, pairing each with its binding.
///
/// `wrapper_binding_idents` mirrors `args`, so a straight zip stays in sync.
pub(super) fn bind_arguments<'a>(
    args: &'a [Arg],
    binding_idents: &'a [syn::Ident],
) -> BoundArguments<'a> {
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

/// Bind one plain step argument, pairing its typed view with its binding.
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

/// Record one classified [`Arg`] and its binding on the accumulator.
///
/// The per-variant construction lives here rather than inline in
/// `bind_arguments`, so that function is a flat build-and-loop. That keeps its
/// nested complexity in one concentrated match instead of two separated bumps
/// spread across the loop, which `bumpy_road_function` flags.
fn record_bound_arg<'a>(bound: &mut BoundArguments<'a>, arg: &'a Arg, binding: &'a syn::Ident) {
    match arg {
        Arg::Fixture {
            pat,
            name,
            ty,
            harness,
        } => bound.fixtures.push(BoundFixtureArg {
            arg: FixtureArg {
                pat,
                name,
                ty,
                harness: harness.as_ref(),
            },
            binding,
        }),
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
        Arg::DocString { binding: kind, .. } => {
            bound.docstring = Some(BoundDocStringArg { binding, kind });
        }
    }
}
