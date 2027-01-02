//! Individual code generators for runtime scaffolding components.
//!
//! This module contains generators for the runtime code that executes BDD scenarios.
//! The generators are split into submodules by concern:
//!
//! - [`step`]: Step execution generators (executor, extractor)
//! - [`step_loop`]: Step executor loop generators (regular steps)
//! - [`outline`]: Outline step executor loop generators (scenario outlines)
//! - [`scenario`]: Scenario-level generators (guard, skip handler)

mod failure_context;
mod outline;
mod precondition;
mod scenario;
mod step;
mod step_loop;
mod step_loop_support;

pub(super) use failure_context::{FailureContextSpec, example_argument, generate_failure_context};
pub(super) use outline::generate_outline_steps_declaration;
pub(super) use precondition::{generate_precondition_prelude, generate_skip_precondition_binding};
pub(super) use scenario::{
    PassRecording,
    generate_scenario_guard,
    generate_scenario_guard_instance,
    generate_skip_handler,
};
pub(super) use step::{
    generate_async_step_executor,
    generate_harness_step_executor,
    generate_skip_extractor,
    generate_step_executor,
};
pub(super) use step_loop::{
    StepCall,
    StepDataSlices,
    generate_failure_handler,
    generate_outline_step_declarations,
    generate_step_declarations,
    generate_step_executor_loop,
    generate_step_executor_loop_outline,
};
