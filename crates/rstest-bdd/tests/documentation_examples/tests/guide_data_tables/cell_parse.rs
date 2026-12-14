//! The users' guide's cell-parse example, compiled as written.
//!
//! The `example-body` markers bound the guide's fenced body with the hidden
//! `#` prefixes removed; `super` compares the two copies so the guide cannot
//! drift from code the compiler accepts.

#[test]
fn cell_parse_error_is_reported() {
    // example-body-start
    use rstest_bdd::{
        DataTableRow,
        datatable::{DataTableError, Rows},
    };

    #[derive(Debug, PartialEq, Eq, DataTableRow)]
    struct UserRow {
        name: String,
        #[datatable(truthy)]
        active: bool,
    }

    let result = Rows::<UserRow>::try_from(vec![
        vec!["name".into(), "active".into()],
        vec!["Alice".into(), "maybe".into()],
    ]);

    let Err(err) = result else {
        panic!("expected the 'maybe' flag to trigger a parse error");
    };

    let DataTableError::CellParse {
        row_number,
        column_index,
        ..
    } = err
    else {
        panic!("unexpected error variant");
    };
    assert_eq!(row_number, 2, "the failure should name the offending row");
    assert_eq!(
        column_index, 2,
        "the failure should name the offending column"
    );
    assert!(
        err.to_string()
            .contains("unrecognised boolean value 'maybe'"),
        "the formatted message should name the rejected value: {err}"
    );
    // example-body-end
}
