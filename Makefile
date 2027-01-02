VALE ?= vale

.PHONY: help all clean test build build-python release lint lint-python update-users-guide-links yamllint actionlint
.PHONY: lint-whitaker typecheck fmt check-fmt markdownlint spellcheck spelling interrogate
.PHONY: nixie publish-check check-published-workspace-dependencies
.PHONY: check-published-gpui stage-published-gpui-e2e e2e-published-gpui
.PHONY: check-published-gpui-e2e-lock
.PHONY: forbid-async-trait vale update-ui-lints-lock update-published-gpui-api-lock update-published-gpui-e2e-lock
.PHONY: update-feature-rebuild-fixtures-lock
.PHONY: check-fixture-lockfiles update-fixture-lockfiles prefetch-fixture-deps prepare-nested-fixtures nextest-run
.PHONY: check-prepared-fixture-workflow check-variant-admission-workflow
.PHONY: test-workflow-contracts public-api update-public-api
.PHONY: test-skip-abort test-skip-cranelift test-doc-compile-fail

SHELL := bash
export PATH := $(HOME)/.cargo/bin:$(HOME)/.bun/bin:$(HOME)/.local/bin:$(PATH)
APP ?= cargo-bdd
CARGO ?= $(or $(shell command -v cargo 2>/dev/null),$(HOME)/.cargo/bin/cargo)
# `.rustfmt.toml` enables unstable rustfmt options, which only a nightly
# rustfmt understands. Formatting keeps its own dated nightly, apart from the
# build pin in rust-toolchain.toml, so that moving the build pin cannot
# reformat the tree out from under unrelated pull requests. The date stays
# fixed so that an upstream rustfmt change cannot do so either.
FMT_TOOLCHAIN ?= nightly-2026-08-07
CARGO_FMT ?= $(CARGO) +$(FMT_TOOLCHAIN) fmt
# `-Z panic-abort-tests` is nightly-only. Reuse the pinned rustfmt nightly,
# which CI's tools lane already installs, so the abort proof needs no second
# toolchain download.
ABORT_TEST_TOOLCHAIN ?= $(FMT_TOOLCHAIN)
# Error-number annotations on `compile_fail` doctests are also nightly-only, so
# the diagnostic check reuses the same pinned nightly.
DOC_COMPILE_FAIL_TOOLCHAIN ?= $(FMT_TOOLCHAIN)
# `cargo-public-api` reads rustdoc JSON, so it runs on a nightly toolchain even
# though the binary itself installs on stable. Both pins are repeated in CI; the
# tool-version pair is protected by tests/workflow_contracts/tool_version_sync_test.py.
# See tools/public-api/README.md for the recording contract.
PUBLIC_API_TOOLCHAIN ?= nightly-2026-08-07
CARGO_PUBLIC_API_VERSION ?= 0.53.0
BUILD_JOBS ?=
RUST_FLAGS ?= -D warnings
# The development build standard (concordat rule `rust-build-defaults`): the
# parallel `rustc` frontend on every host and the mold linker on Linux. The
# pinned nightly provides the frontend. An assigned RUSTFLAGS replaces every
# `rustflags` table in .cargo/config.toml, so each gate recipe that sets it adds
# the standard's flags.
BUILD_HOST_OS := $(shell uname -s)
STANDARD_THREADS_FLAG ?= -Zthreads=8
STANDARD_RUSTFLAGS := $(STANDARD_THREADS_FLAG) $(if $(filter Linux,$(BUILD_HOST_OS)),-Clink-arg=-fuse-ld=mold)
RUSTDOC_FLAGS ?= --cfg docsrs -D warnings
CARGO_FLAGS ?= --workspace --all-targets --all-features
CLIPPY_FLAGS ?= $(CARGO_FLAGS) -- $(RUST_FLAGS)
MDLINT ?= $(shell command -v markdownlint-cli2 2>/dev/null || printf '%s' "$$HOME/.bun/bin/markdownlint-cli2")
# `make fmt` and `make check-fmt` call mdtablefix directly. `--git` selects the
# Markdown files Git tracks and `--include-untracked` adds the untracked files
# Git does not ignore, so a new document is formatted before it is staged.
# `--git` skips symbolic links, so CRUSH.md (a link to AGENTS.md) is never
# rewritten or checked twice. Both modes need mdtablefix 0.6.0 or later; CI
# pins the version in .github/workflows/ci.yml.
MDTABLEFIX ?= mdtablefix
MDTABLEFIX_SELECT = --git --include-untracked
MDTABLEFIX_RULES = --wrap --renumber --breaks --ellipsis --fences
ACRONYM_SCRIPT ?= scripts/update_acronym_allowlist.py
# On MinGW/MSYS the recipe shell cannot read a drive-qualified Windows path,
# but `$(shell command -v uv)` returns one when `setup-uv` prepends a native
# Windows directory to PATH. Convert only drive-qualified paths, so POSIX
# hosts pass their tool paths through untouched.
shell_safe_path = $(shell p='$(strip $(1))'; case "$$p" in ([A-Za-z]:*) \
	if command -v cygpath >/dev/null 2>&1; then cygpath -u "$$p"; else \
	drive="$$(printf '%s' "$$p" | cut -c1 | tr 'A-Z' 'a-z')"; \
	rest="$$(printf '%s' "$$p" | cut -c3- | tr '\\' '/')"; \
	printf '/%s/%s' "$$drive" "$${rest#/}"; \
	fi;; \
	(*) printf '%s' "$$p";; esac)
UV ?= $(or $(shell command -v uv 2>/dev/null),$(HOME)/.local/bin/uv)
UVX ?= $(or $(shell command -v uvx 2>/dev/null),$(HOME)/.local/bin/uvx)
# `?=` only supplies a default when the variable is unset, so a UV or UVX
# inherited from the environment or the command line would still reach the
# recipe shell natively. Convert the resolved value in every case; POSIX paths
# pass through `shell_safe_path` unchanged.
override UV := $(call shell_safe_path,$(UV))
override UVX := $(call shell_safe_path,$(UVX))
UV_ENV = UV_CACHE_DIR=.uv-cache UV_TOOL_DIR=.uv-tools

# The CV-005 CodeScene contracts live in shared-actions and run from a full
# commit, so a fix is a pin bump. `.github/cv005.toml` holds this repository's
# only parameters.
CV005_CONTRACTS_REF ?= 3aa4c3c4d16af155b99045c4dcb0c54026f0abc3
CV005_CONTRACTS = $(UV_ENV) $(UV) tool run --python 3.14 \
	--from 'git+https://github.com/leynos/shared-actions@$(CV005_CONTRACTS_REF)\#subdirectory=packages/cv005-contracts' \
	cv005-contracts

