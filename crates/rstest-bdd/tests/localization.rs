//! Behavioural coverage for localization helpers and diagnostics.

use rstest_bdd::{
    Localizations,
    StepError,
    localization::{
        ScopedLocalization,
        current_languages,
        install_localization_loader,
        language_loader,
        message,
        message_with_args,
        select_localizations,
        strip_directional_isolates,
    },
};
use serial_test::serial;
use unic_langid::langid;

#[test]
fn scoped_localization_overrides_current_thread() {
    let english_id = langid!("en-US");
    let base = ScopedLocalization::new(std::slice::from_ref(&english_id))
        .expect("failed to scope English locale");

    let err = StepError::MissingFixture {
        name: "n".into(),
        ty: "u32".into(),
        step: "s".into(),
    };
    let baseline = strip_directional_isolates(&err.to_string());
    assert_eq!(
        baseline,
        "Missing fixture 'n' of type 'u32' for step function 's'"
    );

    {
        let french_id = langid!("fr");
        let french_guard = ScopedLocalization::new(std::slice::from_ref(&french_id))
            .expect("failed to scope French locale");
        let french = strip_directional_isolates(&err.to_string());
        assert_eq!(
            french,
            "La fixture « n » de type « u32 » est introuvable pour la fonction « s »",
        );
        // Hold the scoped guard until the end of the block so the locale stays active.
        let _ = &french_guard;
    }

    // Keep the base guard alive until after the French scope finishes to restore English.
    let _ = &base;
    let restored = strip_directional_isolates(&err.to_string());
    assert_eq!(restored, baseline);
}

#[test]
fn select_localizations_respects_thread_override() {
    let guard =
        ScopedLocalization::new(&[langid!("en-US")]).expect("failed to scope English locale");
    select_localizations(&[langid!("fr")]).expect("failed to switch to French");

    let err = StepError::PanicError {
        pattern: "p".into(),
        function: "f".into(),
        message: "boom".into(),
    };
    let display = strip_directional_isolates(&err.to_string());
    let lowered = display.to_lowercase();
    assert!(
        display.contains("Panique") || lowered.contains("panic"),
        "message should reflect locale switch, got: {display}",
    );
    // Keep the scoped localization active for the lifetime of the assertion.
    let _ = &guard;
}

#[test]
fn current_languages_reports_thread_override() {
    let guard = ScopedLocalization::new(&[langid!("fr")]).expect("failed to scope French locale");
    let active = current_languages().expect("failed to query current languages");
    assert_eq!(active, vec![langid!("fr"), langid!("en-US")]);
    // Keep the scoped localization active for the lifetime of the assertion.
    let _ = &guard;
}

#[test]
#[serial(localization)]
fn install_localization_loader_replaces_global_loader() {
    let replacement = {
        let loader = language_loader();
        i18n_embed::select(&loader, &Localizations, &[langid!("fr")])
            .expect("failed to prepare replacement loader");
        loader
    };

    install_localization_loader(replacement).expect("failed to install replacement loader");

    let languages = current_languages().expect("failed to query languages after install");
    assert_eq!(languages, vec![langid!("fr"), langid!("en-US")]);

    let restore = {
        let loader = language_loader();
        i18n_embed::select(&loader, &Localizations, &[langid!("en-US")])
            .expect("failed to prepare restoration loader");
        loader
    };

    install_localization_loader(restore).expect("failed to restore original loader");
}

#[test]
fn select_localizations_falls_back_to_english() {
    let guard =
        ScopedLocalization::new(&[langid!("en-US")]).expect("failed to scope English locale");
    let selected =
        select_localizations(&[langid!("zz")]).expect("failed to select fallback locale");
    assert_eq!(selected, vec![langid!("en-US")]);
    // Keep the scoped localization active for the lifetime of the assertion.
    let _ = &guard;
}

