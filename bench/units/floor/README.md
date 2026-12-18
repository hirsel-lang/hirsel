# Single-stream echo floor

Use a prepared x86-64 Linux timing host. Run from the repository root with
a fresh external directory. Supply the original Rust peer from an offline
clone of `https://github.com/hirsel-lang/hirsel.git` in `$upstream`. The builder
checks both source hashes before building. Only the comparison target sees
the temporary source files. Keep the revision and hashes in `build.json`.

The controller requires a configured timing
shield, perf hardware counters, a kernel supporting multishot receive and
the host's fixed CPU layout. Run each load once. Allow about 40 minutes
for the five loads at a saturation rate of 140,000 echoes/s.

```sh
set -e
export TMPDIR=/dev/shm/hirsel-floor
mkdir -p "$TMPDIR"
out=$(mktemp -d "$HOME/.cache/hirsel-scratch/floor.XXXXXXXX")
control=$(mktemp -d)
rev=1163d25ed7fd1151459fc48aa21dac0392a6eb7f
mkdir -p "$control/bench/units/floor"
for path in bench/units/floor/main.rs bench/units/floor/uring.rs bench/units/floor/generator.rs bench/units/floor/trace.rs; do
    git -C "$upstream" show "$rev:$path" > "$control/$path"
done
python3 tools/buck2/prepare.py
taskset -c 8-11 python3 bench/units/floor/build.py "$out/bin" --rust-control "$control"
python3 bench/units/floor/run.py "$out/bin" "$out" smoke
python3 bench/units/floor/analyze.py "$out" smoke
python3 bench/units/floor/run.py "$out/bin" "$out" calibrate
for load in sparse 5 30 60 85; do
    python3 bench/units/floor/run.py "$out/bin" "$out" "$load"
done
python3 bench/units/floor/analyze.py "$out" > "$out/summary.jsonl"
```

Set `UNITS_HIRSEL` to the installed producer and `UNITS_HIRSEL_SHA256` to its
independently pinned SHA-256 to build the Hirsel generator offline with the
native cache (no Buck or Cargo). The build links the ordinary release archives first. A temporary Buck build
file then points at private source copies with diagnostic probes. Probe sites
must match once. The probes never enter a production source file. Both builds
use the release platform, the same Rust dependencies and the LLVM backend for
the Hirsel image. Keep the five executables with their build manifest. Use a
fresh checkout or rerun the ordinary Buck build before consuming its materialized
runtime archives directly, since Buck materializes each configuration at the
same output path.

### Workload

One TCP_NODELAY connection carries pipelined 64-byte sequence frames. Every
word is checked, including after short reads. An incomplete frame, unexpected
reply, short server send, missing recording, unsupported backend, throttling
or failed process invalidates the run. The controller writes a row only after
clean EOF. Backpressure at the generator retains scheduled times and retries
unsent bytes. An unfinished run cannot qualify as a zero-loss sample.

The owner runs on CPU 16, the generator on 17, the pool on 18 and the
controller on 19. The controller takes the timing locks for each round.
The receipt includes the governor, frequency, isolation, sibling masks and
observed sibling busy fractions. A null throttle entry means no CPU
controller at that level. All controlling ancestors must report zero.
Shielded CPUs can still see interrupts and kernel work.

* R-epoll uses level-triggered epoll_wait with timeout zero and one receive
  per ready turn. R-uring uses SINGLE_ISSUER, DEFER_TASKRUN, TASKRUN_FLAG,
  a fixed file and multishot receive into a provided buffer ring. It checks
  deferred work on every empty turn. Both send synchronously.
* H-main runs echo.hirsel on one dedicated shard, spin 50 µs, tape off.
  H-spin0/10/50/100 change only that setting. H-spin50 repeats H-main
  independently for A/A. H-tape enables recording with the same placement.
* Saturation is the median completed rate of three 100,000-frame R-uring
  floods including drain. The paired trials use Poisson interarrivals with
  the same seed across arms in each round. The sparse rate of 9,000/s
  gives a mean gap of 111 µs. Ten rotating fresh-process rounds per load
  each exclude 1,000 warmup echoes and measure 100,000 replies. Process
  CPU covers the server and its helpers. Hardware counts cover the owner
  only. Idle CPU is measured over a separate 30 ms before warmup.
* RTT runs use scheduled send to generator receive return. All times are
  ns. Summaries give the median and lower/upper percentile bootstrap bounds
  over 10,000 resamples of rounds. Ratios pair with R-uring. Deltas pair
  with R-uring except for H-spin50, which pairs with H-main.

### Diagnostics

