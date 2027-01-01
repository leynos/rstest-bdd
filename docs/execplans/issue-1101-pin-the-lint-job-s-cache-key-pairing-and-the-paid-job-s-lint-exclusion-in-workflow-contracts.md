# Pin the lint job's cache key pairing and the paid job's lint exclusion

This ExecPlan is a living document. Update it as implementation and
verification proceed.

## Outcome

Strengthen `tests/workflow_contracts/lint_job_test.py` so:

1. Each hosted `lint` cache restore/save pair must use the computed `LINT_*`
   environment key belonging to its own family (Cargo registry or Whitaker).
2. The paid `build-test` job must not run `make lint` or `make typecheck`
   directly inside longer shell scripts.

## Scope

- Implement the workflow contracts in `tests/workflow_contracts/`, keeping
  the shell matcher in focused support modules if a module would exceed the
  repository's 400-line limit.
- Do not mutate `.github/workflows/ci.yml` in the committed diff.
- Verify each regression against disposable workflow mutations, requiring the
  intended assertion to fail.

## Verification commands

```sh
uv run --no-project --python 3.14 \
  --with 'pytest>=8' --with 'pyyaml>=6' \
  pytest -q tests/workflow_contracts/lint_job_test.py
make test-workflow-contracts
make lint-python
make check-fmt
```

## Progress

- Baseline focused test passed (11 tests).
- Branch renamed and issue/session linkage established.
- Implementation committed in `a40534b82`:
  - `_CACHES` now binds each family to its computed `LINT_*` key, and the
    restore and save contracts check each step against that literal
    expression.
  - `_direct_make_commands` blanks shell comments and quoted spans, joins
    backslash-newline continuations, and splits commands on shell separators
    before matching complete `make lint` or `make typecheck` command words.
- Mutation verification passed with the workflow restored afterwards:
  - Both Cargo cache keys set to the Whitaker expression failed on
    `LINT_CARGO_CACHE_KEY`; both Whitaker keys set to the Cargo expression
    failed on `LINT_WHITAKER_CACHE_KEY`.
  - Changing only the Cargo save key failed the save-specific assertion naming
    `Save Cargo registry`.
  - Adding `make lint` or `make typecheck` by newline, `;`, or `&&` failed the
    paid-job test naming the step and target.
  - Commented, quoted-diagnostic, and longer-target (`make lint-whitaker`)
    mutations did not fail the matcher.
- Focused module: 11 passed.
- `make test-workflow-contracts`: 566 passed with ambient `FORCE_COLOR`
  unset; `FORCE_COLOR=1` injects ANSI codes into nested Pylint output and
  breaks an unrelated string assertion in `pylint_gate_test.py`.
- `make lint-python`: Ruff, Pylint 10.00/10, DF12 Pylint, ambrleaks, and
  interrogate 100% passed.
- `make check-fmt`: passed after wrapping this ExecPlan with `mdtablefix`.
- CodeRabbit review findings addressed:
  - Quoted executable words are preserved and matched: `"echo" make lint` is
    ignored, while `make "lint"` is still detected.
  - Heredoc bodies are blanked before matching, so text such as `make lint`
    inside `cat <<'EOF'` is not treated as an executable command.
  - The matcher was re-verified against newline, semicolon, `&&`, comment,
    quoted-diagnostic, quoted-executable, heredoc, and longer-target cases.
- `make test-workflow-contracts` passed again (567 tests), as did
  `make lint-python` and `make check-fmt`.
- Second CodeRabbit pass addressed repeated heredoc delimiters and
  heredoc-like text in comments; both cases now have regression coverage.
- Third CodeRabbit pass addressed quoted heredoc bodies containing backslash
  newlines and multiple heredocs attached to one command; both are covered by
  regression cases and the manual mutation matrix.
- Subsequent CodeRabbit passes hardened the shell scanner for empty, escaped,
  hyphenated, and multiline-quoted delimiters; arithmetic shifts and arithmetic
  command substitutions; escaped separators and quotes; and word-state
  retention across continuations. The matcher now lives in
  `tests/workflow_contracts/lint_command_support.py` so the test module stays
  below 400 lines.
