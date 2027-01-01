# Hirsel profiler

The launcher in `native/` owns Linux file descriptors, perf rings and process
lifetimes. The checked `core/hosts/prof_image` package handles requests, producer
events, symbolization, HPROF and exports. The development launcher contains that checked
image followed by its little-endian 64-bit length. The launcher executes the
image from a sealed memfd. A staged CLI starts the profiler only when its SHA-256 is the one
the CLI was stamped with.

From the repository root, stage a kit with the profiler. `RT_BUILD` is the runtime compiler
that the runtime tests build.

```sh
tools/compiler-cycle kit target/release-prof prof
export HIRSEL="$PWD/target/release-prof/hirsel" RT_BUILD="$PWD/target/runtime-tools/rt-build"
make -sf runtime/tests/Makefile HIRSEL="$HIRSEL"
target/runtime-tools/host target/runtime-tools/driver --prof runtime "$RT_BUILD" build
```

After a change to the profiler alone, run the first command again. It reuses the rest of the kit.

The live tests also need the checked reader on its own, built outside the parent hosts
workspace.

```sh
mkdir -p target/prof-image-src
cp core/hosts/prof_image/*.{hirsel,lock,hdata} target/prof-image-src/
"$HIRSEL" build target/prof-image-src --frozen -o target/prof-image
target/runtime-tools/host target/runtime-tools/driver --prof runtime "$RT_BUILD" live \
    target/release-prof/hirsel target/prof-image
```

Run the [native toolchain gate](../tests/prof-gate/README.md) with the staged CLI to verify attach, capture, readers and exports.

The [native driver](../../runtime/tests/driver/prof.hirsel) builds the
profiler shell and runs the bare ring checks. The runtime bootstrap compiles
the driver with standard streams and a restricted environment. The Linux
process host owns the pipes for the live tests. Use `shell OUT` to build the shell
without the ring checks.

To run the checked laws outside
the parent hosts workspace, copy the package to an empty directory.

```sh
mkdir -p target/prof-laws
cp core/hosts/prof_image/*.{hirsel,lock,hdata} target/prof-laws/
cp -R core/hosts/prof_image/testdata target/prof-laws/
target/release-prof/hirsel check target/prof-laws --frozen
target/release-prof/hirsel test target/prof-laws --all --grant Tasks --rerun -j 2 --test-timeout 300
```

Use `target/release-prof/hirsel prof run . --out run.hprof` for packages or
`target/release-prof/hirsel prof exec ./app --out run.hprof -- arg`
for a native executable.
On Linux, `prof run` resolves source files relative to the closest enclosing
directory with a regular `hirsel.lock` after the build. With no lock it uses
the package directory. An explicit `--source-root DIR` selects that directory
for every cut. Files relocated under a shorter path require the build's
SHA-256. A changed file at the full path is stale. An unrelated file at a
shorter path leaves the site missing.

To include packed dependencies and std on Linux, supply a [debug
bundle](../../docs/debug-bundle.md) as the source root. Use the same compiler,
package, entry and target for both commands.

```sh
hirsel debug bundle bench --frozen --package-store vendor --out bench.hdb
hirsel prof run bench --frozen --release --package-store vendor --source-root bench.hdb --out run.hprof
```

`run`, `exec` and `attach` take a single copy of the file for all snapshots
and the final capture. The launcher asks its CLI for `hirsel version --json`.
When invoking the launcher directly, pass `--cli /absolute/path/to/hirsel`
before the command. The reader checks the compiler identity before decoding
the source section, then verifies each row's SHA-256. It includes a line only
when the image names the same full path and digest. A missing digest or row
leaves the site missing. A conflicting digest leaves it stale. No directory
is searched in bundle mode. The bundle supplies no native symbols.

Choose a new destination. Linux publication writes an anonymous temporary file,
syncs it, links it under a random temporary name, renames it with
`RENAME_NOREPLACE` and syncs the directory. Reading and capture need a writable current directory
for private staging and an output filesystem with O_TMPFILE support.

## Profile the CI reachability check

From the repository root on Linux, use a fresh output directory for each capture.

