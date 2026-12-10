//! Save-indexing transport, diagnostic, and recovery assertions.

use std::path::Path;

use rstest_bdd_server::{
    config::ServerConfig,
    handlers::handle_did_save_text_document,
    lsp::{
        DidSaveTextDocumentParams,
        NumberOrString,
        PublishDiagnosticsParams,
        TextDocumentIdentifier,
        Url,
    },
    server::ServerState,
};
use tempfile::TempDir;

#[path = "cases.rs"]
mod cases;
#[path = "diagnostics.rs"]
mod diagnostics;
#[path = "fixtures.rs"]
mod fixtures;
#[path = "transport.rs"]
mod transport;

pub(crate) use diagnostics::*;
pub(crate) use fixtures::*;
pub(crate) use transport::*;
