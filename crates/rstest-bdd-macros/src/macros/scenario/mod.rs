//! Implements the `#[scenario]` macro, wiring Rust tests to Gherkin scenarios
//! and surfacing compile-time diagnostics for invalid configuration. Supports
//! mutually exclusive selectors that either bind by index or match the
//! case-sensitive scenario title, defaulting to the first scenario when no
//! selector is supplied. An optional `tags = "…"` argument filters candidate
//! scenarios before selector resolution, keeping tests focused on the relevant
//! examples.
//!
//! An optional `skip_unless = path` argument names a
//! `fn() -> Result<(), E>` precondition (`E: Display`). The generated test
//! evaluates it before any step runs and records the scenario as skipped when
//! it returns `Err`, so skipping works in builds that abort on panic.
//!
//! Tag expressions combine case-sensitive tag names with the operators `not`,
//! `and`, and `or`. The parser applies the precedence `not` > `and` > `or`, and
//! parentheses may override the default binding. For instance, the following
//! test only executes scenarios tagged `@fast` while excluding any marked as
//! `@wip` or `@flaky`:
//!
//! ```ignore
//! #[scenario(
//!     "tests/features/filtering.feature",
//!     tags = "@fast and not (@wip or @flaky)"
//! )]
//! fn fast_stable_cases() {}
//! ```

mod args;
mod callable;
mod diagnostics;
mod expansion;
pub(super) mod paths;
mod return_kind;
mod selection;
mod step_validation;

use proc_macro::TokenStream;
use proc_macro2::Span;

use self::{
    args::{ScenarioArgs, library_scope_tokens},
    callable::{reject_callable_outline, validate_callable},
    expansion::{
        BoundaryDiagnostics,
        ScenarioExpansion,
        SelectedScenario,
        classify_return_and_runtime,
        emit_boundary_warnings,
        generate_scenario,
        resolve_boundary_diagnostics,
        resolve_fixture_setup,
        select_scenario_data,
        tracking_item,
        validate_selected_scenario,
    },
};
use crate::{codegen::scenario::scenario_allows_skip, parsing::tags::TagExpression};

/// Internal data used by the macros implementation.
struct ScenarioTagFilter {
    /// Stores the internal `expr` value.
    expr: TagExpression,
    /// Stores the internal `span` value.
    span: Span,
    /// Stores the internal `raw` value.
    raw: String,
}

/// Encapsulates the data needed to search and filter scenarios.
#[derive(Copy, Clone)]
struct ScenarioLookup<'a> {
    /// Stores the internal `feature` value.
    feature: &'a crate::parsing::feature::FeatureSnapshot,
    /// Stores the internal `candidate_indices` value.
    candidate_indices: &'a [usize],
    /// Stores the internal `tag_filter` value.
    tag_filter: Option<&'a ScenarioTagFilter>,
}

/// Provides the internal `scenario` operation.
pub(crate) fn scenario(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = syn::parse_macro_input!(attr as ScenarioArgs);
    let item_fn = syn::parse_macro_input!(item as syn::ItemFn);
    match try_scenario(&args, item_fn) {
        Ok(tokens) => tokens,
        Err(err) => err,
    }
}
/// Orchestrate the staged expansion of one `#[scenario]` attribute.
///
/// Each stage owns one concern and speaks `proc_macro2` tokens; the only
/// conversion to `proc_macro::TokenStream` happens here, at the boundary.
fn try_scenario(
    args: &ScenarioArgs,
    mut item_fn: syn::ItemFn,
) -> std::result::Result<TokenStream, TokenStream> {
    // Classify the return shape first so an unsupported signature is reported
    // against the user's `fn` rather than against the feature file it also
    // happens to name.
    let (return_kind, runtime) =
        classify_return_and_runtime(&item_fn.sig).map_err(into_macro_tokens)?;
    // Callable emission cannot satisfy an async executor, a harness-supplied
    // parameter, or a test-wrapper attribute, so reject those against the
    // user's function before touching the feature file.
    validate_callable(args, &item_fn).map_err(into_macro_tokens)?;

    let SelectedScenario { feature_path, data } =
        select_scenario_data(args).map_err(into_macro_tokens)?;
    reject_callable_outline(args, &data).map_err(into_macro_tokens)?;
    validate_selected_scenario(&data, &mut item_fn.sig, args.libraries.as_deref())
        .map_err(into_macro_tokens)?;

    // Diagnostics are built before the signature is borrowed mutably, and
    // `#[scenario]` always generates one test, so an error may replace it.
    let diagnostics = resolve_boundary_diagnostics(args, &item_fn).map_err(into_macro_tokens)?;
    let fixture_setup =
        resolve_fixture_setup(&mut item_fn.sig, return_kind).map_err(into_macro_tokens)?;
    // Emit only once no later step can reject this boundary. On stable the
    // warning tokens die with the discarded expansion, but a native nightly
    // warning is already printed, so emitting earlier would leave a warning
    // beside an error, which ADR-0029 forbids.
    emit_boundary_warnings(&diagnostics);

    // The scenario-wide decision; each outline row overrides it with its own
    // effective tags when the code generator projects per-row metadata.
    let allow_skipped = scenario_allows_skip(&data.tags);
    let scope = library_scope_tokens(args.libraries.as_deref());
    let BoundaryDiagnostics {
        resolutions,
        fallback_diagnostics,
    } = diagnostics;
    let expansion = ScenarioExpansion {
        return_kind,
        runtime,
        feature_path,
        data,
        scope,
        allow_skipped,
        fixture_setup,
        resolutions,
        fallback_diagnostics,
    };

    let generated = generate_scenario(expansion, args, &item_fn);
    let tracking = tracking_item(args);

    Ok(proc_macro::TokenStream::from(quote::quote! {
        #tracking
        #generated
    }))
}

/// Adapt a staged error to the macro's public token type.
///
/// Stages speak `proc_macro2` so they stay unit-testable outside an active
/// macro expansion; this is the single conversion at the `#[scenario]`
/// boundary.
fn into_macro_tokens(tokens: proc_macro2::TokenStream) -> TokenStream { TokenStream::from(tokens) }