PROJECT_PYTHON = $(UV_ENV) $(UV) run --python 3.14 python
# Keep the Makefile and CI pins aligned; workflow-contract tests protect the
# shared value without making a specific release part of the test contract.
RUFF_VERSION ?= 0.16.4
RUFF = $(UV_ENV) $(UV) tool run --python 3.14 ruff@$(RUFF_VERSION) --config pyproject.toml
TY_VERSION ?= 0.0.74
TY = $(UV_ENV) $(UV) run --with ty==$(TY_VERSION) ty
TYPOS_CONFIG_BUILDER_VERSION ?= v0.1.3
TYPOS_CONFIG_BUILDER = $(UV_ENV) $(UV) tool run --python 3.14 --from \
	"git+https://github.com/leynos/typos-config-builder.git@$(TYPOS_CONFIG_BUILDER_VERSION)" \
	typos-config-builder
# Shared Markdown file list used by markdownlint and the spelling gate.
MD_FILES_FIND = find . -type f -name '*.md' -not -path '*/target/*' -not -path '*/node_modules/*' -not -path './.vtcode/*' -print0
LADING_REF ?= f2a24c51a59783318f76182053ade0ed1e1cd329
LADING_SPEC ?= lading @ git+https://github.com/leynos/lading@$(LADING_REF)
# Interrogate measures docstring presence over every Python file the repository
# owns: the maintenance scripts, their tests and the workflow-contract suite.
# Ruff owns docstring style. Add a new Python directory here.
INTERROGATE_VERSION ?= 1.7.0
INTERROGATE_TARGETS ?= scripts tests/workflow_contracts
# Level 2 prints a MISSED row per undocumented definition, which the
# `interrogate` target fails on: the rounded percentage alone passes a lone gap.
INTERROGATE_FLAGS ?= -vv --fail-under 100
INTERROGATE = $(UV_ENV) $(UV) tool run --python 3.14 \
	--from 'interrogate==$(INTERROGATE_VERSION)' interrogate
PYTHON_TARGETS ?= $(shell find scripts tests/workflow_contracts -type f -name "*.py" -print | sort)
# Run Pylint on the interpreter whose grammar the lint targets are written in.
# A managed PyPy lags that syntax and reports nothing at all for a module it
# cannot parse -- no score banner, no syntax-error, and no too-many-lines --
# so the 400-line budget would lapse on exactly the modules using it.
PYLINT_PYTHON ?= 3.14
PYLINT_TARGETS ?= scripts tests/workflow_contracts
# One Pylint worker per ten CPUs, and never fewer than two, so the pool keeps
# a useful width on the smallest runner without spawning a worker per core on
# a large one. The CPU count is its own variable so the rule can be exercised
# at a chosen width rather than only at the width of the machine running it.
PYLINT_CPUS ?= $(shell nproc)
PYLINT_JOBS ?= $(shell n=$(PYLINT_CPUS); jobs=$$((n / 10)); [ $$jobs -lt 2 ] && jobs=2; echo $$jobs)
DF12_PYTHON_LINTS_REF ?= 390ab091270cc3f70ac013deee8ed16f5180d802
DF12_PYTHON_LINTS = git+https://github.com/leynos/df12-python-lints.git@$(DF12_PYTHON_LINTS_REF)
DF12_PYTHON ?= 3.14
PYLINT = $(UV_ENV) $(UV) run --python $(PYLINT_PYTHON) pylint -j $(PYLINT_JOBS)
DF12_PYLINT_MESSAGES = R9101,C9102,R9103,R9104,C9105,C9106,C9107,R9108,R9109,R9110,R9111,R9112,C9112
DF12_PYLINT = $(UV_ENV) $(UV) run --python $(DF12_PYTHON) pylint -j $(PYLINT_JOBS) \
	--py-version=$(DF12_PYTHON) --disable=all --load-plugins=df12_python_lints \
	--enable=$(DF12_PYLINT_MESSAGES)
AMBRLEAKS = $(UV_ENV) $(UV) tool run --python $(DF12_PYTHON) \
	--from '$(DF12_PYTHON_LINTS)' ambrleaks
WHITAKER ?= whitaker

build: target/debug/$(APP) ## Build debug binary
build-python: pyproject.toml ## Build Python tooling environment
	$(UV_ENV) $(UV) sync --python 3.14 --group python-tools
release: target/release/$(APP) ## Build release binary

all: release spelling test-workflow-contracts ## Build the release binary and enforce spelling

clean: ## Remove build artefacts
	$(CARGO) clean
	rm -rf .uv-cache .uv-tools

# One `make test` invocation owns the locked, offline validation of the nine
# manifests its Nextest setup scripts cover. The receipt names the resolved
# Cargo home, the invocation token, the digest of every workspace and
# path-dependency manifest, and every covered manifest and lockfile. The
# children reuse it only while all of those inputs match. The token makes a
# receipt left by a failed run unusable by a later invocation, and a detached
# watcher removes it when this make process exits.
#
# The path is unique to this invocation: the shell PID is captured at parse
# time and exported to recursive `make`, and the receipt is removed after the
# suite. The assignments are attached to the `test` target, so a standalone
# `make prepare-nested-fixtures` or `make nextest-run` neither exports a path
# nor makes its setup commands report a missing receipt. See
# `scripts/validate_fixture_cache.py`.
test: export RSTEST_BDD_FIXTURE_CACHE_RECEIPT := $(CURDIR)/target/fixture-cache/receipt.$(shell echo $$$$).json
test: export RSTEST_BDD_FIXTURE_CACHE_TOKEN := $(or $(shell od -An -N16 -tx1 /dev/urandom 2>/dev/null | tr -d ' \n'),$(shell echo $$$$))

