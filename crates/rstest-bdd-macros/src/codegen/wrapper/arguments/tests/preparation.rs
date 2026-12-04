//! Argument-preparation assembly tests.

use super::*;

#[test]
fn prepare_argument_processing_handles_all_argument_types() {
    let args = build_arguments();
    let pattern: syn::LitStr = parse_quote!("^pattern$");
    let ident: syn::Ident = parse_quote!(demo_step);
    let meta = sample_meta(&pattern, &ident);

    let ctx_ident = format_ident!("__rstest_bdd_ctx");
    let placeholder_names = vec![syn::LitStr::new("count", proc_macro2::Span::call_site())];
    let placeholder_hints: Vec<Option<String>> = vec![None];
    let key_ident = format_ident!("__rstest_bdd_table_key_test");
    let cache_ident = format_ident!("__RSTEST_BDD_TABLE_CACHE_TEST");
    let prepared = prepare_argument_processing(
        &args,
        meta,
        ArgumentProcessingInputs {
            ctx_ident: &ctx_ident,
            placeholder_names: &placeholder_names,
            placeholder_hints: &placeholder_hints,
            datatable_idents: Some((&key_ident, &cache_ident)),
        },
    );

    assert_only_statement_contains(
        &prepared.declares,
        "fixture declaration",
        &["__rstest_bdd_ctx", "clone", "MissingFixture"],
    );
    assert_only_statement_contains(
        &prepared.step_arg_parses,
        "step argument parser",
        &["captures", "parse"],
    );

    let Some(datatable_code) = prepared.datatable_decl else {
        panic!("expected datatable declaration");
    };
    assert!(
        datatable_code.to_string().contains("iter"),
        "datatable declaration should iterate the rows"
    );

    let Some(docstring_code) = prepared.docstring_decl else {
        panic!("expected docstring declaration");
    };
    assert!(
        docstring_code.to_string().contains("to_owned"),
        "docstring declaration should own the captured text"
    );
}

/// Assert `statements` holds exactly one entry containing every fragment.
fn assert_only_statement_contains(
    statements: &[proc_macro2::TokenStream],
    description: &str,
    fragments: &[&str],
) {
    let [statement] = statements else {
        panic!("expected a single {description}, got {}", statements.len());
    };
    let code = statement.to_string();
    for fragment in fragments {
        assert!(
            code.contains(fragment),
            "{description} should contain {fragment:?}: {code}"
        );
    }
}
