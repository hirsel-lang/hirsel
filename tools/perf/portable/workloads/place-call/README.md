# Calls between Places

Each caller keeps a single `places.Ref` and makes one synchronous `RunningOnly`
call at a time. The callee is a registered Runner `place_entry` with an in-memory
Store. It receives a one-element list of u64 and returns three times its element
plus the callee number. The caller checks by addition. The load driver also
checks the caller, sequence, destination, reply and total. A refusal, lost
reply, wrong result or unsuccessful slot exit fails the sample.

## What changes between arms

Both arms run the same checked image. In **pack**, all slots run in one
`pack-worker`. In **wire**, the callers run in a second worker process on the
same host. Each slot has its own Places and lifecycle sockets. The driver
uses the worker launch protocol from
[`packed_startup.c`](../../../../../runtime/hirsel-serving-linux/tests/packed_startup.c)
and the reference exchange from
[`packed.hirsel`](../../../../../runtime/hirsel-serving-linux/tests/packed.hirsel).
It acts as a fixed launcher for the known births and entries, confirms the
references, relays `HostPlaceCall` and returns the Runner's `PlaceCalled`.
The measurement excludes Catalog, placement decisions and the general
launcher's authority tables.

The same-pack arm also uses the wire. `core/core/places.hirsel` encodes
`call` through `call_io`. The compiler binds lifecycle operations in
`lower_place.hirsel` and lowers the reference operation in
`lower_designation.hirsel`. In `runtime/hirsel-direct-shells/adapters/place_call.hirsel`
a warm call sends opcode 23. `core/programs/platform/workload_launcher-places.hirsel`
chooses the accepted serving child and writes the lifecycle command.
`runtime/hirsel-serving-linux/packed.hirsel` passes the streams even to
colocated slots. Runner reads the command in `runner-host-wire.hirsel` and
dispatches it in `runner-place-relay.hirsel` and `runner-place-call.hirsel`.
`PublicOnly`, `SamePack` and `AnyHostLink` govern `places.wire` only. This
comparison estimates the effect of separating processes. It cannot isolate
the common framing, socket, scheduling or grant costs.

## Measurement

Every caller warms up for 128 checked calls and then makes 2,048 measured
calls. The driver starts the clock and inherited user instruction counter
at the common release barrier and samples both when the last caller finishes,
before retrieving the latency lists. The driver admits two calls per callee
at once, FIFO, in both arms. Callers include queueing in their elapsed times.
An unpaced 16-to-1 probe stopped at the first `Busy` (10). The grant mint
has one inbox slot. No calls are retried.

Rates use the complete interval. Percentiles use nearest ranks over all
caller samples. Instructions cover the driver and all pack workers. RSS sums
their resident sets at the end barrier, counting shared pages per process.
The guest's timed window excludes startup, authority confirmation and sample
export.

Use the [portable runner](../../README.md) with `--rows place-call` on x86-64
Linux with user instruction counting enabled. Two samples per engine cycle
through pack, wire, wire, pack. The warm-up takes place inside each sample.
For a direct replay, set `HIRSEL` to the absolute path of the shared kit's CLI
and run from the checkout root on a quiet box. On hybrid CPUs restrict the
whole run to the performance cores.

```bash
set -euo pipefail
w="$PWD/tools/perf/portable/workloads/place-call"
out=$(mktemp -d)
make -s -C "$out" -f "$w/Makefile" WORKLOAD="$w" HIRSEL="$HIRSEL"
worker="${HIRSEL%/*}/toolchain/libexec/hirsel/pack-worker"
run_matrix() {
    local row
    for row in "1 1" "4 1" "4 4" "16 1" "16 4"; do
        "$out/load" "$worker" "$1" $row "$out"
    done
}
for round in 1 2 3 4; do
    for arm in pack wire wire pack; do run_matrix "$arm"; done
done
run_matrix pack
run_matrix pack
```

