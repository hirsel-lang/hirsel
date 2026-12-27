# law_board

Runs each tested `core/programs` member through `hirsel test --all --rerun` and publishes the
red labels and the count of members that completed a body. A red `law:<definition>` records the test
outcome. The separate `law:<definition>:evidence` label records missing evidence and cannot
be waived by the tier's known-red list. A passing test keeps its PROG-4 outcome even when
the board reports an evidence loss.

`evidence.hirsel` declares required positive model closures and coverage labels by workspace
member and exact definition. A single fresh observation must contain each required count
as a positive integer. Missing tests, unobserved runs, cached results and depth cuts cannot
supply that evidence. Expected counterexamples and per-seed probes have different obligations.
Update the declarations alongside any change to a required model or coverage label.

For each tested member the board compares the `@test` functions in its sources with the
definitions from `hirsel test --all --list`. The manifest supplies each file's module name.
The board prints names missing on either side and adds `law:<package>:inventory`. An
`@test` in a file that no manifest lists is red as `law:<package>/<file>/<name>`. Nested
packages own their own files. The listed laws still run.

Every listed definition must execute exactly once in a native test. Missing packages, empty
or incomplete discovery, duplicates, ignored tests and cached bodies fail the gate. The tiers
runner cannot waive `law:<package>:inventory`, lost evidence or an empty part.

Linux CI passes a NUL-delimited list from `git diff --no-renames --name-only -z` to
`--changed FILE`. Changes under `core/std` and `core/core` also select their vector or
standard-library consumers. A changed package also selects every member that imports it by
`Path`, directly, from its tests or through other libraries. Files that only the changed
package's own tests compile select no importers. With `--changed`, every `--part` computes that
same selection before dividing the work. Fleet and platform each take two batches, Runner
and Store four each. Batches take every nth sorted definition and the first also runs
refusal cases. Parts with no assignment report that fact. Nightly uses `--scope libraries` for hosts,
tools, SDK, standard library and vector packages. Both runs stage private copies of
`core/net_client` and `core/hosts/prof_image` under `$work/isolated/core/` at the same
relative paths.
The SDK recordings law runs separately with its named fixture and declared root limit.

While members run, the labels file ends in `law:board:infra`, so a board cut off part way is red
and keeps the reds it has already found. When it finishes, the file holds only the members' reds.
The exit is 1 if any label remains.

`hirsel run` reaches the CLI only through `std.exec`, using the `hirsel` profile from a policy
written for each job. A served run only takes relative `--dir` grants, so each member's TMPDIR
parent and all output paths must be inside the checkout.
Run it from the checkout root (linux-full's "Run the part's workspace members' laws" step):

```bash
work=target/law-board
mkdir -p "$work"
image=$(realpath "$HIRSEL_BIN")
mkdir -p "$work/scratch"
scratch="$PWD/$work/scratch"
printf 'exec_v1.Policy(profiles: [("hirsel", Profile(image: "%s", argv0: "hirsel", args: [[Rest]], env: [("PATH", Fixed("%s")), ("HOME", Fixed("%s")), ("HIRSEL_MAX_JOBS", Fixed("2")), ("TMPDIR", Caller)], dirs: [("repo", "%s")])),])\n' \
  "$image" "$PATH" "$HOME" "$PWD" > "$work/exec.hdata"
"$HIRSEL_BIN" run core/tools/law_board --offline --grant Stdout --grant Stderr \
  --grant "Exec=$work/exec.hdata hirsel" --dir . --dir "$work/scratch" -- \
  --root "$PWD" --scratch "$scratch" --logs "$work/logs" --test-cache target/law-board-cache \
  --labels "$work/labels.json" --part "$PART/8" --bodies "$work/bodies.json"
```

Set `PART` to the matrix part, and upload `target/law-board/labels.json` and
`target/law-board/bodies.json`. `--packages M,M..` limits the run to the named members before
`--part` applies; it is for debugging.

## Language cases and documented examples

With the same policy, `--scope corpus` checks, builds and runs every `// expect:` line in
`core/front/cases` and every program in `docs/`, then compares the outcome of each line with the
ledger `core/front/cases.txt`. This is the manual command; Linux CI runs it as `front-corpus`:

```bash
"$HIRSEL_BIN" run core/tools/law_board --offline --grant Stdout --grant Stderr \
  --grant "Exec=$work/exec.hdata hirsel" --dir . --dir "$work/scratch" -- \
  --root "$PWD" --scratch "$scratch" --logs "$work/logs" --scope corpus --width 8
```

`--width N` limits concurrent corpus launches and defaults to 8.

Every corpus child reports its process-group peak RSS through `std.process.wait_with_usage`. The
board refuses a corpus result above the 12 GiB ceiling with the program path and measured bytes,
MiB and GiB before the runner can reach its 16 GiB memory limit. The current
`core/front/runtime/straight-line-calls-10000.hirsel` baseline is about 8.6 GiB.

Any difference is red as `law:local/front_cases@1:inventory` and is printed with its case. The run
writes the ledger it saw to `cases.txt` in the log directory.
[The corpus README](../../front/README.md) describes the ledger.

## Seeded runs

`--seeds N --seed-base K` runs every law of the seeded packages in `seeds.hirsel` under
`hirsel test --sim` at N seeds from K. The VOPR workflow passes seeds that depend on its run number. Each law
owes one fresh body per seed. A canary law that must fail at odd seeds shows that the seed reaches
the program. Laws that need a live `Dir`, `Net` or `Random` grant have no seeded form and are
printed as `no native seed`. To replay a red, pass its seed as K with `--seeds 2` so both canary outcomes run.

The laws run with `hirsel test core/tools/law_board --all`.