test: build-python prefetch-fixture-deps ## Run tests with warnings treated as errors
	# Warm the package cache first, failing the target if it cannot be warmed, so
	# nested builds in the tests resolve nothing under the shared cache lock.
	# `prefetch-fixture-deps` has already fetched the root workspace and every
	# fixture manifest; this line keeps the guard visible here and stays a no-op
	# on a warm cache.
	$(CARGO) fetch --locked
	# Every Cargo command from here on is offline: the prefetch above is the
	# only step allowed to reach the network. `--offline` is explicit because
	# `.cargo/config.toml`'s `[env]` table applies to Cargo's children, not to
	# the outer Cargo whose build or test is running.
	RUSTFLAGS="$(RUST_FLAGS) $(STANDARD_RUSTFLAGS)" $(CARGO) build --offline --bin $(APP) --bin todo-cli $(BUILD_JOBS)
	# Validate the offline fixture package cache once for this invocation. The
	# receipt is handed to all four Nextest children below through the exported
	# variable and token, so their setup commands do not each repeat the nine
	# fetches. A failed validation writes no receipt and stops here. The
	# invocation PID lets the validator start a watcher that removes the receipt
	# if a later step fails or the suite is interrupted.
	$(PROJECT_PYTHON) scripts/validate_fixture_cache.py --validate-all --receipt "$(RSTEST_BDD_FIXTURE_CACHE_RECEIPT)" --invocation-pid "$$PPID"
	# Prepare the nested-Cargo fixtures outside the timed pass, with exactly the
	# pass's package selection and features (see `prepare-nested-fixtures`).
	$(MAKE) prepare-nested-fixtures
	if command -v cargo-nextest >/dev/null 2>&1; then \
		RUSTFLAGS="$(RUST_FLAGS) $(STANDARD_RUSTFLAGS)" $(CARGO) nextest run --profile local --offline $(CARGO_FLAGS) $(BUILD_JOBS); \
	else \
		RUSTFLAGS="$(RUST_FLAGS) $(STANDARD_RUSTFLAGS)" $(CARGO) test --offline $(CARGO_FLAGS) $(BUILD_JOBS); \
	fi
	RUSTFLAGS="$(RUST_FLAGS) $(STANDARD_RUSTFLAGS)" $(CARGO) test --doc --offline --workspace --all-features $(BUILD_JOBS)
	# D4: the parser-neutral runner's outcome carries a complete step sequence
	# whether or not `diagnostics` is on, deliberately diverging from the
	# generated loop, which computes bypassed steps only under
	# `diagnostics_enabled()`. Without this leg that divergence is invisible to
	# every gate the project runs.
	#
	# `$(CARGO_FLAGS)` must NOT be used here. It expands to
	# `--workspace --all-targets --all-features`, and a later `--all-features`
	# wins over `--no-default-features`, so the leg would re-enable `default`
	# (hence `diagnostics`), run the whole workspace, and select the same 2055
	# tests as the leg above — a green leg that proves nothing. Verified with
	# `cargo tree -f '{p} {f}'`: the flags together yield
	# `default,diagnostics,…`, while the flags below yield no features at all.
	# The package selection is `-p rstest-bdd` alone for the same reason:
	# `--workspace` would drag in every other crate, none of which is the
	# subject of this leg.
	#
	# This leg builds a different feature graph from the pass above, so that
	# pass's preparation warms nothing here: prepare it with its own flags.
	$(MAKE) prepare-nested-fixtures PREPARE_FLAGS="-p rstest-bdd --all-targets --no-default-features"
	if command -v cargo-nextest >/dev/null 2>&1; then \
		RUSTFLAGS="$(RUST_FLAGS) $(STANDARD_RUSTFLAGS)" $(CARGO) nextest run --profile local --offline -p rstest-bdd --all-targets --no-default-features $(BUILD_JOBS); \
	else \
		RUSTFLAGS="$(RUST_FLAGS) $(STANDARD_RUSTFLAGS)" $(CARGO) test --offline -p rstest-bdd --all-targets --no-default-features $(BUILD_JOBS); \
	fi
	$(MAKE) check-fixture-lockfiles
	# Exercise the Python documentation helpers alongside the Rust suite.
	$(UV_ENV) $(UV) run pytest scripts/tests
	# The receipt is scoped to this invocation; a later `make test` derives a
	# new path. Removing it leaves no persistent "cache warm" marker behind.
	rm -f -- "$(RSTEST_BDD_FIXTURE_CACHE_RECEIPT)"

# Prove that the non-unwinding skip routes succeed where panics abort.
#
# `panic = "abort"` cannot be configured for a test target on stable, so the
# profile's panic strategy is set through the environment and nightly's
# `-Z panic-abort-tests` teaches the harness to run it. The test binaries are
# deliberately narrow: the workspace suite contains `#[should_panic]` and
# `catch_unwind` tests that require unwinding. `skip_without_unwinding` covers
# the tagged policy-on routes; `skip_without_unwinding_untagged` covers
# untagged skips with the default policy off, including the steps and scenario
# bodies that must not run.
test-skip-abort: ## Prove non-unwinding skip routes under panic=abort
	CARGO_PROFILE_TEST_PANIC=abort \
	RUSTFLAGS="$(RUST_FLAGS) $(STANDARD_RUSTFLAGS)" \
	$(CARGO) +$(ABORT_TEST_TOOLCHAIN) test -Z panic-abort-tests --locked \
		-p rstest-bdd --test skip_without_unwinding \
		--test skip_without_unwinding_untagged $(BUILD_JOBS) \
		-- --include-ignored

# Prove the same routes under the opt-in Cranelift backend. CI does not
# install the Cranelift component, so this is the local smoke proof that
# accompanies the Linux abort lane.
test-skip-cranelift: ## Prove non-unwinding skip routes under Cranelift
	RUSTFLAGS="$(RUST_FLAGS) $(STANDARD_RUSTFLAGS)" \
	$(CARGO) +$(DEV_FAST_TOOLCHAIN) --config "$(DEV_FAST_CONFIG)" test \
		-p rstest-bdd --test skip_without_unwinding \
		--test skip_without_unwinding_untagged $(BUILD_JOBS)

# Verify the `compile_fail,E0034` doctests. Stable rustdoc treats an error
# number after `compile_fail` as plain text, so only the pinned nightly rustdoc
# proves that the skip probe's examples fail with the ambiguous-method error.
test-doc-compile-fail: ## Verify skip-probe compile-fail doctests on nightly
	RUSTFLAGS="$(RUST_FLAGS) $(STANDARD_RUSTFLAGS)" \
	$(CARGO) +$(DOC_COMPILE_FAIL_TOOLCHAIN) test --doc --locked \
		-p rstest-bdd --all-features $(BUILD_JOBS)

target/%/$(APP): ## Build binary in debug or release mode
	$(CARGO) build $(BUILD_JOBS) $(if $(findstring release,$(@)),--release) --bin $(APP)

