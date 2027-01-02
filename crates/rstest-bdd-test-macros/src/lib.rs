//! Test-only procedural macros for lint allowances and scenario cancellation.
//!
//! These macros let integration tests control how a generated scenario is
//! driven without reaching into the expansion: one scopes a lint allowance to
//! an `rstest` fixture, and one replaces a test attribute so an awaited
//! scenario is cancelled at its first suspension point.

use proc_macro::TokenStream;
use quote::quote;
use syn::{Item, ItemFn, ReturnType, parse_macro_input};

/// Allows `unused_braces` only for an `rstest` fixture expansion.
///
/// `rstest` wraps fixture bodies in a nested block. A single-expression body
/// then trips `unused_braces` under denied warnings, while the workspace
/// formatter collapses a multi-line workaround back into that shape.
///
/// Apply this attribute immediately above `#[fixture]`. It deliberately uses
/// `allow` rather than `expect`: fixture bodies may be multi-statement, where
/// an expectation would be unfulfilled. The Clippy expectation is conditional
/// because `clippy::allow_attributes` is unavailable outside a Clippy run.
///
/// # Examples
///
/// ```
/// use rstest::fixture;
/// use rstest_bdd_test_macros::allow_fixture_expansion_lints;
///
/// #[allow_fixture_expansion_lints]
/// #[fixture]
/// fn seed() -> u32 { 7 }
/// ```
#[proc_macro_attribute]
pub fn allow_fixture_expansion_lints(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let parsed_item = parse_macro_input!(item as Item);

    quote! {
        #[allow(
            unused_braces,
            reason = "fixture macro expansion adds a redundant block around expression bodies"
        )]
        #[cfg_attr(
            clippy,
            expect(
                clippy::allow_attributes,
                reason = "the fixture expansion needs a scoped unused-braces allowance"
            )
        )]
        #parsed_item
    }
    .into()
}

/// Polls an awaited test's future once and drops it, cancelling the scenario.
///
/// `rstest` accepts this attribute through `#[test_attr(...)]`, so it can
/// stand in for an executor attribute on an `async fn`. The generated
/// function is synchronous: it polls the original async body once with a
/// no-op waker, requires that poll to suspend, and then drops the future at
/// its first suspension point. The function is left without `#[test]` so a
/// separate test can call it and inspect what the cancelled run recorded.
///
/// # Errors
///
/// Fails to compile when the attributed item is not an `async fn` or does not
/// return `()`, because only an awaited unit-returning test has a future that
/// can be cancelled after one poll.
///
/// # Examples
///
/// ```
/// use rstest_bdd_test_macros::cancel_after_first_poll;
///
/// #[cancel_after_first_poll]
/// async fn suspends_on_first_poll() { std::future::pending::<()>().await; }
///
/// suspends_on_first_poll();
/// ```
#[proc_macro_attribute]
pub fn cancel_after_first_poll(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let mut function = parse_macro_input!(item as ItemFn);
    if function.sig.asyncness.take().is_none() {
        return syn::Error::new_spanned(
            &function.sig,
            "`cancel_after_first_poll` applies to an `async fn`, whose future can be cancelled",
        )
        .to_compile_error()
        .into();
    }
    if !matches!(function.sig.output, ReturnType::Default) {
        return syn::Error::new_spanned(
            &function.sig.output,
            "`cancel_after_first_poll` applies to an awaited test returning `()`",
        )
        .to_compile_error()
        .into();
    }
    let ItemFn {
        attrs,
        vis,
        sig,
        block,
        ..
    } = function;

    quote! {
        #(#attrs)*
        #vis #sig {
            let mut __rstest_bdd_future = ::std::pin::pin!(async move #block);
            let mut __rstest_bdd_context =
                ::std::task::Context::from_waker(::std::task::Waker::noop());
            match ::std::future::Future::poll(
                __rstest_bdd_future.as_mut(),
                &mut __rstest_bdd_context,
            ) {
                ::std::task::Poll::Pending => {}
                ::std::task::Poll::Ready(_) => panic!(
                    "`cancel_after_first_poll` expects the scenario to suspend on its first poll"
                ),
            }
            // Dropping the pinned future here cancels the scenario where it
            // suspended, before it can complete or record a pass.
        }
    }
    .into()
}
