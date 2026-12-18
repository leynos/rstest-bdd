//! Warning queries and emission for policy diagnostics.
//!
//! Both channels share one rendered-warning decision so the presence check
//! cannot disagree with what is eventually emitted. A manifest failure
//! suppresses warnings entirely, while policy errors stop the caller before
//! either channel is reached.

use proc_macro2::TokenStream as TokenStream2;

use super::{SharedPolicyDiagnostics, emit, render};

impl SharedPolicyDiagnostics {
    /// The warnings this boundary would render, when its state is readable.
    fn rendered_warnings(&self) -> Option<Vec<emit::RenderedWarning>> {
        if self.manifest_error().is_some() {
            return None;
        }
        let state = self.state.as_ref()?;
        let warnings = render::warnings(state);
        (!warnings.is_empty()).then_some(warnings)
    }

    /// The warning tokens this boundary owns. Pure.
    ///
    /// Policy errors suppress warnings structurally: the boundary returns
    /// before reaching either channel. `scenarios!` also suppresses this
    /// boundary's warnings when its own generated error list is non-empty, so
    /// an empty expansion reports only the no-scenarios error. A manifest
    /// failure is suppressed defensively here.
    pub(crate) fn warning_tokens(&self) -> TokenStream2 {
        self.rendered_warnings()
            .map_or_else(TokenStream2::new, |warnings| {
                emit::warning_tokens(&warnings)
            })
    }

    /// Emit the native warnings this boundary owns.
    ///
    /// This is the command half: call it at most once per boundary, after the
    /// boundary's last fallible step succeeds, because nightly emission is a
    /// side effect. A manifest failure suppresses it defensively; policy
    /// errors never reach it.
    pub(crate) fn emit_native_warnings(&self) {
        if let Some(warnings) = self.rendered_warnings() {
            emit::emit_native(&warnings);
        }
    }
}
