//! The plans the source-fidelity tables run, and the coordinates they expect.
//!
//! One plan per case, built through the public builder exactly as a frontend
//! would build it. The table's vocabulary — terminal kind, runner, coordinate
//! shape, and document — lives here so the assertions in the parent read as
//! statements about source identity rather than as constructor arguments.
//!
//! # Why the documents are not `.feature` files
//!
//! `spec/cases.toml`, `notes/demo.md`, and `urn:example:doc-7` are identifiers
//! no Gherkin code path can produce. A table written against
//! `features/x.feature` would pass against an implementation that reconstructed
//! the path from a convention rather than carrying the plan's, and carrying the
//! plan's is the whole contract under test.

use rstest_bdd::{
    StepContext,
    StepKeyword,
    runner::{
        FailureKind,
        ScenarioOutcome,
        ScenarioPlan,
        ScenarioPlanBuilder,
        ScenarioScope,
        ScenarioStatus,
        SourceLocation,
        StepInvocation,
        run_scenario,
        run_scenario_async,
    },
};

use super::steps;

/// One of the non-`.feature` documents a case is sourced from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    /// A structured document, where a step is a key or a row.
    Toml,
    /// A prose document, where a step is a line of a fenced block.
    Markdown,
    /// An identifier that is not a filesystem path at all.
    Urn,
}

impl Source {
    /// The opaque path this source contributes to a plan.
    #[must_use]
    pub(crate) const fn path(self) -> &'static str {
        match self {
            Self::Toml => "spec/cases.toml",
            Self::Markdown => "notes/demo.md",
            Self::Urn => "urn:example:doc-7",
        }
    }
}

/// Which runner executes a case's plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Runner {
    /// [`run_scenario`].
    Sync,
    /// [`run_scenario_async`], driven by a current-thread runtime.
    Async,
}

/// How much of each step's coordinate the plan supplies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    /// A path, a line, and a column.
    LineAndColumn,
    /// A path and a line.
    LineOnly,
    /// No coordinate at all.
    Absent,
}

impl Shape {
    /// The location this shape supplies for the step at `index` in `path`.
    #[must_use]
    pub(crate) fn location(self, path: &'static str, index: usize) -> Option<SourceLocation> {
        match self {
            Self::LineAndColumn => Some(SourceLocation::new_static(
                path,
                line(index),
                Some(column(index)),
            )),
            Self::LineOnly => Some(SourceLocation::new_static(path, line(index), None)),
            Self::Absent => None,
        }
    }
}

/// What the plan's second invocation does.
///
/// The two skip variants differ in policy, not in the invocation: one plan
/// permits skipping and one does not, and the runner resolves that flag with
/// the scope's policy to decide whether the skip folds to a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Terminal {
    /// Every step passes; the run has no terminal event.
    None,
    /// A skip the resolved policy permits.
    PermittedSkip,
    /// A skip the resolved policy forces into a suite failure.
    ForcedSkip,
    /// A step no definition matches.
    Undefined,
    /// A step two equally specific definitions match.
    Ambiguous,
    /// A step that declares a fixture the context lacks.
    MissingFixture,
    /// A step whose handler returns an error.
    Assertion,
    /// A step whose handler panics.
    Panic,
}

impl Terminal {
    /// The keyword and text of the terminal invocation, when one exists.
    #[must_use]
    pub(crate) const fn invocation(self) -> Option<(StepKeyword, &'static str)> {
        match self {
            Self::None => None,
            Self::PermittedSkip | Self::ForcedSkip => Some((StepKeyword::Given, steps::SKIPS)),
            Self::Undefined => Some((StepKeyword::Then, steps::UNDEFINED)),
            Self::Ambiguous => Some((StepKeyword::Given, steps::AMBIGUOUS)),
            Self::MissingFixture => Some((StepKeyword::Given, steps::NEEDS_ABSENT)),
            Self::Assertion => Some((StepKeyword::Then, steps::FAILS)),
            Self::Panic => Some((StepKeyword::Then, steps::PANICS)),
        }
    }

    /// The status the run must end with.
    #[must_use]
    pub(crate) const fn expected_status(self) -> ScenarioStatus {
        match self {
            Self::None => ScenarioStatus::Passed,
            Self::PermittedSkip | Self::ForcedSkip => ScenarioStatus::Skipped,
            Self::Undefined
            | Self::Ambiguous
            | Self::MissingFixture
            | Self::Assertion
            | Self::Panic => ScenarioStatus::Failed,
        }
    }