lint: yamllint actionlint ## Run Clippy and the Whitaker Dylint suite with warnings denied
	$(CARGO) clippy $(CLIPPY_FLAGS)
	RUSTDOCFLAGS="$(RUSTDOC_FLAGS)" $(CARGO) doc --workspace --no-deps
	$(MAKE) lint-whitaker
	$(MAKE) lint-python
	$(PROJECT_PYTHON) scripts/check_rs_file_lengths.py
	$(PROJECT_PYTHON) scripts/check_unsafe_code_allows.py
	$(PROJECT_PYTHON) scripts/check_users_guide_links.py
	$(PROJECT_PYTHON) scripts/check_gpui_mapping_table.py
	$(PROJECT_PYTHON) scripts/check_example_imports.py
	$(PROJECT_PYTHON) scripts/check_prelude_exports.py
	$(PROJECT_PYTHON) scripts/check_verus_kernel_bridge.py --repo-root .
	$(PROJECT_PYTHON) scripts/check_docstring_kernel_bridge.py --repo-root .
	$(PROJECT_PYTHON) scripts/check_source_admission_bridge.py --repo-root .
	$(PROJECT_PYTHON) scripts/check_serial_nextest_matrix.py
	$(PROJECT_PYTHON) scripts/check_doc_examples.py

# The public-API gate is deliberately outside `lint`: it needs a nightly
# rustdoc JSON build, the pinned cargo-public-api binary, and registry access to
# fetch the last published release. CI runs it in the hosted `lint` job, beside
# `make lint` and `make typecheck`; the recording contract lives in
# tools/public-api/README.md.
public-api: build-python ## Check the recorded rstest-bdd public API surface
	$(PROJECT_PYTHON) scripts/check_public_api.py \
		--toolchain $(PUBLIC_API_TOOLCHAIN) \
		--tool-version $(CARGO_PUBLIC_API_VERSION)

update-public-api: build-python ## Record the current rstest-bdd public API surface
	$(PROJECT_PYTHON) scripts/check_public_api.py --update \
		--toolchain $(PUBLIC_API_TOOLCHAIN) \
		--tool-version $(CARGO_PUBLIC_API_VERSION)

# Select the aggregated suite by name rather than with `--all`. The suite
# already registers every constituent lint, so naming it loads the same lint
# set. `--all` instead loads every library the installed tree happens to hold,
# and that tree is written by a pinned installer against a rolling release: an
# installer older than a lint cannot prune that lint's standalone library, so
# `--all` loads it beside the suite and rustc panics with "duplicate
# specification of lint" before any of this repository's code is checked.
# Naming the suite keeps the gate independent of that pruning bug.
lint-whitaker: ## Run the Whitaker Dylint suite with warnings denied
	RUSTFLAGS="$(RUST_FLAGS)" $(WHITAKER) --lib whitaker_suite -- $(CARGO_FLAGS) --ignore-rust-version

lint-python: build-python interrogate ## Run Python linters
	$(RUFF) check $(PYTHON_TARGETS)
	$(PYLINT) $(PYLINT_TARGETS)
	$(DF12_PYLINT) $(PYLINT_TARGETS)
	$(AMBRLEAKS) tests

# Interrogate rounds its percentage to one decimal, so `--fail-under 100` alone
# passes a lone gap in a large repository; fail on any MISSED row as well.
interrogate: ## Enforce complete Python docstring coverage
	@report="$$($(INTERROGATE) $(INTERROGATE_FLAGS) $(INTERROGATE_TARGETS))"; \
	  status=$$?; \
	  printf '%s\n' "$$report"; \
	  test "$$status" -eq 0 || exit "$$status"; \
	  if printf '%s\n' "$$report" | grep -q '| *MISSED |'; then \
	    printf '%s\n' 'interrogate: undocumented definitions remain; see the MISSED rows above' >&2; \
	    exit 1; \
	  fi

# The write side of the `lint` step that validates the users-guide reference
# links: it rewrites the block from the one base URL recorded in
# scripts/users_guide_links.py. `lint` runs the checker without --fix, so the
# two agree only while the committed block matches what this command writes.
update-users-guide-links: ## Rewrite the users-guide reference links from the canonical base URL
	$(PROJECT_PYTHON) scripts/check_users_guide_links.py --fix

typecheck: build-python ## Run cargo and Python type checks with warnings denied
	RUSTFLAGS="$(RUST_FLAGS) $(STANDARD_RUSTFLAGS)" $(CARGO) check $(CARGO_FLAGS) $(BUILD_JOBS)
	$(TY) check --python-version 3.14 $(PYTHON_TARGETS)

PUBLISHED_GPUI_MANIFEST := tests/fixtures/published-gpui-api/Cargo.toml
PUBLISHED_GPUI_E2E_DIR := tests/fixtures/published-gpui-e2e
PUBLISHED_GPUI_E2E_STAGE_DIR := target/published-gpui-e2e
# `cargo package` writes `<target dir>/package`, and the target directory
# follows `CARGO_TARGET_DIR` and `build.target-dir`. Naming one here keeps the
# `.crate` files where the extraction below looks, whatever the caller set.
PUBLISHED_GPUI_E2E_PACKAGE_TARGET := target/published-gpui-e2e-package
PUBLISHED_GPUI_E2E_VERSION := 0.7.0
PUBLISHED_GPUI_E2E_PACKAGES := \
	rstest-bdd-patterns \
	rstest-bdd-policy \
	rstest-bdd-harness \
	rstest-bdd-macros \
	rstest-bdd \
	rstest-bdd-harness-gpui \
	rstest-bdd-harness-tokio \
	cargo-bdd
# Cargo resolves a package's dev-dependencies while it prepares the package,
# even though they are stripped from the published manifest. The GPUI adapter's
# test suite depends on the Tokio adapter, which is packaged above, so the same
# path patch covers that resolution.
PUBLISHED_GPUI_E2E_PACKAGE_PATCHES := $(foreach package,$(PUBLISHED_GPUI_E2E_PACKAGES),\
	--config 'patch.crates-io.$(package).path="$(CURDIR)/crates/$(package)"')

check-published-gpui: ## Compile the published gpui 0.3.0 documentation fixture
	# This nested workspace bypasses the root workspace's vendored gpui path.
	# CI exports RUSTFLAGS=-D warnings job-wide; set it here too so an unused
	# import or dead helper fails locally rather than only on CI. Note this
	# does not catch a write-only struct field: rustc's dead_code pass treats
	# `state.field = v` as a use, so such a field warns in neither place.
	RUSTFLAGS="$(RUST_FLAGS)" $(CARGO) check --locked \
		--manifest-path $(PUBLISHED_GPUI_MANIFEST)

