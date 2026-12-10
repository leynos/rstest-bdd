//! Assertions for recoverable indexing diagnostics.

use super::*;

/// Extract `publishDiagnostics` notifications for one URI from captured LSP
/// transport output.
pub(crate) fn rust_diagnostics_for_uri(
    captured: &[u8],
    uri: &Url,
) -> Vec<PublishDiagnosticsParams> {
    decode_lsp_messages(captured)
        .into_iter()
        .filter(|message| {
            message.get("method").and_then(serde_json::Value::as_str)
                == Some("textDocument/publishDiagnostics")
        })
        .filter_map(|message| message.get("params").cloned())
        .filter_map(|params| serde_json::from_value(params).ok())
        .filter(|params: &PublishDiagnosticsParams| &params.uri == uri)
        .collect()
}

/// Return positions whose diagnostics carry the `multiple-step-attributes`
/// code.
fn recoverable_diagnostic_positions(diagnostics: &[PublishDiagnosticsParams]) -> Vec<usize> {
    diagnostics
        .iter()
        .enumerate()
        .filter_map(|(position, params)| {
            params
                .diagnostics
                .iter()
                .any(|diagnostic| {
                    diagnostic.code.as_ref().is_some_and(|code| {
                        matches!(
                            code,
                            NumberOrString::String(code) if code == "multiple-step-attributes"
                        )
                    })
                })
                .then_some(position)
        })
        .collect()
}

/// Assert that every recoverable diagnostic publication is immediately
/// followed by a clearing publication.
pub(crate) fn assert_recoverable_diagnostics_are_cleared(diagnostics: &[PublishDiagnosticsParams]) {
    let recoverable_positions = recoverable_diagnostic_positions(diagnostics);
    assert_eq!(
        recoverable_positions.len(),
        2,
        "both recoverable indexing saves should publish diagnostics"
    );
    for recoverable_position in recoverable_positions {
        assert!(
            diagnostics
                .get(recoverable_position + 1)
                .is_some_and(|params| params.diagnostics.is_empty()),
            "the clearing publication must immediately follow the recoverable diagnostic"
        );
    }
}