    /// The classification the terminal failure must carry, if the run fails.
    #[must_use]
    pub(crate) const fn expected_kind(self) -> Option<FailureKind> {
        match self {
            Self::None | Self::PermittedSkip | Self::ForcedSkip => None,
            Self::Undefined => Some(FailureKind::Undefined),
            Self::Ambiguous => Some(FailureKind::Other),
            Self::MissingFixture => Some(FailureKind::MissingFixture),
            Self::Assertion => Some(FailureKind::Assertion),
            Self::Panic => Some(FailureKind::Panic),
        }
    }

    /// Whether this kind stops the run as a skip rather than as a failure.
    #[must_use]
    pub(crate) const fn is_skip(self) -> bool {
        matches!(self, Self::PermittedSkip | Self::ForcedSkip)
    }

    /// Whether the plan permits a skip without the suite failing.
    #[must_use]
    pub(crate) const fn allows_skipping(self) -> bool { matches!(self, Self::PermittedSkip) }

    /// The document this kind's plan is sourced from.
    ///
    /// Rotated across the kinds so all three non-`.feature` sources appear in
    /// the table, without letting one kind's document stand for every kind's.
    #[must_use]
    pub(crate) const fn source(self) -> Source {
        match self {
            Self::None | Self::Ambiguous | Self::Panic => Source::Markdown,
            Self::PermittedSkip | Self::MissingFixture => Source::Toml,
            Self::ForcedSkip | Self::Undefined | Self::Assertion => Source::Urn,
        }
    }
}

/// One cell of the executed-run table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Case {
    /// What the plan's second invocation does.
    pub(crate) terminal: Terminal,
    /// Which runner executes the plan.
    pub(crate) runner: Runner,
    /// How much coordinate each invocation carries.
    pub(crate) shape: Shape,
}

impl Case {
    /// Construct one table cell.
    #[must_use]
    pub(crate) const fn new(terminal: Terminal, runner: Runner, shape: Shape) -> Self {
        Self {
            terminal,
            runner,
            shape,
        }
    }

    /// This case's plan, built exactly as a frontend would build it.
    ///
    /// Three invocations: a leading pass, the terminal kind at index one, and
    /// a trailing pass. The trailing step is what lets the table assert that a
    /// stopped run still records what followed it as bypassed.
    #[must_use]
    pub(crate) fn build_plan(self) -> ScenarioPlan {
        let path = self.terminal.source().path();
        let terminal = self
            .terminal
            .invocation()
            .unwrap_or((StepKeyword::Given, steps::PASSES));
        ScenarioPlanBuilder::new("Source fidelity", path)
            .at_line(41)
            .allow_skipped(self.terminal.allows_skipping())
            .step(invocation(
                StepKeyword::Given,
                steps::PASSES,
                self.shape.location(path, 0),
            ))
            .step(invocation(
                terminal.0,
                terminal.1,
                self.shape.location(path, 1),
            ))
            .step(invocation(
                StepKeyword::Given,
                steps::PASSES,
                self.shape.location(path, 2),
            ))
            .build()
    }

    /// The location this case expects the step at `index` to report.
    #[must_use]
    pub(crate) fn expected_location(self, index: usize) -> Option<SourceLocation> {
        self.shape.location(self.terminal.source().path(), index)
    }

    /// Run this case's plan through the runner it names.
    ///
    /// The scope's policy is always `fail_on_skipped = true`, so whether a
    /// skip is permitted depends only on the plan's own flag. That injects the
    /// policy instead of reading the process-global override, which a test may
    /// not mutate.
    pub(crate) fn run(self) -> ScenarioOutcome {
        let plan = self.build_plan();
        let mut ctx = StepContext::default();
        let scope = ScenarioScope::new(&mut ctx).with_skip_policy(true);
        match self.runner {
            Runner::Sync => run_scenario(&plan, scope),
            Runner::Async => {
                let built = tokio::runtime::Builder::new_current_thread().build();
                let Ok(runtime) = built else {
                    panic!("a current-thread runtime must be constructible: {built:?}");
                };
                runtime.block_on(run_scenario_async(&plan, scope))
            }
        }
    }
}

/// Build an invocation, attaching the coordinate when the shape supplies one.
#[must_use]
fn invocation(
    keyword: StepKeyword,
    text: &'static str,
    location: Option<SourceLocation>,
) -> StepInvocation {
    let invocation = StepInvocation::new(keyword, text);
    match location {
        Some(location) => invocation.at(location),
        None => invocation,
    }
}

/// The one-based line every shape supplies for the step at `index`.
///
/// Ten apart, so a record that copied a neighbour's line — or the scenario's —
/// reports a value no assertion expects rather than one that happens to
/// coincide.
fn line(index: usize) -> u32 { 100 + 10 * u32::try_from(index).unwrap_or(0) }

/// The one-based column every shape supplies for the step at `index`.
fn column(index: usize) -> u32 { 3 + u32::try_from(index).unwrap_or(0) }
