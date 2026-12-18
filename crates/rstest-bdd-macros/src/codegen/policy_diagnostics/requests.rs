//! The request shapes a diagnostics boundary can be built from.
//!
//! A `#[scenario]` expansion supplies one path pair and the facts about its
//! function; a `scenarios!` expansion supplies an explicit pair, the effective
//! harness its generated tests run against, and whether the deprecated runtime
//! alias was written. Keeping both shapes here lets the owning module ask one
//! question of either without repeating the match in every accessor.

use super::{PolicyInputs, SlotClass};

/// The paths one `#[scenario]` expansion supplies.
#[derive(Clone, Copy)]
pub(crate) struct ScenarioRequest<'a> {
    /// The explicit `harness = ...` argument.
    pub(crate) harness: Option<&'a syn::Path>,
    /// The explicit `attributes = ...` argument.
    pub(crate) attributes: Option<&'a syn::Path>,
    /// The facts about the annotated function.
    pub(crate) facts: ScenarioFacts,
}

/// The paths one `scenarios!` expansion supplies.
#[derive(Clone, Copy)]
pub(crate) struct ScenariosRequest<'a> {
    /// The explicit `harness = ...` argument.
    pub(crate) harness: Option<&'a syn::Path>,
    /// The path generated code runs against, after any alias.
    pub(crate) effective_harness: Option<&'a syn::Path>,
    /// The explicit `attributes = ...` argument.
    pub(crate) attributes: Option<&'a syn::Path>,
    /// Whether the deprecated `runtime` alias was supplied.
    pub(crate) runtime_alias: bool,
}

/// Either shape one boundary diagnoses.
#[derive(Clone, Copy)]
pub(super) enum BoundaryRequest<'a> {
    /// A `#[scenario]` expansion.
    Scenario(ScenarioRequest<'a>),
    /// A `scenarios!` expansion.
    Scenarios(ScenariosRequest<'a>),
}

impl<'a> BoundaryRequest<'a> {
    /// The explicit harness argument, if any.
    pub(super) fn explicit_harness(self) -> Option<&'a syn::Path> {
        match self {
            Self::Scenario(request) => request.harness,
            Self::Scenarios(request) => request.harness,
        }
    }

    /// The path generated code runs against, if any.
    pub(super) fn effective_harness(self) -> Option<&'a syn::Path> {
        match self {
            Self::Scenario(request) => request.harness,
            Self::Scenarios(request) => request.effective_harness,
        }
    }

    /// The explicit attributes argument, if any.
    pub(super) fn attributes(self) -> Option<&'a syn::Path> {
        match self {
            Self::Scenario(request) => request.attributes,
            Self::Scenarios(request) => request.attributes,
        }
    }

    /// The classified inputs, with the supplied classes.
    pub(super) fn inputs(self, harness: SlotClass, attributes: SlotClass) -> PolicyInputs {
        match self {
            Self::Scenario(request) => PolicyInputs::Scenario {
                harness,
                attributes,
                is_async: request.facts.is_async,
                has_executor_attr: request.facts.attributes.has_executor,
                has_tokio_test_attr: request.facts.attributes.has_tokio_test,
                has_gpui_test_attr: request.facts.attributes.has_gpui_test,
            },
            Self::Scenarios(request) => PolicyInputs::Scenarios {
                harness,
                attributes,
                runtime_alias: request.runtime_alias,
            },
        }
    }
}

/// The facts the `#[scenario]` boundary knows about its function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScenarioFacts {
    /// Whether the annotated function is `async`.
    pub(crate) is_async: bool,
    /// The attributes the author already wrote.
    pub(crate) attributes: UserAttributes,
}

/// The user-written attributes one expansion can see.
///
/// Three separate facts: `rstest` accepts an `async` test when any attribute's
/// last segment is `test`, while the generator deduplicates only against the
/// exact `#[tokio::test]` and `#[gpui::test]` spellings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct UserAttributes {
    /// Whether any attribute satisfies `rstest`'s asynchronous-test rule.
    pub(crate) has_executor: bool,
    /// Whether the function already carries `#[tokio::test]`.
    pub(crate) has_tokio_test: bool,
    /// Whether the function already carries `#[gpui::test]`.
    pub(crate) has_gpui_test: bool,
}
