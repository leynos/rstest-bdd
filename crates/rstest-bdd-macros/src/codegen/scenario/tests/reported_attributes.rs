//! Representation refinement: emitted attributes agree with the model.
//!
//! The model's `selected_hint` is only useful if the code generator emits the
//! attributes it implies. This table compares the real
//! [`generate_test_attrs`] output against the model for one concrete witness
//! path per slot class, across both runtime modes and both signature shapes, so
//! a refactor that changed emitted attributes would fail here rather than in a
//! consumer's build.

use proc_macro2::TokenStream as TokenStream2;
use rstest_bdd_policy::TestAttributeHint;

use super::{RuntimeMode, TestAttrPolicy, generate_test_attrs};
use crate::codegen::{
    Framework,
    SlotClass,
    classify_harness_path,
    classify_policy_path,
    default_resolver,
    selected_hint,
};

/// Every slot class the classifier can produce.
const CLASSES: [SlotClass; 7] = [
    SlotClass::Absent,
    SlotClass::Recognized(TestAttributeHint::RstestOnly),
    SlotClass::Recognized(TestAttributeHint::RstestWithTokioCurrentThread),
    SlotClass::Recognized(TestAttributeHint::RstestWithGpuiTest),
    SlotClass::Evidenced(Framework::Tokio),
    SlotClass::Evidenced(Framework::Gpui),
    SlotClass::Foreign,
];

/// Which slot a witness belongs to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    /// The harness slot.
    Harness,
    /// The attributes slot.
    Attributes,
}

/// The harness and attributes type names for one class.
///
/// One table serves both slots, so a new class adds one row rather than two
/// structurally identical functions.
fn witness_names(class: SlotClass) -> Option<(&'static str, &'static str)> {
    match class {
        SlotClass::Absent => None,
        SlotClass::Recognized(TestAttributeHint::RstestOnly) => Some((
            "rstest_bdd_harness::StdHarness",
            "rstest_bdd_harness::DefaultAttributePolicy",
        )),
        SlotClass::Recognized(TestAttributeHint::RstestWithTokioCurrentThread) => Some((
            "rstest_bdd_harness_tokio::TokioHarness",
            "rstest_bdd_harness_tokio::TokioAttributePolicy",
        )),
        SlotClass::Recognized(TestAttributeHint::RstestWithGpuiTest) => Some((
            "rstest_bdd_harness_gpui::GpuiHarness",
            "rstest_bdd_harness_gpui::GpuiAttributePolicy",
        )),
        SlotClass::Evidenced(Framework::Tokio) => Some((
            "alias::rstest_bdd_harness_tokio::TokioHarness",
            "alias::rstest_bdd_harness_tokio::TokioAttributePolicy",
        )),
        SlotClass::Evidenced(Framework::Gpui) => Some((
            "alias::rstest_bdd_harness_gpui::GpuiHarness",
            "alias::rstest_bdd_harness_gpui::GpuiAttributePolicy",
        )),
        SlotClass::Foreign => Some(("custom::TokioHarness", "custom::Policy")),
    }
}

/// A witness path that classifies to `class` in `slot`.
fn witness(slot: Slot, class: SlotClass) -> Option<syn::Path> {
    let (harness, attributes) = witness_names(class)?;
    let text = match slot {
        Slot::Harness => harness,
        Slot::Attributes => attributes,
    };
    match syn::parse_str(text) {
        Ok(path) => Some(path),
        Err(error) => panic!("witness {text} must parse: {error}"),
    }
}

/// Assert that the witness for `class` in `slot` classifies as that class.
///
/// `classify` is the slot's own classifier, so the two slots share one
/// assertion rule while keeping their own recognition path.
fn assert_witness(
    class: SlotClass,
    slot: Slot,
    classify: fn(
        &syn::Path,
        &dyn crate::codegen::CrateResolver,
    ) -> Result<SlotClass, crate::codegen::ResolveError>,
) {
    let Some(path) = witness(slot, class) else {
        return;
    };
    let observed = match classify(&path, default_resolver()) {
        Ok(observed) => observed,
        Err(error) => panic!("the stub resolver cannot fail: {error}"),
    };
    assert_eq!(observed, class, "each witness must classify as its class");
}

#[test]
fn every_witness_classifies_as_intended() {
    for class in CLASSES {
        assert_witness(class, Slot::Harness, classify_harness_path);
        assert_witness(class, Slot::Attributes, classify_policy_path);
    }

    for class in CLASSES {
        let is_absent = class == SlotClass::Absent;
        assert_eq!(
            witness(Slot::Harness, class).is_some(),
            !is_absent,
            "every present harness class needs a witness"
        );
        assert_eq!(
            witness(Slot::Attributes, class).is_some(),
            !is_absent,
            "every present attributes class needs a witness"
        );
    }
}

#[test]
fn generated_attributes_match_the_selected_hint() {
    for harness_class in CLASSES {
        for attributes_class in CLASSES {
            assert_generated_attributes(harness_class, attributes_class);
        }
    }
}

/// Compare one input pair's generated attributes with the model.
fn assert_generated_attributes(harness_class: SlotClass, attributes_class: SlotClass) {
    let harness = witness(Slot::Harness, harness_class);
    let attributes = witness(Slot::Attributes, attributes_class);
    for runtime in [RuntimeMode::Sync, RuntimeMode::TokioCurrentThread] {
        for is_async in [false, true] {
            let hint = selected_hint(harness_class, attributes_class, runtime);
            let tokens = generate_test_attrs(
                &[],
                &TestAttrPolicy {
                    runtime,
                    harness: harness.as_ref(),
                    attributes: attributes.as_ref(),
                },
                is_async,
            );
            let expect_tokio = hint == TestAttributeHint::RstestWithTokioCurrentThread && is_async;
            let expect_gpui = hint == TestAttributeHint::RstestWithGpuiTest;
            let context = format!(
                "{harness_class:?} / {attributes_class:?}, runtime {runtime:?}, async {is_async}"
            );

            assert_eq!(
                has_attribute(&tokens, "tokio :: test"),
                expect_tokio,
                "tokio attribute mismatch for {context}: {tokens}"
            );
            assert_eq!(
                has_attribute(&tokens, "gpui :: test"),
                expect_gpui,
                "gpui attribute mismatch for {context}: {tokens}"
            );
            assert!(
                has_attribute(&tokens, "rstest :: rstest"),
                "rstest is unconditional for {context}: {tokens}"
            );
        }
    }
}

/// Whether the generated token stream carries an attribute path.
fn has_attribute(tokens: &TokenStream2, attribute: &str) -> bool {
    tokens.to_string().contains(attribute)
}