- Assessment follow-up: the issue and ExecPlan reviews found three shell
  constructs that keep `make lint` or `make typecheck` executable while hiding
  them from the matcher. Added brace-group boundaries; executable `$(...)` and
  backtick substitutions in double-quoted text and unquoted heredocs; and
  regression tests separating those from quoted diagnostics and quoted
  heredocs. Moved substitution parsing to `lint_command_substitutions.py` so
  both support modules stay below 400 lines and above CodeScene 9.00.
- Second assessment follow-up: preserved substitutions containing inner
  double-quoted arguments (`result="$(printf "%s" ready; make typecheck)"`),
  recognized executable single-quoted command and target words such as
  `make 'lint'`, and retained negative cases for quoted diagnostics. Quote
  neutralization moved into `lint_command_substitutions.py` to keep
  `lint_command_support.py` below the 400-line module limit.
- Third assessment follow-up: preserved nested double-quoted substitutions
  during initial scanning (so a quoted `#` inside a substitution argument does
  not become a comment), and retained adjacent quoted word fragments so mixed
  quotes such as `make li'nt'` and `'ma'ke lint` resolve to `make lint`.
- Fourth assessment follow-up: ignored shell comments while matching
  substitution parentheses, so a `)` inside a comment no longer closes the
  substitution, and replaced shell separators in adjacent quoted fragments so
  `printf '%s\n' note"; make lint;"` remains a diagnostic rather than a command
  boundary.
- Fifth assessment follow-up: stopped treating `=` as a shell comment
  boundary, so an unquoted `#` inside a word such as `name=#value` no longer
  hides a following `make typecheck` inside a substitution.
- Sixth assessment follow-up: accounted for odd backslash escapes before a
  comment boundary, so an escaped space in `foo\ #bar` keeps a following
  `make typecheck` visible inside a substitution.
- Seventh assessment follow-up: folded backslash-newline continuations before
  evaluating shell comment boundaries, so a comment line continued from a
  previous line stays inert and a following `make typecheck` remains visible
  inside a substitution.

## Review round 1 validation

CodeRabbit formal review `6569926198` on `ac16752d6` requested changes with
five inline findings and two failed pre-merge checks, all addressed in the
repair round:

- Distinguished substitution terminators from command boundaries: the scanner
  and neutralizer now emit executable views without a closing parenthesis, so
  `printf '%s\n' "$(true)" make lint` and `echo $(true) make lint` yield no
  command while `"$(make lint)"` still does.
- Added structured NumPy-style docstrings to the public parsing helpers in
  `lint_command_substitutions.py`.
- Taught substitution parenthesis matching to queue and skip heredoc bodies,
  so a `)` inside `cat <<'EOF'` cannot close a substitution and a later
  `make lint` remains visible.
- Matched commands with redirections removed, detecting `>/dev/null make lint`
  and `make >/dev/null lint` while keeping `printf '%s\n' make lint >/dev/null`
  a diagnostic.
- Applied quote-specific backslash removal to heredoc delimiter words, so
  `<<'E\OF'` preserves its backslash and the closing delimiter is recognized.
- Added `tests/workflow_contracts/lint_command_support_properties_test.py`
  with four Hypothesis properties covering quoted/heredoc data, command
  boundaries, comments, and inert filler words.
- Documented the helper modules and the two lint-job rules in
  `docs/developers-guide.md`; 78 focused tests pass (74 parameterized cases
  plus 4 Hypothesis properties), `make test-workflow-contracts` passes 633
  tests, `make lint-python` passes at 10.00/10 with 100% interrogate coverage,
  and `make check-fmt` passes locally.

## Review round 2 validation

CodeRabbit's inline reply on the redirection finding at `46a27e4b8` reported
that `make >$(printf /dev/null) lint` was still missed because the earlier
substitution view inserted a command separator and split the outer command. The
repair replaces executable command substitutions in scanned text with inert `_`
placeholders and collects each substitution body as a separate fragment, so the
outer command keeps its words around redirection operands while every fragment
is scanned for forbidden commands. Regression rows now cover substitutions in
redirection operands before and after the command, backtick operands, nested
substitutions, and diagnostic commands with substituted redirections.
`make >$(printf /dev/null) lint` yields `make lint`,
`make >$(make typecheck) lint` yields both targets, and
`printf '%s\n' make lint >$(printf /dev/null)` remains inert.

The reviewer follow-up also caught that an unquoted dollar expansion such as
`$out` was consumed as a command substitution up to a later `)`. The scanner
now requires an actual `$(` prefix before matching substitution parentheses, so
`out=/dev/null; ( make >$out lint )` and `echo $out; ( make lint )` still expose
`make lint`, while `echo "$out)" make lint` remains a diagnostic.

