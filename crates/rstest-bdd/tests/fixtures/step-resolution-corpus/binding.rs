// Scoped binding for the shared resolution corpus. The runtime integration
// test builds its scenario scope from the library markers directly; the
// language server indexes this binding to derive the same closed scope, and
// the macro validation test reads the feature corpus directly. The library
// order is deliberately reversed from declaration order.

#[rstest_bdd_macros::scenario(
    path = "scenarios.feature",
    libraries = [resolution_accounts, resolution_filesystem]
)]
fn scoped_corpus_binding() {}
