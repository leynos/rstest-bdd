//! Stateful GPUI fixture data and cleanup.

use std::cell::RefCell;

use rstest::fixture;

#[derive(Clone, Debug, Default)]
pub(crate) struct CounterView {
    pub(crate) value: usize,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ScenarioState {
    pub(crate) entity: Option<gpui::Entity<CounterView>>,
    pub(crate) window: Option<gpui::AnyWindowHandle>,
    pub(crate) opened_window_count: usize,
}

thread_local! {
    static SCENARIO_STATE: RefCell<ScenarioState> =
        RefCell::new(ScenarioState::default());
}

pub(crate) fn reset_state_before_assignment() {
    // Reset before assigning the next scenario's handles so a reused serial
    // test thread cannot observe handles left by a failed or skipped scenario.
    reset_state_after_scenario();
}

fn reset_state_after_scenario() {
    SCENARIO_STATE.with(|state| *state.borrow_mut() = ScenarioState::default());
}

#[derive(Clone, Debug)]
pub(crate) struct ScenarioStateCleanup;

impl Drop for ScenarioStateCleanup {
    fn drop(&mut self) { reset_state_after_scenario(); }
}

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
pub(crate) fn scenario_state_cleanup() -> ScenarioStateCleanup {
    reset_state_before_assignment();
    ScenarioStateCleanup
}

pub(crate) fn with_state<R>(operation: impl FnOnce(&mut ScenarioState) -> R) -> R {
    SCENARIO_STATE.with(|state| operation(&mut state.borrow_mut()))
}

pub(crate) fn current_handles() -> (gpui::Entity<CounterView>, gpui::AnyWindowHandle) {
    with_state(|state| {
        let Some(entity) = state.entity else {
            panic!("scenario should have stored an entity handle");
        };
        let Some(window) = state.window else {
            panic!("scenario should have stored a window handle");
        };
        (entity, window)
    })
}

pub(crate) fn add_counter_windows(
    context: &mut gpui::TestAppContext,
    count: usize,
    first_value: usize,
) -> Vec<(gpui::Entity<CounterView>, gpui::AnyWindowHandle)> {
    (0..count)
        .map(|offset| {
            let (entity, visual_context) = context.add_window_view(|_context| CounterView {
                value: first_value + offset,
            });
            (entity, visual_context.window_handle())
        })
        .collect()
}

pub(crate) fn read_counter_from_window(
    context: &mut gpui::TestAppContext,
    window: gpui::AnyWindowHandle,
    entity: gpui::Entity<CounterView>,
) -> Option<usize> {
    let Some(visual_context) = gpui::VisualTestContext::from_window(window, context) else {
        panic!("owned window handle should reconstruct visual context");
    };
    visual_context.read_entity(entity, |view| view.value)
}
