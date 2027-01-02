//! Proptest strategies for plan specifications and policy booleans.

use proptest::prelude::*;

use super::{
    pairs::InconsistentKind,
    spec::{PlanSpec, Precondition, SOURCES, StepKind, StepShape},
};

/// Strategy for short scenario names that include XML-sensitive characters.
pub(crate) fn any_segment() -> impl Strategy<Value = String> { "[A-Za-z0-9 &<>\"'_-]{1,16}" }

/// Strategy for scenario tags.
pub(crate) fn any_tag() -> impl Strategy<Value = String> { "@[A-Za-z0-9_-]{1,10}" }

/// Strategy for an optional skip reason.
pub(crate) fn any_skip_message() -> impl Strategy<Value = Option<String>> {
    prop::option::of(any_segment())
}

/// Strategy for whether a plan has a precondition and what message it gives.
pub(crate) fn any_precondition() -> impl Strategy<Value = Precondition> {
    prop_oneof![
        Just(Precondition::None),
        Just(Precondition::Rejected(None)),
        any_segment().prop_map(|message| Precondition::Rejected(Some(message))),
    ]
}

/// Strategy for one of the non-`.feature` sources.
pub(crate) fn any_source() -> impl Strategy<Value = &'static str> {
    prop::sample::select(&SOURCES[..])
}

/// Strategy for the coordinate shape a plan supplies.
pub(crate) fn any_step_shape() -> impl Strategy<Value = StepShape> {
    prop_oneof![
        Just(StepShape::LineAndColumn),
        Just(StepShape::LineOnly),
        Just(StepShape::Absent),
    ]
}

/// Strategy for a terminal invocations's kind.
fn any_terminal_kind() -> impl Strategy<Value = StepKind> {
    prop_oneof![
        Just(StepKind::Skip),
        Just(StepKind::Assertion),
        Just(StepKind::Panic),
        Just(StepKind::MissingFixture),
        Just(StepKind::Undefined),
        Just(StepKind::Ambiguous),
    ]
}

/// Strategy for a valid step list: 0..=3 steps, at most one non-pass.
fn any_step_list() -> impl Strategy<Value = Vec<StepKind>> {
    (0usize..=3).prop_flat_map(|count| {
        if count == 0 {
            return Just(Vec::new()).boxed();
        }
        (0..count, prop::option::of(any_terminal_kind()))
            .prop_map(move |(index, terminal)| {
                let mut steps = vec![StepKind::Pass; count];
                if let (Some(kind), Some(slot)) = (terminal, steps.get_mut(index)) {
                    *slot = kind;
                }
                steps
            })
            .boxed()
    })
}

/// Strategy producing valid plan specifications.
pub(crate) fn any_plan_spec() -> impl Strategy<Value = PlanSpec> {
    (
        any_segment(),
        prop::collection::vec(any_tag(), 0..=3),
        any_source(),
        prop::option::of(1u32..=900),
        any::<bool>(),
        any_precondition(),
        any_step_shape(),
        any_step_list(),
    )
        .prop_map(
            |(name, tags, source, scenario_line, allow_skipped, precondition, shape, steps)| {
                PlanSpec {
                    name,
                    tags,
                    source,
                    scenario_line,
                    allow_skipped,
                    precondition,
                    shape,
                    steps,
                    keyword_override: None,
                    line_shift: 0,
                }
            },
        )
}

/// Strategy producing an inconsistent pair kind.
pub(crate) fn any_inconsistent_kind() -> impl Strategy<Value = InconsistentKind> {
    prop_oneof![
        Just(InconsistentKind::IdentityPath),
        Just(InconsistentKind::IdentityName),
        Just(InconsistentKind::IdentityTags),
        Just(InconsistentKind::IdentityLine),
        Just(InconsistentKind::StepCount),
        Just(InconsistentKind::FailedStepText),
        Just(InconsistentKind::SkippedStepText),
        Just(InconsistentKind::StepKeyword),
        Just(InconsistentKind::StepSource),
        Just(InconsistentKind::PlanPermission),
    ]
}

/// Strategy producing a suite entry with a unique scenario name.
pub(crate) fn suite_entry() -> impl Strategy<Value = PlanSpec> { any_plan_spec() }