stage-published-gpui-e2e: ## Package first-party crates for the published GPUI E2E fixture
	# Cargo's package manifest removes workspace path overrides, including the
	# vendored GPUI shim. Extracting the packages makes that published surface
	# available to the standalone fixture without changing the root workspace.
	# Temporary patches let Cargo package dependencies not yet on crates.io;
	# they do not appear in the normalized package manifests being extracted.
	# `tar -m` stamps the extracted files with the current time: package
	# tarballs otherwise carry a fixed 2006 mtime, so a restored fixture
	# target cache treats the previous revision's crate as fresh and links a
	# stale rlib against the newly staged macros.
	rm -rf $(PUBLISHED_GPUI_E2E_STAGE_DIR)
	mkdir -p $(PUBLISHED_GPUI_E2E_STAGE_DIR)
	set -e; \
	for package in $(PUBLISHED_GPUI_E2E_PACKAGES); do \
		$(CARGO) package --allow-dirty --no-verify --package "$$package" \
			--target-dir $(PUBLISHED_GPUI_E2E_PACKAGE_TARGET) \
			$(PUBLISHED_GPUI_E2E_PACKAGE_PATCHES); \
		tar -xzmf "$(PUBLISHED_GPUI_E2E_PACKAGE_TARGET)/package/$$package-$(PUBLISHED_GPUI_E2E_VERSION).crate" \
			-C $(PUBLISHED_GPUI_E2E_STAGE_DIR); \
	done
	$(PROJECT_PYTHON) scripts/check_staged_gpui_dependency.py \
		$(PUBLISHED_GPUI_E2E_STAGE_DIR)/rstest-bdd-harness-gpui-$(PUBLISHED_GPUI_E2E_VERSION)/Cargo.toml

e2e-published-gpui: stage-published-gpui-e2e ## Run the nightly published-GPUI stateful scenario
	# `cd` lets rustup discover this fixture's pinned nightly override.
	cd $(PUBLISHED_GPUI_E2E_DIR) && RUSTFLAGS="$(RUST_FLAGS)" $(CARGO) test --locked

forbid-async-trait: ## Ensure the async-trait crate and macro remain absent
	$(PROJECT_PYTHON) scripts/check_forbidden_async_trait.py

fmt: build-python ## Format Rust and Markdown sources
	$(CARGO_FMT) --all
	# Published GPUI fixtures are their own workspaces, so `--all` misses them.
	$(CARGO_FMT) --manifest-path $(PUBLISHED_GPUI_MANIFEST)
	$(CARGO_FMT) --manifest-path $(PUBLISHED_GPUI_E2E_DIR)/Cargo.toml
	$(RUFF) format $(PYTHON_TARGETS)
	$(RUFF) check --select I --fix $(PYTHON_TARGETS)
	$(MDTABLEFIX) --in-place $(MDTABLEFIX_SELECT) $(MDTABLEFIX_RULES)
	@unset FORCE_COLOR; $(MDLINT) --fix "**/*.md"

check-fmt: build-python ## Verify formatting
	$(CARGO_FMT) --all -- --check
	$(CARGO_FMT) --manifest-path $(PUBLISHED_GPUI_MANIFEST) -- --check
	$(CARGO_FMT) --manifest-path $(PUBLISHED_GPUI_E2E_DIR)/Cargo.toml -- --check
	$(RUFF) format --check $(PYTHON_TARGETS)
	$(MDTABLEFIX) --check $(MDTABLEFIX_SELECT) $(MDTABLEFIX_RULES)

markdownlint: spelling ## Lint Markdown files and enforce en-GB-oxendict spelling
	$(MD_FILES_FIND) | xargs -0 $(MDLINT)

spellcheck: spelling ## Compatibility alias for the repository spelling gate

spelling: ## Enforce en-GB-oxendict in tracked text
	$(TYPOS_CONFIG_BUILDER) gate --repository . --scope all

nixie:
	nixie --renderer merman

# The staged manifests are Cargo's package projection, so inspect them before
# Lading's dry run verifies compilation. This catches stale internal lower
# bounds while their release-compatible package artefacts are available.
check-published-workspace-dependencies: stage-published-gpui-e2e ## Check internal package dependencies target this release
	$(PROJECT_PYTHON) scripts/check_published_workspace_dependencies.py \
		--repository . --staged-dir $(PUBLISHED_GPUI_E2E_STAGE_DIR)

# Lading validates the standalone fixture manifest, whose patch paths require
# the staged package artefacts during the publish dry run.
publish-check: build-python check-published-workspace-dependencies ## Package crates in release order to validate publish readiness
	$(UV_ENV) $(UV) run --with "$(LADING_SPEC)" lading publish --workspace-root . --allow-unpublished-workspace-deps

test-workflow-contracts: ## Validate the mutation-testing caller contract
	$(CV005_CONTRACTS) check --repository .
	$(UV_ENV) $(UV) run --python 3.14 --with 'pytest>=8' --with 'pyyaml>=6' pytest tests/workflow_contracts -q

update-ui-lints-lock: ## Refresh ui_lints trybuild lockfile for `--locked` CI
	$(CARGO) generate-lockfile --manifest-path crates/rstest-bdd/tests/ui_lints/Cargo.toml

update-published-gpui-api-lock: ## Refresh the published GPUI API fixture lockfile
	$(CARGO) generate-lockfile --manifest-path $(PUBLISHED_GPUI_MANIFEST)

update-published-gpui-e2e-lock: stage-published-gpui-e2e ## Refresh the published GPUI E2E fixture lockfile
	cd $(PUBLISHED_GPUI_E2E_DIR) && $(CARGO) generate-lockfile
	# `generate-lockfile` upgrades opt-in optional dependencies; repin the
	# component graph contract to its 1.0.0 baseline while the manifest keeps
	# its caret requirement.
	cd $(PUBLISHED_GPUI_E2E_DIR) && $(CARGO) update -p gpui-component --precise 1.0.0

check-published-gpui-e2e-lock: stage-published-gpui-e2e ## Validate the published GPUI E2E lockfile with cargo metadata --locked
	# The staged manifest patches crates.io names onto target/ artefacts, so
	# discovery-based `check-fixture-lockfiles` cannot see this fixture; this
	# target is its authoritative lockfile gate and e2e-published-gpui reuses it.
	cd $(PUBLISHED_GPUI_E2E_DIR) && $(CARGO) metadata --locked --format-version 1 >/dev/null

# Seed these locks from the established minimal fixture so their offline CI
# runs reuse its dependency resolution. Cargo then adds only each fixture's
# root package and the extra `rstest` closure required by `#[scenario]`.
update-feature-rebuild-fixtures-lock: ## Refresh nested feature-rebuild fixture lockfiles
	cp crates/cargo-bdd/tests/fixtures/minimal/Cargo.lock crates/rstest-bdd/tests/fixtures/rebuild_invalidation/Cargo.lock
	$(CARGO) metadata --manifest-path crates/rstest-bdd/tests/fixtures/rebuild_invalidation/Cargo.toml --format-version 1 >/dev/null
	cp crates/cargo-bdd/tests/fixtures/minimal/Cargo.lock crates/rstest-bdd/tests/fixtures/feature_addition/Cargo.lock
	$(CARGO) metadata --manifest-path crates/rstest-bdd/tests/fixtures/feature_addition/Cargo.toml --format-version 1 >/dev/null

