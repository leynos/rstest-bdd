# Documentation contents

- [Documentation contents](contents.md) is the index for the repository
  documentation set.

## Starting points

- [Users' guide](users-guide.md) explains how to use `rstest-bdd`, its macros,
  fixture model, harness adapters, and Gherkin integration.
- [Developer guide](developers-guide.md) explains contributor workflows,
  maintainer conventions, and implementation practices, including the
  [canonical documentation standard for public API][doc-standard].
- [Repository layout](repository-layout.md) maps the workspace directories,
  crates, examples, support scripts, and vendored shims.
- [Documentation style guide](documentation-style-guide.md) defines the
  writing, formatting, naming, and document-type conventions used here.
- [Roadmap](roadmap.md) tracks accepted delivery work and longer-range
  development sequencing.

## Product and architecture

- [rstest-bdd design](rstest-bdd-design.md) describes the main framework
  design, user-facing model, macro architecture, and implementation rationale.
- [rstest-bdd language server design](rstest-bdd-language-server-design.md)
  describes planned language-server support for feature files and Rust step
  definitions.
- [Testing strategy](testing-strategy.md) explains the test layers and quality
  expectations for this repository.
- [Ergonomics and developer experience](ergonomics-and-developer-experience.md)
  records usability goals and developer-experience trade-offs.
- [Known issues](known-issues.md) collects documented defects, constraints, and
  limitations that maintainers should keep visible.
- [Changelog](CHANGELOG.md) records repository-level release history.

## Requests for comments

- [RFC 0001: Explicit step-library scopes][rfc-0001]
  defines closed-world, lexical selection of a scenario's step vocabulary.
- [RFC 0002: Named step-argument binding][rfc-0002]
  defines name-based `StepArgs` capture binding and shared conversion policy.

## User and migration references

- [Gherkin syntax](gherkin-syntax.md) summarizes the feature-file language
  accepted by the framework.
- [v0.5.0 migration guide](v0-5-0-migration-guide.md) helps users move through
  the v0.5.0 release changes.
- [v0.6.0 migration guide](v0-6-0-migration-guide.md) helps users move through
  the v0.6.0 release changes.
- [v0.7.0 migration guide](v0-7-0-migration-guide.md) helps users adopt the
  v0.7.0 scoped-vocabulary and named-capture contracts.
- [v0.8.0 migration guide](v0-8-0-migration-guide.md) helps users migrate the
  `cargo-bdd` configuration conflict introduced by OrthoConfig v0.12.0 and
  lists the removed `ServerState` workspace-lifecycle accessors.
- [OrthoConfig user's guide](../vendor/ortho-config-v0-12-0/docs/users-guide.md)
  is the link-preserving mirror of the imported upstream guide to configuring a
  command-line application with OrthoConfig v0.12.0.
- [OrthoConfig v0.11.0 migration guide](../vendor/ortho-config-v0-12-0/docs/v0-11-0-migration-guide.md)
  is the link-preserving mirror of the imported upstream guide to moving an
  application from OrthoConfig v0.10.0 to v0.11.0.
- [OrthoConfig v0.12.0 migration guide](../vendor/ortho-config-v0-12-0/docs/v0-12-0-migration-guide.md)
  is the link-preserving mirror of the imported upstream guide to moving an
  application from OrthoConfig v0.11.0 to v0.12.0.
- [Provenance of the imported OrthoConfig v0.12.0 guides](ortho-config-v0-12-0-provenance.md)
  records the release, commit, paths, link mappings, and checksums of those
  three imports.
- [OrthoConfig v0.10.0 migration guide](../vendor/ortho-config-v0-10-0/docs/v0-10-0-migration-guide.md)
  and [its provenance](ortho-config-v0-10-0-provenance.md) are the retained
  historical import from the previous release.
- [Releasing crates](releasing-crates.md) documents the release and publication
  process for workspace crates.
- [Lading user guide](lading-users-guide.md) documents the `lading` release
  tool, which bumps workspace versions, synchronizes internal dependency
  requirements, updates version references in Markdown, and plans and executes
  crate publication.

## Contributor references

- [Canonical localization loader access][loader-access] documents the single
  override-then-global traversal for the active localization loader and its
  poison policy.
- [Complexity antipatterns and refactoring strategies][complexity-guide]
  describes code-health risks and refactoring responses.
- [Cucumber-rs migration and async patterns][cucumber-async]
  records migration knowledge for async behaviour-driven testing.
- [Localizable Rust libraries with Fluent][fluent-guide]
  explains localization patterns relevant to diagnostics and messages.
- [Reliable testing in Rust via dependency injection][dependency-injection]
  captures testing design guidance for injectable dependencies.
- [Rust doctest DRY guide](rust-doctest-dry-guide.md) explains how to keep
  doctests readable without duplicating too much setup.
- [Rust testing with rstest fixtures](rust-testing-with-rstest-fixtures.md)
  documents fixture-oriented testing patterns.
- [Scripting standards](scripting-standards.md) defines repository expectations
  for shell and Python support scripts.

## Decision records

- [ADR 0001: async fixtures and test](adrs/adr-0001-async-fixtures-and-test.md)
  records the async fixture and test decision.
- [ADR 0002: stable step return classification][adr-0002]
  records the return-value classification decision for step functions, as
  amended by ADR-0019.
- [ADR 0003: scenarios macro fixtures](adrs/adr-0003-scenarios-macro-fixtures.md)
  records how scenario macros interact with fixtures.
- [ADR 0004: policy crate](adrs/adr-0004-policy-crate.md) records the decision
  to split policy concerns into a dedicated crate.
- [ADR 0005: async step functions](adrs/adr-0005-async-step-functions.md)
  records the async step-function design decision.
- [ADR 0006: fallible scenario functions](adrs/adr-0006-fallible-scenario-functions.md)
  records the scenario-function fallibility decision.
- [ADR 0007: harness context injection](adrs/adr-0007-harness-context-injection.md)
  records the harness-context injection decision.
- [ADR 0008: harness-led attribute policy defaults][adr-0008]
  records the harness-led attribute-policy default decision.
- [ADR 0009: consistent implicit fixture name normalization][adr-0009]
  records the decision for consistent implicit fixture-name normalization.
- [ADR 0010: feature-file change detection][adr-0010] records the decision for
  making `.feature` files rebuild inputs.
- [ADR 0011: first-party scenario-state helpers][adr-0011] records the planned
  state-store and cleanup-helper direction for stateful harnesses.
- [ADR 0012: guard-based `StepContext` borrowing][adr-0012] records the
  committed v0.7.0 borrowing redesign direction.
- [ADR 0013: adopt Whitaker `no_unwrap_or_else_panic`][adr-0013] records the
  single-lint Whitaker gate decision.
- [ADR 0014: retain the users-guide link validator][adr-0014] records the
  decision to keep `check_users_guide_links.py`, scoped to repository
  references in the vendored users' guide.
- [ADR 0015: name the step-return override outcome][adr-0015] records the
  decision to return `InsertOutcome` from `StepContext::insert_value` instead of
  `Option<Box<dyn Any>>`.
- [ADR 0016: pin the nightly rustfmt toolchain][adr-0016] records the formatting
  toolchain and workspace lint-inheritance decision.
- [ADR 0017: toolchain-aware adapter fallback diagnostics][adr-0017] records the
  toolchain-specific warning and pure-resolution decision for first-party
  adapter fallbacks.
- [ADR 0018: parser-neutral scenario execution][adr-0018] records the accepted
  structured scenario plan and runtime runner for non-Gherkin frontends.
- [ADR 0019: type-directed step-return classification][adr-0019] records the
  inherent-method dispatch that makes local `Result` aliases fallible.
- [ADR 0020: consolidate on the `tracing` logging facade][adr-0020] records the
  decision to emit every workspace diagnostic through `tracing`, keeping `log`
  only to detect an installed `log` listener.
- [ADR 0021: record the users-guide base URL once][adr-0021] records the
  decision to generate the vendored guide's reference block from one recorded
  base URL.
- [ADR 0022: a separate compiler-cache family for the Windows publish dry
  run][adr-0022] records the decision to give the dry run's objects their own
  archive family, sharing the sccache directory with the instrumented one.
- [ADR 0023: adopt the shared CV-005 contract library][adr-0023] records the
  move from a local copy of the CV-005 contract to the pinned shared check.
- [ADR 0024: structural usage tracking in registry lookups][adr-0024] records
  returning `ResolvedStep` from a metadata lookup pair so usage is recorded on
  construction.
- [ADR 0025: the nested-Cargo preparation gate keeps a boolean query][adr-0025]
  records the declined public typed-query redesign, and why the gate keeps one
  function per runner position.
- [ADR 0026: adopt OrthoConfig for the `cargo-bdd` command-line
  interface][adr-0026] records the decision to layer the diagnostic tool's
  settings through OrthoConfig while keeping every library crate free of the
  dependency.
- [ADR 0027: harness adapter crates][adr-0027-harness]
  records the harness-adapter crate decision.
- [ADR 0028: publish a facade prelude][adr-0028] records the decision to
  re-export the procedural macros from `rstest-bdd` and to publish
  `rstest_bdd::prelude` as a gated subset of the crate root.
- [ADR 0029: evidence-based harness and attribute-policy diagnostics][adr-0029]
  records the five code-prefixed diagnostics for non-canonical paths, missing
  policies, conflicting selectors, a missing executor, and the runtime alias
  combined with a harness.

- [ADR 0030: run nested Cargo offline in tests][adr-0030] records the
  three-layer offline contract: a prefetch, evidence at every spawn, Cargo's
  `[env]` default, and the Linux network-namespace proof profile.
- [ADR 0031: resolve the generated `rstest` attribute path through
  `proc_macro_crate`][adr-0031] records renamed-dependency support and the
  `rstest-bdd[E003]` missing-dependency diagnostic.
- [ADR 0032: attributed DocStrings and caller-owned decoding][adr-0032]
  proposes source-backed annotation metadata, explicit caller conversion, and
  the low-level handler migration required to carry that metadata.
- [ADR 0033: await scenario bodies through the harness boundary][adr-0033]
  records the async scenario body, the blocking and awaited run modes, and the
  decision that `TokioHarness` awaits steps without draining detached tasks.
- [ADR 0034: invocation-scoped fixture-cache validation][adr-0034] records the
  invocation-scoped receipt that lets one `make test` validate the locked
  offline cache once and reuse it across its four Nextest passes.
- [ADR 0035: pin the nightly build toolchain][adr-0035] records the dated
  nightly pin, the parallel frontend and `mold` defaults, and the stable MSRV
  check.
- [ADR 0036: non-unwinding skip routes][adr-0036] records the scenario
  precondition and returned-skip marker that record a skip under
  `panic = "abort"` and Cranelift.
- [ADR 0037: read the CLI fixture graph from a preparation cache][adr-0037]
  records caching the fixture's tree closure and metadata under the input hash
  the build stamp uses, so timed tests do not wait on the shared package-cache
  lock.
- [ADR 0038: match declared Examples headers in outlines][adr-0038] records
  substituting only declared Examples headers, preserving other angle-bracket
  text, and retiring the default missing-column diagnostic.
- [ADR 0039: callable scenario emission for doctests][adr-0039] records
  the `attributes = []` opt-in, its synchronous parameterless row-free
  contract, and the diagnostic suppression that keeps the claim honest.
- [ADR 0040: gate public-API changes on a recorded surface][adr-0040] records
  the decision to record the `rstest-bdd`, `rstest-bdd-harness`, and
  `rstest-bdd-patterns` surfaces, fail an unrecorded change, and report each
  delta against the last published release.
- [ADR 0041: typed harness-context extractors][adr-0041] records the
  `Harness<T>`/`HarnessMut<T>` spelling set, the syntactic recognition rule,
  and the verified compile-time borrow-conflict kernel.
- [ADR 0042: scope documentation examples to the public API][adr-0042] records
  the public-API boundary for the examples rule, the decision to deny
  `missing_errors_doc`, and the bespoke checker and shrinking allowlist that
  enforce examples.
- [ADR 0043: capability-scoped filesystem access in the nested-Cargo
  preparation][adr-0043] records the `cap_std::fs::Dir` boundary, handle-bound
  relative link targets and cycle identity, and the macOS execute-only-parent
  limitation.
- [ADR 0044: retain the vendored GPUI test shims][adr-0044] records keeping
  the workspace test shims aligned to GPUI 0.3.0 while the published fixtures
  verify the real crate and its component dependency graph.
- [ADR 0045: one runner-to-report conversion and a failure status][adr-0045]
  records the validated one-way projection, the non-exhaustive `Failed`
  status, the compatibility boundary, and the plan-authoritative skip
  permission.

## Execution plans

- [Execution plans](execplans/) contains implementation plans for roadmap
  tasks, issue work, and accepted follow-up changes.

[adr-0002]: adrs/adr-0002-stable-step-return-classification.md
[adr-0008]: adrs/adr-0008-harness-led-attribute-policy-defaults.md
[adr-0009]: adrs/adr-0009-consistent-implicit-fixture-name-normalization.md
[adr-0010]: adrs/adr-0010-feature-file-change-detection.md
[adr-0011]: adrs/adr-0011-first-party-scenario-state-and-cleanup.md
[adr-0012]: adrs/adr-0012-guard-based-stepcontext-borrowing.md
[adr-0013]: adrs/adr-0013-adopt-whitaker-no-unwrap-or-else-panic.md
[adr-0014]: adrs/adr-0014-retain-users-guide-link-validator.md
[adr-0015]: adrs/adr-0015-insert-outcome-for-step-return-overrides.md
[adr-0016]: adrs/adr-0016-pinned-nightly-rustfmt.md
[adr-0017]: adrs/adr-0017-toolchain-aware-adapter-fallback-diagnostics.md
[adr-0018]: adrs/adr-0018-parser-neutral-scenario-execution.md
[adr-0019]: adrs/adr-0019-type-directed-step-return-classification.md
[adr-0020]: adrs/adr-0020-consolidate-on-the-tracing-logging-facade.md
[adr-0021]: adrs/adr-0021-single-source-base-url-for-users-guide-links.md
[adr-0022]: adrs/adr-0022-separate-compiler-cache-family-for-the-publish-dry-run.md
[adr-0023]: adrs/adr-0023-adopt-the-shared-cv005-contract-library.md
[adr-0024]: adrs/adr-0024-structural-usage-tracking-in-registry-lookups.md
[adr-0025]: adrs/adr-0025-nested-cargo-preparation-gate-query-boundary.md
[adr-0026]: adrs/adr-0026-adopt-ortho-config-for-the-cargo-bdd-cli.md
[adr-0027-harness]: adrs/adr-0027-harness-adapter-crates-for-framework-specific-test-integration.md
[adr-0028]: adrs/adr-0028-publish-a-facade-prelude.md
[adr-0029]: adrs/adr-0029-evidence-based-harness-and-policy-diagnostics.md
[adr-0030]: adrs/adr-0030-offline-nested-cargo-test-contract.md
[adr-0031]: adrs/adr-0031-resolve-the-rstest-attribute-path.md
[adr-0032]: adrs/adr-0032-attributed-docstrings-and-caller-owned-decoding.md
[adr-0033]: adrs/adr-0033-await-scenario-bodies-through-the-harness-boundary.md
[adr-0034]: adrs/adr-0034-invocation-scoped-fixture-cache-validation.md
[adr-0035]: adrs/adr-0035-pinned-nightly-build-toolchain.md
[adr-0036]: adrs/adr-0036-non-unwinding-skip-routes.md
[adr-0037]: adrs/adr-0037-cache-the-cli-fixture-graph-for-timed-tests.md
[adr-0038]: adrs/adr-0038-match-declared-examples-headers-in-outlines.md
[adr-0039]: adrs/adr-0039-callable-scenario-emission.md
[adr-0040]: adrs/adr-0040-public-api-surface-gate.md
[adr-0041]: adrs/adr-0041-typed-harness-context-extractors.md
[adr-0042]: adrs/adr-0042-scope-documentation-examples-to-public-api.md
[adr-0043]: adrs/adr-0043-capability-scoped-preparation-filesystem-access.md
[adr-0044]: adrs/adr-0044-retain-vendored-gpui-test-shims.md
[adr-0045]: adrs/adr-0045-runner-to-report-conversion.md
[complexity-guide]: complexity-antipatterns-and-refactoring-strategies.md
[doc-standard]: developers-guide.md#canonical-documentation-standard-for-public-api
[cucumber-async]: cucumber-rs-migration-and-async-patterns.md
[dependency-injection]: reliable-testing-in-rust-via-dependency-injection.md
[fluent-guide]: localizable-rust-libraries-with-fluent.md
[loader-access]: developers-guide.md#canonical-localization-loader-access
[rfc-0001]: rfcs/rfc-0001-explicit-step-library-scopes.md
[rfc-0002]: rfcs/rfc-0002-named-step-argument-binding.md
