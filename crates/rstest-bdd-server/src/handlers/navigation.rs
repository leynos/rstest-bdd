//! Shared control flow for LSP navigation handlers.
//!
//! Definition and implementation navigation differ only in the file kind they
//! accept, the item they locate at the cursor, and the locations they collect.
//! [`run_navigation_handler`] owns the URI, extension, cursor, and empty-result
//! guards plus response wrapping, while caller closures keep the domain
//! lookups, matching, and log fields.

use std::path::Path;

use super::util::has_extension;
use crate::{
    lsp::{Location, Position, Url},
    server::ServerState,
};

/// A guard that stopped a request before the cursor lookup.
///
/// The template reports the decision to the caller's [`GuardReporter`] rather
/// than logging it itself: `tracing` records the macro's module path as the
/// event target, and target-specific subscribers expect the calling handler's
/// module, not this shared one.
#[derive(Clone, Copy)]
pub(super) enum NavigationGuard<'a> {
    /// The request URI is not a file URI.
    NonFileUri {
        /// URI the client supplied.
        uri: &'a Url,
    },
    /// The file does not have the extension this handler accepts.
    WrongFileKind {
        /// Path the URI resolved to.
        path: &'a Path,
    },
}

/// Emits a [`NavigationGuard`] under the calling handler's tracing target.
pub(super) type GuardReporter = fn(NavigationGuard<'_>);

/// One navigation request: the client inputs, the server state they are
/// resolved against, and the handler's guard reporter.
#[derive(Clone, Copy)]
pub(super) struct NavigationRequest<'a> {
    /// Server state consulted by the lookup and collect closures.
    pub(super) state: &'a ServerState,
    /// Document URI supplied by the client.
    pub(super) uri: &'a Url,
    /// Cursor position supplied by the client.
    pub(super) position: Position,
    /// Required file extension, supplied without a leading dot.
    pub(super) extension: &'a str,
    /// Emits guard events from the calling handler's module.
    pub(super) report_guard: GuardReporter,
}

/// Run the guards and response wrapping shared by navigation requests.
///
/// `lookup` returns the domain item at the cursor position; `collect` turns
/// that item into matching locations and owns the domain-specific debug
/// logging; `wrap` selects the response variant. Returns `None` when the URI
/// is not a file, the file has the wrong extension, no item sits at the
/// cursor, or no locations match.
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
        extension,
        report_guard,
    } = request;
    let Ok(path) = uri.to_file_path() else {
        report_guard(NavigationGuard::NonFileUri { uri });
        return None;
    };
    if !has_extension(&path, extension) {
        report_guard(NavigationGuard::WrongFileKind { path: &path });
        return None;
    }
    let item = lookup(state, &path, position)?;
    let locations = collect(state, &item);
    if locations.is_empty() {
        return None;
    }
    Some(wrap(locations))
}

#[cfg(test)]
mod tests {
    //! Property tests for the shared navigation guards and dispatch.

    use std::{
        cell::Cell,
        sync::atomic::{AtomicUsize, Ordering},
    };

    use proptest::prelude::*;

    use super::*;
    use crate::{
        config::ServerConfig,
        lsp::{Position, Range},
        server::ServerState,
    };

    /// Count of `NonFileUri` reports observed by the probe reporter.
    static NON_FILE_REPORTS: AtomicUsize = AtomicUsize::new(0);

    /// Count of `WrongFileKind` reports observed by the probe reporter.
    static WRONG_KIND_REPORTS: AtomicUsize = AtomicUsize::new(0);

    /// Record the guard kind reported by the template.
    fn probe_reporter(guard: NavigationGuard<'_>) {
        match guard {
            NavigationGuard::NonFileUri { .. } => {
                NON_FILE_REPORTS.fetch_add(1, Ordering::SeqCst);
            }
            NavigationGuard::WrongFileKind { .. } => {
                WRONG_KIND_REPORTS.fetch_add(1, Ordering::SeqCst);
            }
        }
    }

    /// Reset both probe counters before one property case.
    fn reset_reports() {
        NON_FILE_REPORTS.store(0, Ordering::SeqCst);
        WRONG_KIND_REPORTS.store(0, Ordering::SeqCst);
    }

