# Coverage

`hirsel test --all --coverage` runs the selected tests and reports which functions and branches
they reached. `hirsel coverage` merges and compares saved reports without running anything.

Coverage shows where to look. It never changes the exit status of `hirsel test`.

## Run it

Take a package with this file, `grades.hirsel`:

```hirsel
fn grade(score: u64) -> String {
    if score >= 90 {
        "high"
    } else {
        "low"
    }
}

fn spare(n: u64) -> u64 {
    if n == 0 {
        1
    } else {
        n
    }
}

@test
fn high() {
    assert(grade(95) == "high")
}
```

```sh
hirsel test --all --coverage
```

```text
pass executed local/app@1/grades/high (2.072 ms)  coverage 2 fn, 1 arms
test result: 1 passed, 0 failed, 0 timed out, 0 cached, 0 not run
coverage: functions 2/3, arms 1/4
  grades.hirsel:2:8 local/app@1/grades/grade@37-48.0:no other arm taken
  grades.hirsel:9:4 local/app@1/grades/spare#e never entered
  grades.hirsel:10:8 local/app@1/grades/spare@30-36.0:no function not entered
  grades.hirsel:10:8 local/app@1/grades/spare@30-36.0:yes function not entered
  grades.hirsel  functions 2/3, arms 1/4
  local/app@1/grades/high  coverage 2 fn, 1 arms, 3 only
```

These options add to the run. Each one turns coverage on by itself.

