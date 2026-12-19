//! Tests for rendering Examples rows as diagnostic pairs.
//!
//! These cases pin the header order and escaping used by the failure-context
//! block, which carries one `header = "value"` pair per Examples column.

use crate::parsing::examples::format_example_pairs;

#[test]
fn example_pairs_quote_escape_values_and_keep_header_order() {
    let headers = vec!["plan".to_owned(), "note".to_owned(), "count".to_owned()];
    let cells = vec![
        "pro".to_owned(),
        "say \"hi\"\nnow".to_owned(),
        "1".to_owned(),
    ];

    let rendered = format_example_pairs(&headers, &cells);

    assert_eq!(
        rendered, "plan = \"pro\", note = \"say \\\"hi\\\"\\nnow\", count = \"1\"",
        "pairs must follow header order and escape values as single-line Rust literals",
    );
}
