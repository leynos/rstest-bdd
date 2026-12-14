//! The users' guide's missing-column example, compiled as written.
//!
//! The `example-body` markers bound the guide's fenced body with the hidden
//! `#` prefixes removed; `super` compares the two copies so the guide cannot
//! drift from code the compiler accepts.

#[test]
fn missing_column_is_reported() {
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

    let table = vec![vec!["name".into()], vec!["Alice".into()]];

    let Err(DataTableError::MissingColumn { row_number, column }) =
        Rows::<UserRow>::try_from(table)
    else {
        panic!("expected the table to be missing the 'active' column");
    };

    assert_eq!(row_number, 2, "the failure should name the offending row");
    assert_eq!(
        column, "active",
        "the failure should name the missing column"
    );
    // example-body-end
}
