//! Direct GPUI entity and cross-window ownership assertions.

use super::state::CounterView;

#[test]
fn update_entity_returns_not_found_for_unknown_handle() {
    let mut context_with_window = gpui::TestAppContext::single();
    let (stale_entity, _visual_context) =
        context_with_window.add_window_view(|_context| CounterView::default());

    let mut unrelated_context = gpui::TestAppContext::single();
    let (_entity, visual_context) =
        unrelated_context.add_window_view(|_context| CounterView::default());
    let Some(mut unrelated_visual_context) = gpui::VisualTestContext::from_window(
        visual_context.window_handle(),
        &mut unrelated_context,
    ) else {
        panic!("fresh window handle should reconstruct visual context");
    };

    let result = unrelated_visual_context.update_entity(stale_entity, |view| {
        view.value += 1;
        panic!("stale entity handle should not invoke the update closure");
    });

    assert_eq!(
        result,
        Err(gpui::EntityError::NotFound {
            id: stale_entity.id()
        })
    );
}

#[test]
fn entity_error_display_snapshot() {
    let error = gpui::EntityError::NotFound { id: 42 };

    insta::assert_snapshot!(format!("{error}"));
}

#[test]
fn visual_test_context_from_window_returns_none_for_foreign_handle() {
    let mut context_with_window = gpui::TestAppContext::single();
    let (_entity, visual_context) =
        context_with_window.add_window_view(|_context| CounterView::default());
    let foreign_window = visual_context.window_handle();

    let mut unrelated_context = gpui::TestAppContext::single();
    let (_entity, unrelated_visual_context) =
        unrelated_context.add_window_view(|_context| CounterView::default());
    assert_eq!(
        foreign_window.id(),
        unrelated_visual_context.window_handle().id(),
        "this regression must prove equal numeric ids from different contexts do not match"
    );
    assert!(
        gpui::VisualTestContext::from_window(foreign_window, &mut unrelated_context).is_none(),
        "from_window should reject handles from a different TestAppContext"
    );
}

#[test]
fn entity_access_is_rejected_from_the_wrong_window() {
    let mut context = gpui::TestAppContext::single();
    let (first_entity, first_visual_context) =
        context.add_window_view(|_context| CounterView::default());
    let (_second_entity, second_visual_context) =
        context.add_window_view(|_context| CounterView::default());

    assert_eq!(
        first_visual_context.read_entity(first_entity, |view| view.value),
        Some(0),
        "the owning visual context should be able to read its own entity"
    );

    let Some(mut second_visual_context) =
        gpui::VisualTestContext::from_window(second_visual_context.window_handle(), &mut context)
    else {
        panic!("second window handle should reconstruct visual context");
    };
    let update_result = second_visual_context.update_entity(first_entity, |view| {
        view.value += 1;
        panic!("cross-window entity updates should not invoke the update closure");
    });

    assert_eq!(
        update_result,
        Err(gpui::EntityError::NotFound {
            id: first_entity.id()
        }),
        "a visual context should reject entity handles owned by another window"
    );
    assert_eq!(
        second_visual_context.read_entity(first_entity, |view| view.value),
        None,
        "a visual context should not read entity handles owned by another window"
    );
}
