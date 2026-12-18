//! Standalone fixture for a consumer that omits `rstest`.
//!
//! The package deliberately does not depend on `rstest`. Its ordinary scenario
//! target is expected to fail macro expansion with `rstest-bdd[E003]`, while
//! its callable target emits no test attribute and must build and run. The
//! library is empty so the package itself still builds during preparation.
