//! Naming-table regressions for the terminal classifier.
//!
//! Kept in a child module so the main classifier source stays within the
//! per-file line budget; the tests pin the shared comparison-key rule
//! against underscore-prefixed placeholders and explicit names.

use std::collections::HashSet;

use super::{super::super::super::ExtractedArgs, *};

fn ident(name: &str) -> syn::Ident { syn::Ident::new(name, proc_macro2::Span::call_site()) }

#[test]
fn implicit_name_binds_underscore_placeholders_by_comparison_key() {
    for (pat, placeholder, binds) in [
        ("_count", "count", true),
        ("__count", "count", false),
        ("count", "_count", false),
    ] {
        let mut extracted = ExtractedArgs::default();
        let mut placeholders = HashSet::from([placeholder.to_owned()]);
        let mut arg: syn::PatType = parse_quote!(value: usize);
        let ty: syn::Type = parse_quote!(usize);
        let mut ctx = ClassificationContext::new(&mut extracted, &mut placeholders);
        classify_fixture_or_step(&mut ctx, &mut arg, ident(pat), ty)
            .expect("implicit classification should succeed");
        assert_eq!(
            matches!(extracted.args.as_slice(), [Arg::Step { .. }]),
            binds,
            "parameter `{pat}` against placeholder `{placeholder}`"
        );
        assert_eq!(
            placeholders.contains(placeholder),
            !binds,
            "placeholder `{placeholder}` survival after `{pat}`"
        );
    }
}
