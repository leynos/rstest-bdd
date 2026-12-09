//! Tests for workspace lifecycle task ownership.

use std::future::pending;

use tokio::sync::oneshot;

use super::*;
use crate::lsp::{TextDocumentIdentifier, Url};

/// Fixed document limit from `DeferredDocumentSaves`.
const MAX_DEFERRED_DOCUMENTS: usize = 128;

fn save_with_uri(uri: &str, source: &str) -> DidSaveTextDocumentParams {
    let Ok(uri) = Url::parse(uri) else {
        panic!("test URI must parse");
    };
    DidSaveTextDocumentParams {
        text_document: TextDocumentIdentifier { uri },
        text: Some(source.to_owned()),
    }
}

fn folder(index: u8) -> WorkspaceFolder {
    let Ok(uri) = Url::parse(&format!("file:///folder-{index}")) else {
        panic!("test folder URI must parse");
    };
    WorkspaceFolder {
        uri,
        name: format!("folder-{index}"),
    }
}

struct CancellationSignal(Option<oneshot::Sender<()>>);

impl Drop for CancellationSignal {
    fn drop(&mut self) {
        if let Some(sender) = self.0.take() {
            let _ = sender.send(());
        }
    }
}

#[tokio::test]
async fn retry_aborts_the_superseded_workspace_task() {
    let (cancelled_sender, cancelled) = oneshot::channel();
    let (started_sender, started) = oneshot::channel();
    let task = tokio::spawn(async move {
        let _signal = CancellationSignal(Some(cancelled_sender));
        if started_sender.send(()).is_err() {
            return;
        }
        pending::<()>().await;
    });
    let mut lifecycle = WorkspaceLifecycle::default();
    lifecycle.replace_task(task);
    assert!(started.await.is_ok(), "workspace task should start");

    lifecycle.begin(Vec::new(), true);

    assert!(
        cancelled.await.is_ok(),
        "retry should cancel workspace work"
    );
}

#[test]
fn defer_save_rejects_a_new_document_after_the_fixed_limit() {
    let mut lifecycle = WorkspaceLifecycle::default();
    for index in 0..MAX_DEFERRED_DOCUMENTS {
        let outcome = lifecycle.defer_save(save_with_uri(
            &format!("file:///deferred-{index}.rs"),
            "source",
        ));
        assert!(outcome.is_ok(), "save {index} should be retained");
    }
    let retained = lifecycle.deferred_count();

    let rejected = lifecycle.defer_save(save_with_uri("file:///deferred-overflow.rs", "source"));

    assert!(
        matches!(rejected, Err(DeferredSaveDropReason::DocumentLimit)),
        "a save beyond the fixed document limit should be rejected"
    );
    assert_eq!(
        lifecycle.deferred_count(),
        retained,
        "rejection must not change the queue"
    );
}

#[test]
fn begin_stores_and_replaces_folders() {
    let mut lifecycle = WorkspaceLifecycle::default();
    let first = vec![folder(1), folder(2)];

    lifecycle.begin(first.clone(), true);

    assert_eq!(
        lifecycle.folders(),
        first.as_slice(),
        "begin must store the supplied folders"
    );

    let second = vec![folder(3)];

    lifecycle.begin(second.clone(), false);

    assert_eq!(
        lifecycle.folders(),
        second.as_slice(),
        "a retry must replace the stored folders"
    );
}

#[tokio::test]
async fn replace_task_aborts_the_superseded_task() {
    let (first_cancelled_sender, first_cancelled) = oneshot::channel();
    let (started_sender, started) = oneshot::channel();
    let first = tokio::spawn(async move {
        let _signal = CancellationSignal(Some(first_cancelled_sender));
        if started_sender.send(()).is_err() {
            return;
        }
        pending::<()>().await;
    });
    let mut lifecycle = WorkspaceLifecycle::default();
    lifecycle.replace_task(first);
    assert!(
        started.await.is_ok(),
        "the first workspace task should start"
    );

    let (second_cancelled_sender, _second_cancelled) = oneshot::channel();
    let second = tokio::spawn(async move {
        let _signal = CancellationSignal(Some(second_cancelled_sender));
        pending::<()>().await;
    });
    lifecycle.replace_task(second);

    assert!(
        first_cancelled.await.is_ok(),
        "replace_task should abort the superseded task"
    );
    assert!(
        lifecycle.task.has_retained_task(),
        "replace_task should retain the new task"
    );
}

mod properties;
