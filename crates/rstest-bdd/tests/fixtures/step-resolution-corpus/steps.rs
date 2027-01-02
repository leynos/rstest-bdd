// Shared step definitions for the cross-layer resolution corpus.
//
// The runtime integration test includes this file at its crate root, the
// macro validation test parses the attributes, and the language server indexes
// the source text. Keep definitions in plain `#[given("...")]` and
// `#[step_library]` form so all three readers see the same vocabulary.

use std::convert::Infallible;
use std::str::FromStr;
use std::sync::Mutex;

use rstest_bdd::{given, step_library};
use rstest_bdd_patterns::MutexExt;

/// Placeholder text captured by the corpus handlers, which ignore its value.
///
/// The handlers record only which definition ran, so they accept this marker
/// instead of allocating a `String` for text they discard.
struct Captured;

impl FromStr for Captured {
    type Err = Infallible;

    fn from_str(_: &str) -> Result<Self, Self::Err> { Ok(Self) }
}

static LAST_INVOKED: Mutex<Option<&'static str>> = Mutex::new(None);

/// Clear the last handler recorded by a corpus definition.
pub fn reset_invoked() { *LAST_INVOKED.lock_ignoring_poison() = None; }

/// Return the name of the last corpus handler that ran.
pub fn last_invoked() -> Option<&'static str> { *LAST_INVOKED.lock_ignoring_poison() }

/// Record which corpus handler executed.
fn record(name: &'static str) { *LAST_INVOKED.lock_ignoring_poison() = Some(name); }

#[given("corpus global {item}")]
fn corpus_global(_item: Captured) { record("corpus_global"); }

#[step_library]
mod resolution_filesystem {
    //! Filesystem vocabulary for the shared corpus.

    use super::{given, record, Captured};

    #[given("corpus tie {value}")]
    fn filesystem_tie(_value: Captured) { record("filesystem_tie"); }

    #[given("corpus typed value {n:u32}")]
    fn filesystem_typed(_n: u32) { record("filesystem_typed"); }

    #[given("corpus overlap {item}")]
    fn filesystem_overlap_generic(_item: Captured) { record("filesystem_overlap_generic"); }

    #[given("corpus overlap apples {tail}")]
    fn filesystem_overlap_literal(_tail: Captured) { record("filesystem_overlap_literal"); }

    #[given("corpus exact {item}")]
    fn filesystem_exact_generic(_item: Captured) { record("filesystem_exact_generic"); }

    #[given("corpus raw {n:u32}")]
    fn filesystem_raw_exact(_n: u32) { record("filesystem_raw_exact"); }

    #[given("corpus attachment {item}")]
    fn filesystem_attachment_generic(_item: Captured, docstring: String) {
        let _ = docstring;
        record("filesystem_attachment_generic");
    }
}

#[step_library]
mod resolution_accounts {
    //! Accounts vocabulary for the shared corpus.

    use super::{given, record, Captured};

    #[given("corpus tie {value}")]
    fn accounts_tie(_value: Captured) { record("accounts_tie"); }

    #[given("corpus exact phrase")]
    fn accounts_exact() { record("accounts_exact"); }

    #[given("corpus typed value {item}")]
    fn accounts_typed_generic(_item: Captured) { record("accounts_typed_generic"); }

    #[given("corpus overlap {item}")]
    fn accounts_overlap_generic(_item: Captured) { record("accounts_overlap_generic"); }

    #[given("corpus attachment phrase")]
    fn accounts_attachment_exact() { record("accounts_attachment_exact"); }
}
