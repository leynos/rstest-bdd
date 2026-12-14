//! The users' guide's data-table and docstring examples, compiled as written.
//!
//! Each sibling module carries one fenced example from `docs/users-guide.md`.
//! The docstring example is compared character for character; the statement
//! examples are compared after removing the indentation their enclosing test
//! function adds and un-hiding the Rustdoc-style `#`-prefixed setup lines, so
//! the guide stays idiomatic while the compiled copy remains exact.

/// The guide's cell-parse example, compiled as written.
mod cell_parse;
/// The guide's docstring declaration example, compiled as written.
mod docstring_steps;
/// The guide's missing-column example, compiled as written.
mod missing_column;

use eyre::Result;

use super::{super::documented_example, example_text};

/// Assert that every restored guide fence matches its compiled copy.
#[test]
fn guide_data_table_examples_are_compiled_as_written() -> Result<()> {
    let cases = [
        (
            "datatable-missing-column-error",
            compiled_statements(include_str!("missing_column.rs")),
        ),
        (
            "datatable-cell-parse-error",
            compiled_statements(include_str!("cell_parse.rs")),
        ),
    ];
    for (id, compiled) in cases {
        pretty_assertions::assert_eq!(
            guide_body(id)?,
            compiled,
            "the `{id}` example in docs/users-guide.md must match the compiled copy",
        );
    }
    Ok(())
}

/// Assert that the docstring declaration example compiles as documented.
#[test]
fn docstring_step_functions_are_compiled_as_written() -> Result<()> {
    pretty_assertions::assert_eq!(
        example_text(include_str!("docstring_steps.rs")),
        guide_body("docstring-step-functions")?,
        "the `docstring-step-functions` example must match the compiled copy",
    );
    Ok(())
}

/// The guide body for `id`, with Rustdoc-style hidden lines un-hidden.
fn guide_body(id: &str) -> Result<String> {
    let body = documented_example(id)?.body;
    Ok(unhide(body.trim_end()))
}

/// Render `#`-prefixed hidden lines as the code a Rust compiler sees.
fn unhide(body: &str) -> String {
    body.lines()
        .map(|line| match line {
            "#" => "",
            line => line.strip_prefix("# ").unwrap_or(line),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Extract the statements between the `example-body` markers, removing the
/// four-space base indent the enclosing test function adds.
fn compiled_statements(source: &str) -> String {
    let mut statements = Vec::new();
    let mut inside = false;
    for line in source.lines() {
        match line.trim() {
            "// example-body-start" => inside = true,
            "// example-body-end" => break,
            _ if inside => statements.push(line.strip_prefix("    ").unwrap_or(line)),
            _ => {}
        }
    }
    statements.join("\n")
}
