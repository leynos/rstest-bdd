//! Argument extraction primitives shared by the wrapper generator.
//!
//! Arguments are stored as a single [`Arg`] enum so later stages can iterate
//! over the original function signature without juggling parallel vectors for
//! fixtures, captures, and Gherkin-specific parameters.

use std::{collections::HashSet, fmt};

use self::classify::harness_extractor::{HarnessRequest, ParamLabel};

pub(crate) mod classify;
mod extract;
pub(crate) mod harness_borrow;
pub use extract::extract_args;

// Re-export `normalize_param_name` for internal use by `classify`. When this
// module is included via `#[path]` in tests, `crate::utils` is unavailable, so
// we provide a standalone implementation here that matches the canonical one in
// `crate::utils::pattern`.
#[cfg(not(test))]
pub(super) use crate::utils::pattern::normalize_param_name;

#[cfg(test)]
pub(super) fn normalize_param_name(name: &str) -> &str { name.strip_prefix('_').unwrap_or(name) }

// Re-export `ungroup_type` for the same test-harness reason: the direct
// inclusion used by `tests/args.rs` and `tests/args_str_ref.rs` has no
// `crate::utils` module, so the test build mirrors the helper locally.
#[cfg(not(test))]
pub(super) use crate::utils::result_type::ungroup_type;

#[cfg(test)]
pub(super) fn ungroup_type(ty: &syn::Type) -> &syn::Type {
    match ty {
        syn::Type::Paren(paren) => ungroup_type(&paren.elem),
        syn::Type::Group(group) => ungroup_type(&group.elem),
        _ => ty,
    }
}

/// Everything required to describe a single step-function argument.
#[derive(Clone, PartialEq)]
pub enum Arg {
    /// A fixture injection or a harness-context request.
    Fixture {
        /// The parameter's diagnostic label.
        pat: ParamLabel,
        /// The fixture key the wrapper requests.
        name: syn::Ident,
        /// The type as written (outer extractor lifetime normalized).
        ty: syn::Type,
        /// The harness-context borrow request, when this parameter asks for
        /// the reserved context key.
        harness: Option<HarnessRequest>,
    },
    /// A plain step argument bound to the placeholder it claimed by name.
    Step {
        /// Stores the internal `pat` value.
        pat: syn::Ident,
        /// The placeholder name claimed during classification. Wrapper
        /// preparation uses it to select this argument's capture position and
        /// type hint, so declaration order never picks a capture.
        placeholder: String,
        /// Stores the internal `ty` value.
        ty: syn::Type,
    },
    /// Represents the internal validation outcome.
    StepStruct {
        /// Stores the internal `pat` value.
        pat: syn::Ident,
        /// Stores the internal `ty` value.
        ty: syn::Type,
    },
    /// Represents the internal validation outcome.
    DataTable {
        /// Stores the internal `pat` value.
        pat: syn::Ident,
        /// Stores the internal `ty` value.
        ty: syn::Type,
    },
    /// A `DocString` argument: legacy `docstring: String`, owned `DocString`,
    /// or decoded through a caller-provided callable.
    DocString {
        /// Stores the internal `pat` value.
        pat: syn::Ident,
        /// How the wrapper binds this `DocString` argument.
        binding: DocStringBinding,
    },
}

/// How a `DocString` parameter is bound by a generated wrapper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocStringBinding {
    /// The legacy `docstring: String` parameter receives the body text.
    Legacy,
    /// `#[docstring] document: DocString` receives an owned attributed value.
    Owned,
    /// `#[docstring(with = decode)] value: T` receives the callable's output.
    Decoded {
        /// Callable path resolved in the caller's scope.
        decoder: syn::Path,
    },
}

/// Borrowed view of an [`Arg::Fixture`], so callers never re-match the variant.
#[derive(Clone, Copy)]
pub struct FixtureArg<'a> {
    /// The parameter's diagnostic label.
    pub pat: &'a ParamLabel,
    /// Stores the internal `name` value.
    pub name: &'a syn::Ident,
    /// Stores the internal `ty` value.
    pub ty: &'a syn::Type,
    /// The harness-context borrow request, when present.
    pub harness: Option<&'a HarnessRequest>,
}

/// Borrowed view of an [`Arg::Step`], so callers never re-match the variant.
#[derive(Clone, Copy)]
pub struct StepArg<'a> {
    /// Stores the internal `pat` value.
    pub pat: &'a syn::Ident,
    /// The placeholder this argument claimed, as recorded by classification.
    pub placeholder: &'a str,
    /// Stores the internal `ty` value.
    pub ty: &'a syn::Type,
}

#[derive(Clone, Copy)]
/// Internal data used by the macros implementation.
pub struct StepStructArg<'a> {
    /// Stores the internal `pat` value.
    pub pat: &'a syn::Ident,
    /// Stores the internal `ty` value.
    pub ty: &'a syn::Type,
}

#[derive(Clone, Copy)]
/// Internal data used by the macros implementation.
pub struct DataTableArg<'a> {
    /// Stores the internal `ty` value.
    pub ty: &'a syn::Type,
}