The [ABBA receipt](../../../discovery/abba/place-call.json) keeps every sample.
One arm observation covers the five shapes in order. It sums wall nanoseconds
and retired instructions and takes the largest end-barrier RSS. Each metric
reports the median of eight observations per arm and the larger arm's
relative noise from `portable/judge.hirsel` (`noise`, in percent).
The last two same-pack sweeps are the wall-time negative control.

## Recorded run

The source baseline was `2310a56d591` on main. The shared kit was
`156903db9dc`. Between those revisions, call lowering, the direct-shell
adapter, pack worker, Runner relay and grant mint were unchanged. The edits
in `places.hirsel` concern publish refusals and the addition in
`packed.hirsel` queries pool memory. Neither runs here. Both arms use the
same compiled plan. Absolute counts belong to this kit since other compiler
and runtime code changed.

The selected eight-vCPU host was 99% idle over the second before the run.
All 1,511,424 timed answers including the controls matched, with zero
refusals. Splitting the packs changed median sweep wall time from 3.533 s
to 3.292 s and user instructions by −0.01%. Discovery marked the receipt
pending. Initial load was 0.39 (limit 0.25), wall-time noise was 6.64% and
the same-pack control drifted 16.93% (limit 2% each). The placement
difference is smaller than the control drift. Both arms pay the wire cost,
so these measurements cannot bound the savings from bypassing the wire.

## Before classification at registration

The callee consumed about 98% of user instructions in both shapes. The
largest single operation was rebuilding the two schemas used to recognize a
Front policy entry. That check ran even for the ordinary `answer` entry.
The fixed C launcher accounted for 0.17% and 0.19% respectively. Its cost
says nothing about the authority tables in a full launcher.

These are estimated **user instructions per checked call** in two separate
workers. Each sample contributes to one row. The columns begin with the
caller and callee processes, including their guest code. The C driver is
separate. Zero means no sample attributed. The short runtime names omit
`hirsel_core_`.

| Exclusive stage | 1→1 caller | 1→1 callee | 16→4 callers | 16→4 callees |
|---|---:|---:|---:|---:|
| Front policy schemas · `front_consult_entry` | 0 | 153,859 | 0 | 135,725 |
| Allocation, charge, drop and RC · `alloc_small`, `free_small`, `share` | 1,002 | 66,196 | 1,174 | 64,844 |
| Task, channel and cell synchronization · `run_one`, `park_word`, `latest_read` | 0 | 61,890 | 70 | 68,767 |
| Copies and clears · `pack_memmove`, `pack_bzero` | 0 | 34,383 | 94 | 30,144 |
| Runner turns and relay · `head_until_wait`, `head_call_event` | 0 | 18,418 | 0 | 18,091 |
| Socket I/O and waits · `live_recv_bounded`, `host_send_pair` | 2,380 | 3,588 | 1,949 | 17,219 |
| Framing and link locks · `place_issue`, `read_lifecycle_commands`, `decode_control` | 2,067 | 12,378 | 2,231 | 12,380 |
| Grant, birth and control checks · `lists_host`, `stamped_place_key` | 250 | 12,318 | 423 | 11,879 |
| Store upkeep · `journal_drain_groups`, `attention_mark` | 0 | 11,003 | 0 | 8,762 |
| Clock reads · `host_clock_gettime`, vDSO | 1,002 | 6,099 | 705 | 5,493 |
| Argument and reply codec · `validate_argument`, `take_u64`, `encode_u64` | 751 | 2,153 | 892 | 2,267 |
| Step charging · `work_steps`, `draw_steps` | 0 | 1,495 | 0 | 1,395 |
| Grant mint · `mint_place_call`, `serve_mint`, `mint_once` | 0 | 239 | 0 | 436 |
| Workload guest · `drive`, `answer` | 125 | 179 | 235 | 87 |
| Unattributed | 689 | 2,810 | 493 | 7,258 |
| **Worker counters** | **8,266** | **387,008** | **8,266** | **384,747** |

The three process counters agreed with the independent inherited counter
within 0.001% in every run. Entries round independently. Of the callee
synchronization row, about 21.6k and 27.7k instructions sampled in or within
three frames of park, wait and wake functions. Including channel and task
work on the mint stacks gives 6.1k and 5.6k for minting. These subsets and
inclusive costs must not be added to the rows.

