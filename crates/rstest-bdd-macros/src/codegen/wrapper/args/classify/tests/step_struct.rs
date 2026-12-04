//! Step-struct classification tests.

use super::*;

#[test]
fn extract_step_struct_attribute_detects_marker() {
    let mut arg = pat_type(quote!(#[step_args] args: Args));
    match extract_step_struct_attribute(&mut arg) {
        Ok(true) => {}
        Ok(false) => panic!("attribute should be detected"),
        Err(err) => panic!("attribute parse failed: {err}"),
    }
    assert!(
        arg.attrs.is_empty(),
        "the marker attribute should be stripped after detection"
    );
}

#[test]
fn classify_step_struct_blocks_placeholders() {
    let mut extracted = ExtractedArgs::default();
    let mut placeholders = HashSet::from(["alpha".to_owned(), "beta".to_owned()]);
    let arg = pat_type(quote!(#[step_args] args: Args));

    match classify_step_struct(&mut extracted, &arg, &mut placeholders) {
        Ok(()) => {}
        Err(err) => panic!("step struct classification should succeed: {err}"),
    }

    assert!(placeholders.is_empty());
    assert_eq!(
        extracted.blocked_placeholders,
        HashSet::from(["alpha".to_owned(), "beta".to_owned()])
    );
    assert!(
        extracted
            .step_struct()
            .is_some_and(|step| step.pat == "args")
    );
}