# The authoritative fixture-lockfile gate: the script discovers every
# workspace opt-out manifest with local path dependencies and a committed
# lockfile, and the staged published-GPUI E2E fixture has its own target so
# CI and this refresh path always agree on the fixture set.
check-fixture-lockfiles: check-published-gpui-e2e-lock ## Validate every fixture lockfile with cargo metadata --locked
	$(PROJECT_PYTHON) scripts/check_fixture_lockfiles.py

# Refresh must stay the mirror of the check target: the staged published-GPUI
# E2E fixture is regenerated through its dedicated target so a dependency bump
# cannot stale it out from under `cargo test --locked`.
update-fixture-lockfiles: update-published-gpui-e2e-lock ## Regenerate every fixture lockfile via cargo generate-lockfile
	$(PROJECT_PYTHON) scripts/check_fixture_lockfiles.py --refresh

# Warm ~/.cargo/registry from the root lockfile and every committed fixture
# lockfile. Every test route spawns Cargo with `--offline`, and the mutation
# lane runs no outer online workspace build that would have resolved those
# lockfiles already, so the prefetch has to finish before any test starts.
# The root fetch comes first because the fixture gate deliberately skips the
# workspace root, and the root's own test binaries spawn Cargo too. This is
# the one place in the test route that is allowed to reach the network: the
# Nextest lane denies it, so the packages must already be here.
prefetch-fixture-deps: ## Warm the Cargo cache for every offline test route
	$(CARGO) fetch --locked
	$(PROJECT_PYTHON) scripts/check_fixture_lockfiles.py --fetch

# Compile the fixture dependency graphs the nested-Cargo suites need, before
# any timed assertion runs.
#
# `make test` calls this before each of its test passes, with that pass's own
# package selection and features in `PREPARE_FLAGS`, so a loaded host pays the
# cold nested builds here rather than inside a timed test's deadline. The
# preparation tests also remain members of the suite, where `.config/nextest.toml`
# schedules them first; on a prepared tree they stamp in seconds. The
# variant-admission preparation is additionally gated on the command-local
# `RSTEST_BDD_VARIANT_ADMISSION_PREPARE=1` assignment below: an ordinary
# unfiltered Nextest or plain Cargo run executes that hook as a no-op, so it
# never starts a fixture build inside a test body and never withdraws a warm
# record its readers need. Run this directly when a run selects a subset — a
# filtered `cargo nextest run`, or a single test — because nextest then fails
# the timed test with the command that prepares it rather than letting that
# test's deadline pay for a cold build. It is idempotent: a warm target
# directory costs one stamp read per family.
#
# The environment deliberately matches the pass it prepares. The preparation
# stamps record the build-relevant environment and the toolchain, so preparing
# under a different `RUSTFLAGS` or feature selection only warms a tree the
# timed tests will not reuse. `PREPARE_FLAGS` defaults to the main pass's
# `$(CARGO_FLAGS)`; the D4 leg of `test` overrides it. Without `cargo-nextest`
# the same selection runs under `cargo test`, which is the lazy-preparation
# path the timed tests take anyway.
#
# Every timed nextest invocation in this Makefile — both passes of `test` and
# `nextest-run` — selects `--profile local`, whose run, preparation and
# compile-test limits are sized for a development host where nested builds
# queue behind hundreds of other compile requests. The default profile's limits
# are tied to the CI watchdog and job timeouts and cannot grow that far; see
# `profile.local` in `.config/nextest.toml`.
#
# The preparation pass can opt into `profile.local-deep-queue` when a host's
# queue is deeper than the local profile's 240 m preparation period can
# absorb. The opt-in is exact: only `DEEP_QUEUE_PREPARE=1` selects it. It
# applies to this target alone, so no timed assertion inherits a preparation
# ceiling, and a command-line variable reaches both recursive calls `test`
# makes. See `profile.local-deep-queue` in `.config/nextest.toml`.
PREPARE_FLAGS ?= $(CARGO_FLAGS)
DEEP_QUEUE_PREPARE ?= 0
ifeq ($(DEEP_QUEUE_PREPARE),1)
PREPARE_PROFILE := local-deep-queue
else
PREPARE_PROFILE := local
endif
prepare-nested-fixtures: ## Prepare the nested-Cargo fixture build trees before a test pass
	if command -v cargo-nextest >/dev/null 2>&1; then \
		RSTEST_BDD_VARIANT_ADMISSION_PREPARE=1 RUSTFLAGS="$(RUST_FLAGS) $(STANDARD_RUSTFLAGS)" $(CARGO) nextest run --profile $(PREPARE_PROFILE) --offline $(PREPARE_FLAGS) $(BUILD_JOBS) \
			-E 'test(/nested_fixture_preparation$$/)'; \
	else \
		RSTEST_BDD_VARIANT_ADMISSION_PREPARE=1 RUSTFLAGS="$(RUST_FLAGS) $(STANDARD_RUSTFLAGS)" $(CARGO) test --offline $(PREPARE_FLAGS) $(BUILD_JOBS) \
			nested_fixture_preparation; \
	fi

# Run a filtered nextest selection in the environment the preparation stamps.
#
# The two targets are one policy. `prepare-nested-fixtures` records the
# build-relevant environment in its stamp, `RUSTFLAGS` among it, and every
# timed test refuses a stamp composed under a different one. A filtered
# `cargo nextest run` typed by hand inherits whatever the caller's shell holds
# — nothing, for `RUSTFLAGS` — so it computes a different fingerprint and
# refuses the stamp the preparation has just written. Both halves are then
# correct and still fail to compose, which is the failure the stamp exists to
# report but cannot explain: it names the environment as the cause without
# ever naming the value it wants.
#
# Use this for the run half, so the environment has one owner:
#
#   make nextest-run EXPR='binary_id(cargo-bdd::cli) & test(=list_steps_runs)'
#
# `EXPR` is passed to nextest verbatim. Quote it for your shell, not for Make:
# a `$` inside it is Make's to expand, so an anchored `test(/^name$/)` reaches
# nextest as `test(/^name/)` unless written `$$` — or avoided, as the exact
# `test(=name)` operator avoids it.
nextest-run: ## Run a filtered nextest selection in the preparation's build environment
	$(if $(EXPR),,$(error nextest-run: set EXPR to a nextest filter expression, e.g. EXPR='test(=list_steps_runs)'))
	RUSTFLAGS="$(RUST_FLAGS) $(STANDARD_RUSTFLAGS)" $(CARGO) nextest run --profile local --offline $(CARGO_FLAGS) $(BUILD_JOBS) \
		-E '$(EXPR)'