| Per call | 1→1 insns | Syscalls | Switches | 16→4 insns | Syscalls | Switches |
|---|---:|---:|---:|---:|---:|---:|
| C driver | 658 | 8.010 | 2.000 | 748 | 6.960 | 0.461 |
| Caller pack | 8,266 | 5.002 | 1.000 | 8,266 | 5.002 | 1.065 |
| Callee pack | 387,008 | 9.078 | 2.000 | 384,747 | 6.748 | 1.266 |
| **All processes** | **395,933** | **22.091** | **5.001** | **393,762** | **18.710** | **2.792** |

The warm request and reply use lengths, tags, identifiers and bounds.
There is no per-message checksum or signature operation on this route.
The mint runs the guest's bounded function returning its salt. No Store
transaction is submitted by `answer`, so there is no commit cost here.
The Store samples are Head maintenance, including checking journal and
index work. A handler that writes state would be a different workload.

### What could be reused

The figures below are ceilings from the sampled work, in 1→1 and 16→4
order. None measures a speedup. The first ceiling overlaps the second.

1. **Front policy classification, up to 219k and 196k including its
   allocations and copies.** [`call_permit`](../../../../../core/programs/runner/runner-place-call.hirsel)
   prevents an ordinary Place from calling a Catalog-only policy.
   [`front_consult_entry`](../../../../../core/programs/runner/runner-place-entry.hirsel)
   constructs the schemas for `FrontConsult` and `WireDecision` and compares
   both with the registered binding. The success path checks at preparation,
   before effects after minting, and before returning the
   [relay result](../../../../../core/programs/runner/runner-place-relay.hirsel).
   The first check accounted for about 77k and 68k, the next two together
   for 141k and 128k. Classification depends on the registered schema bytes.
   That fact could be established once per immutable binding and refreshed
   on replacement. A failed schema build cannot establish a classification.
   The security decision is still per call. Check live authority, source,
   allowed entry, generation, stamped birth, drain, cancellation and deadline
   at their existing boundaries. A cached positive permit on a Ref would
   ignore changes to those facts.
2. **Allocation and ownership, up to 67k and 66k.** The
   [allocator](../../../../../runtime/hirsel-direct-shells/kernel/base/memory.hirsel)
   manages charged blocks, sharing and reclamation. Temporary schemas alone
   account for 38.0k and 37.6k of this row. Reusing the classification could
   avoid that part. Independent arguments, replies and outstanding tasks
   still need owned lifetimes. Any reuse must preserve payer limits, refunds
   and isolation, including charged decoding of untrusted input.
3. **Task and channel synchronization, up to 62k and 69k.** The relay
   transfers work to the Head, waits for a [grant](../../../../../core/programs/runner/runner-mint.hirsel),
   and waits for permission and reply acknowledgements.
   [Channel waits](../../../../../runtime/hirsel-direct-shells/kernel/base/channel.hirsel)
   and [latest-value reads](../../../../../runtime/hirsel-direct-shells/kernel/base/cells.hirsel)
   synchronize ownership and live cancellation state. Per-call decisions,
   bounded admission, FIFO, cancellation and step charging must survive any
   change. Worker or channel storage could be long-lived only if each
   attempt retains its own completion and cancellation state. No measured
   fraction of these waits is known to be removable.

### How attribution was measured

On the eight-vCPU AMD EPYC KVM host `boat-overflow-1` (initial load 0.01),
the split arm ran 12 × 2,048 and 3 × 32,768 timed calls. All 122,880 answers
matched, with zero refusals. The source checkout was `39b8e03afcc`. The
shared kit, worker and plan digests match the ABBA run above. Counts apply
to that kit, including its codec implementation. The newer source has a
direct writer for some flat records. The permission and Front schema paths
examined here were unchanged.

