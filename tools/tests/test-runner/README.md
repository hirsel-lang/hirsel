# Installed test runner checks

This program runs an installed `hirsel test` on small packages, the way a consumer would. It
compares verdicts, simulation records, printed commands, stored failures and coverage rows.

Run from the checkout root:

```bash
set -eu
h=$(realpath "$HIRSEL_BIN")
mkdir -p target
work=$(mktemp -d target/test-runner.XXXXXXXX)
mkdir "$work/files"
printf 'exec_v1.Policy(profiles: [("hirsel", Profile(image: "%s", argv0: "hirsel", args: [[Rest]], env: [("PATH", Fixed("/usr/bin:/bin")), ("HOME", Fixed("%s")), ("HIRSEL_CACHE_DIR", Fixed("%s"))], dirs: [("work", "%s")]))])\n' \
  "$h" "$HOME" "${HIRSEL_CACHE_DIR:-$HOME/.cache/hirsel}" "$PWD/$work/files" > "$work/exec.hdata"
"$h" run tools/tests/test-runner --frozen --grant Tasks --grant Stderr \
  --grant "Exec=$work/exec.hdata hirsel" --dir . --dir "$work/files" -- "$PWD/$work/files" \
  evidence race shell repro reduction starvation laws
```

Name one or more checks. Each needs a fresh work directory if it is run twice.

Nightly runs these:

| check | proves |
|---|---|
| `evidence` | A test keeps its verdict and simulation record alone, grouped and at one seed. A missing record never passes. A missing grant is refused before execution. |
| `race` | Sixteen uniform seeds find both orders of a race, and the printed command repeats the failure and its record. |
| `shell` | A simulated selection publishes a record when no test takes `Tasks`. |
| `repro` | The printed command of a plain `--sim` run repeats its verdict and record. |
| `reduction` | A failing schedule gets a verified replay token, shorter unless `--no-sim-minimize`. |
| `starvation` | `--sim-fail-on-starvation` fails a run that leaves a ready Unit or task unrun. |
| `laws` | `--laws` reports the bounds of a property that changes its configuration. |

The installed command does not serve these yet. Move a check into the nightly step when it passes.

| check | waits for |
|---|---|
| `corpus` | `--property-corpus` |
| `rebind` | `--rebind-dir` |
| `coverage_seeds` | `--coverage` with `--sim --seeds` |
| `coverage_laws` | `--coverage` on a sampled property, alone and with `--laws` |
| `coverage_runs` | `--coverage-runs` |
| `coverage_targets` | `--coverage-targets` |

`starvation` cuts a run at its start to leave two ready Units unrun. That run already fails, so
the check does not cover a run that exits 0 and fails only for starvation.
