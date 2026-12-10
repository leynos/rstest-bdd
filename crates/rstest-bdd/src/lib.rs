//! Core library for `rstest-bdd`.
//! This crate exposes helper utilities used by behaviour tests. It also defines
//! the global step registry used to orchestrate behaviour-driven tests.

extern crate self as rstest_bdd;

/// Loads the canonical callable scenario example during doctest collection.
///
/// The Markdown file is included only for doctests, so its fence is compiled
/// and executed by `cargo test --doc` without appearing in normal
/// documentation. The item name lets the doctest be filtered by name.
#[cfg(doctest)]
#[doc = include_str!("docs/callable_scenario_example.md")]
pub struct CallableScenarioExample;

pub mod config;
pub mod execution;
mod macros;
mod skip;
mod skip_outcome;
mod step_failure;
#[doc(hidden)]
pub mod step_return;

/// Returns a greeting for the library.
///
/// # Examples
///
/// ```
/// use rstest_bdd::greet;
///
/// assert_eq!(greet(), "Hello from rstest-bdd!");
/// ```
#[must_use]
pub const fn greet() -> &'static str { "Hello from rstest-bdd!" }

#[cfg(feature = "diagnostics")]
use ctor::ctor;
pub use i18n_embed::fluent::FluentLanguageLoader;
pub use inventory::{iter, submit};

pub mod async_step;
mod context;
pub mod datatable;
// The shared localization catalogue and its loader state live in the harness
// crate; the runtime re-exports them so existing paths keep resolving.
#[doc(inline)]
pub use rstest_bdd_harness::localization;
#[doc(inline)]
pub use rstest_bdd_harness::panic_localized;
pub mod panic_support;
mod pattern;
mod placeholder;
pub mod prelude;
mod registry;
pub mod reporting;
pub mod runner;
mod skip_helpers;
pub mod state;
pub mod step_args;
mod types;

pub mod global {
    //! Built-in compatibility library selected by unscoped scenarios.

    /// Identity selected by compatibility scenarios.
    pub const STEP_LIBRARY: crate::StepLibraryId = crate::GLOBAL_STEP_LIBRARY;
}
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

pub use context::{
    __macro_support,
    FixtureBorrowError,
    FixtureRef,
    FixtureRefMut,
    Harness,
    HarnessMut,
    InsertOutcome,
    RSTEST_BDD_HARNESS_CONTEXT_FIXTURE,
    StepContext,
};
/// Typed data table support shared with the prelude.
///
/// `DataTableRow` also names a derive macro re-exported from
/// `rstest_bdd_macros`; the trait and the macro occupy separate namespaces, so
/// the one path imports both.
pub use datatable::{DataTableError, DataTableRow, Rows};
pub use localization::{
    LocalizationError,
    Localizations,
    current_languages,
    install_localization_loader,
    select_localizations,
};
pub use pattern::StepPattern;
pub use placeholder::extract_placeholders;
#[cfg(feature = "diagnostics")]
pub use registry::dump_registry;
pub use registry::{
    BypassedScenario,
    FixtureRequirement,
    GLOBAL_STEP_LIBRARY,
    ResolvedStep,
    Step,
    StepFixtureRequirements,
    StepLibrary,
    StepLibraryId,
    StepLookupError,
    StepScope,
    duplicate_steps,
    find_step,
    find_step_async,
    find_step_async_with_mode,
    find_step_with_metadata,
    find_step_with_metadata_in_scope,
    find_step_with_mode,
    lookup_step,
    lookup_step_async,
    lookup_step_async_with_mode,
    lookup_step_with_metadata,
    record_bypassed_steps,
    unused_steps,
};