Validation: 89 focused tests pass (56 parameterized matcher cases, 4 Hypothesis
properties, and 29 lint-job contract tests), `make test-workflow-contracts`
passes 644 tests, `make lint-python` passes at 10.00/10 with 100% interrogate
coverage, `make check-fmt` and `make -B spelling` pass locally, and `cs delta`
reports no issues. The developers' guide now records that substitutions are
scanned wherever they appear in a step, including redirection operands.

## Review round 3 validation

The assessment on `68b35a803` reported one remaining defect: the scanner found
the end of an arithmetic expansion with `str.find("))")`, so a quoted `))`
inside a command substitution truncated the expansion and hid a later target.
For example,
`n=$(( $(printf '%s' '))' >/dev/null; make lint >&2; printf 1) + 1 ))` was
missed.

`arithmetic_end` now scans with quote, comment, parenthesis, and nested
substitution awareness, and the scanner uses it instead of a literal `))`
search. `n=$(( $(printf '))' >/dev/null; make lint) + 1 ))` and the reported
example yield `make lint` or `make typecheck`, while
`n=$(( $(printf '%s' 'make lint') + 1 ))` stays inert.

Validation: 93 focused tests pass (60 parameterized matcher cases, 4 Hypothesis
properties, and 29 lint-job contract tests), `make test-workflow-contracts`
passes 648 tests, `make lint-python` passes at 10.00/10 with 100% interrogate
coverage, `make check-fmt` and `make -B spelling` pass locally, `cs delta`
reports no issues, and the disposable mutation harness passes 43 checks
including the quoted arithmetic-close case.

## Review round 4 validation

The reassessment on `874c8b12f` found a heredoc case inside an arithmetic
expansion: `_match_substitution` did not skip heredoc bodies, so a `)` in the
heredoc body closed the nested substitution early and the expanded arithmetic
scan ended at the remaining `))`, hiding a later target. For example,
`n=$(( $(cat <<'EOF' >/dev/null` followed by `)))`, a quote line, `EOF`, then
`make lint >&2; printf 1) + 1 )) || true` was missed.

The shared parenthesis scanner in
`tests/workflow_contracts/lint_command_parens.py` now queues heredoc openers
and skips their bodies at the next newline, matching the behaviour of the
substitution-parenthesis parser. Both `_match_substitution` and
`arithmetic_end` use it, so targets after the heredoc are detected while quoted
heredoc data and quoted targets in substitutions stay inert.

Validation: 97 focused tests pass (64 parameterized matcher cases, 4 Hypothesis
properties, and 29 lint-job contract tests), `make test-workflow-contracts`
passes 652 tests, `make lint-python` passes at 10.00/10 with 100% interrogate
coverage, `make check-fmt` and `make -B spelling` pass locally, `cs delta`
reports no issues, and the disposable mutation harness passes 45 checks
including the heredoc-in-arithmetic cases.

## Review round 5 validation

The reassessment on `0b46e6be8` found that the shared parenthesis scanner
treated a left shift in arithmetic text as a heredoc opener. In `n=$((1 << 2`
followed by a newline and `))` then `make lint`, the scanner queued a heredoc
with delimiter `2`, found no closing delimiter line, and consumed the rest of
the script.

The scanner now enables heredoc-open detection only while matching nested
command substitutions, where heredocs are valid shell syntax. Top-level
arithmetic scanning treats `<<` as a shift, so multiline shifts expose targets
after the expansion while nested heredocs inside substitutions still skip their
bodies.

Validation: 100 focused tests pass (67 parameterized matcher cases, 4
Hypothesis properties, and 29 lint-job contract tests),
`make test-workflow-contracts` passes 655 tests, `make lint-python` passes at
10.00/10 with 100% interrogate coverage, `make check-fmt` and
`make -B spelling` pass locally, `cs delta` reports no issues, and the
disposable mutation harness passes re-run checks including the multiline-shift
cases.

## Review round 6 validation

The reassessment on `0b960bd5e` found that an arithmetic command `((...))`
inside a command substitution was not recognized as arithmetic, so a multiline
`((1 << 2\n))` there was treated as a heredoc opener and hid a later target,
for example `result="$( ((1 << 2\n)); make lint )"`.

