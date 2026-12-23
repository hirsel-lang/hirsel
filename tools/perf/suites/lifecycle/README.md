# Helper program lifecycle

[lifecycle](main.hirsel) starts helpers through `std.exec.exchange`. The four
`worker.lifecycle` cases of [plan.json](plan.json) are for
[`hirsel-perf bracket`](../../README.md#comparing-variants-with-a-parent).

| Case | Work |
| --- | --- |
| `empty` | 40 times, start a helper that reads nothing, then exchange nothing with another |
| `echo` | One helper sends 25 MiB of binary input back |
| `convert` | 25 conversions of 1 MiB each, 4 at a time |
| `timeouts` | 20 helpers that never answer and have a child of their own, each with a 50 ms deadline |

Prepare `DIR` below the ledger's data directory, once per arm for the build:

```sh
arm=DIR/bundle/arms/parent
mkdir -p "$arm" DIR/bundle/inputs/portable
(cd tools/perf && hirsel build suites/lifecycle --release --frozen --json \
  --grant Args --grant Stdin --grant Stdout --grant Stderr --grant Clock --grant Tasks \
  --grant Dir=/proc/self/fd --grant 'Exec=portable/exec.policy shell' \
  -o "$arm/lifecycle") > "$arm/lifecycle.json"
cp tools/perf/portable/exec.policy DIR/bundle/inputs/portable/
perl -e 'binmode STDOUT; for my $r (0..99) { print pack("C*",
  map { ($_*$_ >> 7 ^ $_ + $r) & 255 } 0..262143) }' > DIR/bundle/inputs/body
sed "s/PARENT/$parent/; s/CHANGE/$change/" tools/perf/suites/lifecycle/plan.json > DIR/plan.json
```

`-o` and the redirection need `DIR` as an absolute path. The digests in the plan
are those of the input for `echo`, of Perl's `tr/a-z/A-Z/` over it for `convert`,
and of the lines `40 empty` and `20 stopped`. Use the same build in both arms to
see the host's noise.

The report compares the time of the whole run and the peak memory of the program with
its helpers. The bracket also refuses a helper that outlives the program.
The `work` rows of `raw.tsv` hold what each run measured inside. Times are in nanoseconds,
as the median and the maximum:

| Figure | Meaning |
| --- | --- |
| `create_ns`, `exit_ns` | Until the helper has started, and from then until its exit is seen |
| `exchange_ns` | One whole exchange |
| `queue_ns` | From the arrival of all conversions until one of them starts |
| `active_max` | Conversions running at once |
| `drain_ns` | From the last start to the last result, or from a deadline until the call returns |
| `handles_before`, `handles_max`, `handles_after` | Open descriptors of the program |
