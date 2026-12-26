# Ownership mutation checks

Run from the checkout root with the shared native compiler. Select the functions
that changed, or pass their repository-relative paths with one `--changed` per
path. A file selects its registered edits once. Use `--list` to see the selection.

```bash
export HIRSEL="$HOME/.cache/hirsel/self-host/hirsel"
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel"
mkdir -p target
"$HIRSEL" run tools/ci/exec_policy --offline --grant Stdout --grant Stderr -- mutants \
  "image=$(readlink -f "$HIRSEL")" "home=$HOME" "cache=$HIRSEL_CACHE_DIR" "repo=$PWD" \
  > target/mk1-exec.hdata
"$HIRSEL" run tools/ci/cli --grant Stdout --grant Stderr --grant Tasks \
  --grant "Exec=target/mk1-exec.hdata hirsel" --dir . -- mutants --target ownership \
  --remote --timeout 300 --changed set_prov --changed join_partial_prov
```

Omit `--remote` on a build host to execute there. To include the swap and call
aliasing rules, use `--changed compiler/hirsel-code-admission/partial_loans.hirsel`
and `--changed compiler/hirsel-code-admission/core_facts.hirsel`. The command runs
one exact native probe on a temporary copy of the compiler workspace, then on
one edited rule at a time. The probe decodes the witness bodies and calls
`check_core`. Expected verdicts stay in the runner.

- `set_prov` removes the partial-source recovery added in `c5118c59c7b`.
  In `fb_joined_partial_body([0, 0, 1], true)` the anchored root arrives before
  the partial root. Losing that information permits the nested write through
  the Cell. The inline sibling still fails the shared-storage check.
- `join_partial_prov` refuses identical direct roots with an empty field path.
  The legal Cell write for `[1, 1, 1]` now loses provenance at v5. The inline
  sibling already exceeded its loan ceiling.
- `origin_anchored_for` compares only path lengths when checking a swapped view.
  `check_access_overlap` ignores overlapping call arguments. Disjoint fields and
  the same case-field read before and after a move serve as controls.

A detection requires the entire expected transcript, including exact
`InvalidCoreIr` reasons, and at least one acceptance change. A different reason
alone contributes zero flips. An unchanged transcript survives. Use `--enforce`
to exit 1 on survivors. Missing or ambiguous edits, build errors, crashes,
timeouts, cached or missing results and unexpected verdicts make the run
inconclusive and exit 2.
