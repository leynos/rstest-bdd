//! Hidden support items called only by macro-generated scenario scaffolding.
//!
//! Generated code needs four things the public runner and reporting APIs do
//! not expose: the sealed extractor constructor, the scenario-record publisher
//! that converts runner outcomes through the one production conversion, the
//! precondition bridge, and the step wrappers' request construction. Each
//! item is `#[doc(hidden)]` so the published surface stays focused on the
//! types a user names.

// The sealed construction seam for generated extractor parameters lives here
// too: the macro cannot call `Harness::new` directly, because a parameter whose
// written type merely looks like an extractor would then compile as long as a
// constructor of that name existed. Routing through a sealed trait makes a
// foreign `Harness<T>` fail with a targeted diagnostic instead.

#![doc(hidden)]

mod sealed {
    //! Prevents downstream implementations of the construction seam.

    /// Marks the two extractor views as the only implementors.
    pub trait Sealed {}

    impl<T: ?Sized> Sealed for crate::context::Harness<'_, T> {}

    impl<T: ?Sized> Sealed for crate::context::HarnessMut<'_, T> {}
}

/// Constructs a recognized extractor from the borrowed harness context.
///
/// Macro-generated code calls this for every parameter with an extractor
/// type. The trait is sealed: only [`Harness`](crate::context::Harness) and
/// [`HarnessMut`](crate::context::HarnessMut) implement it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not an rstest-bdd harness extractor",
    note = "parameters typed `Harness<T>` or `HarnessMut<T>` request the harness \
            context; to inject an ordinary fixture of this type, add \
            `#[from(fixture_name)]`"
)]
pub trait HarnessView: Sized + sealed::Sealed {
    /// The reference the view wraps: `&'a T` or `&'a mut T`.
    type Borrow;

    /// Wrap an already-borrowed harness context.
    fn from_borrow(borrow: Self::Borrow) -> Self;
}

impl<'a, T: ?Sized> HarnessView for crate::context::Harness<'a, T> {
    type Borrow = &'a T;

    fn from_borrow(borrow: Self::Borrow) -> Self { crate::context::Harness::new(borrow) }
}

impl<'a, T: ?Sized> HarnessView for crate::context::HarnessMut<'a, T> {
    type Borrow = &'a mut T;

    fn from_borrow(borrow: Self::Borrow) -> Self { crate::context::HarnessMut::new(borrow) }
}

pub use super::{
    outcome_publisher::{finish_precondition, publish_completion, publish_outcome, publish_skip},
    step_bridge::{MacroPlanSpec, MacroStepBridge, macro_plan},
};

/// Record every planned invocation of a rejected `skip_unless` precondition as
/// bypassed in the diagnostics registry.
///
/// The generated precondition prelude calls this after building the plan and
/// before [`finish_precondition`], so the registry write is an explicit step
/// of generated code and the publication seam reads no registry state.
pub fn record_precondition_bypassed(plan: &crate::runner::ScenarioPlan, message: Option<&str>) {
    super::precondition_bypassed::record_precondition_bypassed(plan, message);
}

/// Resolve the run's `fail_on_skipped` policy once at the start of a
/// generated scenario.
///
/// Generated bodies call this before creating their report guard and pass the
/// value into [`MacroStepBridge::new`], so assembling the outcome never
/// re-reads the process-wide configuration; the one read site is the
/// `resolve_fail_on_skipped` helper used by `ScenarioScope::new`.
#[must_use]
pub fn scenario_fail_on_skipped() -> bool { crate::runner::resolve_fail_on_skipped() }

/// Convert one line of the step-failure context from generated code.
///
/// The generated failure-context builder pushes each localized line through
/// the shared Fluent catalogue. This helper keeps that construction out of the
/// public runtime surface while sharing one renderer between every scenario
/// shape.
#[must_use]
pub fn failure_context_line(id: &str, args: &[(&str, &str)]) -> String {
    crate::localization::message_with_args(id, |fluent| {
        for (key, value) in args {
            fluent.set((*key).to_owned(), (*value).to_owned());
        }
    })
}
