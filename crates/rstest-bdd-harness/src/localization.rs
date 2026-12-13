//! Localization utilities shared by runtime diagnostics and harness adapters.
//!
//! The crate embeds one Fluent catalogue and owns the only global and
//! thread-local loader state. The `rstest-bdd` runtime re-exports this module,
//! so runtime diagnostics and harness panic rendering resolve the same locale
//! instead of maintaining separate catalogues.
//!
//! This module is available when the `localization` feature is enabled.

use std::{
    cell::RefCell,
    sync::{LazyLock, RwLock, RwLockReadGuard},
};

use fluent::FluentArgs;
use i18n_embed::{
    I18nEmbedError,
    fluent::{FluentLanguageLoader, fluent_language_loader},
};
use rust_embed::RustEmbed;
use thiserror::Error;
use unic_langid::LanguageIdentifier;

/// Embedded Fluent resources shipped with the crate.
///
/// The struct implements [`RustEmbed`], allowing callers to seed a
/// [`FluentLanguageLoader`] with the bundled locale files.
///
/// # Examples
/// ```
/// # use rstest_bdd_harness::localization::{Localizations, language_loader};
/// # use unic_langid::langid;
/// let loader = language_loader();
/// let selected = i18n_embed::select(&loader, &Localizations, &[langid!("en-US")]).unwrap();
/// assert!(
///     selected.contains(&langid!("en-US")),
///     "selection must include en-US, got: {selected:?}",
/// );
/// ```
#[derive(RustEmbed)]
#[folder = "i18n"]
pub struct Localizations;

/// Creates a language loader configured for the shared catalogue.
///
/// The Fluent domain and fallback language come from this crate's
/// `i18n.toml`, so callers do not repeat them and cannot drift from the
/// embedded assets.
///
/// # Examples
/// ```
/// # use rstest_bdd_harness::localization::{Localizations, language_loader};
/// # use unic_langid::langid;
/// let loader = language_loader();
/// let selected = i18n_embed::select(&loader, &Localizations, &[langid!("fr")]).unwrap();
/// assert!(
///     selected.contains(&langid!("fr")),
///     "selection must include fr, got: {selected:?}",
/// );
/// ```
#[must_use]
pub fn language_loader() -> FluentLanguageLoader { fluent_language_loader!() }

/// Global localization loader used when no thread-local override is active.
static LANGUAGE_LOADER: LazyLock<RwLock<FluentLanguageLoader>> = LazyLock::new(|| {
    let loader = language_loader();
    if let Err(error) =
        i18n_embed::select(&loader, &Localizations, &[unic_langid::langid!("en-US")])
    {
        panic!("failed to load default English translations: {error}");
    }
    RwLock::new(loader)
});

thread_local! {
    /// Thread-local loader override used by scoped localization tests.
    static OVERRIDE_LOADER: RefCell<Option<FluentLanguageLoader>> = const { RefCell::new(None) };
}

/// Errors from localization setup and queries.
#[derive(Debug, Error)]
pub enum LocalizationError {
    /// Global or thread-local localization state was poisoned.
    #[error("localization state is poisoned")]
    Poisoned,
    /// Loading or selecting Fluent resources failed.
    #[error("failed to load localization resources: {0}")]
    Loader(#[from] I18nEmbedError),
}

/// RAII guard that installs a thread-local localization loader for the
/// lifetime of the guard.
#[must_use]
pub struct ScopedLocalization {
    /// Loader override that was active before this guard was created.
    previous: Option<FluentLanguageLoader>,
}

impl ScopedLocalization {
    /// Load the requested locales into a dedicated loader and make it the
    /// active loader for the current thread.
    ///
    /// # Errors
    ///
    /// Returns [`LocalizationError::Loader`] if localization resources cannot
    /// be loaded for the requested languages.
    pub fn new(requested: &[LanguageIdentifier]) -> Result<Self, LocalizationError> {
        let loader = language_loader();
        i18n_embed::select(&loader, &Localizations, requested)?;
        let previous = OVERRIDE_LOADER.with(|cell| cell.replace(Some(loader)));
        Ok(Self { previous })
    }
}

impl Drop for ScopedLocalization {
    fn drop(&mut self) {
        let previous = self.previous.take();
        OVERRIDE_LOADER.with(|cell| {
            *cell.borrow_mut() = previous;
        });
    }
}

/// Replace the global localization loader with a preconfigured instance.
///
/// # Errors
///
/// Returns [`LocalizationError::Poisoned`] when the global loader lock is poisoned.
pub fn install_localization_loader(loader: FluentLanguageLoader) -> Result<(), LocalizationError> {
    let mut guard = LANGUAGE_LOADER
        .write()
        .map_err(|_| LocalizationError::Poisoned)?;
    *guard = loader;
    Ok(())
}

/// Acquire a read guard, reporting lock poisoning as [`LocalizationError::Poisoned`].
///
/// This is the localization module's single poison policy. Unlike the
/// workspace-wide `RwLockExt::read_ignoring_poison` helper, the localization API
/// promises to report poisoning rather than recover from it.
fn read_or_poisoned<T>(lock: &RwLock<T>) -> Result<RwLockReadGuard<'_, T>, LocalizationError> {
    lock.read().map_err(|_| LocalizationError::Poisoned)
}

