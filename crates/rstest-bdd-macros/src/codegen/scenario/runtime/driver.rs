//! Selection of the step executor a generated scenario uses.
//!
//! A scenario runs its steps in one of three ways, fixed when the macro
//! expands. The choice decides both the executor function emitted beside the
//! test and the call the step loop makes, so the two are derived from one
//! value here rather than from parallel conditionals in each generator.

use proc_macro2::TokenStream as TokenStream2;

use super::{
    generators::{
        PassRecording,
        StepCall,
        generate_async_step_executor,
        generate_harness_step_executor,
        generate_step_executor,
    },
    types::ScenarioMetadata,
};

/// How a generated scenario drives its steps.
#[derive(Debug, Clone, Copy)]
pub(super) enum StepDriver<'a> {
    /// A synchronous test function calls each step's synchronous handler.
    Blocking,
    /// An `async fn` test function awaits each step's native async handler.
    Awaited,
    /// A harness drives the scenario body and selects the handler through the
    /// run mode it reports.
    HarnessSelected {
        /// Tokens naming the harness API crate that defines the run mode.
        harness_crate: &'a TokenStream2,
    },
}

impl<'a> StepDriver<'a> {
    /// Selects the driver for a scenario.
    ///
    /// A harness takes precedence: it owns the decision about how the body is
    /// driven, whatever the test function's own signature says.
    pub(super) fn for_scenario(metadata: &'a ScenarioMetadata<'_>) -> Self {
        match (metadata.harness_api_path.as_ref(), metadata.is_async) {
            (Some(harness_crate), _) if metadata.harness.is_some() => {
                Self::HarnessSelected { harness_crate }
            }
            (_, true) => Self::Awaited,
            (_, false) => Self::Blocking,
        }
    }

    /// Generates the executor function this driver calls.
    pub(super) fn step_executor(self, scope: &TokenStream2) -> TokenStream2 {
        match self {
            Self::Blocking => generate_step_executor(scope),
            Self::Awaited => generate_async_step_executor(scope),
            Self::HarnessSelected { harness_crate } => {
                generate_harness_step_executor(scope, harness_crate)
            }
        }
    }

    /// Describes the call a step loop makes to this driver's executor.
    pub(super) fn step_call(self) -> StepCall {
        match self {
            Self::Blocking => StepCall::blocking(),
            Self::Awaited => StepCall::awaited(),
            Self::HarnessSelected { .. } => StepCall::harness_selected(),
        }
    }

    /// States when this driver's scenario may be recorded as passed.
    ///
    /// An awaited scenario is a future too: a caller may drive the generated
    /// `async fn` inside a `select!`, a timeout, or a `join` handle and drop
    /// it at a suspension point, whether or not a harness owns the body. A
    /// blocking function cannot be abandoned, so it alone records its pass on
    /// drop; both async shapes require the body's completion to be reported
    /// first.
    pub(super) fn pass_recording(self) -> PassRecording {
        match self {
            Self::Blocking => PassRecording::OnDrop,
            Self::Awaited | Self::HarnessSelected { .. } => PassRecording::OnCompletion,
        }
    }
}
