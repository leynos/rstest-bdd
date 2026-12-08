# Contributing

Thank you for helping improve `rstest-bdd`.

Before submitting a pull request:

- run `make fmt` and ensure `git diff --exit-code` reports no changes
- run `make lint`
- run `make test`
- run `make markdownlint`
- run `make nixie` to validate Mermaid diagrams

The CI pipeline runs the same commands and will fail if any step reports an
error.

## Testing guidelines

- Prefer semantic behaviour tests for scenario execution changes. Assert
  runtime-observable outcomes such as skip propagation, step ordering, fixture
  lifecycle, and panic metadata rather than relying only on generated code
  shape.
- Keep structural macro tests for compile errors, emitted attributes, and other
  code generation details that are genuinely implementation-specific.
- See [Testing Strategy](docs/testing-strategy.md) for the preferred patterns
  and invariants to cover.

## Localization guidelines

- Keep feature files and step definitions in the same language. If you add a
  new locale, include feature coverage in `tests/features/i18n/` or under an
  example crate so that CI exercises the keyword catalogue.
- Translation resources live under `crates/rstest-bdd-harness/i18n/`, behind
  the harness crate's `localization` feature, and `rstest-bdd` re-exports them
  at its existing paths. Update both English (`en-US`) and the translated
  catalogues when strings change, and document the change in
  `docs/rstest-bdd-design.md`.
- Gherkin keywords must match the canonical catalogue from `gherkin`.
  Cross-check against the upstream list before adding new keywords to a feature
  file.