/// Text rendered when poisoned localization state prevents a localized message.
///
/// Infallible surfaces — [`Display`](std::fmt::Display) implementations and the
/// [`message`] helpers — cannot return [`LocalizationError::Poisoned`], so they
/// render this fixed text instead. The fallback runs only when the global
/// `LANGUAGE_LOADER` lock is poisoned; the thread-local override cannot fail.
const POISONED_LOCALIZATION_MESSAGE: &str = "localization state is poisoned";

/// Run `callback` against the active thread-local or global loader.
///
/// The thread-local [`ScopedLocalization`] override wins when present;
/// otherwise the global loader is read under a shared lock. A poisoned global
/// lock is reported as [`LocalizationError::Poisoned`] rather than recovered.
///
/// # Errors
///
/// Returns [`LocalizationError::Poisoned`] when the global loader lock is
/// poisoned and no thread-local override is active.
pub(crate) fn with_active_loader<R>(
    callback: impl FnOnce(&FluentLanguageLoader) -> R,
) -> Result<R, LocalizationError> {
    OVERRIDE_LOADER.with(|cell| {
        let borrow = cell.borrow();
        if let Some(loader) = borrow.as_ref() {
            return Ok(callback(loader));
        }
        drop(borrow);
        let guard = read_or_poisoned(&LANGUAGE_LOADER)?;
        Ok(callback(&guard))
    })
}

/// Resolve a localization result, rendering the fallback on failure.
///
/// Today only [`LocalizationError::Poisoned`] can reach this point, because
/// [`with_active_loader`] acquires nothing that can fail to load. The
/// [`Loader`](LocalizationError::Loader) arm keeps the mapping total and
/// defensive: both failures have no localized text to offer, so both render
/// the same deterministic fallback rather than panicking.
fn fallback_on_error(result: Result<String, LocalizationError>) -> String {
    match result {
        Ok(text) => text,
        Err(LocalizationError::Poisoned | LocalizationError::Loader(_)) => {
            POISONED_LOCALIZATION_MESSAGE.to_owned()
        }
    }
}

/// Render localized text, or [`POISONED_LOCALIZATION_MESSAGE`] when poisoned.
///
/// This is the infallible companion to [`with_active_loader`] for the runtime's
/// [`Display`](std::fmt::Display) implementations and the public [`message`]
/// helpers. It is an implementation interface between the harness and the
/// runtime, hidden from the generated documentation; use [`message`] or
/// [`message_with_args`] instead unless you are implementing that shared
/// formatting path.
#[doc(hidden)]
#[must_use]
pub fn render_or_fallback(render: impl FnOnce(&FluentLanguageLoader) -> String) -> String {
    fallback_on_error(with_active_loader(render))
}

/// Poison the global loader so a process-isolated test can observe the
/// degraded behaviour.
///
/// This is a test seam for the runtime crate, whose integration tests must
/// poison this module's private loader. It is compiled only with the
/// `test-support` feature.
///
/// # Panics
///
/// Panics if the global loader lock was already poisoned before the call.
#[doc(hidden)]
#[cfg(feature = "test-support")]
pub fn __rstest_bdd_poison_localization_loader_for_test() {
    assert!(
        LANGUAGE_LOADER.read().is_ok(),
        "the global localization loader should start unpoisoned",
    );
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let Ok(_guard) = LANGUAGE_LOADER.write() else {
            unreachable!("the precondition above rules out a poisoned lock");
        };
        panic!("intentionally poison the global localization loader");
    }));
    assert!(
        outcome.is_err(),
        "the poisoning closure must panic while the write lock is held",
    );
}

