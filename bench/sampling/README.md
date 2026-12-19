# Private generator samples

The x86-64 Linux launcher and generator must both opt in. Normal builds do
not include these files. The controller owns the server, places the threads
and runs one generator per trial. This directory has no timing driver.

A staged generator compiles the checked foreign header, pins the archive digest
in the private package and adds a hidden tick-rate reader to a copy of the
runtime. It leaves the host import lists unchanged. The generator pins to CPU 17
for floor trials; the Units load generator reads the pre-user-code
`UDP_CLOCK_EPOCH <ns>` line from stderr. Remote floor or unmeasured Wire modes
use their own ordinary build and launch.

The entry takes `s: Foreign[samples.Session]`. Preallocate a mutable
`List[u64]` with the indicated **length**. A return of `1u8` publishes the
sample. A zero leaves the list untouched and invalidates the trial. Use a
single caller. No call takes an identity, descriptor or channel number.

| Call | Length | Values |
|---|---:|---|
| `native.child_cpu(s, mut row)` | 1 | Whole echo process CPU nanoseconds |
| `native.cycles(s, mut row)` | 1 | Raw owner cycles |
| `native.instructions(s, mut row)` | 1 | Raw owner instructions |
| `native.self_ticks(s, mut row)` | 2 | Self user + system ticks, then positive ticks per second |
| `native.mono_ns(s)` | — | Raw Linux `CLOCK_MONOTONIC` nanoseconds (does not consume a launcher ticket; returns `0` on clock failure) |
| `native.dispatch_start(s, params)` | 11 | Starts the private dispatcher thread sharing the inherited CPU mask; returns `1u8` or `0u8` |
| `native.dispatch_poll(s, mut out)` | `1 + 5*k` | Non-blocking drain; returns event count `n`, `0` (empty, `out[0]` = next target ns), or `u64::MAX` (EOF, `out[0]` = `0` clean / `1` OOM) |
| `native.dispatch_stop(s)` | — | Signals stop, joins the dispatcher thread, frees its queue, and returns total `Turn` count issued |

The dispatcher `params` list is `[start_ns, end_ns, sessions, reserved_hot,
skew_clients, churn_per_s, seed, rate_bits, burst_at_bits, burst_len_bits,
burst_x_bits]`, where the four trailing fields are IEEE-754 `f64` bit patterns
and `start_ns`/`end_ns` are absolute `CLOCK_MONOTONIC` nanoseconds derived from
the `UDP_CLOCK_EPOCH` handoff. The thread runs the SplitMix64 Poisson + churn
schedule (`bench/units/rust/src/bin/loadgen.rs`), sleeping with `nanosleep`
(capped at 10 ms slices for responsive stop) until 50 µs before each target,
then spinning to the target. Each drained event occupies 5 `u64` words:
`[kind, slot, id_or_client, intended_ns, offered_ns]` (`kind`: `1` = turn,
`2` = replace). `dispatch.c` uses only existing `glibc.symbols` imports and no
affinity syscalls. `dispatch_probe.hirsel` exercises this interface.

For floor take child CPU A and B before their respective idle wall stamps.
After warmup take cycles, instructions, then child CPU C. After the last
timestamped and checked echo take child CPU D, cycles, then instructions
before shutdown. Each endpoint consumes one launcher ticket and a fresh
read of the bound task's status. The supervisor must keep the child unreaped.

For Wire run take each CPU sample before its wall stamp. Echo takes wall A
then CPU A and wall B then CPU B. Both self descriptors open in the generator
at launch. Each read obtains current process ticks and calls
`sysconf(_SC_CLK_TCK)`. Divide each sample independently before subtraction.

The `units/sampling/overhead` row in tools/perf/suites/units.hirsel measures these
probes on a host with the floor CPU and hardware counter permissions:
`hirsel-perf run units/sampling`. The probes do not report or qualify
timings themselves.
