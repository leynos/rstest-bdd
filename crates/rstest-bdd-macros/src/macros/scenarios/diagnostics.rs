//! The warnings and rejections a `scenarios!` expansion owns.
//!
//! Emission is decided here rather than in the expansion, because a boundary
//! that reports an error must emit no warnings: on nightly a warning has
//! already been printed when it is emitted, so ordering is the only way to
//! suppress one.

use proc_macro2::{Span, TokenStream as TokenStream2};

use super::{RuntimeMode, TagFilter};
use crate::{
    codegen::SharedPolicyDiagnostics,
    utils::{errors::error_to_tokens, warnings::emit_warning},
};

/// Reject an invocation that generated no tests and reported no other error.
///
/// A tag filter always keeps its specific no-match diagnostic. Without a
/// filter the directory produced nothing, usually because every discovered
/// outline had no eligible rows; adapter warnings suppress that generic
/// diagnostic so the user receives the configuration guidance instead of a
/// misleading empty result.
pub(super) fn check_empty_results(
    tests: &[TokenStream2],
    errors: &mut Vec<TokenStream2>,
    tag_filter: Option<&TagFilter>,
    dir_lit: &syn::LitStr,
    has_fallback_diagnostics: bool,
) {
    if !tests.is_empty() || !errors.is_empty() {
        return;
    }
    if let Some(filter) = tag_filter {
        let err = syn::Error::new(
            filter.span,
            format!("no scenarios matched tag expression `{}`", filter.raw),
        );
        errors.push(error_to_tokens(&err));
        return;
    }
    if has_fallback_diagnostics {
        return;
    }
    let err = syn::Error::new(
        dir_lit.span(),
        format!("no scenarios found in `{}`", dir_lit.value()),
    );
    errors.push(error_to_tokens(&err));
}

/// The warning tokens a generated module carries, or none if it was rejected.
///
/// A generated error rejects the module, so it suppresses this boundary's
/// warnings on both channels, including the alias notice: ADR-0029 forbids a
/// warning beside an error, whatever produced the error.
pub(super) fn generated_module_diagnostics(
    resolutions: &SharedPolicyDiagnostics,
    errors: &[TokenStream2],
    runtime: RuntimeMode,
) -> TokenStream2 {
    if !errors.is_empty() {
        return TokenStream2::new();
    }
    let warnings = emit_scenario_warnings(resolutions);
    // Emitted after the error decision so E002 replaces this warning for the
    // configuration it reports, on both channels.
    emit_runtime_deprecation_warning(runtime);
    warnings
}

/// Run both halves of the warning channel, in order.
fn emit_scenario_warnings(resolutions: &SharedPolicyDiagnostics) -> TokenStream2 {
    resolutions.emit_native_warnings();
    resolutions.warning_tokens()
}

/// Warn about the deprecated `runtime` compatibility alias.
///
/// The alias combined with an explicit harness is an error decided before this
/// runs, so this only ever describes the alias on its own.
fn emit_runtime_deprecation_warning(runtime: RuntimeMode) {
    if runtime != RuntimeMode::TokioCurrentThread {
        return;
    }
    emit_warning(
        Span::call_site(),
        concat!(
            "the `runtime = \"tokio-current-thread\"` syntax is ",
            "deprecated; use ",
            "`harness = rstest_bdd_harness_tokio::TokioHarness` instead"
        )
        .to_owned(),
        None,
    );
}
