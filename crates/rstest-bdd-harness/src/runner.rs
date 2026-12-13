//! Shared scenario runner request and metadata types.

use std::{
    future::Future,
    pin::Pin,
    task::{Context, Poll, Waker},
};

use crate::RunMode;

/// Scenario metadata provided to harness adapters.
///
/// # Examples
///
/// ```
/// use rstest_bdd_harness::ScenarioMetadata;
///
/// let metadata = ScenarioMetadata::new(
///     "tests/features/login.feature",
///     "Successful login",
///     12,
///     vec!["@smoke".to_string()],
/// );
/// assert_eq!(metadata.feature_path(), "tests/features/login.feature");
/// assert_eq!(metadata.scenario_name(), "Successful login");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioMetadata {
    /// The feature path containing the scenario.
    feature_path: String,
    /// The name of the scenario being run.
    scenario_name: String,
    /// The one-based line number of the scenario in its feature file.
    scenario_line: u32,
    /// The tags associated with the scenario.
    tags: Vec<String>,
}

impl ScenarioMetadata {
    /// Creates metadata for one scenario run.
    #[must_use]
    pub fn new(
        feature_path: impl Into<String>,
        scenario_name: impl Into<String>,
        scenario_line: u32,
        tags: Vec<String>,
    ) -> Self {
        Self {
            feature_path: feature_path.into(),
            scenario_name: scenario_name.into(),
            scenario_line,
            tags,
        }
    }

    /// Returns the feature path.
    #[must_use]
    pub fn feature_path(&self) -> &str { &self.feature_path }

    /// Returns the scenario name.
    #[must_use]
    pub fn scenario_name(&self) -> &str { &self.scenario_name }

    /// Returns the one-based line number in the feature file.
    #[must_use]
    pub const fn scenario_line(&self) -> u32 { self.scenario_line }

    /// Returns the scenario tags.
    #[must_use]
    pub fn tags(&self) -> &[String] { &self.tags }
}

impl Default for ScenarioMetadata {
    fn default() -> Self { Self::new("<unknown>", "<unknown>", 1, Vec::new()) }
}

/// A callable scenario runner owned by a harness.
///
/// A runner wraps the body of one scenario. A harness drives it in one of two
/// ways, and that choice is the harness's alone:
///
/// - [`ScenarioRunner::run`] drives the body to completion on the calling thread without an
///   executor. A harness that provides no async runtime uses this path.
/// - [`ScenarioRunner::run_async`] returns the body as a future. A harness that owns an async
///   runtime awaits it, so a step that suspends is polled until it completes.
///
/// # Examples
///
/// ```
/// use rstest_bdd_harness::ScenarioRunner;
///
/// let runner = ScenarioRunner::new(|value: u32| value + 1);
/// assert_eq!(runner.run(41), 42);
/// ```
pub struct ScenarioRunner<'a, C, T> {
    /// The scenario body in the form its author supplied.
    body: RunnerBody<'a, C, T>,
}

/// A boxed scenario body future.
///
/// The future is deliberately not `Send`: a scenario body borrows fixtures and
/// its step context across suspension points, and is always driven on the
/// thread that created it.
type ScenarioFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// The two forms a scenario body can take.
enum RunnerBody<'a, C, T> {
    /// A body that never suspends.
    Blocking(Box<dyn FnOnce(C) -> T + 'a>),
    /// A body written once in async form and told how it is being driven.
    Async(Box<dyn FnOnce(C, RunMode) -> ScenarioFuture<'a, T> + 'a>),
}

impl<'a, C, T> ScenarioRunner<'a, C, T> {
    /// Wraps a closure that never suspends as a scenario runner.
    #[must_use]
    pub fn new(inner: impl FnOnce(C) -> T + 'a) -> Self {
        Self {
            body: RunnerBody::Blocking(Box::new(inner)),
        }
    }

    /// Wraps an async scenario body as a scenario runner.
    ///
    /// `inner` receives the harness context and the [`RunMode`] the harness
    /// selected, and returns the future that runs the scenario. The body must
    /// honour the mode: under [`RunMode::Blocking`] the returned future must
    /// complete without suspending, because no executor is driving it.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_harness::{RunMode, ScenarioRunner};
    ///
    /// let runner = ScenarioRunner::new_async(|value: u32, mode: RunMode| async move {
    ///     if mode.is_async() { value + 1 } else { value }
    /// });
    /// assert_eq!(runner.run(41), 41);
    /// ```
    #[must_use]
    pub fn new_async<F, Fut>(inner: F) -> Self
    where
        F: FnOnce(C, RunMode) -> Fut + 'a,
        Fut: Future<Output = T> + 'a,
    {
        Self {
            body: RunnerBody::Async(Box::new(move |context, mode| {
                Box::pin(inner(context, mode))
            })),
        }
    }

    /// Drives the scenario body to completion on the calling thread.
    ///
    /// An async body is run under [`RunMode::Blocking`].
    ///
    /// # Panics
    ///
    /// Panics when an async body suspends under [`RunMode::Blocking`]. Nothing
    /// would resume it, so the alternative is a test that hangs. A harness
    /// that can resume a suspended body must drive [`ScenarioRunner::run_async`]
    /// instead.
    #[must_use]
    pub fn run(self, context: C) -> T {
        match self.body {
            RunnerBody::Blocking(inner) => inner(context),
            RunnerBody::Async(inner) => {
                complete_without_suspending(inner(context, RunMode::Blocking))
            }
        }
    }

