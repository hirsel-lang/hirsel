# QUIC codec first use

[The oracle log](oracle.txt) records both directions. The original and
re-encoded batch, three field transcripts and two refusal vectors agreed
byte for byte. All runs used the shared kit at
`6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1`. The two executable SHA-256s
were identical on the two physical i9-13900 hosts used for timing and
profiling.

* Hirsel `ef2b4904371e14954cf4e8341935c5c411922a659c49645f851ed93e1f96828d`
* ngtcp2 `bee27f19a1ce16abd9931e6848a7d24662bbdea59431bf7d6da3b7c9db43ab9f`

## Paired measurements on 2026-12-29

The [portable runner](portable.json) from
`b67c2accb3ff68cabe64544a7175cec0c5df7b7e` passed all eight engine
results. The workload digest describes the staged workload before the
results, final documentation and move of the C archive into `fixtures/`.
The final setup reproduced both image digests and all nine binary transcripts
and inputs. The [strict ABAB run](measurements.tsv)
used the same prepared binaries and inputs on bazelbox-03, Linux
7.0.0-22-generic, GCC 15.2.0 and perf 7.0.14. Both engines ran on CPU 4
in `hirsel_perf.slice`. All 40 ABAB windows had 100% user-event coverage
on cpu_core and zero runtime on cpu_atom. The runner requests cpu_core
events directly.

The table gives medians per operation over five strict pairs. The ratio
is the median of the five Hirsel/ngtcp2 instruction ratios.

| Operation | Hirsel instructions | ngtcp2 instructions | Ratio | Hirsel cycles | ngtcp2 cycles | Hirsel ns | ngtcp2 ns |
|---|---:|---:|---:|---:|---:|---:|---:|
| Header decode | 1,969.26 | 267.26 | 7.37× | 605.45 | 130.89 | 234.14 | 51.10 |
| Frame decode | 1,143.15 | 248.05 | 4.61× | 298.15 | 103.92 | 107.21 | 38.13 |
| Frame encode | 388.74 | 172.39 | 2.25× | 157.32 | 108.51 | 54.66 | 40.29 |
| Malformed rejection | 1,428.22 | 199.08 | 7.17× | 401.60 | 46.27 | 139.33 | 16.15 |

CPU 4 and its sibling 5 were 100% idle in the preceding second. CPU 5
accrued one user tick and four system ticks during the combined runs.
Other work on the host kept load1 between 19.57 and 20.22. The governor
was powersave with turbo on. Treat cycles and elapsed time as provisional.
For example, the portable header medians were 213.27 and 30.91 ns, while
instruction ratios agreed to two decimals across both runs. These are
codec comparisons on one host. They do not measure transport throughput.

The [new reduction](slopes.tsv) produced matching stdout for all 21
pairs, also checked against the literal-width control at each size.
The three-point slopes were 7.00 versus 5.00 instructions per iteration
and 2.24 versus 2.00 cycles. The existing reductions keep their original
measurements, with this consumer added to their origins.

## Profiles and compiler findings

The portable profile selected frame decode with 2,332 cycles samples and
2,142 instructions samples. [Longer independent profiles](profiles.tsv)
used `hirsel prof exec` and peer `perf record` on CPU 8 of bazelbox-05.
They include setup. The pass counts for headers, frame decode, frame
encode and refusals were 1,152, 512, 640 and 81,920. Operations and sums
matched for each pair. The table gives the top five self shares of sampled
periods. Peer sample totals use perf's rounded display. Throttling limited
Hirsel's sampled fractions. The profiler withheld the encode instruction
ranking at 72.2% coverage. These profiles locate work and supply no timings.