#[test]
fn localizations_embed_resources() {
    let Some(asset) = Localizations::get("en-US/rstest-bdd.ftl") else {
        panic!("expected embedded English translations");
    };
    let contents = std::str::from_utf8(&asset.data).expect("embedded translations should be UTF-8");
    assert!(
        contents.contains("step-error-missing-fixture"),
        "embedded catalogue should include step error messages"
    );
}

#[test]
fn every_locale_defines_the_docstring_failure_context_keys() {
    // `Localizations` is the shared harness catalogue that the runtime
    // re-exports; every maintained locale must define both DocString-related
    // failure-context messages so a decoder failure never falls back mid-block.
    let catalogues: Vec<_> = Localizations::iter()
        .filter(|path| path.ends_with("/rstest-bdd.ftl"))
        .collect();
    assert!(
        catalogues.len() >= 35,
        "all maintained locales must be embedded, found {}",
        catalogues.len()
    );
    for path in catalogues {
        let Some(locale) = path.strip_suffix("/rstest-bdd.ftl") else {
            panic!("unexpected catalogue path {path}");
        };
        let language = match locale.parse::<unic_langid::LanguageIdentifier>() {
            Ok(language) => language,
            Err(error) => panic!("catalogue path {path} names an invalid locale: {error}"),
        };
        // A loader whose fallback is the locale itself loads only that
        // catalogue, so a missing message cannot be satisfied by English.
        let loader = rstest_bdd::FluentLanguageLoader::new("rstest-bdd", language.clone());
        if let Err(error) =
            i18n_embed::select(&loader, &Localizations, std::slice::from_ref(&language))
        {
            panic!("failed to load {path}: {error}");
        }
        for key in [
            "failure-context-docstring-at",
            "failure-context-docstring-relative",
            "step-error-docstring-decode",
        ] {
            let has_value = loader
                .with_fluent_message(key, |message| message.value().is_some())
                .unwrap_or(false);
            assert!(has_value, "{path} must define a message value for {key}");
        }
    }
}

#[test]
fn message_helpers_use_active_locale() {
    let guard = ScopedLocalization::new(&[langid!("fr")]).expect("failed to scope French locale");
    let plain = strip_directional_isolates(&message("assert-step-err-success"));
    assert!(plain.contains("réussi"));
    let detailed = strip_directional_isolates(&message_with_args(
        "assert-step-err-missing-substring",
        |args| {
            args.set("display", "boom".to_owned());
            args.set("expected", "snap".to_owned());
        },
    ));
    assert!(detailed.contains("boom"));
    // Keep the scoped localization active for the lifetime of the assertion.
    let _ = &guard;
}

/// A payload with neither `Display` nor `Debug`, forcing the localized
/// opaque-payload arm of [`rstest_bdd::panic_message`].
struct Opaque;

/// Captures the boxed payload produced by [`std::panic::panic_any`].
fn opaque_payload() -> Box<dyn std::any::Any + Send> {
    match std::panic::catch_unwind(|| std::panic::panic_any(Opaque)) {
        Err(payload) => payload,
        Ok(()) => panic!("panic_any must unwind with the opaque payload"),
    }
}

#[test]
fn runtime_reexports_render_the_scoped_opaque_payload() {
    let payload = opaque_payload();
    let guard = ScopedLocalization::new(&[langid!("fr")]).expect("failed to scope French locale");

    let through_runtime = strip_directional_isolates(&rstest_bdd::panic_message(payload.as_ref()));
    let through_harness =
        strip_directional_isolates(&rstest_bdd_harness::panic_message(payload.as_ref()));

    for rendered in [&through_runtime, &through_harness] {
        assert!(
            rendered.contains("charge utile de panique non affichable"),
            concat!(
                "the scoped French catalogue must render the opaque payload through ",
                "both re-exported paths, got: {}",
            ),
            rendered,
        );
    }
    // Keep the scoped localization active for the lifetime of the assertions.
    let _ = &guard;
}
