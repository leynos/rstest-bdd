//! Unit tests for the runtime `DocString` value and borrowed view.

use rstest::rstest;

use super::{DocString, DocStringRef};
use crate::runner::SourceLocation;

#[rstest]
#[case("")]
#[case("plain text")]
#[case("{\"id\": 7}\n")]
fn owned_docstring_preserves_content_and_optional_metadata(#[case] content: &str) {
    let bare = DocString::new(content.to_owned());
    assert_eq!(
        bare.content(),
        content,
        "content should round-trip verbatim"
    );
    assert_eq!(bare.media_type(), None, "a new DocString has no annotation");
    assert_eq!(bare.source(), None, "a new DocString has no source");

    let location = SourceLocation::new_static("specs/payload.feature", 9, Some(7));
    let attributed = DocString::new(content.to_owned())
        .with_media_type("Application/JSON; charset=utf-8")
        .at(location.clone());
    assert_eq!(
        attributed.content(),
        content,
        "content survives attribution"
    );
    assert_eq!(
        attributed.media_type(),
        Some("Application/JSON; charset=utf-8"),
        "annotations are opaque and case-sensitive"
    );
    assert_eq!(
        attributed.source(),
        Some(&location),
        "source identity is retained"
    );
}

#[test]
fn view_is_copy_and_round_trips_to_owned() {
    let location = SourceLocation::new_static("specs/payload.feature", 3, Some(7));
    let owned = DocString::new("body")
        .with_media_type("json")
        .at(location.clone());
    let view: DocStringRef<'_> = owned.as_ref();
    let copied = view;

    assert_eq!(view, copied, "the view is a Copy type");
    assert_eq!(view.content(), "body", "view borrows content");
    assert_eq!(view.media_type(), Some("json"), "view borrows annotation");
    assert_eq!(view.source(), Some(&location), "view borrows source");
    assert_eq!(
        view.to_owned(),
        owned,
        "detaching a view reproduces the owned value"
    );
}

#[test]
fn const_constructors_support_generated_static_arguments() {
    // The view borrows a `static`, mirroring the item generated inside a
    // function body; a function-local `const` would trip E0493 because a
    // `SourceLocation` carries a droppable `SourcePath::Shared` variant.
    static LOCATION: SourceLocation = SourceLocation::new_static("a.feature", 4, Some(7));
    const VIEW: DocStringRef<'static> = DocStringRef::new("\nbody\n")
        .with_media_type("json")
        .at(&LOCATION);

    assert_eq!(VIEW.content(), "\nbody\n", "content is const-constructible");
    assert_eq!(
        VIEW.media_type(),
        Some("json"),
        "annotation is const-constructible"
    );
    assert_eq!(
        VIEW.source(),
        Some(&LOCATION),
        "source reference is const-constructible"
    );
}

#[test]
fn from_reference_borrows_as_view() {
    let owned = DocString::new("body").with_media_type("text/plain");
    let from_impl: DocStringRef<'_> = (&owned).into();

    assert_eq!(from_impl, owned.as_ref(), "From<&DocString> matches as_ref");
}