    /// Build a location the collect closure can return.
    fn probe_location() -> Location {
        let Ok(uri) = Url::parse("untitled:location") else {
            panic!("probe location URI must parse");
        };
        Location {
            uri,
            range: Range::new(Position::new(0, 0), Position::new(0, 1)),
        }
    }

    proptest! {
        /// A rejected request reports exactly one guard and runs no caller
        /// closure; an accepted request calls lookup once, then collect and
        /// wrap exactly in proportion to their results.
        #[test]
        fn navigation_guards_and_dispatch_follow_the_contract(
            requested_extension in "[a-zA-Z0-9]{1,6}",
            matching_extension in any::<bool>(),
            uppercase_extension in any::<bool>(),
            non_file_uri in any::<bool>(),
            has_item in any::<bool>(),
            has_locations in any::<bool>(),
            line in 0u32..100,
        ) {
            reset_reports();
            let state = ServerState::new(ServerConfig::default());
            let uri = if non_file_uri {
                let Ok(uri) = Url::parse("untitled:probe") else {
                    return Err(TestCaseError::fail("untitled URI must parse"));
                };
                uri
            } else {
                let file_extension = if matching_extension {
                    if uppercase_extension {
                        requested_extension.to_ascii_uppercase()
                    } else {
                        requested_extension.clone()
                    }
                } else {
                    format!("x{requested_extension}")
                };
                let path = std::env::temp_dir().join(format!("navigation-probe.{file_extension}"));
                let Ok(uri) = Url::from_file_path(&path) else {
                    return Err(TestCaseError::fail("probe path must be a file URI"));
                };
                uri
            };
            let lookup_calls = Cell::new(0u32);
            let collect_calls = Cell::new(0u32);
            let wrap_calls = Cell::new(0u32);
            let location = probe_location();
            let result = run_navigation_handler(
                NavigationRequest {
                    state: &state,
                    uri: &uri,
                    position: Position::new(line, 0),
                    extension: &requested_extension,
                    report_guard: probe_reporter,
                },
                |_, _, _| {
                    lookup_calls.set(lookup_calls.get() + 1);
                    has_item.then_some(7u8)
                },
                |_, _| {
                    collect_calls.set(collect_calls.get() + 1);
                    if has_locations {
                        vec![location.clone()]
                    } else {
                        Vec::new()
                    }
                },
                |locations| {
                    wrap_calls.set(wrap_calls.get() + 1);
                    locations.len()
                },
            );
            if non_file_uri {
                prop_assert!(result.is_none(), "a non-file URI must not navigate");
                prop_assert_eq!(NON_FILE_REPORTS.load(Ordering::SeqCst), 1);
                prop_assert_eq!(WRONG_KIND_REPORTS.load(Ordering::SeqCst), 0);
                prop_assert_eq!(lookup_calls.get(), 0);
                prop_assert_eq!(collect_calls.get(), 0);
                prop_assert_eq!(wrap_calls.get(), 0);
                return Ok(());
            }
            if !matching_extension {
                prop_assert!(result.is_none(), "a wrong file kind must not navigate");
                prop_assert_eq!(NON_FILE_REPORTS.load(Ordering::SeqCst), 0);
                prop_assert_eq!(WRONG_KIND_REPORTS.load(Ordering::SeqCst), 1);
                prop_assert_eq!(lookup_calls.get(), 0);
                prop_assert_eq!(collect_calls.get(), 0);
                prop_assert_eq!(wrap_calls.get(), 0);
                return Ok(());
            }
            prop_assert_eq!(NON_FILE_REPORTS.load(Ordering::SeqCst), 0);
            prop_assert_eq!(WRONG_KIND_REPORTS.load(Ordering::SeqCst), 0);
            prop_assert_eq!(lookup_calls.get(), 1);
            if has_item {
                prop_assert_eq!(collect_calls.get(), 1);
                if has_locations {
                    prop_assert_eq!(wrap_calls.get(), 1);
                    prop_assert_eq!(result, Some(1));
                } else {
                    prop_assert!(result.is_none(), "no matches must not navigate");
                    prop_assert_eq!(wrap_calls.get(), 0);
                }
            } else {
                prop_assert!(result.is_none(), "a missing item must not navigate");
                prop_assert_eq!(collect_calls.get(), 0);
                prop_assert_eq!(wrap_calls.get(), 0);
            }
        }
    }
}