impl Arg {
    /// Provides the internal `fn` operation.
    /// Borrow this argument as a fixture, when it is one.
    pub fn as_fixture(&self) -> Option<FixtureArg<'_>> {
        match self {
            Self::Fixture {
                pat,
                name,
                ty,
                harness,
            } => Some(FixtureArg {
                pat,
                name,
                ty,
                harness: harness.as_ref(),
            }),
            _ => None,
        }
    }

    /// Provides the internal `fn` operation.
    ///
    /// Not `const`: exposing the claimed placeholder as `&str` derefs an owned
    /// `String`, and `String::deref` is not a constant operation.
    pub fn as_step(&self) -> Option<StepArg<'_>> {
        match self {
            Self::Step {
                pat,
                placeholder,
                ty,
            } => Some(StepArg {
                pat,
                placeholder,
                ty,
            }),
            _ => None,
        }
    }

    /// Provides the internal `fn` operation.
    pub const fn as_step_struct(&self) -> Option<StepStructArg<'_>> {
        match self {
            Self::StepStruct { pat, ty } => Some(StepStructArg { pat, ty }),
            _ => None,
        }
    }

    /// Provides the internal `fn` operation.
    pub const fn as_datatable(&self) -> Option<DataTableArg<'_>> {
        match self {
            Self::DataTable { ty, .. } => Some(DataTableArg { ty }),
            _ => None,
        }
    }
}

impl fmt::Debug for Arg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fixture {
                pat,
                name,
                ty,
                harness,
            } => f
                .debug_struct("Fixture")
                .field("pat", pat)
                .field("name", name)
                .field("ty", ty)
                .field("harness", &harness.is_some())
                .finish(),
            Self::Step {
                pat,
                placeholder,
                ty,
            } => f
                .debug_struct("Step")
                .field("pat", pat)
                .field("placeholder", placeholder)
                .field("ty", ty)
                .finish(),
            Self::StepStruct { pat, ty } => f
                .debug_struct("StepStruct")
                .field("pat", pat)
                .field("ty", ty)
                .finish(),
            Self::DataTable { pat, ty } => f
                .debug_struct("DataTable")
                .field("pat", pat)
                .field("ty", ty)
                .finish(),
            Self::DocString { pat, binding } => f
                .debug_struct("DocString")
                .field("pat", pat)
                .field("binding", binding)
                .finish(),
        }
    }
}

/// Ordered arguments plus quick-look indexes for unique variants.
#[derive(Clone, Default)]
pub struct ExtractedArgs {
    /// Stores the internal `args` value.
    pub args: Vec<Arg>,
    /// Stores the internal `step_struct_idx` value.
    pub(super) step_struct_idx: Option<usize>,
    /// Stores the internal `datatable_idx` value.
    pub(super) datatable_idx: Option<usize>,
    /// Stores the internal `docstring_idx` value.
    pub(super) docstring_idx: Option<usize>,
    /// Stores the internal `blocked_placeholders` value.
    pub(super) blocked_placeholders: HashSet<String>,
}

impl ExtractedArgs {
    /// Provides the internal `push` operation.
    pub fn push(&mut self, arg: Arg) -> usize {
        let idx = self.args.len();
        self.args.push(arg);
        idx
    }

    /// Provides the internal `fixtures` operation.
    pub fn fixtures(&self) -> impl Iterator<Item = FixtureArg<'_>> {
        self.args.iter().filter_map(Arg::as_fixture)
    }

    /// Provides the internal `step_args` operation.
    pub fn step_args(&self) -> impl Iterator<Item = StepArg<'_>> {
        self.args.iter().filter_map(Arg::as_step)
    }

    /// Provides the internal `step_struct` operation.
    pub fn step_struct(&self) -> Option<StepStructArg<'_>> {
        self.step_struct_idx
            .and_then(|idx| self.args.get(idx))
            .and_then(Arg::as_step_struct)
    }

    /// Provides the internal `datatable` operation.
    pub fn datatable(&self) -> Option<DataTableArg<'_>> {
        self.datatable_idx
            .and_then(|idx| self.args.get(idx))
            .and_then(Arg::as_datatable)
    }
}

impl fmt::Debug for ExtractedArgs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut dbg = f.debug_struct("ExtractedArgs");
        dbg.field("count", &self.args.len());
        if !self.args.is_empty() {
            let labels: Vec<_> = self
                .args
                .iter()
                .map(|arg| match arg {
                    Arg::Fixture { pat, .. } => format!("fixture {pat}"),
                    Arg::Step { pat, .. } => format!("step {pat}"),
                    Arg::StepStruct { pat, .. } => format!("step_struct {pat}"),
                    Arg::DataTable { pat, .. } => format!("datatable {pat}"),
                    Arg::DocString { pat, binding } => match binding {
                        DocStringBinding::Legacy => format!("docstring {pat}"),
                        DocStringBinding::Owned => format!("docstring_owned {pat}"),
                        DocStringBinding::Decoded { decoder } => {
                            format!("docstring_decoded {pat} ({decoder:?})")
                        }
                    },
                })
                .collect();
            dbg.field("args", &labels);
        }
        dbg.field("step_struct_idx", &self.step_struct_idx)
            .field("datatable_idx", &self.datatable_idx)
            .field("docstring_idx", &self.docstring_idx)
            .field("blocked_placeholders", &self.blocked_placeholders)
            .finish()
    }
}
