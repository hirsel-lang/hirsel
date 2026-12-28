# Compiler and state-machine mutation checks

Run from the checkout root with the shared native compiler. Compiler targets
(`ownership`, `typecheck`, `coreir`, and `all`) run curated, anchor-checked
mutations against isolated temporary copies of `compiler/` and verify that real
laws kill every mutant.

```bash
export HIRSEL="$HOME/.cache/hirsel/self-host/hirsel"
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel"
mkdir -p target
"$HIRSEL" run tools/ci/exec_policy --offline --grant Stdout --grant Stderr -- mutants \
  "image=$(readlink -f "$HIRSEL")" "home=$HOME" "cache=$HIRSEL_CACHE_DIR" "repo=$PWD" \
  > target/mutants-exec.hdata
"$HIRSEL" run tools/ci/cli --grant Stdout --grant Stderr --grant Tasks \
  --grant "Exec=target/mutants-exec.hdata hirsel" --dir . -- mutants \
  --target typecheck --enforce
```

Use `--list` to inspect selected mutants without executing them. Pass one or
more `--changed` / `--changed-file` flags (rule name, function name, or
repository-relative path) to diff-scope `--target ownership|typecheck|coreir|all`;
omitting `--changed` runs every registered mutant in the chosen target(s).

## Compiler targets

### `ownership` (`compiler/hirsel-code-admission`)

Runs the native `ownership_probe` on a temporary copy of `compiler/`, checking
the full expected verdict transcript (including exact `InvalidCoreIr` reasons)
and at least one acceptance flip per rule:

- `set_prov` (`partial_loans.hirsel`): removes partial-source recovery.
- `join_partial_prov` (`partial_loans.hirsel`): refuses to join direct origins of one parameter when the first has an empty field path.
- `origin_anchored_for` (`partial_loans.hirsel`): compares only path lengths for swapped views.
- `check_access_overlap` (`core_facts.hirsel`): ignores overlapping call arguments.

### `typecheck` (`compiler/hirsel-compiler`)

- `match_exhaustiveness_skip` (`patterns.hirsel`, `match_expr`): skips match exhaustiveness refusal.
- `noalloc_allocation_bypass` (`check.hirsel`, `no_alloc`): skips `LANG-8` allocation refusal inside `noalloc`.
- `waits_effect_bypass` (`check_call.hirsel`, `call_with`): skips `waits` effect propagation check on calls.
- `region_outlives_bypass` (`check_region.hirsel`, `check_outlives`): skips `MEM-6` region outlives checks.
- `mut_anchor_escape_bypass` (`check_block.hirsel`, `install_view`): skips `OWN-11` unanchored mutable-parameter view escape check.
- `authority_grant_bypass` (`check_authority.hirsel`, `judge_authority`): skips `CAP-1`/`CAP-10` ungranted capability refusal.

### `coreir` (`compiler/hirsel-compiler`)

- `ir_validate_inst_operands` (`ir.hirsel`, `validate`): skips CoreIR instruction operand/result/failure-target bounds validation.
- `ir_validate_edge_transfers` (`ir.hirsel`, `transfer`): skips CoreIR block-parameter arity checks on reachable CFG/cleanup edges.
- `forward_inst_equivalence` (`lower_validate.hirsel`, `check_inst`): skips CoreIR destination-forwarding instruction/type/origin agreement checks.
- `rewrite_unclaimed_inst` (`lower_rewrite.hirsel`, `check_rewrites`): skips rewrite verifier rejection of unclaimed instruction edits.
- `rewrite_unclaimed_flow` (`lower_rewrite.hirsel`, `check_rewrites`): skips rewrite verifier rejection of unclaimed control-flow changes.
- `clean_release_drop_check` (`lower_clean.hirsel`, `clean_type`): treats resource/finalizer drops as clean without failure-path checks.

### `all`

Selects across `ownership`, `typecheck`, and `coreir` (or diff-scopes across
only the catalogs matching `--changed` / `--changed-file`).

## Exit codes

- `0`: all selected mutants were killed (or `--enforce` was not passed and no run was inconclusive).
- `1`: `--enforce` was passed and at least one mutant survived.
- `2`: inconclusive or invalid run — anchor drift (missing/ambiguous snippet), build refusal (`Unviable`), crash, timeout, cached/missing result, compiler digest drift, or unknown target/selector.
