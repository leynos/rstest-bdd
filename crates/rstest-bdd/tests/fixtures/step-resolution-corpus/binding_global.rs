// Global binding for the shared resolution corpus. It selects the built-in
// global library so the same scenarios exercise the default scope used by
// scenarios and editor bindings without a `libraries` argument.

#[rstest_bdd_macros::scenario(path = "scenarios_global.feature")]
fn global_corpus_binding() {}
