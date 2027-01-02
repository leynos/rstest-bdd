//! Minimal `#[gpui::test]` implementation for the rstest-bdd workspace.

use proc_macro::TokenStream;
use quote::{format_ident, quote};
use syn::{
    Error,
    FnArg,
    ItemFn,
    PatType,
    Signature,
    Type,
    TypeReference,
    parse::Nothing,
    parse_macro_input,
};

/// Runs a test inside the workspace GPUI shim.
///
/// The annotated function may be synchronous or asynchronous, may take zero or
/// more `&gpui::TestAppContext` parameters, and may return any type that
/// implements [`std::process::Termination`], such as `()` or
/// `Result<(), E>`.
///
/// The generated wrapper preserves the declared test name in
/// `TestAppContext::test_function_name()`.
///
/// # Examples
///
/// ```rust,ignore
/// #[gpui::test]
/// fn renders_a_view(context: &gpui::TestAppContext) {
///     assert_eq!(context.test_function_name(), Some("renders_a_view"));
/// }
/// ```
///
/// ```rust,ignore
/// #[gpui::test]
/// async fn saves_state(context: &gpui::TestAppContext) -> Result<(), &'static str> {
///     assert_eq!(context.test_function_name(), Some("saves_state"));
///     Ok(())
/// }
/// ```
///
/// # Errors
///
/// Emits a compile error when the function is generic, uses a receiver
/// parameter, or declares parameters other than references to
/// `gpui::TestAppContext`.
#[proc_macro_attribute]
pub fn test(args: TokenStream, input: TokenStream) -> TokenStream {
    let _ = parse_macro_input!(args as Nothing);
    let mut function = parse_macro_input!(input as ItemFn);

    if let Err(error) = validate_signature(&function.sig) {
        return error.to_compile_error().into();
    }

    let outer_attrs = std::mem::take(&mut function.attrs);
    let outer_name = function.sig.ident.clone();
    let inner_name = format_ident!("__{outer_name}");
    function.sig.ident = inner_name.clone();

    let context_setup = match build_context_setup(&function.sig, &outer_name) {
        Ok(tokens) => tokens,
        Err(error) => return error.to_compile_error().into(),
    };
    let ContextSetup {
        setup,
        args,
        teardown,
    } = context_setup;

    let call = if function.sig.asyncness.is_some() {
        quote! {
            let executor = gpui::BackgroundExecutor::new(std::sync::Arc::new(dispatcher.clone()));
            gpui::assert_test_outcome(executor.block_test(#inner_name(#(#args),*)));
        }
    } else {
        quote! {
            gpui::assert_test_outcome(#inner_name(#(#args),*));
        }
    };

    let expanded = quote! {
        #(#outer_attrs)*
        #[test]
        fn #outer_name() {
            #function

            gpui::run_test(1, &[], 0, &mut |dispatcher, _seed| {
                #(#setup)*
                #call
                #(#teardown)*
                // On the workspace shim `run_until_parked`, `forbid_parking`,
                // and `drain_tasks` are no-ops; the order still matches the
                // GPUI 0.3.0 expansion so published GPUI exercises the real
                // calls.
                dispatcher.drain_tasks();
            }, None);
        }
    };

    expanded.into()
}

/// Generated statements and arguments that isolate each injected test context.
///
/// Keeping creation and teardown alongside their corresponding argument list
/// lets the expansion drain and close each context after the generated test
/// body returns normally. A panic while evaluating the body or its result
/// skips these post-call statements; retry orchestration remains owned by
/// `gpui::run_test`.
struct ContextSetup {
    /// Statements that construct the mutable contexts before the test body.
    setup: Vec<proc_macro2::TokenStream>,
    /// Borrowed context arguments passed to the annotated test function.
    args: Vec<proc_macro2::TokenStream>,
    /// Statements that drain and close contexts after a normal body return.
    ///
    /// A panic before these statements execute bypasses this generated
    /// cleanup sequence.
    teardown: Vec<proc_macro2::TokenStream>,
}

/// Reject signature forms the shim cannot execute while preserving error spans.
///
/// The generated wrapper needs concrete context bindings, so generic functions
/// and receiver parameters have no sound expansion in this limited test API.
///
/// # Examples
///
/// A concrete context parameter is accepted:
///
/// ```rust,ignore
/// let signature: syn::Signature = syn::parse_quote!(
///     fn renders_a_view(context: &gpui::TestAppContext)
/// );
/// assert!(validate_signature(&signature).is_ok());
/// ```
fn validate_signature(signature: &Signature) -> syn::Result<()> {
    if !signature.generics.params.is_empty() {
        return Err(Error::new_spanned(
            &signature.generics,
            "gpui::test does not support generic functions in this workspace",
        ));
    }

    for input in &signature.inputs {
        let FnArg::Typed(argument) = input else {
            return Err(Error::new_spanned(
                input,
                "gpui::test does not support receiver parameters",
            ));
        };

        validate_argument(argument)?;
    }

    Ok(())
}

/// Confirm that one injected parameter is a reference to the test context.
///
/// This intentionally rejects arbitrary references because every argument is
/// supplied by a newly constructed `gpui::TestAppContext`.
fn validate_argument(argument: &PatType) -> syn::Result<()> {
    let Type::Reference(reference) = argument.ty.as_ref() else {
        return Err(Error::new_spanned(
            argument,
            "gpui::test only supports &TestAppContext parameters in this workspace",
        ));
    };

    validate_context_reference(reference)
}

/// Validate the terminal type name of a context reference at its source span.
///
/// The shim accepts qualified context paths, but reports the offending type
/// directly when the final segment cannot be provided by its generated setup.
fn validate_context_reference(reference: &TypeReference) -> syn::Result<()> {
    let Type::Path(path) = reference.elem.as_ref() else {
        return Err(Error::new_spanned(
            reference,
            "gpui::test only supports references to TestAppContext",
        ));
    };

    let Some(last_segment) = path.path.segments.last() else {
        return Err(Error::new_spanned(path, "expected a concrete path"));
    };

    if last_segment.ident == "TestAppContext" {
        Ok(())
    } else {
        Err(Error::new_spanned(
            reference,
            "gpui::test only supports &TestAppContext parameters in this workspace",
        ))
    }
}

/// Generate context construction, argument borrowing, and deterministic teardown.
///
/// When the generated test body returns normally, each supplied context is
/// drained before and after it is quit, preventing pending tasks from leaking
/// between retry attempts. Because the wrapper invokes the test body before
/// these statements, a panic skips this post-call teardown; this helper does
/// not install an unwind guard, and retry handling remains in `run_test`.
/// On the workspace shim the teardown hooks are no-ops kept for source
/// compatibility with the GPUI 0.3.0 expansion.
fn build_context_setup(
    signature: &Signature,
    declared_name: &syn::Ident,
) -> syn::Result<ContextSetup> {
    let mut setup = Vec::new();
    let mut args = Vec::new();
    let mut teardown = Vec::new();

    for (index, input) in signature.inputs.iter().enumerate() {
        let FnArg::Typed(argument) = input else {
            unreachable!("validated above");
        };

        validate_argument(argument)?;

        let binding = format_ident!("cx_{index}");
        setup.push(quote! {
            let mut #binding = gpui::TestAppContext::build(
                dispatcher.clone(),
                Some(stringify!(#declared_name)),
            );
        });
        args.push(quote!(&mut #binding));
        teardown.push(quote! {
            #binding.run_until_parked();
            #binding.executor().forbid_parking();
            #binding.quit();
            #binding.run_until_parked();
        });
    }

    Ok(ContextSetup {
        setup,
        args,
        teardown,
    })
}
