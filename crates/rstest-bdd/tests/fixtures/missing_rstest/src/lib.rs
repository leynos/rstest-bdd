//! Standalone compile-fail fixture for the missing-`rstest` diagnostic.
//!
//! The package deliberately does not depend on `rstest`. Its integration test
//! is expected to fail macro expansion with `rstest-bdd[E003]`; the library is
//! empty so the package itself still builds during preparation.