A measurement-only copy of `load.c` opened Linux counters for the driver
without inheritance and for each worker PID with inheritance before launching
slots. Read differences across the existing warm and finish barriers give
`instructions:u`, `raw_syscalls:sys_enter` and software context switches.
These include the small barrier and counter-read cost. Kernel instructions
are excluded. The all-process instruction counter remained in place.

At the warm barrier the probe opened per-thread user instruction events
with IP and user call chain (28 frames) on the workers. Periods varied
between roughly 1.15M and 1.82M instructions for 1→1 and 1.97M and 2.33M
for 16→4. The reported series had no lost or throttled records. Resolve
the packed text addresses against each slot's `memfd:packed` mapping and
the assembled image's [named spans](../../../../../compiler/hirsel-packed-place/hirsel_mod.hirsel).
Resolve the worker against its ELF load addresses and symbols.

Pool samples by process and shape, then multiply each stage's sample share
by that process's counted instructions per call. Caller and callee sample
counts were 132 and 6,472 for 1→1, 352 and 17,652 for 16→4. Small rows,
especially on the caller, are approximate. Charge runtime primitives to
their own row first, with locks assigned by caller. Use the enclosing
permission, schema, lifecycle frame or value-codec operation for shared
helpers. The remaining Runner and Store code goes to their respective rows.

When an interrupt arrived in the kernel, a recognizable socket or scheduler
return address identified the user-side boundary. Other such samples remain
unattributed. This affects about 3.6k and 16.4k instructions in socket I/O
and 1.9k and 17.9k in synchronization. Treat those rows as estimates near
the syscall boundary. They cannot measure the cost inside the kernel.

The physical hosts available through `pick-box` had one-minute loads of
12.52, 29.61 and 37.80 at the timing check. None met discovery's quiet-host
limit, so the matrix was not repeated. The original receipt remains pending.

## Classifying the entry at registration

Runner now stores the result of `front_consult_entry` on the registered
worker. The Place owns the worker list. Each slot gains one logical byte
for a Boolean (48 to 49 bytes). The list charges capacity times slot size,
rounded up to eight bytes. Entry schema errors still return `Bounds` in
`host_definition` before classification or any worker slot allocation.
Replacing the registry replaces the worker and its classification together.
The live authority and caller checks still run at all three boundaries.

The comparison below uses the same split-worker probe and sample attribution
as above. Both arms used the shared compiler and worker at `156903db9dc`.
The guest's toolchain libraries came from `--libraries` with that compiler's
core and std, plus Runner, Store and claim_rule from `93f89c82d03` on main.
Only the treatment included the Runner change. The two plans had SHA-256
prefixes `f35b447e974a` and `4a9b6cc2d389`. Samples alternated before and
after on the same host. Each arm checked 24,576 and 98,304 calls with zero
refusals. The timing receipt is unchanged.

| User instructions per call | 1→1 before | 1→1 after | 16→4 before | 16→4 after |
|---|---:|---:|---:|---:|
| Front policy schemas | 154,263 | 0 | 133,888 | 0 |
| Allocation, charge, drop and reference counting | 69,418 | 31,642 | 68,799 | 28,506 |
| Task, channel and cell synchronization | 61,813 | 58,913 | 66,375 | 59,518 |
| Copies and clears | 32,473 | 10,854 | 33,498 | 8,842 |
| Runner turns and relay | 19,118 | 18,186 | 18,219 | 17,234 |
| Socket I/O and waits | 5,523 | 5,260 | 15,672 | 12,921 |
| Framing and link locks | 14,827 | 13,379 | 16,206 | 13,299 |
| Permission, birth and control checks | 13,057 | 14,795 | 13,150 | 12,583 |
| Store upkeep | 10,761 | 8,884 | 8,345 | 8,333 |
| Clock reads | 7,075 | 7,503 | 6,426 | 5,622 |
| Argument and reply codec | 2,185 | 3,034 | 2,946 | 3,059 |
| Step charging | 1,262 | 2,027 | 1,398 | 1,290 |
| Grant mint | 180 | 477 | 459 | 262 |
| Workload guest | 183 | 124 | 270 | 185 |
| Unattributed | 3,104 | 3,774 | 7,392 | 5,144 |
| C driver | 658 | 658 | 748 | 742 |
| **All processes** | 395,902 | 179,512 | 393,791 | 177,540 |