    /// Returns the scenario body as a future for the harness to await.
    ///
    /// An async body is run under [`RunMode::Async`], so each suspension is an
    /// ordinary `Pending` that the harness's executor resumes. A body built
    /// with [`ScenarioRunner::new`] runs to completion on the first poll.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::{
    ///     future::Future,
    ///     task::{Context, Poll, Waker},
    /// };
    ///
    /// use rstest_bdd_harness::{RunMode, ScenarioRunner};
    ///
    /// let runner = ScenarioRunner::new_async(|value: u32, mode: RunMode| async move {
    ///     if mode.is_async() { value + 1 } else { value }
    /// });
    /// // A harness awaits this future on its own executor; one poll is enough
    /// // here because this body never suspends.
    /// let mut future = std::pin::pin!(runner.run_async(41));
    /// let mut task_context = Context::from_waker(Waker::noop());
    /// assert_eq!(future.as_mut().poll(&mut task_context), Poll::Ready(42));
    /// ```
    pub async fn run_async(self, context: C) -> T {
        match self.body {
            RunnerBody::Blocking(inner) => inner(context),
            RunnerBody::Async(inner) => inner(context, RunMode::Async).await,
        }
    }
}

/// Polls a future that must already be complete and returns its output.
///
/// # Panics
///
/// Panics when the future suspends.
fn complete_without_suspending<T>(mut future: ScenarioFuture<'_, T>) -> T {
    let mut task_context = Context::from_waker(Waker::noop());
    match future.as_mut().poll(&mut task_context) {
        Poll::Ready(output) => output,
        Poll::Pending => panic!(concat!(
            "the scenario body suspended while a harness drove it through the blocking ",
            "`run` path; a harness that executes suspending scenario bodies must await ",
            "`run_async` instead",
        )),
    }
}

impl<'a, T> ScenarioRunner<'a, (), T> {
    /// Wraps a zero-argument closure for harnesses that use unit context.
    #[must_use]
    pub fn new_without_context(inner: impl FnOnce() -> T + 'a) -> Self {
        Self::new(move |()| inner())
    }

    /// Executes a unit-context runner without explicitly passing `()`.
    #[must_use]
    pub fn run_without_context(self) -> T { self.run(()) }
}

/// A harness execution request for one scenario.
///
/// # Examples
///
/// ```
/// use rstest_bdd_harness::{ScenarioMetadata, ScenarioRunRequest, ScenarioRunner};
///
/// let request = ScenarioRunRequest::new(
///     ScenarioMetadata::new("tests/features/auth.feature", "User signs in", 9, vec![]),
///     ScenarioRunner::new(|value: i32| value.to_string()),
/// );
/// assert_eq!(request.run(7), "7");
/// ```
pub struct ScenarioRunRequest<'a, C, T> {
    /// Metadata describing the scenario execution.
    metadata: ScenarioMetadata,
    /// The callable runner for the scenario.
    runner: ScenarioRunner<'a, C, T>,
}

impl<'a, C, T> ScenarioRunRequest<'a, C, T> {
    /// Creates a request from metadata and a runner.
    #[must_use]
    pub fn new(metadata: ScenarioMetadata, runner: ScenarioRunner<'a, C, T>) -> Self {
        Self { metadata, runner }
    }

    /// Returns immutable metadata for diagnostics or harness setup.
    #[must_use]
    pub fn metadata(&self) -> &ScenarioMetadata { &self.metadata }

    /// Consumes the request and returns metadata and runner separately.
    #[must_use]
    pub fn into_parts(self) -> (ScenarioMetadata, ScenarioRunner<'a, C, T>) {
        (self.metadata, self.runner)
    }

    /// Executes the runner with harness-provided context.
    ///
    /// # Panics
    ///
    /// Panics when an async scenario body suspends; see
    /// [`ScenarioRunner::run`].
    #[must_use]
    pub fn run(self, context: C) -> T { self.runner.run(context) }

    /// Returns the scenario body as a future for the harness to await.
    ///
    /// A harness that owns an async runtime drives this path so that a step
    /// which suspends is polled until it completes; see
    /// [`ScenarioRunner::run_async`].
    pub async fn run_async(self, context: C) -> T { self.runner.run_async(context).await }
}

impl<'a, T> ScenarioRunRequest<'a, (), T> {
    /// Creates a unit-context request from metadata and a zero-argument runner.
    #[must_use]
    pub fn new_without_context(
        metadata: ScenarioMetadata,
        runner: impl FnOnce() -> T + 'a,
    ) -> Self {
        Self::new(metadata, ScenarioRunner::new_without_context(runner))
    }

    /// Executes a unit-context request without explicitly passing `()`.
    #[must_use]
    pub fn run_without_context(self) -> T { self.run(()) }
}

/// Type alias for the common unit-context runner case.
pub type StdScenarioRunner<'a, T> = ScenarioRunner<'a, (), T>;

/// Type alias for the common unit-context request case.
pub type StdScenarioRunRequest<'a, T> = ScenarioRunRequest<'a, (), T>;

#[cfg(test)]
mod tests;