Each load directory is a single receipt. Keep rows.jsonl with the corresponding
owner and generator files. The extra 10,000-frame round uses CLOCK_MONOTONIC
on the same host. Join in verified stream order after removing warmup from the
owner. The five differences run from schedule through generator send return,
readable CQE or epoll observation, Unit re-entry or inline dispatch, server
send return and generator receive return. When a running Unit reads directly,
the successful receive is the first observation. Such requests include queue
time in S2 and have zero S3. A ready event handled inline also has zero S3.
Cross-core receive can precede send return. Keep signed differences. The
analyzer checks the per-request sum against independently measured RTT
percentiles and reports the median stage times of the same slowest 1%.

The first owner line counts successive nonblocking looks during the active
connection, resetting at warmup and across blocking enters. Upper bin edges
are 100 ns times powers of two through 1,638,400 ns, then overflow. This
includes busy service between looks. Rows thereafter hold readiness, resume,
send return, cumulative global allocations and counters since the previous
send. The analyzer names the counters. They cover owner I/O call sites,
park transitions, outgoing MSG_RING requests, refund posts, poll turns,
empty turns and direct reads. MSG_RING uses io_uring_register. Global
allocations include reallocations and exclude payload allocations that bypass
the Rust global allocator. Diagnostic times are separate from acceptance RTTs.

### Shared receive and remote release

The echo uses ordinary TCP reads and keeps its payload in one Unit. Its
round trips cannot measure shared buffer returns or remote refunds. Use
these separate native workloads to check those paths. Build the harnesses
with `.buck2/bin/buck2 build --show-full-output //:hirsel-rt-reactor-unittest-harness //:hirsel-rt-kernel-unittest-harness`
and run each from its crate directory with the selector below.

* On Linux, set `HIRSEL_TEST_REQUIRE_FILE_RING=1` for the reactor and run
  `a_wrapped_ring_tail_loses_and_reorders_nothing_on_each_backend`.
  The four-entry ring must return at least 81,920 buffers of up to 16 bytes.
  The receiver checks the entire stream against the sent pattern and
  finishes with no outstanding buffers. The readiness backend must agree.
* In the kernel, run
  `native_busy_home_recovers_remote_last_drop_without_reader_resuming`.
  Each of 1,024 rounds freezes two successive wrappers with the same owner
  layout. The second must avoid a global lookup. A different Unit reads
  the sequence number and drops the sole holder. The home must recover
  all three node charges before it can repeat under the same limit.

### Two hosts

Keep NIC results in a separate directory. Build with `--listen "$server_ip"`
to grant that one IPv4 address. Copy the same floor executable to the peer.
On the server and peer respectively, for one reference trial, run

```sh
taskset -c 16 "$out/bin/floor" R-uring "$server_ip:38177"
taskset -c 2 ./floor load "$server_ip:38177" 100000 9000 1 0
```

For the other reference use R-epoll. For H-main use a fresh working
directory with `printf '50\n16\n18\n' > placement` and run

```sh
HIRSEL_CORES_SETTINGS="$PWD/placement" taskset -c 16,18 "$out/bin/live/echo" "$server_ip:38177"
```

For H-spin change the first line. For H-tape use the tape executable with
`HIRSEL_RECORD=echo.tape` and verify the output. The final zero in the peer
command disables local server CPU reads. Its fields are completed, partial
writes, elapsed ns, unavailable CPU, unavailable idle CPU, idle interval ns,
and three RTT percentiles in ns. Capture host metadata on both machines,
pin to disjoint idle cores, recalibrate with rate zero over that link and
repeat the rotating protocol. Only RTT has a common clock across these hosts.

## Frozen peer identities

| Source | Git blob | SHA-256 |
| --- | --- | --- |
| `bench/units/floor/generator.rs` | `42f627b8aebaf7a558c3122b9d38b66baadff18c` | `a4260c915c1e7fff16aa9142a3d24d84b5deb6a44cfe2c9bca944f4f45c63f7f` |
| `bench/units/floor/main.rs` | `db5fc62a33cc6574f951406a80e8f68110c09f60` | `058947fab381b8df9df6206477009802cf15d7cf3e7080684f56f569cc066dd3` |
| `bench/units/floor/trace.rs` | `15cf8a8d2721fae78791185a4bccd9caae7ef6e3` | `f8b996fd4696083a24a4a16b1ffdfc06ec38d80b38d2c6da38a2ccc9f2d14664` |
| `bench/units/floor/uring.rs` | `20a1871d7077158a61b18cd8f5ff1129b1230003` | `39f01efa90206eaa8736260c8c3c69d4d31af8460353e4eb8e73d562032c1e60` |