| Option | Does |
|---|---|
| `--coverage-out FILE` | saves the report as a profile. FILE must be inside the working directory |
| `--coverage-base FILE` | adds a [comparison](#compare-two-runs) with an earlier profile |
| `--coverage-targets FILE` | lists only the unreached sites on the source lines in FILE |
| `--coverage-runs` | keeps one row for each run in the profile |

If one of these files can't be read or written, the command says so on stderr. The results and
the exit status stay the same.

`--coverage` works with the options that select tests, and with `--workspace`, `--release`,
`--sim`, `--laws`, `--json` and `--watch`. Every selected test runs: coverage neither uses nor
records cached passes.

Coverage runs locally unless you ask for `--remote`. For example, to run the tests on the
pool and save the profile in the current directory:

```sh
hirsel test --remote --coverage-runs --coverage-out run.json
```

The worker returns the profile with the test results. Your machine writes the file and reads
any `--coverage-base` and `--coverage-targets` files. If the profile is missing or the compressed
report exceeds the pool's reply limit, the command fails and says why.

A targets file has one JSON object on each line. Lines count from 1 and both ends are included. A
`file` without a `/` matches that file name in any directory.

```json
{"file": "grades.hirsel", "begin_line": 9, "end_line": 15}
```

## What counts

A **site** is a place that a test can reach. There are two kinds:

- **Function.** Reached when the function starts.
- **Arm.** Each decision below has an arm `yes` and an arm `no`. An arm is reached when the
  decision goes that way.

| Decision | `yes` | `no` |
|---|---|---|
| the condition of `if`, `else if` or `while` | it is true | it is false |
| `for` | there is an item to run the body with | there is none, or no more |
| `for` over an inclusive range (`a ..= b`), decision `.0` | the range has an item | the range is empty |
| `for` over an inclusive range, decision `.1`, after each turn | that was the last item | another item follows |
| `?` on a `Result` | it is `Error`, so the function returns | it is `Ok` |
| `?` on an `Option` | it is `None`, so the function returns | it is `Some` |

Each refutable pattern in a match, including each alternative and the patterns in `if let` and
`while let`, has a pair of arms. `yes` means the pattern matched. A guard has its own pair, as
does each operand of `&&` and `||`. For these expressions `yes` means true and `no` means false.
A skipped operand, guard or alternative reaches neither arm. For `?=>`, `yes` means the error
mapping ran and `no` means the value passed through.

The arms inside a closure count for the function that holds it.

The totals cover the package under test:

- Every function with a body counts, called or not. A test function counts only when it is
  selected.
- A generic function counts only when a selected test uses it. All its instances are one function.
- Dependencies never count, and neither do `core` and `std`. With `--workspace`, each member
  tested counts.

To see what the `std.prop` tests reach in std's own modules, run this in the toolchain
repository, where the package `core` holds those modules as source:

```sh
hirsel test core --all --coverage --filter /prop/ \
  --grant Tasks --grant Clock --grant Random --grant Env
```

## Read the report

**Test rows** end with the functions and arms that the run reached.

**The summary** gives sites reached and sites in total: `functions 2/3, arms 1/4`.

**Unreached sites** follow, each with its position, its key and one of four states:

| State | Means |
|---|---|
| `never entered` | no test called the function |
| `function not entered` | the arm belongs to a function that no test called |
| `decision not reached` | the function ran, but no test evaluated this decision |
| `other arm taken` | tests evaluated the decision and always went the other way |

A function's key is `PATH#e`. An arm's key is `PATH@START-END.N:yes` or `:no`. `START` and `END`
are the byte offsets of the decision from the function's name, so an edit elsewhere in the file
doesn't change the key. `N` is 0 for an ordinary decision, 1 for the second decision of an inclusive
range, and 1 and 2 for the left and right operands of a short-circuit expression.

**File totals** count functions and arms in each file. With multiple packages the file name includes the package path.

**Test totals** come last, over all runs of each test. `3 only` is the number of sites that no other
test in the report reached. It includes the test function itself.

**`coverage unobserved`** on a test row means that the run's coverage was lost, so the report leaves
that run out. Its verdict stands. This happens when the test's output and coverage records
together pass 64 MiB, and the row then says so.

## What is refused

The command refuses these with a message and gives no report:

- `--failed`, `--fail-each`, `--fixture`, `--link-only`, `--metrics` or `--replay` with
  `--coverage`;
- a `--target` other than the host;
- a test that takes `Exec` or links foreign code.

## Compare two runs

Save a profile, change something, and compare:

```sh
hirsel test --all --coverage-out before.json
hirsel test --all --coverage-base before.json
```

If the first run had only the test `high`, and the second also has a test `low`, the report ends
with:

```text
coverage: 3 -> 5 sites
selection differs
+ local/app@1/grades/grade@37-48.0:no
+ local/app@1/grades/low#e
```

`+` marks a site that only the new run reached, and `-` one that only the old run reached.
`selection differs` means that the two runs had different tests or seeds. A function whose source
changed is listed as `changed PATH`, and its sites are left out of the comparison.

To check a change to a random generator, compare on the same seeds and then on fresh ones.
`--seeds N` runs seeds 0 to N-1, and `--seed-base K` starts at K instead:

```sh
hirsel test --all --sim --seeds 32 --coverage-out fixed.json
hirsel test --all --sim --seeds 32 --seed-base 1000 --coverage-out fresh.json
```

A `std.prop` property draws its data from `Config.seed`, which these options don't set. The test
must read its seed with `std.sim.world.test_seed` and store it there
([prop](../core/std/api/prop.md#sim-seeds)).

In the toolchain repository, [simulation campaigns](../tools/sim-campaign.md) run seeded tests on fresh
seeds and keep their coverage.

## Work with saved profiles

| Command | Does |
|---|---|
| `hirsel coverage merge INPUT... [-o FILE]` | adds the profiles together and prints the report |
| `hirsel coverage diff BASE NEW` | compares two profiles, as `--coverage-base` does |
| `hirsel coverage diff PROFILE --test DEFINITION` | compares one test with all the others. `+` marks a site that only the others reached, and `-` one that only this test reached |

All three take `--json`. `merge` also takes `--base FILE` and `--targets FILE`, which work like
`--coverage-base` and `--coverage-targets`.

Each merge input can be a file, a directory or `@LIST`. A directory contributes its regular
files in name order, without descending into subdirectories. LIST is a UTF-8 file with one
profile path per line. Relative paths start at the working directory. Blank lines are skipped.
A refused profile is named in the error.

`merge` refuses profiles that:

- hold the same run twice, meaning the same test at the same seed;
- come from different sources of one function;
- were built for different targets, or one with `--release` and one without.

These commands exit 0 when they report, 1 when they refuse an input and 2 on a usage error.

## Read the JSON

A profile is one JSON document. `--coverage-out` and `hirsel coverage merge -o` write it,
`hirsel coverage merge --json` prints it, and `hirsel test --all --coverage --json` has it as
`result.coverage`.

| Field | Holds |
|---|---|
| `hirsel_coverage` | the format version, 5. Other versions are refused, so save an older profile again |
| `builds`, `scope` | the target and whether it was a release build; the packages that count |
| `selection` | the number of tests and runs, and a digest of their names and seeds |
| `runs`, `failed_runs`, `unobserved_runs` | how many runs were counted, how many of those failed, and how many were lost |
| `totals` | `reached` and `total` for `functions` and `arms` |
| `files` | each file with its own function and arm totals |
| `functions` | each function's position, `src` (a digest of its source), `referenced` and `entered_runs` |
| `unreferenced` | functions outside the selected tests' call graph, with their positions |
| `sites` | each site's key, position, `passed_runs`, `failed_runs` and `reached_by` (test definitions and builds, with the exact seeds when run rows are kept) |
| `uncovered` | the unreached sites with their `state`, and `"target": true` when a targets file selected them |
| `tests` | each test's seeds, as inclusive ranges with `null` for a run without a seed, its run counts and `reached` |
| `run_rows` | with `--coverage-runs`, each run's test, seed, verdict and `reached` |
| `diff` | with a base, the counts before and after, the keys `gained` and `lost`, and `changed_functions` |

Positions count lines and columns from 1. `reached` is a base64 bitset over `sites`: site `i` is
bit `i % 8` of byte `i / 8`, lowest bit first.

In `hirsel test --json`, each row of `result.tests` has its own
`"coverage": {"functions": 2, "arms": 1, "only": 3}`, or `null` for an unobserved run.
