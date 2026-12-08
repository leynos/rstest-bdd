//! Behavioural coverage for the harness-owned panic renderer.
//!
//! The runtime crate re-exports these items, so the tests also pin the shared
//! loader contract: a locale scoped through the harness changes the rendered
//! opaque-payload diagnostic, and the relocated Fluent catalogue is embedded
//! in this crate.

use std::any::Any;

use rstest::rstest;
use rstest_bdd_harness::{
    localization::{Localizations, ScopedLocalization, language_loader, message_with_loader},
    panic_message,
};
use unic_langid::langid;

/// A payload with neither `Display` nor `Debug`, forcing the localized
/// fallback arm of [`panic_message`].
struct Opaque;

/// A constructor for a boxed panic payload used by the table test.
type PayloadFactory = fn() -> Box<dyn Any + Send>;

/// Captures the boxed payload produced by [`std::panic::panic_any`].
fn opaque_payload() -> Box<dyn Any + Send> {
    match std::panic::catch_unwind(|| std::panic::panic_any(Opaque)) {
        Err(payload) => payload,
        Ok(()) => panic!("panic_any must unwind with the opaque payload"),
    }
}

/// Renders a payload through the harness-owned helper.
fn render(payload: &(dyn Any + Send)) -> String {
    rstest_bdd_harness::localization::strip_directional_isolates(&panic_message(payload))
}

#[rstest]
#[case::borrowed_str(|| Box::new("borrowed") as Box<dyn Any + Send>, "borrowed")]
#[case::owned_string(|| Box::new(String::from("owned")) as Box<dyn Any + Send>, "owned")]
#[case::unit(|| Box::new(()) as Box<dyn Any + Send>, "()")]
#[case::integer(|| Box::new(7_u32) as Box<dyn Any + Send>, "7")]
#[case::boolean(|| Box::new(true) as Box<dyn Any + Send>, "true")]
fn panic_message_renders_common_payloads(
    #[case] payload: PayloadFactory,
    #[case] expected: &str,
) {
    let payload = payload();

    assert_eq!(
        render(payload.as_ref()),
        expected,
        "common payloads must render through their Display implementation",
    );
}

#[test]
fn opaque_payload_renders_the_english_fallback_by_default() {
    let rendered = render(opaque_payload().as_ref());

    assert!(
        rendered.contains("non-debug panic payload of type"),
        "the default locale must render the English opaque-payload diagnostic, got: {rendered}",
    );
}

#[test]
fn scoped_locale_renders_the_opaque_payload_in_that_locale() {
    let baseline = render(opaque_payload().as_ref());
    {
        let _guard =
            ScopedLocalization::new(&[langid!("fr")]).expect("failed to scope French locale");
        let french = render(opaque_payload().as_ref());

        assert!(
            french.contains("charge utile de panique non affichable"),
            "the French catalogue must render the opaque-payload diagnostic, got: {french}",
        );
        assert_ne!(
            french, baseline,
            "the scoped locale must change the rendered diagnostic",
        );
    }

    let restored = render(opaque_payload().as_ref());
    assert_eq!(
        restored, baseline,
        "dropping the scope must restore the previous locale",
    );
}

#[test]
fn relocated_catalogue_is_embedded_in_the_harness_crate() {
    let asset = Localizations::get("fr/rstest-bdd.ftl")
        .expect("the harness must embed the French catalogue");
    let contents =
        std::str::from_utf8(&asset.data).expect("the embedded catalogue must be valid UTF-8");

    assert!(
        contents.contains("panic-message-opaque-payload"),
        "the relocated catalogue must keep the opaque-payload key",
    );
}

#[test]
fn language_loader_selects_locales_from_the_relocated_catalogue() {
    let loader = language_loader();
    let selected = i18n_embed::select(&loader, &Localizations, &[langid!("fr")])
        .expect("the language loader must select the French catalogue");

    assert!(
        selected.contains(&langid!("fr")),
        "selection must include the requested French locale, got: {selected:?}",
    );

    let rendered = message_with_loader(&loader, "panic-message-opaque-payload", |args| {
        args.set("type", "Probe".to_owned());
    });
    assert!(
        rendered.contains("charge utile de panique non affichable"),
        "the selected loader must render the relocated French catalogue, got: {rendered}",
    );
}