```sh
out=$(mktemp -d)
"$HIRSEL" build tools/ci/check --release -o "$out/check"
"$HIRSEL" prof exec "$out/check" --out "$out/reach.hprof" -- reach
"$HIRSEL" prof top "$out/reach.hprof" --limit 80 --json
perf stat -e instructions:u -- "$out/check" reach
```

Look for self cycles in `reach/has_word`, `reach/breaks` and the string helpers
they call. Treat inclusive totals as lower bounds when stacks are incomplete. To compare
two builds, run both executables on the same checkout and compare their exit
status and diagnostics before comparing unprofiled instruction counts.

## Release kits

From the repository root, run `tools/self-hosting/build_3target_kits.sh` with
the prepared inputs from `bootstrap_zero_rust.sh`. The builder installs a
copy of the profiler its CLI starts at `libexec/hirsel/prof` in each kit. The kit manifest
covers it through the tarball SHA-256. To rebuild just those images, use a staged x86-64 Linux
`KIT` that holds each target's shells under `toolchain/targets`.

```sh
for target in linux-x86_64 linux-arm64 darwin-arm64; do
    tools/compiler-cycle programs "$KIT" "$target" "$OUTPUT/$target/libexec/hirsel" prof
done
target/runtime-tools/host target/runtime-tools/driver --prof runtime "$RT_BUILD" workloads "$DIRECT_COMPILER" "$SHELL_KITS" "$HIRSEL" target/prof-workloads
target/runtime-tools/host target/runtime-tools/driver --prof runtime "$RT_BUILD" inflight "$OUTPUT" target/prof-workloads
target/runtime-tools/host target/runtime-tools/driver --prof runtime "$RT_BUILD" targets "$OUTPUT" target/prof-image spin.hprof memory.hprof
target/runtime-tools/host target/runtime-tools/driver --prof runtime "$RT_BUILD" snapshots "$OUTPUT/linux-x86_64/libexec/hirsel/prof"
target/runtime-tools/host target/runtime-tools/driver --prof runtime "$RT_BUILD" terminal "$EXTRACTED_X86_KIT/hirsel"
target/runtime-tools/host target/runtime-tools/driver --prof runtime "$RT_BUILD" sources "$OUTPUT/linux-x86_64/libexec/hirsel/prof" target/release-prof/hirsel "$SPIN_PACKAGE"
```

`workloads` builds a program for each release target, so `SHELL_KITS` needs
the `empty-shell` and its descriptor from all three kits. For `targets`,
capture `spin.hprof` from `tools/tests/prof-gate/spin` built with `--release`,
and `memory.hprof` from `target/prof-workloads/linux-x86_64` with
`--mem --set host.prof.mem_rate=1`, which records every allocation.

On Linux x86-64 and ARM64, the profiler is a libc PIE with an embedded reader.
Each reader links its target's Tasks shell to support mapped profile data.
The Mac profiler links the checked reader object with libSystem.
The pinned release CLIs predate the `prof` subcommand. Invoke the installed
executable directly, with `--cli /absolute/path/to/hirsel` before `run` for
a package build. The staged x86 CLI above also supports `hirsel prof run`.

## Capture and reporting

On Linux, pass `--source-root DIR` or `--source-root FILE` to select source
text for `exec` or `attach`. The profile embeds only the referenced lines from
captured frames and compiler remarks.

