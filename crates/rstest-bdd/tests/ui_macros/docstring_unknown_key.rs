//! Compile-fail fixture: `#[docstring(...)]` accepts only `with = <callable>`.

use rstest_bdd_macros::given;

fn decode(value: rstest_bdd::DocStringRef<'_>) -> Result<String, std::convert::Infallible> {
    Ok(value.content().to_owned())
}

#[given("a step using an unknown key")]
fn step(
    #[docstring(format = decode)]
    document: String,
) {
    let _ = document;
}

fn main() {}
