# Which allocation sites keep bytes live?

Rank aligned payload bytes held over a named interval of a Linux x86-64
release run. Use the single-threaded native heap's direct descriptor stream.
The [profile reader](../../../core/hosts/prof_image/native.hirsel) consumes
individual lifetimes internally. The archive keeps site totals and snapshots,
which lose the pairing between size and duration.

## Capture and replay

Build a regular release program that prints the two `core.host.mono_ns`
timestamps around the work of interest. Include setup and teardown in the
capture so that the first and last events bracket the interval. For a program
that prints start and end as its first two output fields, use Bash as follows.

```bash
set -euo pipefail
hirsel build tools/perf/lifetimes --release -o rank
hirsel build "$package" --release -o app
read -r base size < <(readelf -SW app | awk '$2==".text.hirsel" {print "0x"$4, "0x"$6}')
env -i HIRSEL_PROF_ALLOC_FD=198 HIRSEL_PROF_ALLOC_RATE=1 ./app 198>events >run
status=$?
digest=$(sha256sum events | cut -d' ' -f1)
printf '%d %d 1 0 %s\n' "$((size))" "$status" "$digest" >capture
read -r start end rest <run
read -r -a receipt <capture
./rank requests "$start" "$end" "${receipt[@]}" <events >sites.tsv
offset=$(awk 'NR==2 {print $4}' sites.tsv)
addr2line -fe app "$(printf '0x%x' "$((base + offset))")"
```

Keep the executable, inputs, run output, capture and events together.
The [native entry](../../../compiler/hirsel-compiler/native_object.hirsel)
requires the descriptor setting **first** in the environment. The
[writer](../../../compiler/hirsel-compiler/native_heap.s) emits five
little-endian u64 words directly to an empty file per event. This tool
only accepts that allocation and release subset of the
[observation format](../../../docs/spec/profiling.md#memory-and-budgets).
Shared mapped streams, diagnostic shells and profile archives are unsupported.

The receipt fields are the size of `.text.hirsel` in bytes, process exit
status, sampling rate, records lost and the capture-time SHA-256 of the
events. The direct writer is unsampled and exits 74 on clock or write failure.
With a successful exit to a dedicated regular file, the rate is one and
loss is zero. There is no footer. Preserve the original receipt to detect
even a whole-record truncation. Never reconstruct it from a partial file.
The tool rejects failed, sampled, lossy, changed or malformed inputs before
printing rows. Validate the program's answer against a run of the same
image and inputs without tracing. Recording itself changes timings.

## Reading the TSV

Each row identifies one allocation instruction by its offset in
`.text.hirsel` (tagged return offset minus one). Use the exact executable
for symbols. A shared helper can represent many source callers.
Equal timestamps follow file order. A free retires its address for reuse.

* `byte_ns` sums each allocation's size times its live nanoseconds inside
  `[start_ns, end_ns)`, including allocations already live at the start.
  Rows sort by decreasing byte-time, then increasing offset.
* `mean_live_bytes` divides that integer by the window duration for display
  as a floating-point number. Use the integer ratio for an exact value.
* `allocated_bytes` counts only starts in the window, including immediate frees.
* `later_frees` and `later_bytes` count allocations alive just before the cut
  with a matching release at or after the end. `censored_bytes` counts those
  with no release in the entire capture. Both contribute time only to the cut.

These are observed payload lifetimes. They say nothing about RSS, leaks or
the CPU cost of freeing. Products and site sums must fit in u64.

```bash
hirsel test tools/perf/lifetimes --all --release --exact local/perf_lifetimes@1/main/exact_live_integral
```
