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
    sync::{LazyLock, RwLock},
};

use fluent::FluentArgs;
use i18n_embed::{
    I18nEmbedError,
    fluent::{FluentLanguageLoader, fluent_language_loader},
};
use rstest_bdd_patterns::RwLockExt;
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

/// Activate the best matching localizations for the provided language identifiers.
///
/// # Errors
///
/// Returns [`LocalizationError::Poisoned`] if the global loader lock is poisoned
/// or [`LocalizationError::Loader`] when resource selection fails.
pub fn select_localizations(
    requested: &[LanguageIdentifier],
) -> Result<Vec<LanguageIdentifier>, LocalizationError> {
    OVERRIDE_LOADER.with(|cell| -> Result<_, LocalizationError> {
        if let Some(loader) = cell.borrow_mut().as_mut() {
            let selected = i18n_embed::select(loader, &Localizations, requested)?;
            return Ok(selected);
        }
        let guard = LANGUAGE_LOADER
            .read()
            .map_err(|_| LocalizationError::Poisoned)?;
        let selected = i18n_embed::select(&*guard, &Localizations, requested)?;
        Ok(selected)
    })
}

/// Query the currently active localizations.
///
/// # Errors
///
/// Returns [`LocalizationError::Poisoned`] if the loader lock is poisoned.
pub fn current_languages() -> Result<Vec<LanguageIdentifier>, LocalizationError> {
    OVERRIDE_LOADER.with(|cell| -> Result<_, LocalizationError> {
        if let Some(loader) = cell.borrow().as_ref() {
            return Ok(loader.current_languages());
        }
        let guard = LANGUAGE_LOADER
            .read()
            .map_err(|_| LocalizationError::Poisoned)?;
        Ok(guard.current_languages())
    })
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
pub fn message(id: &str) -> String { with_loader(|loader| loader.get(id)) }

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
    with_loader(|loader| message_with_loader(loader, id, configure))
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

/// Run a callback against the active thread-local or global loader.
///
/// A thread-local scope installed by [`ScopedLocalization`] shadows the global
/// loader for the current thread; otherwise the global loader is used. This is
/// an implementation interface between the harness and the runtime, hidden
/// from the generated documentation; use [`message`] or [`message_with_args`]
/// instead unless you are implementing that shared-loader path.
///
/// # Examples
/// ```
/// # use rstest_bdd_harness::localization::with_loader;
/// let message = with_loader(|loader| loader.get("assert-step-err-success"));
/// assert!(
///     !message.is_empty(),
///     "the active loader must render a non-empty message",
/// );
/// ```
#[doc(hidden)]
#[must_use]
pub fn with_loader<R>(callback: impl FnOnce(&FluentLanguageLoader) -> R) -> R {
    OVERRIDE_LOADER.with(|cell| {
        let borrow = cell.borrow();
        if let Some(loader) = borrow.as_ref() {
            return callback(loader);
        }
        drop(borrow);
        let guard = LANGUAGE_LOADER.read_ignoring_poison();
        callback(&guard)
    })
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