/// Whether the crate was built with the `diagnostics` feature enabled.
#[must_use]
pub const fn diagnostics_enabled() -> bool { cfg!(feature = "diagnostics") }
pub use execution::{ExecutionError, MissingFixtureDiagnostic, MissingFixturesDetails};
#[doc(hidden)]
pub use panic_support::catch_unwind_future as __rstest_bdd_catch_unwind_future;
/// Re-export of the `DataTable` derive macro.
#[doc(inline)]
pub use rstest_bdd_macros::DataTable;
/// Re-export of the `DataTableRow` derive macro.
#[doc(inline)]
pub use rstest_bdd_macros::DataTableRow;
/// Re-export of the `ScenarioState` derive macro.
#[doc(inline)]
pub use rstest_bdd_macros::ScenarioState;
/// Re-export of the `StepArgs` derive macro.
#[doc(inline)]
pub use rstest_bdd_macros::StepArgs;
/// Re-export of the `given` attribute macro.
#[doc(inline)]
pub use rstest_bdd_macros::given;
/// Re-export of the `scenario` attribute macro.
#[doc(inline)]
pub use rstest_bdd_macros::scenario;
/// Re-export of the `scenarios` function-like macro.
#[doc(inline)]
pub use rstest_bdd_macros::scenarios;
/// Re-export of the `step_library` attribute macro.
///
/// A scoped vocabulary is declared with this macro, so a consumer that uses
/// step libraries would otherwise have to name `rstest-bdd-macros`. It stays
/// out of [`prelude`] because no step signature, `#[derive]`, or attribute in
/// the examples needs it yet; the facade's re-export is what keeps the macro
/// crate an implementation detail.
#[doc(inline)]
pub use rstest_bdd_macros::step_library;
/// Re-export of the `then` attribute macro.
#[doc(inline)]
pub use rstest_bdd_macros::then;
/// Re-export of the `when` attribute macro.
#[doc(inline)]
pub use rstest_bdd_macros::when;
#[doc(hidden)]
pub use skip::{
    ScopeKind as __rstest_bdd_scope_kind,
    SkipRequest,
    StepScopeGuard as __rstest_bdd_scope_guard,
    enter_scope as __rstest_bdd_enter_scope,
    request_current_skip as __rstest_bdd_request_current_skip,
};
#[doc(hidden)]
pub use skip_helpers::{
    __rstest_bdd_assert_scenario_detail_flag,
    __rstest_bdd_assert_scenario_detail_message_absent,
    __rstest_bdd_assert_scenario_detail_message_contains,
    __rstest_bdd_assert_step_skipped_message_absent,
    __rstest_bdd_assert_step_skipped_message_contains,
    __rstest_bdd_expect_skip_flag,
    __rstest_bdd_expect_skip_message_absent,
    __rstest_bdd_expect_skip_message_contains,
    __rstest_bdd_unwrap_step_skipped,
};
pub use state::{ScenarioState, Slot};
pub use step_args::{StepArgs, StepArgsError, StepCapture};
/// Generated asynchronous step wrappers use this Tokio bridge; downstream
/// code must not call it directly.
#[doc(hidden)]
pub use tokio as __rstest_bdd_tokio;
pub use types::{
    AsyncStepFn,
    PatternStr,
    PlaceholderError,
    PlaceholderSyntaxError,
    StepCtx,
    StepDoc,
    StepExecution,
    StepExecutionMode,
    StepFn,
    StepFuture,
    StepKeyword,
    StepKeywordParseError,
    StepPatternError,
    StepTable,
    StepText,
    StepTextRef,
    UnsupportedStepType,
};

#[cfg(feature = "diagnostics")]
/// Emit diagnostics data before libtest parses the binary arguments.
fn dump_steps() {
    // Only activate when explicitly enabled by the diagnostics runner.
    if std::env::var_os("RSTEST_BDD_DUMP_STEPS").is_some()
        && std::env::args().any(|a| a == "--dump-steps")
    {
        reporting::run_dump_seeds();
        #[expect(
            clippy::print_stdout,
            clippy::print_stderr,
            reason = "registry dump is written to standard streams"
        )]
        {
            match dump_registry() {
                Ok(json) => println!("{json}"),
                Err(e) => eprintln!("failed to serialize step registry: {e}"),
            }
        }
        std::process::exit(0);
    }
}

#[cfg(all(
    feature = "diagnostics",
    any(target_os = "android", target_os = "linux")
))]
// This runs after inventory's unprioritized `.init_array` registrations.
#[ctor(unsafe, link_section = ".init_array.99999")]
fn dump_steps_after_inventory_registration() { dump_steps(); }

#[cfg(all(
    feature = "diagnostics",
    not(any(target_os = "android", target_os = "linux"))
))]
#[ctor(unsafe)]
fn dump_steps_after_inventory_registration() { dump_steps(); }

#[doc(inline)]
pub use panic_support::panic_message;

