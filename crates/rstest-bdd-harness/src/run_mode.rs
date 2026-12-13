//! The way a harness drives a scenario body.

/// How a harness is driving a scenario body.
///
/// A harness never constructs this value itself: it selects a mode by calling
/// [`ScenarioRunner::run`](crate::ScenarioRunner::run) or
/// [`ScenarioRunner::run_async`](crate::ScenarioRunner::run_async), and the
/// runner passes the matching mode to an async scenario body.
///
/// # Examples
///
/// ```
/// use rstest_bdd_harness::RunMode;
///
/// assert!(RunMode::Async.is_async());
/// assert!(!RunMode::Blocking.is_async());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunMode {
    /// No executor is driving the body, so it must complete without
    /// suspending.
    Blocking,
    /// The harness awaits the body, so it may suspend and be resumed.
    Async,
}

impl RunMode {
    /// Whether the harness awaits the scenario body.
    #[must_use]
    pub const fn is_async(self) -> bool { matches!(self, Self::Async) }
}
