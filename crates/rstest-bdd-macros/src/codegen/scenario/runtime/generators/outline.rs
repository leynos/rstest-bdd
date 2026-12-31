//! Outline declaration and precondition helpers.
//!
//! Outline execution shares the step loop generator with regular scenarios;
//! this module keeps the per-row declaration the precondition path needs
//! outside the harness closure, and the per-row source arrays used by the
//! failure context.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use super::step_loop_support::outline_declarations;
use crate::codegen::scenario::helpers::ProcessedStepTokens;

/// Declares the selected outline row's steps outside the harness closure.
///
/// The harness precondition needs the bypassed steps before the adapter runs,
/// and the adapter closure body declares its own shadowed `__rstest_bdd_steps`.
pub(in crate::codegen::scenario::runtime) fn generate_outline_steps_declaration(
    all_rows_steps: &[ProcessedStepTokens],
    step_lines: &[TokenStream2],
) -> TokenStream2 {
    let declarations = outline_declarations(all_rows_steps, step_lines);
    quote! {
        #declarations
    }
}