The stage estimates combine the two workers. Their separate instruction
counters give the following breakdown. Totals above use the inherited
counter, including the driver. Rounding accounts for differences of up
to two instructions per call.

| Process | 1→1 before | 1→1 after | 16→4 before | 16→4 after |
|---|---:|---:|---:|---:|
| Caller pack | 8,263 | 8,263 | 8,265 | 8,264 |
| Callee pack | 386,980 | 170,591 | 384,777 | 168,534 |

Before the change, 3,612 of 6,437 and 9,014 of 17,614 callee samples
included `front_consult_entry` on the stack. After the change, none of
2,861 and 7,706 did. The allocation and copying rows include the work of
building the schemas. The allocator and scheduler were unchanged.

## Joining the call body directly

In `c0edebbad4c`, `await_call_body` started a watcher at
`runner-place-relay.hirsel:257`. The watcher started and joined the body
(lines 229–230), then sent its result (245). Even success caused the relay
to cancel and join the watcher (271). In `4335018c6ea` the
[relay](../../../../../core/programs/runner/runner-place-relay.hirsel#L235)
owns the body handle. Dropping its per-attempt completion guard signals the
relay even on failure. The result travels through the join. A stop or expiry
still cancels and joins that same body before releasing any credit.

The split-worker probe above alternated the two plans on the eight-vCPU
AMD EPYC guest. Both used kit `156903db9dc` with Runner, Store and claim_rule
from `c0edebbad4c`. Only the relay changed. Plan SHA-256 prefixes were
`63a431b77718` and `5994f58f2a6c`. Each arm checked 12 × 2,048 calls at 1→1
and 3 × 32,768 at 16→4, or 245,760 in all, with zero refusals. The range of
each all-process series was under 0.03% of its median. Timing remains pending.

| User instructions per checked call | 1→1 before | 1→1 after | 16→4 before | 16→4 after |
|---|---:|---:|---:|---:|
| Driver median | 658 | 658 | 737 | 732 |
| Caller pack median | 8,261 | 8,261 | 8,265 | 8,266 |
| Callee pack median | 170,790 | 164,116 | 168,685 | 161,361 |
| **Inherited counter median** | **179,709** | **173,035** | **177,693** | **170,358** |
| Task, channel and cell primitives, estimated | 57,700 | 52,400 | 54,900 | 52,500 |

Medians are independent. The last row uses pooled sample shares per worker
and shape. It counts kernel functions in tasks, channel, cells, units and
idle, plus `park_word`, `dispatch_before_park`, `park_timed`, `yield_worker`,
`wake_workers` and `reset_stacks`. Assign lock leaves by their enclosing
function and kernel interrupts by the first user frame. Exclude memory
primitives and generated drops. This narrower grouping applies to both
arms here. Callee samples assigned were 961/2,847, 881/2,758, 2,511/7,724
and 2,377/7,327 in column order. Use the counters for the total difference.

### Where the relay waits

A separate run counted events in the callee pack with inherited Linux
uprobes on a copy of the same worker (`91bf09f35d7e`) across the warm and
finish barriers, 2,048 and 32,768 checked calls per arm. Probes perturb
scheduling. Figures include concurrent upkeep, ready queue changes and
work crossing the barriers. A wait can find its result already queued.

| Events per checked call | 1→1 before | 1→1 after | 16→4 before | 16→4 after |
|---|---:|---:|---:|---:|
| Task starts | 3 | 2 | 3 | 2 |
| Joins | 2 | 1 | 2 | 1 |
| Nonblocking join attempts | 1.00 | 1.00 | 1.66 | 1.54 |
| Cancellation requests | 1 | 0 | 1 | 0 |
| Sends / nonblocking sends | 6 / 6 | 5 / 7 | 6 / 6 | 5 / 7 |
| Receives / deadline receives | 8 / 5 | 8 / 5 | 7.99 / 5 | 7.99 / 5 |
| Nonblocking receive probes | 6.00 | 6.00 | 9.95 | 9.20 |
| Child parks / wakes | 6.02 / 6.02 | 5.01 / 5.01 | 3.88 / 3.88 | 2.34 / 2.34 |
| Channel wait registrations | 12.00 | 12.00 | 11.99 | 11.98 |
| Pool suspensions / wake claims / hand-offs | 0 / 0 / 0 | 0 / 0 / 0 | 0 / 0 / 0 | 0 / 0 / 0 |
| Lock / spin lock acquisitions | 75.00 / 74.04 | 67.00 / 72.02 | 74.14 / 71.59 | 66.04 / 68.93 |

Runner lines below refer to `4335018c6ea`. Count runtime calls at the
corresponding `hirsel_core_*` entries, including unsuccessful probes.

* In `runner-place-relay.hirsel`, intake spawns the relay (208) and
  `reap_calls` tries each live handle (106). The relay starts one body
  (240) and joins it (250 or 263). Completion sends one tag (7) to the
  stop-or-result wait (249). A join alone could miss a cancellation while
  the body blocks. The entry keeps its byte budget and step bound.
* Preparation (288, 299), mint (runner-place-call.hirsel 175–176) and two
  permissions (195, 205) use four request/reply pairs. The mint receives
  and answers at runner-mint.hirsel 68–71. The Head receives through
  runner-cutover.hirsel 108 or 114 and answers at runner-head-loop.hirsel
  1318 and 1285. The checks precede minting, effects and reply respectively.
* The relay waits for the last outstanding Head mark to close (326), even
  when a cancelled call has abandoned a queued decision. The writer pair
  (379, 383, 456, 498) holds the slot through the final cancellation and
  deadline check and FIFO write. Only then can `HeadWake` (345) prompt an
  otherwise idle Head to sweep the generation hold (runner.hirsel 842).
  These are twelve messages in all, plus the closure receive. Nonblocking
  sweeps and batching vary with the number in flight.
* In the worker at `156903db9dc`, count the waiting branch of
  [park_child](../../../../../runtime/hirsel-direct-shells/kernel/variants/live/tasks.hirsel#L511)
  and its removal at `finish_unpark` (588). Channel wait registration runs at
  variants/unobserved/channel.hirsel 66. A local task start does not imply
  a pool hand-off. Count `suspend_unit`, successful `claim_parked` and the
  [handoff insertion](../../../../../runtime/hirsel-direct-shells/kernel/base/units.hirsel#L783)
  separately. Count `lock` and `spin_lock` at base/memory_locks.hirsel 2, 21.
  Sampled callers include latest reads (base/cells.hirsel 165), channel
  access (base/channel.hirsel 286, 367, 423, 620) and child notices
  (variants/live/tasks.hirsel 335, 605, 639).

The law `place_call_settles_each_attempt_once` holds two entered bodies
while a third replies. It checks each terminal by ID, joins all three and
checks the starting byte credit after every round. Always stopping the
first active flight left one terminal missing and the law failed with
`Empty`. Restoring the ID match passed.

## Moving the live handles into the reply

The next comparison kept the preceding guest sources and kit, with the
direct join in both arms. The plans were `5994f58f2a6c` and `cbb336f27ebd`.
The same alternating split-worker series checked another 245,760 calls.
No call was refused. Every paired observation used fewer instructions.
The largest range divided by its all-process median was 0.16%.

| Per checked call | 1→1 before | 1→1 after | 16→4 before | 16→4 after |
|---|---:|---:|---:|---:|
| Callee instruction median | 164,099 | 163,534 | 161,676 | 161,186 |
| **Inherited instruction median** | **173,022** | **172,445** | **170,681** | **170,181** |
| Sender copies | 15 | 13 | 15 | 13 |
| Latest handle copies | 13 | 9 | 13 | 9 |
| Reference increments (`share`) | 77.00 | 70.99 | 76.95 | 70.95 |

The last three rows come from separate callee probes as above. The first
two kinds of copy contribute to the third row. Preparation borrows the
mint sender because the entry already takes an owned handle for its closure.
The job borrows its attempt inside the step bound, so it can still read
`entered` on failure. After the last permission check the relay moves the
Head sender and both flags out of its control, drops its outstanding mark
and waits for the remaining marks. The writer takes the cancellation flag
directly. A queued Head turn still needs independent handles and may outlive
the requester's wait.

The contention law now checks the cancelled ID before issuing a second
stop and tests a late stop between queuing and acknowledging a reply.
Giving the writer a snapshot instead of the live flag failed the late-stop
assertion. The restored law and both binding and mint checks passed with
the `79d4c1f7ecd` kit plus `25c02e01cf4`.

## Validating the birth without allocating a key at preparation

In `cfa383625ce`, `prepare_call_worker` discarded the second value from
`checked_call_worker` (runner-place-call.hirsel 137). That constructed a
codec buffer and decoded a PlaceKey. Preparation now borrows the birth
from the source after validating its spelling in `permitted_call_binding`.
Both permission replies still own their keys. The live checks, including
the one after minting, run in their original order.

The split-worker probe on kit `156903db9dc` compared plans `cbb336f27ebd`
and `ec12e8c6e054`, keeping the previous changes in both. All 245,760
answers matched with zero refusals. Each of the 15 pairs used fewer
instructions. All-process ranges were below 0.26% of their medians.
Separate callee probes counted calls to `alloc_small` and `free_small`.

| Per checked call | 1→1 before | 1→1 after | 16→4 before | 16→4 after |
|---|---:|---:|---:|---:|
| Callee instruction median | 163,523 | 161,619 | 161,322 | 159,389 |
| **Inherited instruction median** | **172,429** | **170,508** | **170,312** | **168,377** |
| Small allocations | 53.00 | 51.00 | 53.80 | 51.77 |
| Small frees | 40.00 | 38.00 | 40.79 | 38.77 |

Removing the birth check let an invalid caller pass preparation in the
contention law. Restoring it passed that law, the Front policy, binding
replacement and post-mint checks on `79d4c1f7ecd` plus `25c02e01cf4`.

## Sharing the stamped source within one attempt

At `2a0f6d1c84d`, `copy_call_control` cloned the two strings in
`CallSource` four times. The relay copies the control for the body and
preparation (runner-place-relay.hirsel 244 and 293). Each of the two
permission requests copies it once more (runner-place-call.hirsel 211).
Admission now wraps the source in one Arc for that attempt. All four
copies share it. The Head still consults the live registry on every turn.
Cancellation flags, deadlines, channels and outstanding marks keep their
original scope.

With the same kit `156903db9dc` and guest baseline, plans `ec12e8c6e054`
and `691d681c898a` checked 245,760 calls in all. Digests matched, no
calls were refused and every pair used fewer instructions. All-process
ranges were below 0.12% of the respective medians. The last three rows
come from separate callee probes.

| Per checked call | 1→1 before | 1→1 after | 16→4 before | 16→4 after |
|---|---:|---:|---:|---:|
| Callee instruction median | 161,696 | 157,596 | 159,448 | 155,404 |
| **Inherited instruction median** | **170,612** | **166,512** | **168,427** | **164,385** |
| Small allocations | 51.00 | 44.00 | 51.72 | 44.78 |
| Small frees | 38.00 | 31.00 | 38.72 | 31.78 |
| Reference increments (`share`) | 71.00 | 74.99 | 70.95 | 74.95 |

Substituting the first caller's birth in every control copy failed the
contention law at the second caller's birth assertion. Restoring the
attempt's source passed all four focused laws. The test kit
`79d4c1f7ecd` plus `25c02e01cf4` lacks the newer Front `reuse_port`
option. The laws used Runner and dependencies from `cfa383625ce` with
the current call, entry, relay and call-law files overlaid.

The two remaining argument copies at relay lines 244 and 294 warrant a
separate count. Preparation and the body may outlive their respective
waits, so both need ownership for as long as they use the bytes. A timed
comparison still needs a qualifying host.