# Prove the two halves above compose, as a runnable target rather than a
# recipe-text pin.
#
# Deliberately not a leg of `test`. A cold preparation of one family was
# measured at 89 s on a warm cache and 239 s on CI, and the driver begins from
# an empty target directory by design, so it costs a cold build every time and
# has no place in a suite that runs on every local edit. It is a checker in the
# same sense as its siblings — `check_fixture_lockfiles`, `check_users_guide_links`
# — which are also reachable targets rather than suite legs, and it is listed
# with them for that reason. Run it when changing the preparation, the stamp, or
# either target.
check-prepared-fixture-workflow: ## Prove the filtered preparation workflow end to end
	$(PROJECT_PYTHON) scripts/check_prepared_fixture_workflow.py

# Prove the variant-admission cold and warm preparation paths end to end.
#
# Like its sibling checker, this is deliberately not a leg of `test`: it starts
# from an empty target root and pays for the outer build and the fixture
# builds. It counts the fixture commands the variant-admission binary makes at
# the command boundary — never the outer compilation — so a selected assertion
# case can be shown to perform zero builds and cleans under nextest and plain
# Cargo. Run it when changing the variant-admission preparation, the record or
# the shared preparation policy.
check-variant-admission-workflow: ## Prove the variant-admission preparation workflow end to end
	$(PROJECT_PYTHON) scripts/check_variant_admission_workflow.py

help: ## Show available targets
	@grep -E '^[a-zA-Z_-]+:.*?##' $(MAKEFILE_LIST) | \
	awk 'BEGIN {FS=":"; printf "Available targets:\n"} {printf "  %-20s %s\n", $$1, $$2}'

vale: ## Check prose
	$(VALE) sync
	$(PROJECT_PYTHON) $(ACRONYM_SCRIPT)
	$(VALE) --no-global --output line .

# Opt-in accelerated debug builds (Cranelift + mold); requires a nightly
# toolchain. See AGENTS.md and tools/dev-fast/config.toml.
DEV_FAST_TOOLCHAIN ?= nightly-2026-08-16
DEV_FAST_CONFIG ?= tools/dev-fast/config.toml

.PHONY: dev-build dev-test
dev-build: ## Build debug binaries with Cranelift and mold
	$(CARGO) +$(DEV_FAST_TOOLCHAIN) --config "$(DEV_FAST_CONFIG)" build

dev-test: ## Run tests with Cranelift and mold
	$(CARGO) +$(DEV_FAST_TOOLCHAIN) --config "$(DEV_FAST_CONFIG)" test
# ---------------------------------------------------------------------------
# Verus proofs (roadmap 12.2.1)
#
# The proof tree in `verus/` has no Cargo manifest, so `make test`, `make lint`
# and `make all` never compile it, and Verus's toolchain never replaces the
# workspace's stable channel. The shared rust-prover-tools package owns Verus,
# Z3, and the run; CI installs through the shared install-prover-tools action.
# The revision is read from one file.
# ---------------------------------------------------------------------------
override PROVER_TOOLS_REF_FILE := tools/rust-prover-tools/REF
override PROVER_TOOLS_REF := $(strip $(shell awk '/^ref:/ { print $$2; exit }' $(PROVER_TOOLS_REF_FILE)))
ifeq ($(shell printf '%s' '$(PROVER_TOOLS_REF)' | grep -Ec '^[0-9a-f]{40}$$'),0)
$(error PROVER_TOOLS_REF missing or malformed; expected "ref: <40-hex>" in $(PROVER_TOOLS_REF_FILE))
endif
override PROVER_TOOLS_SOURCE := git+https://github.com/leynos/rust-prover-tools.git@$(PROVER_TOOLS_REF)
# Contract tests substitute a recording fake only when both variables are
# supplied on the make command line; environment values never unlock the seam.
PROVER_TOOLS_ORIGINS := $(origin PROVER_TOOLS_CONTRACT_TEST),$(origin PROVER_TOOLS)
ifeq ($(PROVER_TOOLS_ORIGINS),command line,command line)
else
override PROVER_TOOLS := $(UV_ENV) $(UV) tool run --python 3.14 --from "$(PROVER_TOOLS_SOURCE)" prover-tools
endif

VERUS_PROOF_FILE ?= verus/harness_borrow/main.rs
# The DocString range and splice kernel is a second independent proof root.
VERUS_DOCSTRING_PROOF_FILE ?= verus/docstring_location/main.rs
# Additional proof roots verified alongside `VERUS_PROOF_FILE`. The
# source-admission root verifies the checked byte-admission kernel shared by
# the macro loader and language-server indexing; the reporting root proves the
# runner-to-report sequence totals.
VERUS_EXTRA_PROOF_FILES ?= verus/source_admission/main.rs
VERUS_REPORTING_PROOF_FILE ?= verus/reporting/main.rs
# Every root `make verus` verifies, one `--proof-file` argument each.
VERUS_PROOF_FILES ?= $(VERUS_PROOF_FILE) $(VERUS_DOCSTRING_PROOF_FILE) $(VERUS_EXTRA_PROOF_FILES) $(VERUS_REPORTING_PROOF_FILE)
VERUS_FLAGS ?=
VERUS_INSTALL_FLAGS ?=
# Each entry is `<proof root>:<diagnostic region>`; the region names the file
# and lines the analyser must report the single seeded failure in. The
# harness-borrow controls come first, then the source-admission controls
# (N0 vacuity probe over the real proof tree, N1 accepts one byte over the
# inclusive raw limit in `admit_feature_len`, N2 completes a positive read
# without an observed EOF, N3 saturating addition accepts an overflowing
# count at a maximal raw limit).
VERUS_NEGATIVE_CONTROLS ?= \
	verus/harness_borrow/negative/main_n0.rs:verus/harness_borrow/negative/n0_probe.rs:14-22 \
	verus/harness_borrow/negative/main_n1.rs:verus/harness_borrow/negative/n1_kernel.rs:92-98 \
	verus/harness_borrow/negative/main_n2.rs:verus/harness_borrow/negative/n2_kernel.rs:111-117 \
	verus/harness_borrow/negative/main_n3.rs:verus/harness_borrow/negative/n3_kernel.rs:109-115 \
	verus/harness_borrow/negative/main_n4.rs:verus/harness_borrow/negative/n4_kernel.rs:82-88 \
	verus/harness_borrow/negative/main_n5.rs:verus/harness_borrow/negative/../model_lemmas.rs:88-98 \
	verus/docstring_location/negative/main_n0.rs:verus/docstring_location/negative/n0_probe.rs:14-15 \
	verus/docstring_location/negative/main_n1.rs:verus/docstring_location/negative/n1_kernel.rs:84-84 \
	verus/docstring_location/negative/main_n2.rs:verus/docstring_location/negative/n2_kernel.rs:183-183 \
	verus/docstring_location/negative/main_n3.rs:verus/docstring_location/negative/n3_kernel.rs:50-50 \
	verus/source_admission/negative/main_n0.rs:verus/source_admission/negative/n0_probe.rs:16-16 \
	verus/source_admission/negative/main_n1.rs:verus/source_admission/negative/n1_kernel.rs:193-199 \
	verus/source_admission/negative/main_n2.rs:verus/source_admission/negative/n2_kernel.rs:316-316 \
	verus/source_admission/negative/main_n3.rs:verus/source_admission/negative/n3_kernel.rs:316-316 \
	verus/reporting/negative/main_n6.rs:verus/reporting/negative/n6_probe.rs:14-17 \
	verus/reporting/negative/main_n7.rs:verus/reporting/negative/../lemmas.rs:38-44
