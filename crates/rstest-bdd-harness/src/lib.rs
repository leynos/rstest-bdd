//! Harness adapter contracts for `rstest-bdd`.
//!
//! This crate provides a framework-agnostic interface for executing scenario
//! runners and supplying test attributes through policy plug-ins.
//!
//! The optional `localization` feature adds the shared Fluent catalogue, the
//! localized panic renderer, and the loader state that the `rstest-bdd`
//! runtime re-exports. Harness adapters that report panic diagnostics enable
//! it, so they do not depend on the runtime crate merely to format a message.

mod adapter;
#[cfg(feature = "test-support")]
#[doc(hidden)]
pub mod binary_test_support;
mod error;
#[cfg(feature = "localization")]
pub mod localization;
#[cfg(feature = "test-support")]
#[doc(hidden)]
pub mod macrotest_support;
pub mod nested_cargo;
#[cfg(feature = "localization")]
mod panic_message;
mod policy;
pub mod policy_conformance;
mod run_mode;
mod runner;
mod std_harness;
#[cfg(test)]
mod test_utils;
#[cfg(feature = "testing")]
mod testing;
#[doc(hidden)]
pub mod trybuild_staging;

pub use adapter::HarnessAdapter;
pub use error::{HarnessError, HarnessErrorContext, HarnessResult};
#[cfg(feature = "localization")]
pub use panic_message::panic_message;
pub use policy::{AttributePolicy, DefaultAttributePolicy, TestAttribute};
pub use run_mode::RunMode;
pub use runner::{
    ScenarioMetadata,
    ScenarioRunRequest,
    ScenarioRunner,
    StdScenarioRunRequest,
    StdScenarioRunner,
};
pub use std_harness::StdHarness;
#[cfg(feature = "testing")]
pub use testing::FailingHarness;
pub use tracing;
