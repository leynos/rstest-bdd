# Pin the lint job's cache key pairing and the paid job's lint exclusion

This ExecPlan is a living document. Update it as implementation and verification proceed.

## Outcome

Strengthen `tests/workflow_contracts/lint_job_test.py` so:
1. Each hosted `lint` cache restore/save pair must use the computed `LINT_*`
   environment key belonging to its own family (Cargo registry or Whitaker).
2. The paid `build-test` job must not run `make lint` or `make typecheck`
   directly inside longer shell scripts.

## Scope

- Modify only `tests/workflow_contracts/lint_job_test.py` for implementation.
- Do not mutate `.github/workflows/ci.yml` in the committed diff.
- Verify each regression against disposable workflow mutations, requiring the
  intended assertion to fail.

## Verification commands

- `uv run --no-project --python 3.14 --with 'pytest>=8' --with 'pyyaml>=6' pytest -q tests/workflow_contracts/lint_job_test.py`
- `make test-workflow-contracts`
- `make lint-python`
- `make check-fmt`

## Progress

- Baseline focused test passed (11 tests).
- Branch renamed and issue/session linkage established.