/// Activate the best matching localizations for the provided language identifiers.
///
/// # Errors
///
/// Returns [`LocalizationError::Poisoned`] if the global loader lock is poisoned
/// or [`LocalizationError::Loader`] when resource selection fails.
pub fn select_localizations(
    requested: &[LanguageIdentifier],
) -> Result<Vec<LanguageIdentifier>, LocalizationError> {
    let selected =
        with_active_loader(|loader| i18n_embed::select(loader, &Localizations, requested))?;
    selected.map_err(LocalizationError::Loader)
}

/// Query the currently active localizations.
///
/// # Errors
///
/// Returns [`LocalizationError::Poisoned`] if the loader lock is poisoned.
pub fn current_languages() -> Result<Vec<LanguageIdentifier>, LocalizationError> {
    with_active_loader(FluentLanguageLoader::current_languages)
}

/// Retrieve a localized string without interpolation arguments.
///
/// # Examples
/// ```
/// # use rstest_bdd_harness::localization;
/// assert_eq!(
///     localization::message("placeholder-pattern-mismatch"),
///     "pattern mismatch",
///     "the English catalogue must render the placeholder diagnostic",
/// );
/// ```
#[must_use]
pub fn message(id: &str) -> String { render_or_fallback(|loader| loader.get(id)) }

/// Retrieve a localized string with Fluent arguments supplied via a closure.
///
/// # Examples
/// ```
/// # use rstest_bdd_harness::localization;
/// let rendered = localization::message_with_args("panic-message-opaque-payload", |args| {
///     args.set("type", "Example".to_string());
/// });
/// assert!(
///     rendered.contains("Example"),
///     "the rendered message must include the argument, got: {rendered}",
/// );
/// ```
#[must_use]
pub fn message_with_args<F>(id: &str, configure: F) -> String
where
    F: FnOnce(&mut FluentArgs<'static>),
{
    render_or_fallback(|loader| message_with_loader(loader, id, configure))
}

/// Render a localized message using a specific Fluent loader.
///
/// This is the loader-explicit counterpart to [`message_with_args`] and an
/// implementation interface between the harness and the runtime, hidden from
/// the generated documentation. The runtime uses it when it already holds the
/// loader a caller supplied, so a formatted diagnostic and the loader that
/// formatted it stay together. Use [`message_with_args`] instead unless you
/// are implementing that cross-crate path.
///
/// # Examples
/// ```
/// # use rstest_bdd_harness::localization::{
/// #     Localizations, language_loader, message_with_loader,
/// # };
/// # use unic_langid::langid;
/// let loader = language_loader();
/// i18n_embed::select(&loader, &Localizations, &[langid!("en-US")]).unwrap();
/// let rendered = message_with_loader(&loader, "panic-message-opaque-payload", |args| {
///     args.set("type", "Example".to_owned());
/// });
/// assert!(
///     rendered.contains("Example"),
///     "the rendered message must include the argument, got: {rendered}",
/// );
/// ```
#[doc(hidden)]
#[must_use]
pub fn message_with_loader<F>(loader: &FluentLanguageLoader, id: &str, configure: F) -> String
where
    F: FnOnce(&mut FluentArgs<'static>),
{
    let mut args: FluentArgs<'static> = FluentArgs::new();
    configure(&mut args);
    loader.get_args_fluent(id, Some(&args))
}

/// Remove Unicode directional isolates inserted by Fluent during interpolation.
#[must_use]
pub fn strip_directional_isolates(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(*c, '\u{2066}' | '\u{2067}' | '\u{2068}' | '\u{2069}'))
        .collect()
}

/// Panic with a localized message resolved from a Fluent ID and key–value args.
///
/// The `rstest-bdd` runtime re-exports this macro at its crate root, so runtime
/// assertion helpers keep the same spelling while sharing this catalogue.
///
/// # Examples
/// ```
/// # use rstest_bdd_harness::panic_localized;
/// let outcome = std::panic::catch_unwind(|| panic_localized!("assert-step-err-success"));
/// assert!(outcome.is_err(), "panic_localized! must unwind");
/// ```
#[macro_export]
macro_rules! panic_localized {
    ($id:expr $(, $key:ident = $value:expr )* $(,)?) => {{
        let message = $crate::localization::message_with_args($id, |args| {
            $( args.set(stringify!($key), $value.to_string()); )*
        });
        panic!("{message}");
    }};
}
