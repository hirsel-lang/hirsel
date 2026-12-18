# Cross-Place calls

The nightly board runs two workloads over three carriers. The caller is a Hub
Place that holds two classes of the callee Template: `near` children share the
caller's pack host, and `apart` children run in their own process. The App also
hosts the same callee as a Place of its own, packed in the caller's tenant pool
with its own loopback listener. The probe drives the caller over ordinary Wire
through its loopback listener, which the deploy binds on a concrete port. The
caller then calls its callee:

- `tier0` opens a `places.wire` link to the `near` child (a Tier 0 carrier).
- `tier1` opens a `places.wire` link to the `apart` child (a Tier 1 carrier).
- `public` dials the hosted callee's listener with `route()`, the control.

A class child has no public route, so the control cannot be the `near` child.

Each Place keeps a Directory Store. The Place recipes use Cranelift from the
release toolchain to reduce cold assembly time before each measured window.

The compiler has a known memory regression during deployment. A standalone
`pack_host --describe` for the packed `near` callee peaked at 1,853,804 KiB
(1.77 GiB RSS). A 2 GiB limit shared with the launcher can therefore kill
Describe before sampling starts. The per-call timings begin after deployment.

- `cross-place/read-only` measures a warm unrecovered transaction that reads a
  u64 cell. The probe checks the returned value and the stable callee version.
- `cross-place/recovered-write` measures `steps.deliver` from its entry until
  the durable result returns. The call writes the next u64 value through a
  recovered Wire entry. The probe checks the two caller commits, the one
  callee commit and the final cell value. Trigger scheduling and settlement
  are outside the timed interval.

A call is refused as a sample when its session's carrier is not the arm's:
a link arm whose session fell to the public route, or a public arm that rode a
link. The launcher logs the carrier it mints for each link, and the receipt
records it. A `tier0` or `tier1` run fails unless the launcher minted exactly
that carrier, and a `public` run fails if it minted any.

The receipt keeps the caller's start and fold intervals and the callee Wire
interval, which includes the callee's durability fence. The read-only median
is the warm transport control. Subtracting it from the write median estimates
the extra durable path, including the callee's mutation work. The probe keeps
per-call timestamps in addition to the p50 and p99 metrics.

Build the pinned kit with `root//bench/perf-canary:board-cross-place` on
`//tools/buck2:release`. The kit locks the Place sources and the three recipe
hashes, and carries no code store: a recipe that uses core work cursors
assembles only against the compiler cache that checked its sources. Each
deployment checks the kit's sources with the kit's toolchain, requires the
three locked hashes, and gives the launcher that same cache.

The row contracts hash the method: its version, both class memory allowances,
the publication mode, and each arm's placement and transport. A kit locked under another method is refused. For a private local integration smoke, run
`python3 bench/cross-place/cross_place_bench.py smoke KIT OUTPUT`. It runs
two warmup and three measured calls per workload and arm. The smoke needs
local loopback sockets and a disk-backed temporary directory.

The rows follow the same A/A admission and A/B receipt rules as the existing
nightly workloads. The first HEAD with the new kit uses the existing rebase
path if the previous baseline lacks that kit.

## Real-link laws

Build the law kit from the release toolchain, then run the cases. The crash case uses the ordinary Directory filesystem.

```sh
export HIRSEL_CACHE_DIR="${HIRSEL_CACHE_DIR:-$HOME/.cache/hirsel}"
export HIRSEL_JOBS=2 HIRSEL_MEMORY_LIMIT=8G
tools/capped python3 bench/cross-place/cross_place_bench.py prepare TOOLCHAIN LAW_KIT --laws
tools/capped python3 bench/cross-place/cross_place_bench.py \
    laws LAW_KIT OUTPUT covered-reads idle-floor admission held-release drain mid-call-close
```

The covered-reads case sends two 64-byte arguments, a 65-byte argument and
another 64-byte argument to each placement. The near reader must answer its
64-byte reads over the link, reusing its first queue and reopening a fresh one
after the 65-byte read. A covered read off that link has no carrier, because
the Front refuses a class child's birth-label path: the 65-byte read and every
apart read must fail with `ConnectDenied`. The launcher log must show exactly
two Tier 0 opens.

The law holder binds a named caller for recovery. The fence and drain cases
use Linux FUSE, `fuse-overlayfs`, `fusermount3`, and a C compiler to hold one
write to the holder's active Directory journal. The caller checks for an early
reply while that write is held. During drain, the holder must send the reply,
close the link and exit within its two-second grace period. The mid-call close
case checks the replacement link in the launcher log and reads back the cell
after settling the pending write.