#[doc(hidden)]
#[must_use]
pub fn __rstest_bdd_payload_from_value<T: std::any::Any>(
    value: T,
) -> Option<Box<dyn std::any::Any>> {
    if std::any::TypeId::of::<T>() == std::any::TypeId::of::<()>() {
        None
    } else {
        Some(Box::new(value) as Box<dyn std::any::Any>)
    }
}

/// Error type produced by step wrappers.
///
/// The variants categorize the possible failure modes when invoking a step.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum StepError {
    /// Raised when a required fixture is absent from the [`StepContext`].
    MissingFixture {
        /// Name of the missing fixture.
        name: String,
        /// Type of the missing fixture.
        ty: String,
        /// Step function that requested the fixture.
        step: String,
    },
    /// Raised when the invoked step function returns an [`Err`] variant.
    ExecutionError {
        /// Pattern text used when invoking the step.
        pattern: String,
        /// Name of the step function.
        function: String,
        /// Error message produced by the step function.
        message: String,
    },
    /// Raised when the step function panics during execution.
    PanicError {
        /// Pattern text used when invoking the step.
        pattern: String,
        /// Name of the step function.
        function: String,
        /// Panic payload converted to a string.
        message: String,
    },
    /// Returned when a step asks the scenario to be skipped without unwinding.
    ///
    /// A step declared to return [`StepResult<T>`] can return [`skipped`] from
    /// anywhere in its body. The generated wrapper maps this variant to a
    /// skipped scenario, so it also works in builds compiled with
    /// `panic = "abort"` or the Cranelift backend. It is never a step failure.
    Skipped {
        /// Optional reason describing why execution stopped.
        message: Option<String>,
    },
}

use step_failure::{StepFailureContext, rendered_step_context};

impl StepError {
    /// Render the error message using the provided Fluent loader.
    ///
    /// [`Skipped`](Self::Skipped) carries a caller-supplied reason rather than
    /// a localized diagnostic, so it renders verbatim. Every other variant
    /// resolves a Fluent identifier and interpolates its fields.
    ///
    /// # Examples
    /// ```
    /// # use rstest_bdd::StepError;
    /// # use rstest_bdd::localization::{Localizations, language_loader};
    /// # use i18n_embed::fluent::FluentLanguageLoader;
    /// # use unic_langid::langid;
    /// let loader: FluentLanguageLoader = {
    ///     let loader = language_loader();
    ///     i18n_embed::select(&loader, &Localizations, &[langid!("en-US")]).unwrap();
    ///     loader
    /// };
    /// let error = StepError::MissingFixture {
    ///     name: "db".into(),
    ///     ty: "Pool".into(),
    ///     step: "Given a database".into(),
    /// };
    /// let message = error.format_with_loader(&loader);
    /// // Check the key components (name, type, step) rather than exact format.
    /// assert!(message.contains("db"));
    /// assert!(message.contains("Pool"));
    /// assert!(message.contains("Given a database"));
    /// ```
    #[must_use]
    pub fn format_with_loader(&self, loader: &FluentLanguageLoader) -> String {
        match self {
            Self::MissingFixture { name, ty, step } => {
                localization::message_with_loader(loader, "step-error-missing-fixture", |args| {
                    args.set("name", name.clone());
                    args.set("ty", ty.clone());
                    args.set("step", step.clone());
                })
            }
            Self::ExecutionError {
                pattern,
                function,
                message,
            } => rendered_step_context(
                loader,
                &StepFailureContext {
                    id: "step-error-execution",
                    pattern,
                    function,
                    message,
                },
            ),
            Self::PanicError {
                pattern,
                function,
                message,
            } => rendered_step_context(
                loader,
                &StepFailureContext {
                    id: "step-error-panic",
                    pattern,
                    function,
                    message,
                },
            ),
            Self::Skipped { message } => message
                .clone()
                .unwrap_or_else(|| "scenario skipped".to_owned()),
        }
    }
}

impl std::fmt::Display for StepError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = localization::render_or_fallback(|loader| self.format_with_loader(loader));
        f.write_str(&message)
    }
}

impl std::error::Error for StepError {}

pub use skip_outcome::skipped;

/// Convenient alias for fallible step return values.
///
/// The `#[given]`, `#[when]`, and `#[then]` macros recognize this alias when
/// determining whether a step returns a `Result<..>` or a payload value.
pub type StepResult<T, E = StepError> = Result<T, E>;
