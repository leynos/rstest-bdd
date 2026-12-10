//! Property coverage for lifecycle transition invariants.

use proptest::prelude::*;
use tokio::runtime::Builder;

use super::*;

#[derive(Clone, Debug)]
enum LifecycleOperation {
    /// Start a new initialization transaction.
    Begin { pending: bool, folder_count: u8 },
    /// Defer one did-save notification.
    DeferSave { uri: u8, source_length: u8 },
    /// Finish the current initialization.
    FinishCurrent,
    /// Finish an identifier that is not current.
    FinishStale,
    /// Install a fresh background task.
    ReplaceTask,
    /// Take the retained task handle.
    TakeTask,
}

fn lifecycle_operations() -> impl Strategy<Value = Vec<LifecycleOperation>> {
    let operation = prop_oneof![
        (any::<bool>(), 0_u8..3).prop_map(|(pending, folder_count)| {
            LifecycleOperation::Begin {
                pending,
                folder_count,
            }
        }),
        (0_u8..8, 0_u8..32).prop_map(|(uri, source_length)| {
            LifecycleOperation::DeferSave { uri, source_length }
        }),
        Just(LifecycleOperation::FinishCurrent),
        Just(LifecycleOperation::FinishStale),
        Just(LifecycleOperation::ReplaceTask),
        Just(LifecycleOperation::TakeTask),
    ];
    prop::collection::vec(operation, 0..48)
}

fn save(uri: u8, source_length: u8) -> DidSaveTextDocumentParams {
    save_with_uri(
        &format!("file:///deferred-{uri}.rs"),
        &"x".repeat(usize::from(source_length)),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn preserves_lifecycle_transition_invariants(
        operations in lifecycle_operations()
    ) {
        let runtime = Builder::new_current_thread()
            .build()
            .expect("test runtime must build");
        let _guard = runtime.enter();
        let mut lifecycle = WorkspaceLifecycle::default();
        let mut current_id: Option<u64> = None;
        let mut retained_task = false;

        for operation in operations {
            match operation {
                LifecycleOperation::Begin {
                    pending,
                    folder_count,
                } => {
                    let folders =
                        (0..folder_count).map(folder).collect::<Vec<_>>();
                    let id = lifecycle.begin(folders.clone(), pending);
                    let expected = current_id
                        .map_or(1, |previous| previous.wrapping_add(1));
                    prop_assert_eq!(
                        id,
                        expected,
                        "begin must increment the identifier by one"
                    );
                    current_id = Some(id);
                    retained_task = false;
                    prop_assert_eq!(
                        lifecycle.deferred_count(),
                        0,
                        "begin must clear deferred saves"
                    );
                    prop_assert_eq!(
                        lifecycle.folders(),
                        folders.as_slice(),
                        "begin must store the supplied folders"
                    );
                    prop_assert!(
                        !lifecycle.task.has_retained_task(),
                        "begin must drop the retained task handle"
                    );
                }
                LifecycleOperation::DeferSave { uri, source_length } => {
                    let pending_before = lifecycle.preparation_pending();
                    let count_before = lifecycle.deferred_count();
                    if let Ok(depth) =
                        lifecycle.defer_save(save(uri, source_length))
                    {
                        prop_assert_eq!(
                            depth,
                            lifecycle.deferred_count(),
                            "defer_save must report the retained depth"
                        );
                    } else {
                        prop_assert_eq!(
                            lifecycle.deferred_count(),
                            count_before,
                            "a rejected save must not change the queue"
                        );
                        prop_assert_eq!(
                            lifecycle.preparation_pending(),
                            pending_before,
                            "a rejected save must not change the flag"
                        );
                    }
                }
                LifecycleOperation::FinishCurrent => {
                    let Some(id) = current_id else { continue };
                    let drained = lifecycle.finish(id);
                    prop_assert!(
                        drained.is_some(),
                        "finishing the current initialization must succeed"
                    );
                    prop_assert_eq!(
                        lifecycle.deferred_count(),
                        0,
                        "finishing must drain deferred saves"
                    );
                    prop_assert!(
                        !lifecycle.preparation_pending(),
                        "finishing must clear the preparation flag"
                    );
                }
                LifecycleOperation::FinishStale => {
                    let stale_id = current_id
                        .map_or(1, |id| id.wrapping_add(1));
                    let pending_before = lifecycle.preparation_pending();
                    let count_before = lifecycle.deferred_count();
                    prop_assert!(
                        lifecycle.finish(stale_id).is_none(),
                        "a stale initialization must not finish"
                    );
                    prop_assert_eq!(
                        lifecycle.preparation_pending(),
                        pending_before,
                        "a stale finish must not change the flag"
                    );
                    prop_assert_eq!(
                        lifecycle.deferred_count(),
                        count_before,
                        "a stale finish must not drain deferred saves"
                    );
                }
                LifecycleOperation::ReplaceTask => {
                    lifecycle.replace_task(tokio::spawn(pending::<()>()));
                    retained_task = true;
                    prop_assert!(
                        lifecycle.task.has_retained_task(),
                        "replace_task must retain the new handle"
                    );
                }
                LifecycleOperation::TakeTask => {
                    let taken = lifecycle.take_task();
                    prop_assert_eq!(
                        taken.is_some(),
                        retained_task,
                        "take_task must report whether a handle was retained"
                    );
                    retained_task = false;
                }
            }

            prop_assert!(
                lifecycle.deferred_count() <= MAX_DEFERRED_DOCUMENTS,
                "deferred saves must stay within the fixed document limit"
            );
        }
    }

    #[test]
    fn begin_wraps_the_initialization_identifier(
        start in (u64::MAX - 8)..=u64::MAX
    ) {
        let mut lifecycle = WorkspaceLifecycle {
            initialization_id: start,
            ..WorkspaceLifecycle::default()
        };

        let id = lifecycle.begin(Vec::new(), true);

        prop_assert_eq!(
            id,
            start.wrapping_add(1),
            "begin must wrap the identifier at u64::MAX"
        );
    }
}
