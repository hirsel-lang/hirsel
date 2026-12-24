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
  evidence race explore shell repro reduction starvation laws \
  coverage_seeds coverage_laws coverage_runs coverage_targets corpus rebind fixture groups entry timeouts doc
```

Name one or more checks. Each needs a fresh work directory if it is run twice.

Nightly runs these:

| check | proves |
|---|---|
| `evidence` | A test keeps its verdict and simulation record alone, grouped and at one seed. A missing record never passes. A missing grant is refused before execution. |
| `race` | Sixteen uniform seeds find both orders of a race, and the printed command repeats the failure and its record. |
| `explore` | A search visits schedules by deviation count, stops at its bounds and replays the first failure. A failed run it cannot write a schedule for keeps its own cause. Schedules around a blocked task close. Channel waits, sleeps and `task.next` resume at the earliest deadline, and cancellation wakes them. |
| `shell` | A simulated selection publishes a record when no test takes `Tasks`. |
| `repro` | The printed command of a plain `--sim` run repeats its verdict and record. |
| `reduction` | A failing schedule gets a verified replay token, shorter unless `--no-sim-minimize`. One too long for a token keeps its failure and the other runs. |
| `starvation` | `--sim-fail-on-starvation` keeps the verdict of a run that ran everything, also when it drops or cancels its children. |
| `laws` | `--laws` reports the entry point and bounds of a property that changes its configuration, including one that takes `Tasks` and a corpus. |
| `coverage_seeds` | `--coverage` folds a seeded sweep and counts passed and failed runs at each site. |
| `coverage_laws` | `--laws` and `--coverage` each report the same rows alone and together, coverage keeps the test's own output, and a loop of five million steps stays observed. |
| `coverage_runs` | `--coverage-runs` keeps one row per run and changes no total. `?` reaches `yes` when it returns early, on an `Option` and on a `Result`. |
| `coverage_targets` | `--coverage-targets` narrows the uncovered list to the given lines. |
| `corpus` | A saved failure is replayed before a fresh search, a changed failure is told apart, and a stale case is retired. |
| `rebind` | `--rebind-dir` moves one directory grant for one exact test or for a program run, keeps its rights and the other bindings, reuses no cached run and prints a receipt. |
| `fixture` | `--fixture` binds only the parameter it names, read-only, wherever that parameter stands. Every other `Dir` keeps its own grant and still needs its approval. |
| `groups` | A test with a `group` is left out of an ordinary run, which needs none of its grants and names it. `--group` and `--exact` each run it and still ask for its grants. An unknown group is refused, and one workspace member is enough to have the group. |
| `entry` | `--entry DEF -o FILE` builds one entry's binary from a package that lists refused sources, and refuses an entry that does not exist. |
| `timeouts` | Command and compile limits stop with status 71 and name the limit. A running test spends no compile budget, a flag replaces the manifest's budget, a bad limit is refused, and a budget that runs out inside a large function names it. |
| `doc` | `--doc` runs each Hirsel fence of the production modules and no ordinary test, reaches the package through its public API, and names a failure at its source line. |

`corpus` and `rebind` need a `hirsel` built from `eb103fb190` or later. An older one exits 70 with
"test is not served by the Hirsel command line yet". `entry` and `timeouts` need one whose
`hirsel check --help` lists `--compile-timeout`. At `21809613c1` the other fifteen checks pass.

`starvation` cuts a run at its start to leave two ready Units unrun. That run already fails. A run
that exits 0 cannot starve: a parent waits for every child it drops or cancels
([CONC-8](../../../docs/spec/tasks.md)). The check runs dropped and cancelled children at four seeds
and requires that all of them ran and that the flag keeps each pass.
