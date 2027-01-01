//! Helpers for wrapping scenario bodies during code generation.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use crate::codegen::scenario::ScenarioReturnKind;

/// Where the scenario function's own block is placed in the generated test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BlockPlacement {
    /// Directly in a synchronous test function.
    SyncFunction,
    /// Directly in an `async fn` test function.
    AsyncFunction,
    /// Inside the async scenario body a harness drives.
    HarnessBody,
}

impl BlockPlacement {
    /// Selects the placement for a scenario.
    ///
    /// A harness takes precedence because it relocates the block into the
    /// body it drives.
    pub(super) fn for_scenario(is_async: bool, has_harness: bool) -> Self {
        match (has_harness, is_async) {
            (true, _) => Self::HarnessBody,
            (false, true) => Self::AsyncFunction,
            (false, false) => Self::SyncFunction,
        }
    }
}

/// Wraps the scenario function's block for its placement and return kind.
///
/// A fallible block is evaluated so that an `Err` marks the pass recorder as
/// recorded before it propagates, and so the recorder cannot publish a pass
/// for a scenario body that returned an error. A block placed in a
/// harness-driven body is always evaluated inside a synchronous closure: the
/// scenario function was declared without `async`, and the closure keeps
/// `.await` rejected there even though the surrounding generated body is
/// asynchronous.
pub(super) fn wrap_scenario_block(
    block: &syn::Block,
    return_kind: ScenarioReturnKind,
    placement: BlockPlacement,
) -> TokenStream2 {
    if !return_kind.is_fallible() {
        return match placement {
            BlockPlacement::HarnessBody => quote! { (|| #block)() },
            BlockPlacement::SyncFunction => quote! { #block },
            // The awaited block is wrapped so a diverging user block has the
            // block's own unit type rather than `!`, keeping the completion
            // call that follows it reachable.
            BlockPlacement::AsyncFunction => quote! { (async #block).await },
        };
    }

    let outcome = match placement {
        BlockPlacement::AsyncFunction => quote! { (async #block).await },
        BlockPlacement::SyncFunction | BlockPlacement::HarnessBody => quote! { (|| #block)() },
    };
    quote! {
        match #outcome {
            Ok(()) => Ok(()),
            Err(__rstest_bdd_err) => {
                __rstest_bdd_pass_recorder.mark_recorded();
                Err(__rstest_bdd_err)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    //! Tests for placing the scenario function's block in generated code.

    use rstest::rstest;

    use super::{BlockPlacement, wrap_scenario_block};
    use crate::codegen::scenario::ScenarioReturnKind;

    #[rstest]
    #[case::sync_function(false, false, BlockPlacement::SyncFunction)]
    #[case::async_function(true, false, BlockPlacement::AsyncFunction)]
    #[case::harness_with_sync_function(false, true, BlockPlacement::HarnessBody)]
    #[case::harness_takes_precedence(true, true, BlockPlacement::HarnessBody)]
    fn placement_follows_the_scenario_shape(
        #[case] is_async: bool,
        #[case] has_harness: bool,
        #[case] expected: BlockPlacement,
    ) {
        assert_eq!(
            BlockPlacement::for_scenario(is_async, has_harness),
            expected,
            "async {is_async}, harness {has_harness}"
        );
    }

    #[rstest]
    #[case::sync_unit(
        BlockPlacement::SyncFunction,
        ScenarioReturnKind::Unit,
        "{ body () ; }"
    )]
    #[case::async_unit(
        BlockPlacement::AsyncFunction,
        ScenarioReturnKind::Unit,
        "(async { body () ; }) . await"
    )]
    #[case::harness_unit(
        BlockPlacement::HarnessBody,
        ScenarioReturnKind::Unit,
        "(|| { body () ; }) ()"
    )]
    fn unit_block_is_wrapped_for_its_placement(
        #[case] placement: BlockPlacement,
        #[case] return_kind: ScenarioReturnKind,
        #[case] expected: &str,
    ) {
        let block: syn::Block = syn::parse_quote!({
            body();
        });
        assert_eq!(
            wrap_scenario_block(&block, return_kind, placement).to_string(),
            expected,
            "a harness body must keep the block in a synchronous closure"
        );
    }

    #[rstest]
    #[case::sync_function(BlockPlacement::SyncFunction, "match (|| { body () }) () {")]
    #[case::async_function(BlockPlacement::AsyncFunction, "match (async { body () }) . await {")]
    #[case::harness_body(BlockPlacement::HarnessBody, "match (|| { body () }) () {")]
    fn fallible_block_is_evaluated_for_its_placement(
        #[case] placement: BlockPlacement,
        #[case] expected_prefix: &str,
    ) {
        let block: syn::Block = syn::parse_quote!({ body() });
        let tokens =
            wrap_scenario_block(&block, ScenarioReturnKind::ResultUnit, placement).to_string();
        assert!(
            tokens.starts_with(expected_prefix),
            "expected the block to start with `{expected_prefix}`, got: {tokens}"
        );
        assert!(
            tokens.contains("__rstest_bdd_pass_recorder . mark_recorded ()"),
            "an error must mark the scenario as recorded before it propagates: {tokens}"
        );
    }
}
