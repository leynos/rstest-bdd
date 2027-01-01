//! The generator's model of a plan, its terminal step, and its policy.
//!
//! A [`PlanSpec`] is the input to the property suite. It is not a production
//! type: the suite converts it to a real [`ScenarioPlan`] through the public
//! builder exactly as a frontend would, and the oracle reads the spec to
//! recompute the expected record independently of the production conversion.

use rstest_bdd::{
    StepKeyword,
    runner::{FailureKind, ScenarioPlan, ScenarioPlanBuilder, SourceLocation, StepInvocation},
};

use super::steps;

/// Non-`.feature` documents the generator sources plans from.
pub(crate) const SOURCES: [&str; 3] = ["spec/cases.toml", "notes/demo.md", "urn:example:doc-7"];

/// One planned invocation, named by what it does to the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepKind {
    /// A step that passes.
    Pass,
    /// A step that requests a skip.
    Skip,
    /// A step whose handler returns an error.
    Assertion,
    /// A step whose handler panics.
    Panic,
    /// A step whose fixture is absent from the context.
    MissingFixture,
    /// A step no definition matches.
    Undefined,
    /// A step two equal definitions match.
    Ambiguous,
}

impl StepKind {
    /// The keyword the invocation is issued under.
    #[must_use]
    pub(crate) const fn keyword(self) -> StepKeyword {
        match self {
            Self::Pass | Self::Skip | Self::MissingFixture | Self::Ambiguous => StepKeyword::Given,
            Self::Assertion | Self::Panic | Self::Undefined => StepKeyword::Then,
        }
    }

    /// The step text the frontend recorded.
    #[must_use]
    pub(crate) const fn text(self) -> &'static str {
        match self {
            Self::Pass => steps::PASS,
            Self::Skip => steps::SKIP,
            Self::Assertion => steps::FAIL_ASSERT,
            Self::Panic => steps::FAIL_PANIC,
            Self::MissingFixture => steps::NEEDS_ABSENT,
            Self::Undefined => steps::UNDEFINED,
            Self::Ambiguous => steps::AMBIGUOUS,
        }
    }

    /// The classification a terminal failure of this kind must carry.
    #[must_use]
    pub(crate) const fn failure_kind(self) -> Option<FailureKind> {
        match self {
            Self::Pass | Self::Skip => None,
            Self::Assertion => Some(FailureKind::Assertion),
            Self::Panic => Some(FailureKind::Panic),
            Self::MissingFixture => Some(FailureKind::MissingFixture),
            Self::Undefined => Some(FailureKind::Undefined),
            Self::Ambiguous => Some(FailureKind::Other),
        }
    }

    /// Whether this invocation is a passing step.
    #[must_use]
    pub(crate) const fn is_pass(self) -> bool { matches!(self, Self::Pass) }
}

/// How much of a step's coordinate the plan supplies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepShape {
    /// A path, a line, and a column.
    LineAndColumn,
    /// A path and a line.
    LineOnly,
    /// No coordinate at all.
    Absent,
}

/// A plan's precondition, if it has one.
#[derive(Debug, Clone)]
pub(crate) enum Precondition {
    /// The scenario has no precondition.
    None,
    /// The precondition rejected the scenario; `None` means it gave no reason.
    Rejected(Option<String>),
}

impl Precondition {
    /// The scenario was rejected by its precondition; the message is optional.
    pub(crate) fn rejected(&self) -> Option<&Option<String>> {
        match self {
            Self::None => None,
            Self::Rejected(message) => Some(message),
        }
    }

    /// Whether the plan has a precondition at all.
    pub(crate) fn is_some(&self) -> bool { matches!(self, Self::Rejected(_)) }
}

/// The plan input to one property case.
#[derive(Debug, Clone)]
pub(crate) struct PlanSpec {
    /// Scenario name.
    pub(crate) name: String,
    /// Scenario tags.
    pub(crate) tags: Vec<String>,
    /// The non-Gherkin document path.
    pub(crate) source: &'static str,
    /// The scenario's declared line, when known.
    pub(crate) scenario_line: Option<u32>,
    /// Whether the plan permits skipping.
    pub(crate) allow_skipped: bool,
    /// The scenario's precondition, if any.
    pub(crate) precondition: Precondition,
    /// How much coordinate each invocation carries.
    pub(crate) shape: StepShape,
    /// The planned invocations, at most one non-`Pass`.
    pub(crate) steps: Vec<StepKind>,
    /// An explicit keyword override for the paired-plan generator; `None` uses
    /// each step kind's own keyword.
    pub(crate) keyword_override: Option<StepKeyword>,
    /// A line offset added to every step's location, for the paired-plan
    /// generator; `0` leaves the locations unchanged.
    pub(crate) line_shift: u32,
}

impl PlanSpec {
    /// A plan with no steps, for the empty-plan property.
    pub(crate) fn empty(allow_skipped: bool, precondition: Precondition) -> Self {
        Self {
            name: "empty plan".to_owned(),
            tags: Vec::new(),
            source: "spec/cases.toml",
            scenario_line: Some(41),
            allow_skipped,
            precondition,
            shape: StepShape::LineAndColumn,
            steps: Vec::new(),
            keyword_override: None,
            line_shift: 0,
        }
    }

    /// Apply a coordinate shape and scenario-line presence.
    pub(crate) fn apply_shape(&mut self, shape: StepShape, scenario_has_line: bool) {
        self.shape = shape;
        if scenario_has_line {
            if self.scenario_line.is_none() {
                self.scenario_line = Some(41);
            }
        } else {
            self.scenario_line = None;
        }
    }

    /// The first non-passing invocation, when the plan has one.
    pub(crate) fn terminal_event(&self) -> Option<(usize, StepKind)> {
        self.steps
            .iter()
            .enumerate()
            .find(|(_, kind)| !kind.is_pass())
            .map(|(index, kind)| (index, *kind))
    }

    /// Build the production plan this spec describes.
    pub(crate) fn build(&self) -> ScenarioPlan {
        let mut builder = ScenarioPlanBuilder::new(self.name.clone(), self.source);
        if let Some(line) = self.scenario_line {
            builder = builder.at_line(line);
        }
        if self.allow_skipped {
            builder = builder.allow_skipped(true);
        }
        for tag in &self.tags {
            builder = builder.tag(tag.clone());
        }
        for (index, kind) in self.steps.iter().enumerate() {
            builder = builder.step(invocation(
                *kind,
                index,
                self.shape,
                self.source,
                self.keyword_override,
                self.line_shift,
            ));
        }
        builder.build()
    }
}

/// Build one invocation at `index`, attaching the shape's coordinate.
fn invocation(
    kind: StepKind,
    index: usize,
    shape: StepShape,
    source: &'static str,
    keyword_override: Option<StepKeyword>,
    line_shift: u32,
) -> StepInvocation {
    let keyword = keyword_override.unwrap_or_else(|| kind.keyword());
    let invocation = StepInvocation::new(keyword, kind.text());
    let base_index = u32::try_from(index).unwrap_or(0);
    let line = 100 + 10 * base_index + line_shift;
    let location = match shape {
        StepShape::LineAndColumn => Some(SourceLocation::new(source, line, Some(3 + base_index))),
        StepShape::LineOnly => Some(SourceLocation::new(source, line, None)),
        StepShape::Absent => None,
    };
    match location {
        Some(location) => invocation.at(location),
        None => invocation,
    }
}

/// The runner skip policy booleans a case runs under.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PolicySpec {
    /// The explicit `fail_on_skipped` the scope is constructed with.
    pub(crate) fail_on_skipped: bool,
}