Use `--mem --set host.prof.mem_rate=1` for every allocation. On Linux x86-64,
`prof run --mem` selects the kit's pinned memory shell. It adds [root charges,
region slack, release frames and residency](../../docs/spec/profiling.md#memory-and-budgets)
to the allocation stream. For an allocation-only capture use
`target/release-prof/toolchain/libexec/hirsel/prof exec APP --mem --out FILE` with a regular build.
The observer records aligned payload allocations, releases, allocation sites and timestamps
on descriptor 198. The heap traffic class covers payloads over 256 KiB.
ARM64 records offsets relative to the program entry so PIE relocation does
not require guest perf data. Ordinary Linux x86-64 builds sample in the native heap.
With `mem_target_sampled=1`, traffic, live and peak bytes are estimates. Check
`live_bytes_estimated` and `peak_live_bytes_estimated` in the capture quality
fields. Use `--mem=exact` for every lifetime. These are payload bytes, excluding
RSS, allocator slack and budget charges. Task recordings
(`HIRSOBS8`) have their own reader.

For folded allocation stacks weighted by observed bytes use
`prof export run.hprof --format folded --mem --out stacks`. For Linux
user-mode emulation run the ARM64 profiler under QEMU with `exec APP --runner /usr/bin/qemu-aarch64-static
--no-cpu --mem --out run.hprof`. Set `QEMU_LD_PREFIX` to the guest sysroot.
The runner receives the open application image through /proc/self/fd.

For streaming runs, pass `--snapshot-ms 500` to Linux `exec` or `run` for
periodic snapshots, or send SIGUSR1 (manual) or SIGUSR2 (incident) to the Linux
supervisor after launch. A producer connected to `HIRSEL_PROFILE_EVENTS` can
also submit `snapshot` with a trigger, session, source, pid, window and fresh
sequence. A completed producer event crossing its positive `threshold_ns`
requests an incident cut. The supervisor pins the monotonic time and
publishes `OUT.1`, `OUT.2`, etc. during collection. On exit it writes
`OUT` with the next sequence. Read a cut with
`prof snapshot OUT.1 --out snapshot.json`. Perf drains continue while each cut is encoded. The
period is a minimum scheduling interval. Keep space for each numbered file.

A [rolling capture](../../docs/spec/profiling.md#rolling-capture) publishes its CPU window and
producer events every second. Those files have `rolling_window=1` and
`runtime_trace_complete=0`. The final file adds the task recording, which the launcher makes
as for any other `--tasks` capture.

Linux `self-check` measures live process clocks and max RSS without perf.
Darwin `exec APP --mem --out FILE` records native allocations only, with the
same memory rate setting as on Linux. It names sites from the `APP.dSYM` beside
the executable, and refuses a program it cannot read before starting it. The program is
spawned suspended, so that the launcher can read its load address before it runs.
Ctrl-C ends the program, and what it allocated until then is saved.
Darwin `self-check --out FILE` samples the calling thread. Darwin
`attach PID --duration SECONDS --out FILE` requires Mach task access, which
macOS refuses unless the profiler or the target has the entitlement for it. It then says
so and exits 2. Ctrl-C ends the capture early and saves it. The capture samples the first enumerated thread, whether it runs or waits.
Pauses of a millisecond last longer than that, so each sample stands for the time since the
one before it. The capture keeps the newest 131,072 samples, over two minutes, and counts the
rest as lost. The oldest one kept then stands for a millisecond. The walk
follows up to 14 frame records and stores raw addresses. If the program ends early,
the capture holds what was sampled until then. The Darwin reader is granted the working directory
alone, so an offline input path is relative to it and holds no `..`. Use a fresh output name on every platform.

## Linux sampling and detached debug

Before opening perf descriptors, the launcher asks the pinned checked reader
to size the rings. A launch opens one ring per online CPU and selected event,
and every thread of the program shares them. The launcher merges those rings
by time as it writes the capture. Attach opens one ring per thread and event,
starting from the target's tasks, and so does a launch whose CPUs do not fit
at the smallest ring size. Each ring includes a metadata page. A ring per CPU
holds 120 ms of samples, so the launcher can be kept off a busy CPU that long
without loss, and a ring per thread holds 30 ms, so that more threads fit. No
ring is larger than 4 MiB. The planner uses the smaller of the locked-memory
allowance and 130 MiB for rings per CPU or 64 MiB for rings per thread, and counts
available descriptors after the launcher's open files and a rescan slot. With
rings per thread, new threads must fit with every event at the chosen size. An
insufficient minimum refuses capture. The kernel can still refuse a mapping if
other processes have consumed the shared perf allowance.

With rings per CPU, the kernel counts each thread's sampling period separately
on every CPU, as it does for `perf record`. A thread can therefore lose up to
one unfinished period on each CPU it visits. This is negligible for steady
threads, but totals read low for many threads that each run briefly. In
frequency mode each of these counts also starts at a period of one, which adds
small samples at the start. Every sample carries its own period as its weight.
`coverage.sampling` compares the sampled total with a counted one, so it shows
how much is missing. Each counter adds about 1 µs to each switch between threads
and 8 µs to each thread start.

In JSON, `quality.perf_buffers` reports peak concurrent rings, data bytes per
ring, peak mapped bytes including metadata, the highest pending byte count
on any ring, and `limited_by` (null, "group cap" or "locked memory").
Check `samples_lost`, `perf_loss_advice` when present, and `profiler_cpu_ns`
before interpreting the results. Attribution captures are separate from
timed runs. Unsampled launches have no perf buffers.

Linux `prof run` requests `--prof-markers` on its private package build, which also writes the debug file.
The reader looks beside that image for `.build-id/xx/yyyy.debug`.
An explicit `--debug PATH` takes precedence and is independent of
`--source-root`. Only verified DWARF supplies a sidecar digest and
source remarks in HPROF section 10. A missing automatic candidate leaves
the image's own symbols available. A mismatched candidate fails capture.

Linux `prof attach` without `--debug` looks beside the running executable too. It ignores
a candidate that doesn't match, and both `prof exec` and `prof attach` report
`compiler_remarks=missing` for a Hirsel program without compiler remarks, advising
`hirsel prof run` or rebuilding with `hirsel build --report-frames` and passing `--debug`.

## Opt-in Linux observations

`hirsel prof run --tasks` links the kit's `toolchain/observing-shell`, which
`tools/compiler-cycle kit` builds and stages for x86-64 Linux. The observing shell and sealed replay
recordings select the instrumented sources. Plain shells omit them.
To test a changed observing runtime without a full kit, use the staged compiler
above and run this from the repository root:

```sh
target/runtime-tools/host target/runtime-tools/driver direct runtime "$RT_BUILD" target/observe "$HIRSEL" x86_64 --profile
target/release-prof/hirsel self-host stage --observing-shell target/observe/sim.shell --out target/observer
tools/compiler-cycle programs target/observer linux-x86_64 target/observer-prof prof
tools/compiler-cycle add-programs target/observer target/observer-prof
target/runtime-tools/host target/runtime-tools/driver --prof runtime "$RT_BUILD" sources target/release-prof/toolchain/libexec/hirsel/prof \
    target/release-prof/hirsel tools/tests/prof-gate/spin target/observer/hirsel
target/runtime-tools/host target/runtime-tools/driver --prof runtime "$RT_BUILD" markers target/observe target/observer/hirsel
```

The stage takes an x86-64 Linux observing shell only. The fourth
test argument activates the live native controls on x86-64. The first
three exercise source validation and the automatic remark sidecar
independently of runtime observations.

`hirsel prof run PACKAGE --tasks --out run.hprof` makes 100 MiB of
shared memory, seals its size and gives the child its path in `HIRSEL_PROFILE`, with
`HIRSEL_PROFILE_TASKS=1`. The child checks the size, layout and seals before it runs its
own code and exits with 103 if one is wrong. Ambient
settings cannot redirect the file, and a host command that the program starts
inherits neither. `hirsel build PACKAGE --release --prof-markers -o app` links
this shell for a local x86-64 Linux Tasks program. `hirsel prof exec ./app --tasks`
starts a capture and refuses an ordinary build before it starts. Guard marker
calls with `if prof.enabled()`. `PACKAGE` must take
`Tasks` and grant it in its manifest `program`, as
`tools/prof/tests/markers` does. Without `--tasks`, `prof stages` says the
stages were not observed.
Use `prof stages run.hprof --json` to inspect
intervals and counter totals, and `prof units run.hprof --json` for unit
states and scheduling. The `markers` test exercises three local requests,
three cross-Unit requests, exact allocation counts for marked operations
beside a busy task, one operation per wait cause with its time fully split,
and an isolated queue with 33 pending wakes. The `direct` package marks a
socket receive to check its I/O wait and would-block counts.

To count the allocations of one operation, mark its beginning and end on the
same task with any stage and entity ID. `interval_allocations` in `prof stages`
gives each operation's blocks and bytes, and `stage_allocations` their totals
and distribution. The [status column](../../docs/spec/profiling.md) separates a
true zero from an operation that could not be counted. Each begin and end mark
takes 260 bytes of the recording, so it holds the newest 128,000 operations or so.

The same marks answer where the operation's time went:

```sh
hirsel prof run PACKAGE --out run.hprof
hirsel prof stages run.hprof --json | jq '.result.result | .interval_usage, .stage_usage'
hirsel prof units run.hprof --json | jq .result.result.task_waits
```

`interval_usage` splits each interval into CPU, off-CPU, ready and wait time by
reason, with its dispatches, wakes, socket calls, faults, context switches and
retained bytes before and after. `unaccounted_ns` is zero when the split covers
the whole interval. `stage_usage` sums the split by stage. `task_waits` gives the
same causes for all tasks with their percentiles. An unavailable total is null,
never zero.

With `--tasks` the launcher sets `HIRSEL_PROFILE` and `HIRSEL_PROFILE_TASKS=1` for the program,
which records into 100 MiB of the launcher's memory. The launcher stages the used parts as
`observations`. The reader does not synthesize counters for an ordinary run or an absent
producer. See [the source test](../../runtime/tests/driver/prof_reports.hirsel).

`prof units --json` exposes `task_costs` by runtime task ID. Kinds 1–5
record task creation, state, dispatch and wake edges. Kind 27 carries
end-of-task totals. Running time uses dispatch-thread CPU, bounded by
elapsed time. Ready time runs from creation, yield or observed wake until
dispatch. Blocked time runs from suspension to observed wake. Unknown
includes the residual during dispatch, timer waits and other waits without a
readiness timestamp. These measurements are independent of sampled stack unwinding.

The `queue_turns` table pairs posts and claims by unit ID and generation.
A `spill` post requested injection but landed on ready. Compare owner with
executing worker to identify a steal. A missing endpoint leaves delay null.
Check the loss ledger before reconciling counts. The recording keeps the newest
1,044,480 posts and claims. Older ones count as evicted in the loss ledger. The `worker_searches` table counts claims,
empty searches, fresh work on recheck, shutdown and park attempts per
worker. A park attempt does not measure sleep time.

`worker_totals` has one row per worker number, summed over every pool the
process ran. A maximum is the largest of any pool.

| Column | Meaning |
| --- | --- |
| `posts` | Units queued on this worker, by any thread |
| `queue_depth_sum`, `queue_depth_max` | Units on its queue just after each post, summed and at most. Divide the sum by `posts` for the mean |
| `local_pops`, `remote_pops` | Units this worker claimed from its own queue and from another worker's |
| `wakes_useful`, `wakes_unused` | Wakes after which it ran a unit, or prepared to park again without one |
| `wake_to_run_ns`, `wake_to_run_max_ns` | Time from the pool's latest wake, read when this worker woke, to its next unit, summed over useful wakes and at most |
| `dispatch_cpu_ns`, `run_cpu_ns`, `search_cpu_ns`, `park_cpu_ns` | The worker thread's CPU time while running the scheduler loop and picking its next unit, running units, searching after it found none or was woken, and parking, which includes giving back idle stacks |

`pool_totals` counts work that any thread can do: `wake_attempts` calls to wake
the pool, `wakes_sent` to sleeping workers, and `refund_batches` that returned
`refund_bytes` of memory charge to a budget. A call sends no wake when a worker
is already searching, none sleeps or an earlier wake is still pending. Refunds
after the last pool ends are not reported.

Over a complete capture `posts` equals `local_pops` plus `remote_pops`, summed
over all workers. These totals do not use the event ring, but the records
that carry them can be lost, so compare them only when `runtime_trace_complete`
is 1, `runtime_events_lost` is 0 and the table is not `truncated`. The stage
clocks read thread CPU time at each change and add their own cost to the totals.

Allocation totals count requested block bytes including runtime storage.
Frees reduce the original allocating task's live count even on another
worker. End retention is measured at task completion, including results
still held for the joiner. Task 0 holds bytes outside tracked tasks.
These aggregates are separate from sampled `--mem` traffic. The producer
exports no block addresses, payloads or credentials.

The run tracks up to 256 writers, 1,024 workers, 8,192 tasks, 65,536 live blocks
(32 probes per lookup), 1,044,480 queue turns shared by the workers and
64 MiB of event segments plus 1 MiB of shared writer tails.
Kind 28 reports losses, and lost counters apart from lost task records.
After a retention lookup overflows, subsequent peak and end counts stay
null. Inspect `runtime_trace_complete`, `runtime_events_lost`,
`runtime_memory_lost` and `runtime_unpaired_events` before using totals.
After registration a writer publishes complete events into its shared tail and
takes the ring lock only to transfer a batch. A signal can interrupt one attempt
per writer. The reader counts that attempt as lost even when earlier records have
been evicted.

### Wire records and socket scope

The hooks cover raw TCP send-pair and bounded receive, UDP batch send
and UDP receive, including try-receive. TLS and shared endpoint paths
have no dedicated hooks. Kind 24 brackets each logical socket operation
as a task stage without inferring any request identity.

The recording's places are in
[the specification](../../docs/spec/profiling.md#rolling-evidence). In an event segment
each record has a little-endian 28-byte header
`monotonic_ns:u64 tid:u32 kind:u16 word_count:u16 payload_len:u32 writer_sequence:u64`,
then the following little-endian u64 words and no payload.

| Kind | Words | Meaning |
| --- | --- | --- |
| 24 | stage, edge, entity kind, ID, width, bytes, reason | Passive marker |
| 24 | the seven words above, task, 21 running totals | Begin or end marker with the marking task's totals. All ones means unavailable |
| 25 | member kind, ID, container kind, ID | Entity link |
| 26 | unit, state, cause, pending | Unit state change |
| 27 | counter, entity kind, ID, value | Producer counter, including tiered pager codes 47–54 |
| 27 | 32–79, 3, 0, value | Process-wide transfer counters on task zero |
| 27 | 80–84, 13, unit, turn × 65,536 + worker | Ready, injected or spill post, ready or injected claim. Kept in the queue blocks |
| 27 | 85–89, 14, worker, count | Claim, empty, fresh work, shutdown, park attempt |
| 27 | 90–102, 15, worker, value | Worker totals in `worker_totals` column order, one set per pool |
| 27 | 103–106, 16, 0, value | Wake attempts, wakes sent, refund batches and refunded bytes since the last pool ended |
| 24 | 4 or 5, edge, 3, task, 1, bytes, 0 | Socket write or read, edge 1 begin or 2 end |
| 27 | 8, 3, task, count | Block allocations |
| 27 | 12, entity kind, entity ID, delta | `runtime_counter.socket_data_calls` |
| 27 | 13, entity kind, entity ID, delta | `runtime_counter.socket_would_block` |
| 27 | 14–16, 3, task, bytes | Allocated, peak retained, end retained |
| 27 | 17–20, 3, task, ns | Running, ready, blocked, unknown |
| 8 | token, nonzero unit ID, runtime task ID, operation, site | Begin one logical `io_op` |
| 9 | token, phase (1–5), callback ns | Add callback time |
| 10 | token, pending ns | Add readiness wait time |
| 11 | token, bytes transferred, tag (u8), code (u32), status (u8) | Complete `io_op` |

The totals of a 29-word marker are, in order, allocations, allocated bytes,
retained bytes, then nanoseconds running, off CPU, ready and waiting for
receive, send, join, timer, I/O, predicate and unsplit, then dispatches,
wakes, socket calls, would-block results, minor faults, major faults,
voluntary switches and involuntary switches. Wait reason 7 is `predicate`, a
task parked until a word in memory changes.

Use entity kind 3 for a task or 2 for a unit. Keep the writer sequence
stable per writer and each outstanding token unique across writers. In
the profiled socket adapter, count each data syscall attempt (including
retries) just after the call, and only EAGAIN/EWOULDBLOCK for code 13.
Examples are the recv and sendmsg loops in `hirsel_core_live_recv_bounded`
and `hirsel_core_live_send_pair`, immediately before `shared_again`.
Bracket `wait_ready` with monotonic timestamps. Complete once with actual
bytes, including partial transfers. For batch syscalls count one call and
sum transferred bytes, excluding unsent packets. `prof stages` sums deltas.
`prof tail` groups `written`, `pending_ns` and `callback_ns` by site and
operation. These are byte and time measurements, not inferred copy counts.
