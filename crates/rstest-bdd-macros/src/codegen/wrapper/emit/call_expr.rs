//! Call expression generation based on step return kind.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;

use crate::return_classifier::StepReturnStrategy;

/// Generate the call expression for a step function based on its return strategy.
///
/// This helper emits the token stream that invokes the user's step function,
/// then either applies an explicit hint or asks the compiler to classify its
/// concrete return type. The expression evaluates to a
/// `rstest_bdd::step_return::StepReturnOutcome`, so a returned
/// `StepError::Skipped` is distinguished from an ordinary failure before any
/// panic handling runs.
///
/// When `is_async` is `true`, the generated call expression includes `.await`.
pub(super) fn generate_call_expression(
    strategy: StepReturnStrategy,
    ident: &syn::Ident,
    arg_idents: &[syn::Ident],
    is_async: bool,
) -> TokenStream2 {
    let path = crate::codegen::rstest_bdd_path();
    let call = if is_async {
        quote! { #ident(#(#arg_idents),*).await }
    } else {
        quote! { #ident(#(#arg_idents),*) }
    };
    match strategy {
        StepReturnStrategy::Unit => unit_outcome(&path, &call),
        StepReturnStrategy::Never => never_outcome(&call),
        StepReturnStrategy::ForcedValue => forced_value_outcome(&path, &call),
        StepReturnStrategy::ForcedResult => forced_result_outcome(&path, &call),
        StepReturnStrategy::Dispatch => dispatch_outcome(&path, &call),
    }
}

/// Normalize a unit-returning step into an empty continuation.
fn unit_outcome(path: &TokenStream2, call: &TokenStream2) -> TokenStream2 {
    quote! {{
        #call;
        #path::step_return::StepReturnOutcome::Continue(::core::option::Option::None)
    }}
}

/// Keep a diverging step's type-checking shape.
fn never_outcome(call: &TokenStream2) -> TokenStream2 {
    quote! {{
        #call;
        unreachable!()
    }}
}

/// Normalize a value-returning step into an optional payload.
fn forced_value_outcome(path: &TokenStream2, call: &TokenStream2) -> TokenStream2 {
    quote! {
        #path::step_return::StepReturnOutcome::Continue(
            #path::__rstest_bdd_payload_from_value(#call)
        )
    }
}

/// Normalize a `result`-hinted step, preserving a returned skip.
fn forced_result_outcome(path: &TokenStream2, call: &TokenStream2) -> TokenStream2 {
    quote! {{
        use #path::step_return::StepSkipPayload as _;
        let __rstest_bdd_step_return_value = #call;
        let __rstest_bdd_skip =
            #path::step_return::StepSkipProbe(&__rstest_bdd_step_return_value)
                .__rstest_bdd_skip_payload();
        match __rstest_bdd_step_return_value {
            ::core::result::Result::Ok(value) => {
                #path::step_return::StepReturnOutcome::Continue(
                    #path::__rstest_bdd_payload_from_value(value)
                )
            }
            ::core::result::Result::Err(error) => match __rstest_bdd_skip {
                ::core::option::Option::Some(message) => {
                    #path::step_return::StepReturnOutcome::Skip(message)
                }
                ::core::option::Option::None => {
                    #path::step_return::StepReturnOutcome::Failure(error.to_string())
                }
            },
        }
    }}
}

/// Normalize an unhinted return through the runtime return probe.
fn dispatch_outcome(path: &TokenStream2, call: &TokenStream2) -> TokenStream2 {
    quote! {{
        use #path::step_return::StepReturnValueKind as _;
        use #path::step_return::StepSkipPayload as _;
        let __rstest_bdd_step_return_value = #call;
        let __rstest_bdd_skip =
            #path::step_return::StepSkipProbe(&__rstest_bdd_step_return_value)
                .__rstest_bdd_skip_payload();
        if let ::core::option::Option::Some(__rstest_bdd_message) = __rstest_bdd_skip {
            #path::step_return::StepReturnOutcome::Skip(__rstest_bdd_message)
        } else {
            let __rstest_bdd_step_return_tag = #path::step_return::StepReturnProbe(
                &__rstest_bdd_step_return_value,
            )
            .__rstest_bdd_step_return_kind();
            #path::step_return::StepReturnNormalize::normalize(
                __rstest_bdd_step_return_tag,
                __rstest_bdd_step_return_value,
            )
        }
    }}
}

#[cfg(test)]
mod tests {
    //! Snapshot coverage for the type-directed dispatch emission.

    use insta::assert_snapshot;
    use quote::format_ident;

    use super::{StepReturnStrategy, generate_call_expression};

    /// Verifies the emitted dispatch expression through its approved snapshot.
    #[test]
    fn dispatches_through_the_runtime_probe() {
        let ident = format_ident!("step");
        let tokens = generate_call_expression(StepReturnStrategy::Dispatch, &ident, &[], false);

        assert_snapshot!(tokens.to_string());
    }
}