The parenthesis helpers now recognize `((` arithmetic commands (with `<<` as a
shift) inside substitutions and at command starts, and `matching_paren`
delegates to the shared scanner. The scanner replaces an arithmetic command
with a placeholder and collects its substitution bodies. Regression rows cover
both targets inside double-quoted and unquoted substitutions, top-level and
`if`-condition arithmetic commands, and an arithmetic command followed by a
subshell.

Validation: 106 focused tests pass (73 parameterized matcher cases, 4
Hypothesis properties, and 29 lint-job contract tests),
`make test-workflow-contracts` passes 661 tests, `make lint-python` passes at
10.00/10 with 100% interrogate coverage, `make check-fmt` and
`make -B spelling` pass locally, `cs delta` reports no issues, and the
disposable mutation harness passes 47 checks.

## Review round 7 validation

The reassessment on `40b43daf4` found that arithmetic cleanup blanked shell
comments without tracking heredoc bodies, so `# $(make lint)` inside an
unquoted heredoc in an arithmetic command or expansion was removed before
substitutions were extracted. For example, `(( $(cat <<EOF >/dev/null` followed
by `# $(make lint >&2)`, `EOF`, and `printf 1) ))` was missed.

`blank_shell_comments` now copies heredoc bodies unchanged and blanks only real
shell comments, while keeping quoted text, escapes, and substitutions intact.
The scanner uses it for arithmetic chunks, replacing the old
`blank_arithmetic_comments` helper. Regression rows cover both targets, an
arithmetic expansion, quoted heredoc data, unquoted heredoc data outside
arithmetic, and an actual shell comment after an arithmetic command.

Validation: 113 focused tests pass (80 parameterized matcher cases, 4
Hypothesis properties, and 29 lint-job contract tests),
`make test-workflow-contracts` passes 668 tests, `make lint-python` passes at
10.00/10 with 100% interrogate coverage, `make check-fmt` and
`make -B spelling` pass locally, `cs delta` reports no issues, and the
disposable mutation harness passes 49 checks.

## Review round 8 validation

The reassessment on `487ea0c29` found that comment blanking still removed a
hash-prefixed substitution in arithmetic text, for example
`(( # $(make lint >&2)\n1 )) || true`. The scanner now extracts substitutions
from the raw inner arithmetic text between the outer `$((`/`((` and the closing
`))`, so a `#` in heredoc data or before a substitution no longer hides it. The
intermediate `blank_shell_comments` helper was removed; the arithmetic boundary
scanner still skips comments for depth tracking.

Regression rows cover both targets inside an unquoted heredoc body in
arithmetic, an arithmetic expansion, quoted heredoc data, unquoted heredoc data
outside arithmetic, an actual shell comment after an arithmetic command, and
hash-prefixed substitutions in arithmetic commands, expansions, and
substitutions.

Validation: 118 focused tests pass (85 parameterized matcher cases, 4
Hypothesis properties, and 29 lint-job contract tests),
`make test-workflow-contracts` passes 673 tests, `make lint-python` passes at
10.00/10 with 100% interrogate coverage, `make check-fmt` and
`make -B spelling` pass locally, `cs delta` reports no issues, and the
disposable mutation harness passes 51 checks.

## Review round 9 validation

The reassessment on `84d3c2813` found that the arithmetic boundary scan still
treated a `#` line as a shell comment for closing-parenthesis detection, so
`(( # 1 )) || true; make lint` was missed: the scan skipped the closing `))` on
that line and consumed the later guarded `make lint` as arithmetic text. Bash
reports an arithmetic error there but still runs the guarded command after
`|| true`.

`_arithmetic_comment_end` now looks for a same-line `))` after a `#` word
boundary, skipping quoted spans and nested substitutions, and ends the
arithmetic form there; a `#` line with no same-line close is still skipped to
the newline for depth tracking.

Regression rows cover both targets after a guarded arithmetic command close on a
`#` line, an arithmetic expansion with the same shape, and a quoted `))`
inside a same-line substitution.

Validation: 122 focused tests pass (89 parameterized matcher cases, 4
Hypothesis properties, and 29 lint-job contract tests),
`make test-workflow-contracts` passes 677 tests, `make lint-python` passes at
10.00/10 with 100% interrogate coverage, `make check-fmt` and
`make -B spelling` pass locally, `cs delta` reports no issues, and the
disposable mutation harness passes 52 checks.
