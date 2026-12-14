//! The users' guide's docstring declaration example, compiled as written.
//!
//! The step functions are never bound to a scenario; compiling them proves the
//! documented argument names, types, and order are accepted by the macros. The
//! guide's fenced example is compiled here character for character.

use rstest_bdd::{given, then, when};

#[given("the following numbers:")]
fn capture_table(datatable: Vec<Vec<String>>) {
    // ...
    let _ = datatable;
}

#[when("I submit:")]
fn capture_docstring(docstring: String) {
    // ...
    let _ = docstring;
}

#[then("table and text:")]
fn capture_both(datatable: Vec<Vec<String>>, docstring: String) {
    // datatable must precede docstring
    let _ = (datatable, docstring);
}
