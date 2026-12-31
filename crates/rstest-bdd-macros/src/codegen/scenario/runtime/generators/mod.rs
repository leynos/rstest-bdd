//! Individual code generators for runtime scaffolding components.
//!
//! The generators are split into submodules by concern:
//!
//! - [`plan`]: static step declarations, the lowered plan binding, and the failure-context
//!   reporting value;
//! - [`precondition`]: the `skip_unless` binding and rejection branch;
//! - [`run`]: the runner call for each execution shape.
//!
//! Generated code contains static data and calls into the runtime bridge; it
//! does not classify step results or build skip and failure records.

mod plan;
mod precondition;
mod run;

pub(super) use plan::{
    generate_outline_plan_declarations,
    generate_outline_row_binding,
    generate_plan_binding,
    generate_regular_plan_declarations,
    generate_regular_row_binding,
    generate_reporting_binding,
    generate_reporting_declarations,
};
pub(super) use precondition::{generate_precondition_prelude, generate_skip_precondition_binding};
pub(super) use run::{RunShape, generate_run_call};