VERUS_TRUST_ROOTS ?= $(VERUS_PROOF_FILES) $(foreach control,$(VERUS_NEGATIVE_CONTROLS),$(firstword $(subst :, ,$(control))))

# The prover-tools runner accepts `VERUS_BIN`/`INPUT_VERUS_BIN` as an override
# of the verifier it runs. An ambient value would let a proof target verify
# with a binary other than the pinned release, so clear both before any recipe
# runs (the completeness assessment's reproducibility finding).
unexport VERUS_BIN INPUT_VERUS_BIN

.PHONY: install-verus verus verus-negative verus-trust-audit

install-verus: ## Install the pinned Verus release and Z3
	$(PROVER_TOOLS) verus install --repo-root . $(VERUS_INSTALL_FLAGS)
	$(PROVER_TOOLS) z3 install --repo-root .

verus: ## Run the pinned Verus proof roots
	$(PROVER_TOOLS) verus run --repo-root . --z3 pinned $(foreach root,$(VERUS_PROOF_FILES),--proof-file "$(root)") $(VERUS_FLAGS)

verus-negative: ## Reject every seeded negative control and locate its failure
	@set -e; for entry in $(VERUS_NEGATIVE_CONTROLS); do \
		root=$${entry%%:*}; region=$${entry#*:}; \
		log=$$(mktemp "$${TMPDIR:-/tmp}/verus-negative-XXXXXX.log"); \
		if $(PROVER_TOOLS) verus run --repo-root . --z3 pinned --proof-file "$$root" >"$$log" 2>&1; then \
			printf 'verus-negative: %s unexpectedly verified\n' "$$root" >&2; \
			rm -f "$$log"; \
			exit 1; \
		fi; \
		status=0; \
		$(PROVER_TOOLS) verus analyse-log --log "$$log" --repo-root . --expect-failure "$$region" || status=$$?; \
		rm -f "$$log"; \
		if [ "$$status" -ne 0 ]; then exit "$$status"; fi; \
	done

verus-trust-audit: ## Fail when the proof tree contains a trusted item
	@set -e; total=0; \
	for root in $(VERUS_TRUST_ROOTS); do \
		out=$$($(PROVER_TOOLS) audit trust --repo-root . "$$root"); \
		printf '%s\n' "$$out"; \
		count=$$(printf '%s\n' "$$out" | sed -nE 's/.*audited [0-9]+ files?, ([0-9]+) trusted items?.*/\1/p' | tail -1); \
		if [ -z "$$count" ]; then \
			printf 'verus-trust-audit: %s produced no summary line\n' "$$root" >&2; \
			exit 2; \
		fi; \
		total=$$((total + count)); \
	done; \
	if [ "$$total" -ne 0 ]; then \
		printf 'verus-trust-audit: %s trusted items in the proof tree\n' "$$total" >&2; \
		exit 1; \
	fi

YAMLLINT ?= yamllint
ACTIONLINT ?= actionlint

# yamllint reads `.yamllint.yml`, which extends `.yamllint-estate.yml`, and
# resolves that path against the working directory, so it runs from the root.
yamllint: ## Lint every tracked YAML file strictly
	git ls-files --cached -- '*.yml' '*.yaml' >/dev/null
	git ls-files -z '*.yml' '*.yaml' | xargs -0 -r $(YAMLLINT) --strict --

actionlint: ## Lint the GitHub Actions workflows, including their shell scripts
	$(ACTIONLINT)

# ---------------------------------------------------------------------------
# Kani bounded model checking (roadmap 13.2.1 verification)
#
# The reporting-conversion harnesses live in `crates/rstest-bdd/src/reporting/
# conversion/kani.rs` behind `#[cfg(kani)]`, so the normal build never compiles
# them. `prover-tools` owns the pinned installation and the version check; the
# proof itself runs through `$(KANI)` against the exact installed snapshot.
# These targets are not part of `make test`, `make lint`, or `make all`; CI
# runs the smoke tier on pull requests and the full tier nightly.
# ---------------------------------------------------------------------------
KANI ?= $(CARGO) kani
KANI_FLAGS ?=
KANI_PACKAGE_FLAGS ?= -p rstest-bdd
# Fast pull-request tier: the reporting-conversion harnesses that CBMC
# verifies in seconds, each over a finite symbolic input domain with no heap
# collections. The assembled-outcome policy matrix is measured intractable and
# is documented, with compensating evidence, in docs/developers-guide.md.
KANI_SMOKE_HARNESSES ?= junit_counts_are_total an_empty_pass_is_not_converted conversion_decision_is_total

.PHONY: install-kani kani-check kani kani-full formal-pr formal-nightly

install-kani: ## Install the pinned Kani verifier
	$(PROVER_TOOLS) kani install --repo-root .

kani-check: ## Fail if the installed Kani does not match tools/kani/VERSION
	$(PROVER_TOOLS) kani check-version --repo-root . --kani-command "$(KANI)"

kani: kani-check ## Fast smoke tier: the named reporting-conversion harnesses
	$(KANI) $(KANI_PACKAGE_FLAGS) \
		$(foreach harness,$(KANI_SMOKE_HARNESSES),--harness "$(harness)") \
		$(KANI_FLAGS)

kani-full: kani-check ## Every harness in the package; nightly only
	$(KANI) $(KANI_PACKAGE_FLAGS) $(KANI_FLAGS)

formal-pr: kani ## Pull-request formal gate
formal-nightly: kani-full ## Scheduled formal gate