* Header reads spend 27.9% of sampled cycles in `bitpack.take_word`. At
  `cursor.hirsel:54`, counting the leading zeros of a zero byte and dividing
  by eight still emits a constant load, `lzcnt` and a shift. In the
  [reduction](../../../../mine/veins/x64-unfolded-byte-width/main.hirsel)
  the width is computed outside the loop, but every byte offset still
  multiplies by it. [The loop disassembly](width.txt) includes two controls.
  Replacing only `width::[u8]()` by `1` eliminates the multiply, as does GCC
  using `sizeof(uint8_t)`. The probe looks for the extra multiply inside
  the sampled rotation and offset loop. The reduction isolates the missed
  constant fold. Its ratio cannot be assigned to the whole header decoder.
* `next_frame` accounts for 11.0% of frame decode cycles. [The call at
  0x11adc](next-frame.txt) writes a result from `frame_body` (0x147e0)
  to stack storage. Three 16-byte moves and one 8-byte move copy its
  payload to `Ok(Some(frame))`. This is `call-result-copied-into-enum`.
* [Two further copies](copies.txt) match existing reductions.
  `bitpack.take_be` advances the cursor, yet copies all three words of
  its unchanged byte view back on return (`unchanged-view-copied-back`).
  Encoding spends 19.7% of sampled cycles in `move_bytes`, where the
  medium-size path still uses 16-byte loads and stores on x86-64-v3
  (`x64-v3-medium-copy`).
* Refusals concentrate in `subreader` and `take_be`. The C peer uses a
  direct cursor and separate fixed-bit and ACK checks. These and the
  different frame representations are API costs in this comparison.

## Reproduction

Use the [standalone build and oracle](../README.md) to prepare `$out`.
For the portable result, pin the runner itself to the chosen CPU when
selecting the workload. It takes one warm-up and five paired samples,
reversing the engine order on alternate measured rounds. For the strict
ABAB comparison use the same release executables, setup root and passes.
Set `pin` to an available P-core whose SMT sibling is idle. The extra
Atom events serve as migration controls.

```bash
set -euo pipefail
mask=$(head -1 /sys/devices/cpu_core/cpus)
events=cpu_core/instructions/u,cpu_core/cycles/u,cpu_core/branch-misses/u,cpu_core/cache-misses/u
events+=,cpu_atom/instructions/u,cpu_atom/cycles/u,cpu_atom/branch-misses/u,cpu_atom/cache-misses/u
cd "$out"
mkdir abab
cd abab
mkfifo perf.ctl perf.ack
while read -r op passes; do
    for pair in 1 2 3 4 5; do
        for exe in hirsel ngtcp2; do
            cmd=("$out/hirsel" "$op" "$passes" --perf-fifo abab/perf.ctl abab/perf.ack)
            if [[ "$exe" == ngtcp2 ]]; then
                cmd=("$out/peer" "$op" "$out" "$passes" --perf-fifo "$PWD/perf.ctl" "$PWD/perf.ack")
            fi
            f="$op-$pair-$exe"
            taskset -c "$mask" setarch x86_64 -R perf stat -D -1 \
                --control="fifo:$PWD/perf.ctl,$PWD/perf.ack" --no-big-num -x ';' \
                -o "$f.stat" -e "$events" -- taskset -c "$pin" "${cmd[@]}" >"$f.json"
        done
    done
done <<'ROWS'
header_decode 16
frame_decode 8
frame_encode 8
malformed_reject 1024
ROWS
```

Check each JSON count and sum against the [row expectations](../workload.json).
Require 100% P-core counter coverage and zero runtime with `<not counted>`
on every Atom event. To repeat the compiler reduction, compile the two
[programs](../../../../mine/veins/x64-unfolded-byte-width/) using the
[vein manifest](../../../../mine/veins/vein.hdata), Hirsel release with
`--target-cpu x86-64-v3` and GCC `-O3 -march=x86-64-v3 -ffp-contract=off`.
Measure the three iteration counts in the baseline, seven pairs each.
The two successive differences of the per-size medians must agree within
15%. Baseline ratios use the high minus low medians to remove startup.
