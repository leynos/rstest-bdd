//! Both macro entry points must select steps by retained Examples row.

use rstest_bdd_macros::{scenario, when};

/// The fixture comes from the case attribute, independently of the capture
/// substituted into the step text. Swapping the two step arrays must fail.
#[when("the outline value is {observed}")]
fn check_row(#[from(value)] expected: &str, observed: String) {
    assert!(matches!(expected, "alpha" | "beta"));
    assert_eq!(observed, expected);
}

/// Keep the case argument available to the step just as in bulk expansion.
#[scenario(path = "tests/features/outline_empty_rows/outline_empty_rows.feature")]
fn retained_rows_keep_case_indexes_aligned(value: &'static str) {
    assert!(matches!(value, "alpha" | "beta"));
}

mod bulk {
    //! Exercise the same fixture-to-capture comparison in generated tests.

    use rstest_bdd_macros::scenarios;

    scenarios!("tests/features/outline_empty_rows");
}
