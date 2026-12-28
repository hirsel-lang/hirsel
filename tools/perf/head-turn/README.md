# Ordered Head turns

Build the runner test entry once per revision. It uses the checkout's runner
and Store through the same cross-worker ingress as the turn law. To measure a
revision before this workload existed, include the identical test source and
its test manifest entry in both builds.

```bash
"$HIRSEL" test core/programs/runner --package-store core/vendor --frozen \
    --release --entry runner@1/runner/ordered_turn_main --dir . \
    --grant Args --grant Clock --grant Random --grant Tasks --grant Telemetry \
    --grant Stdout --set build.root_limit=536870912 -o "$RUN/$arm"
```

The `send-once` and `recovered` rows run one blind `put` per call. Their
`-transfer` modes move an amount between two rows, with two typed reads and two
writes per call, and their `-transfer-journal` modes do so with the Directory
journal.

Build the Store's transfer entry for
two typed reads and two writes per call without the runner. It takes the modes
`transfer` (resident) and `transfer-journal` (Directory journal), so their
difference is the journal's cost per call.

```bash
"$HIRSEL" test core/programs/store --package-store core/vendor --frozen \
    --release --entry store@1/store/turn_transfer_main --dir . \
    --grant Args --grant Clock --grant Random --grant Tasks \
    --grant Stdout --set build.root_limit=1610612736 -o "$RUN/$arm-transfer"
```

Each row in `cases` supplies the mode, calls per turn and turn count. The
single-call rows show what each turn costs before calls share it. Set `CPU` to an
idle physical core and `RUN` to an absolute scratch directory with the images
named A, B, A-transfer and B-transfer. Run from the checkout root.

```bash
set -euo pipefail
while read -r mode width rounds; do
    for block in {1..5}; do
        i=0
        for arm in A B B A; do
            i=$((i + 1))
            row="$RUN/$mode.$width.$block.$i.$arm"
            image="$RUN/$arm"
            case $mode in transfer*) image="$image-transfer" ;; esac
            taskset -c "$CPU" perf stat -x, -e instructions:u,cycles:u -o "$row.perf" \
                /usr/bin/time -f %M -o "$row.kib" "$image" "$mode" "$width" "$rounds" \
                > "$row.out"
        done
    done
done < tools/perf/head-turn/cases
```

`head_ns` sums only writer-turn execution, including Store batch close.
Divide by `calls` for nanoseconds per call. Counters and peak RSS cover the
process, including input construction and checks. Each write replaces one row.
The driver checks every versioned reply and issue before advancing the cursor,
then checks the final row and version. A failed check exits without a timing row.

Runs of one row at two turn counts share their setup: the difference in
`instructions:u` over the difference in calls is the cost of one call.

Runner rows without `-journal` measure resident Store CPU work. The runner law
`ordered_writer_turn_matches_single_call_prefixes` separately exercises the
Directory journal, crash recovery and retained replies at each prefix.
