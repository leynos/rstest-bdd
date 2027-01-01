//! Inconsistent pairs the public API permits and the error each must raise.
//!
//! The conversion is public and takes two references, so a caller can pair an
//! outcome with a plan that did not produce it. These generators build pairs
//! that disagree in exactly one way, and the property asserts the conversion
//! refuses each with the matching typed error rather than publishing a record.

use rstest_bdd::StepKeyword;

use super::spec::{PlanSpec, PolicySpec, Precondition, SOURCES, StepKind, StepShape};

/// Ways a plan and outcome pair can disagree at the public boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InconsistentKind {
    /// The plans name different documents.
    IdentityPath,
    /// The plans name different scenarios at the same location.
    IdentityName,
    /// The plans carry different scenario tags at the same location.
    IdentityTags,
    /// The plans name different scenario lines.
    IdentityLine,
    /// The plans have different step counts.
    StepCount,
    /// The plans have the same step count but different failed-step text.
    FailedStepText,
    /// The plans have the same step count but different skipped-step text.
    SkippedStepText,
    /// The plans have the same count and step text but different keywords.
    StepKeyword,
    /// The plans have the same steps but each invocation carries a different
    /// source line.
    StepSource,
    /// The paired plan has the other `allow_skipped` permission.
    ///
    /// The permission is part of the executed plan's identity, so the pair is
    /// refused as an identity mismatch.
    PlanPermission,
}

/// The error group a [`pair_for`] pair must produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PairError {
    /// An identity disagreement.
    Identity,
    /// A step disagreement.
    Step,
}

/// Build a pair of plans whose outcome and paired plan disagree as `kind` says.
pub(crate) fn pair_for(
    kind: InconsistentKind,
    fail_on_skipped: bool,
) -> (PlanSpec, PlanSpec, PolicySpec, PairError) {
    let base = base_plan();
    let (run_plan, other, error, fail_on_skipped) = match kind {
        InconsistentKind::IdentityPath => (
            base.clone(),
            with_path(&base),
            PairError::Identity,
            fail_on_skipped,
        ),
        InconsistentKind::IdentityName => (
            base.clone(),
            with_name(&base),
            PairError::Identity,
            fail_on_skipped,
        ),
        InconsistentKind::IdentityTags => (
            base.clone(),
            with_tags(&base),
            PairError::Identity,
            fail_on_skipped,
        ),
        InconsistentKind::IdentityLine => (
            base.clone(),
            with_line(&base),
            PairError::Identity,
            fail_on_skipped,
        ),
        InconsistentKind::StepCount => (
            base.clone(),
            with_extra_step(&base),
            PairError::Step,
            fail_on_skipped,
        ),
        InconsistentKind::FailedStepText => (
            with_steps(&base, vec![StepKind::Assertion]),
            with_steps(&base, vec![StepKind::Panic]),
            PairError::Step,
            fail_on_skipped,
        ),
        InconsistentKind::SkippedStepText => (
            with_steps(&base, vec![StepKind::Skip]),
            base,
            PairError::Step,
            fail_on_skipped,
        ),
        InconsistentKind::StepKeyword => (
            base.clone(),
            with_keyword(&base),
            PairError::Step,
            fail_on_skipped,
        ),
        InconsistentKind::StepSource => (
            base.clone(),
            with_shifted_source(&base),
            PairError::Step,
            fail_on_skipped,
        ),
        InconsistentKind::PlanPermission => permission_pair(&base, fail_on_skipped),
    };
    (run_plan, other, PolicySpec { fail_on_skipped }, error)
}

/// The common plan both sides of a pair start from.
fn base_plan() -> PlanSpec {
    PlanSpec {
        name: "paired plan".to_owned(),
        tags: vec!["@paired".to_owned()],
        source: SOURCES[0],
        scenario_line: Some(41),
        allow_skipped: false,
        precondition: Precondition::None,
        shape: StepShape::LineAndColumn,
        steps: vec![StepKind::Pass],
        keyword_override: None,
        line_shift: 0,
    }
}

/// Clone `base` with a different document path.
fn with_path(base: &PlanSpec) -> PlanSpec {
    let mut other = base.clone();
    other.source = SOURCES[1];
    other
}

/// Clone `base` with a different scenario name.
fn with_name(base: &PlanSpec) -> PlanSpec {
    let mut other = base.clone();
    "another scenario".clone_into(&mut other.name);
    other
}

/// Clone `base` with different scenario tags.
fn with_tags(base: &PlanSpec) -> PlanSpec {
    let mut other = base.clone();
    other.tags = vec!["@other".to_owned()];
    other
}

/// Clone `base` with a different scenario line.
fn with_line(base: &PlanSpec) -> PlanSpec {
    let mut other = base.clone();
    other.scenario_line = Some(42);
    other
}

/// Clone `base` with one extra passing step.
fn with_extra_step(base: &PlanSpec) -> PlanSpec {
    let mut other = base.clone();
    other.steps.push(StepKind::Pass);
    other
}

/// Clone `base` with the supplied step kinds.
fn with_steps(base: &PlanSpec, steps: Vec<StepKind>) -> PlanSpec {
    let mut other = base.clone();
    other.steps = steps;
    other
}

/// Clone `base` with an overridden first-step keyword.
fn with_keyword(base: &PlanSpec) -> PlanSpec {
    let mut other = base.clone();
    other.keyword_override = Some(StepKeyword::Then);
    other
}

/// Clone `base` with every step's source line shifted by one.
fn with_shifted_source(base: &PlanSpec) -> PlanSpec {
    let mut other = base.clone();
    other.line_shift = 1;
    other
}

/// Build the permission-only disagreement pair.
///
/// Both plans keep the same skip step so the plan's `allow_skipped`
/// permission is the only difference.
fn permission_pair(
    base: &PlanSpec,
    fail_on_skipped: bool,
) -> (PlanSpec, PlanSpec, PairError, bool) {
    let run_plan = with_steps(base, vec![StepKind::Skip]);
    let mut other = with_steps(base, vec![StepKind::Skip]);
    other.allow_skipped = true;
    (run_plan, other, PairError::Identity, fail_on_skipped)
}
