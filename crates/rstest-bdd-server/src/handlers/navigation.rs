//! Shared control flow for LSP navigation handlers.
//!
//! Definition and implementation navigation differ only in the file kind they
//! accept, the item they locate at the cursor, and the locations they collect.
//! [`run_navigation_handler`] owns the URI, extension, cursor, and empty-result
//! guards plus response wrapping, while caller closures keep the domain
//! lookups, matching, and log fields.

use std::path::Path;

use tracing::debug;

use super::util::has_extension;
use crate::{
    lsp::{Location, Position, Url},
    server::ServerState,
};

/// One navigation request: the client inputs, the server state they are
/// resolved against, and the guard labels.
#[derive(Clone, Copy)]
pub(super) struct NavigationRequest<'a> {
    /// Server state consulted by the lookup and collect closures.
    pub(super) state: &'a ServerState,
    /// Document URI supplied by the client.
    pub(super) uri: &'a Url,
    /// Cursor position supplied by the client.
    pub(super) position: Position,
    /// Request name used in guard messages, such as `"definition"`.
    pub(super) request_kind: &'static str,
    /// Human-readable file kind used in extension guard messages, such as
    /// `"Rust"`.
    pub(super) file_kind: &'static str,
    /// Required file extension, supplied without a leading dot.
    pub(super) extension: &'static str,
    /// Message logged when no domain item sits at the cursor position.
    pub(super) missing_item_message: &'static str,
}

/// Run the guards and response wrapping shared by navigation requests.
///
/// `lookup` returns the domain item at the cursor position; `collect` turns
/// that item into matching locations and owns the domain-specific debug
/// logging; `wrap` selects the response variant. Returns `None` when the URI
/// is not a file, the file has the wrong kind, no item sits at the cursor, or
/// no locations match.
#[must_use]
pub(super) fn run_navigation_handler<'a, Item, R>(
    request: NavigationRequest<'a>,
    lookup: impl FnOnce(&'a ServerState, &Path, Position) -> Option<Item>,
    collect: impl FnOnce(&'a ServerState, &Item) -> Vec<Location>,
    wrap: impl FnOnce(Vec<Location>) -> R,
) -> Option<R> {
    let NavigationRequest {
        state,
        uri,
        position,
        request_kind,
        file_kind,
        extension,
        missing_item_message,
    } = request;
    let Ok(path) = uri.to_file_path() else {
        debug!(%uri, "ignoring {} request for non-file URI", request_kind);
        return None;
    };
    if !has_extension(&path, extension) {
        debug!(
            ?path,
            "ignoring {} request for non-{} file", request_kind, file_kind
        );
        return None;
    }
    let Some(item) = lookup(state, &path, position) else {
        debug!(?position, "{}", missing_item_message);
        return None;
    };
    let locations = collect(state, &item);
    if locations.is_empty() {
        return None;
    }
    Some(wrap(locations))
}
