# Rate admission under contention

Select `--rows rate-gcra-contended` in the portable runner. It builds both
releases offline for x86-64-v3. The [configuration and source hashes](inputs.sha256)
pin the package, peer, flags and [row definitions](workload.json).
Run the byte comparison alone from this directory with

```bash
out=$(mktemp -d)
"$HIRSEL" build hirsel --frozen --package-store ../../../../../core/vendor \
    --target-cpu x86-64-v3 --grant Args --grant Tasks --grant Cores=8 \
    --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$PWD/Makefile" check
```

## Implementations

The package [hirsel-lang/rate](https://github.com/hirsel-lang/rate/tree/c7610e457f517d2ea7bf70eb93a7ad19dcc220ca)
is frozen at root `sha256:bdfc3cae8eaf81863d5859b58204c585430b30a3eb8a1a546f151225bc916520`.
The [driver](hirsel/main.hirsel) calls public `gcra.check`, `gcra.check_n`,
`bucket.try_take` and `bucket.reserve`. The library provides mutable single-key
values. The driver owns the keyed maps and delivers requests to their owners.

The [peer](peer.rs) builds [governor 0.10.4](https://github.com/boinkor-net/governor/tree/9f3a79dd47dd32acd589c562b8d4fefe99b93372)
with its `no_std` feature, `InMemoryState` for direct admission and
`HashMapStateStore` (hashbrown and spinning_top) for keyed admission.
Its source archive is the output of the following command at that checkout.
The other archives are unmodified crates.io sources including their licenses.

```bash
git archive --format=tar.gz 9f3a79dd47dd32acd589c562b8d4fefe99b93372 \
    LICENSE governor/src governor/Cargo.toml governor/README.md > governor.tar.gz
```

The [Makefile](Makefile) uses rustc directly, edition 2018 for governor and
the driver, opt-level 3, fat LTO, embedded bitcode and one codegen unit.
This revision exposes `check`, `check_n`, `check_key` and `check_key_n`. It
has no `check_at` or `check_key_at`. An atomic fake clock supplies nanoseconds
to the public methods. A barrier prevents clock advancement during a wave.

There is no governor bucket API. The two bucket controls compare observable
behavior at exactly 1,000 cells/s with capacity 8. For immediate consumption
the peer projects GCRA onto a Boolean. For FIFO reservation it retries a
denied batch at the earliest legal time and carries that virtual clock
forward. The reservation comparison includes this adapter's cost. The
[fractional refill laws](hirsel/laws.hirsel) separately check rounding at
3 and 7 cells/s. The zero-period constructor rejects zero in both libraries.
Zero burst is refused at governor's NonZeroU32 boundary and by Hirsel's
constructor. Governor cannot request zero cells. Hirsel accepts a zero-cost
no-op. On rewind the peer clamps the clock before calling governor. Hirsel
receives the original backward timestamp.

## Corpus and observable answers

The [six input digests](corpus.sha256) cover 131,072 little-endian triples
of u64 key, arrival nanoseconds and cost per file. SplitMix64 starts at
`0x47435241` in each file. Uniform sampling uses a remainder. Zipf sampling
uses the integer cumulative weights floor(2^48 / rank). Every key in the
configured space is warmed with one admission at zero. The first request
comes after at least ten emission intervals, when that debt has drained.

| Key space | Distribution | Distinct keys visited | Key 0 requests | Cost 1 | Cost 2 | Cost 3 | Cost 8 | Cost 9 |
|---:|---|---:|---:|---:|---:|---:|---:|---:|
| 1 | Both | 1 | 131072 | 87296 | 22784 | 13568 | 4608 | 2816 |
| 1000 | Uniform | 1000 | 112 | 86198 | 24573 | 12144 | 4106 | 4051 |
| 1000 | Zipf | 1000 | 17405 | 86265 | 24531 | 12270 | 4125 | 3881 |
| 100000 | Uniform | 72956 | 1 | 86228 | 24348 | 12398 | 4060 | 4038 |
| 100000 | Zipf | 29328 | 10847 | 86257 | 24384 | 12415 | 4010 | 4006 |

Each of 512 waves contains 256 simultaneous arrivals. The gap cycles through
1 ns bursts, 333,333 ns overloads, 1 ms steady emissions and 12 ms refills.
The emission interval is 1 ms and the burst is 8 cells. Cost 9 is permanently
inadmissible. The two one-key traces coincide, so both run in setup and only
one is timed. Setup checks direct and keyed serial answers for every file.
All keyed traces also run with four and eight workers in each engine.

The wire answer starts with one allow bit per request, low bit first, then
one little-endian u64 delay per request. Zero means immediate, and u64::MAX
means impossible or false for the Boolean control. A successful reservation
may have a nonzero delay. Setup compares all bytes with the serial peer and
checks the [frozen answers](answers.sha256). Every timed pair checks the
same SHA-256, operation count and admitted cell total after counters stop.

## Concurrent admission

Each of N workers offers every Nth request in a wave. All workers compete
for the same state of a given key. Governor shares N stores. In Hirsel each
[worker](hirsel/shards.hirsel) owns one of N maps and a bounded inbox, and
sends each ticket to the owner selected by key modulo N. Even the one-key
case has N producers. The comparison includes each implementation's
synchronization and delivery costs. It cannot isolate GCRA arithmetic.

Within a wave, all requests for a given key have the same cost. Only their
identities are exchangeable. Hirsel checks every ticket exactly once, rejects
a change of timestamp or cost and maps per-key results back to successive
equivalent slots. The peer places successful admissions first in each group
and requires a common retry delay for the remaining requests. No check assigns
a winner to a particular worker. An independent absolute theoretical arrival
time calculation checks every wait and update. The per-key cell total at each
admission must fit 8 plus the elapsed whole intervals. For reservations that
budget is checked at the committed service time. After concurrent runs
each engine requests a full burst at the final timestamp for every key.
Its wait must equal the outstanding debt derived from accepted cells, so
a lost final update remains visible even without another arrival.

One warm-up pair precedes five alternating pairs per row. Serial rows use the
first available CPU. Four workers get distinct cores. Eight workers use
eight hardware threads, preferring separate cores before siblings. Wall time spans the first release through the last
completion. The FIFO-controlled perf window includes the same wave barriers.
Input generation, map warmup, thread creation, result canonicalization,
verification, hashing and process startup are outside the timed interval.

## First run on 29 December 2026

This run used the package revision `b6d2ada2b3a89e3b8faf146aa1825990322d49b8`.
The portable runner passed all 36 engine rows on an idle i9-13900 with
rustc 1.99.0 and shared kit `6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1`.
The portable workload digest was
`afc4d4927515fded45c2059c5d7fca6435492510c2e51ba733cfff3541c76938`. The
one-minute load ranged from 0.77 to 0.79 during measurement. The P-core
PMU counted user instructions and cpu_atom reported `<not counted>`.
The eight-worker mask covered four physical P-cores with both SMT threads.
The table reports median nanoseconds per request and user instructions
per request. Each figure includes the worker coordination described above.

| Row | Hirsel ns | Governor ns | Hirsel instructions | Governor instructions |
|---|---:|---:|---:|---:|
| direct-1 | 6.00 | 4.13 | 161.9 | 87.5 |
| keyed-1-uniform-1 | 8.02 | 10.11 | 238.9 | 122.3 |
| keyed-1-uniform-4 | 118.79 | 57.08 | 868.5 | 156.8 |
| keyed-1-uniform-8 | 144.05 | 99.73 | 988.3 | 172.7 |
| keyed-1000-uniform-1 | 19.35 | 12.49 | 228.8 | 115.9 |
| keyed-1000-uniform-4 | 91.97 | 61.82 | 851.3 | 150.4 |
| keyed-1000-uniform-8 | 104.07 | 70.35 | 979.0 | 156.5 |
| keyed-1000-zipf-1 | 16.33 | 13.18 | 232.0 | 118.3 |
| keyed-1000-zipf-4 | 90.47 | 66.31 | 851.1 | 153.4 |
| keyed-1000-zipf-8 | 109.67 | 76.61 | 1003.3 | 160.6 |
| keyed-100000-uniform-1 | 17.78 | 13.29 | 224.9 | 116.0 |
| keyed-100000-uniform-4 | 91.10 | 59.21 | 850.3 | 150.1 |
| keyed-100000-uniform-8 | 104.26 | 71.69 | 977.8 | 156.8 |
| keyed-100000-zipf-1 | 20.10 | 13.55 | 227.5 | 117.1 |
| keyed-100000-zipf-4 | 91.93 | 60.59 | 844.4 | 151.4 |
| keyed-100000-zipf-8 | 107.83 | 75.42 | 990.6 | 158.9 |
| take-1 | 1.56 | 3.74 | 45.2 | 65.5 |
| reserve-1 | 47.38 | 10.32 | 1092.6 | 139.6 |

### Where the cycles went

The portable Hirsel profiler identified `spin_lock_slow` and `send_copy`
on the eight-worker 1,000-key Zipf row. It marked the capture degraded
(195 cycle samples and 104 instruction samples, instruction ranking
withheld). Twelve additional interleaved pairs of FIFO-controlled
`perf record -F 997 -e cpu_core/cycles/u` collected 3,935 Hirsel and
3,208 peer samples with zero reported losses. All 24 invocations reproduced
the serial digest. Weighted by sampled period, Hirsel spent 31.29% in
`spin_lock_slow`, 12.73% in `send_copy`, 7.33% in `hirsel_core_conn_send`
and 4.07% in `receive_copy`. The gate and request inboxes both use these
paths. The samples cannot assign all lock time to any one call site.

The existing [channel transfer reduction](../../../mine/veins/channel-item-transfer/)
isolates the per-item cost. Both binaries printed identical ordered outputs
at 1,003, 501,003 and 1,001,003 iterations. On CPU 0, successive differences
gave 461.02 and 461.02 instructions per transfer in Hirsel against 41.00 and
41.00 in the GCC 15.2 twin. Both used x86-64-v3. This reproduces a runtime
cost independently of maps, rate arithmetic and contention. 

## Single-worker rows on 30 December 2026

Package revision `01842ebf0a794393a385306d3d7b99e1c821f664` was built with shared kit
`5e502e33816f24c34bfbee00dbdebd36de3d139f`. Instructions are exact. Both
machines were busy, and a run costs up to 1.6 times the cycles while the
sibling thread works. The cycle columns are therefore ratios, Hirsel over
governor, of the fifth-lowest run out of 45 interleaved rounds on the
i9-13900 and 24 on the EPYC 7401P. The contended rows were not repeated.
All runs gave the same digest per row.

| Row | Hirsel instructions | Governor instructions | i9-13900 cycles | EPYC 7401P cycles |
|---|---:|---:|---:|---:|
| direct-1 | 151.3 | 95.5 | 1.54 | 1.71 |
| keyed-1-uniform-1 | 202.3 | 122.3 | 1.15 | 1.25 |
| keyed-1000-uniform-1 | 202.3 | 115.8 | 1.64 | 1.59 |
| keyed-1000-zipf-1 | 201.0 | 118.3 | 1.32 | 1.36 |
| keyed-100000-uniform-1 | 196.4 | 116.2 | 2.39 | 1.93 |
| keyed-100000-zipf-1 | 197.8 | 117.1 | 1.78 | 1.49 |
| take-1 | 34.3 | 65.5 | 0.60 | 0.76 |
| reserve-1 | 107.9 | 147.6 | 0.54 | 0.61 |

The reservation row fell from 1,092.6 to 107.9 instructions because the
compiler now divides a 128-bit value by a 64-bit one in hardware when the
quotient fits. A Hirsel limiter stores its interval and burst with each key,
40 bytes against 8 in governor, which costs most with 100,000 keys.
