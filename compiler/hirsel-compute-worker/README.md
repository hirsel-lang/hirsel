# Compute worker

The unprivileged daemon on each Compute host. It takes `LISTEN_ADDRESS TLS_NAME`, accepts
attempts from the [coordinator](../hirsel-compute-coordinator/README.md) and hands each to
the root [job broker](../../runtime/hirsel-job-broker/README.md). It writes the
qualification that [Fleet](../../core/programs/fleet/COMPUTE-VERIFICATION.md) reads.

`config` holds the coordinator's approved set, plus:

* `chain.pem`, the service's certificate chain.
* `depot.addr` and `depot.name`.
* Optional [`compute.json`](../../docs/spec/compute.md#service-settings) for pricing, deadlines and test directories.
* `broker.socket`, the absolute path of the broker's socket.
* `worker.json` with a `safety` vector, `history_bytes` for sessions, replay and
  receipts and `supervisor_bytes` for concurrent broker tasks. JSON integers are strings.
  Both roles draw from the same funded vector.

At startup the worker takes `history_bytes` and the room for its own role probe off the
`funded` vector in `capacity.json`, and offers jobs only the rest. It does not start unless
one default job fits in that rest, so fund a host for its jobs plus one probe. `PROBE` in
[attempt.hirsel](attempt.hirsel) and `probe_room` in [owner.hirsel](owner.hirsel) set that
room.

The worker reads `capacity.json`, `cpu-pressure`, `meminfo`, `stat`, `incarnation` and
`rollout/` under `feed` and replaces `qualification.json`. Expose live Linux procfs
CPU pressure, memory and CPU time files under those names. Expose the cgroup v2
hierarchy read-only at `feed/cgroup`. Set `feed/cgroup-path` to the relative path
of the job delegation root, which the
[broker](../../runtime/hirsel-job-broker/README.md) creates when it starts. For a broker in
`/var/lib/jobs` under `system.slice/job-broker.service`:

```bash
printf 'system.slice/job-broker.service/hirsel-%s' \
    "$(printf %s /var/lib/jobs | sha256sum | cut -d' ' -f1)" >feed/cgroup-path
```

Each non-root ancestor must expose its memory, PID and CPU controls. A group without a
cpuset controller uses the CPUs of its nearest ancestor that has one. Missing headroom closes
new admission. A resource that runs short is offered as short on its own, so the coordinator's
`limiting` names it. A cordon or CPU pressure over the limit offers nothing. The worker verifies the Fleet incarnation again at checkout, takes two
CPU readings and subtracts outstanding promises from the resulting headroom.
Scratch is private tmpfs charged to the guest memory controller. Scratch and inode
budgets come from the dedicated allocation. `outbox` is the test publisher's
result directory. Its group must be the worker's, with the setgid bit set, for example mode 2770
owned by the publisher, so that the worker can read and remove each result. Otherwise a passing
test ends as `attempt custody is undecided`, exit 75. A drained cgroup failure with a recorded
memory or task peak becomes a declaration-bound resource failure, and a drained non-zero failure
with a 25-byte record becomes a declaration-bound job failure. An unknown drain
retains occupancy and cannot authorize another execution.

A job placed before a rollout can reach the worker after it. When the source arrives, the
worker reads `rollout/` again while the job holds its lease. It runs the job only if the
generation and epoch in the declaration match one of these:

* `active.json`, while it is unfenced
* the candidate in the journal, at the epoch after the active one. The candidate keeps that
  epoch once it is activated.

So a job declared before a generation succeeded itself is refused too. The worker also refuses
if `active.json` exists but cannot be read. Without an `active.json`, nothing has been rolled
out and a job runs under any epoch. The client reports `worker cannot start the job under
its rollout selection`, exit 75. Nothing has run. The caller runs the command again, which
declares a new attempt under the current selection.

Each offer and probe names the coordinator's attempt epoch. The worker refuses one older than
the newest it has heard and tells the newer coordinator how many older attempts still hold
room. See the coordinator's [observations](../hirsel-compute-coordinator/README.md#observations).

By default a test job gets `/tests/N` directories of 128 MiB and 8192 inodes from its own memory.
Scratch, the output limit and 448 MiB for the compiler that runs the tests come off first.
Each directory then takes 128 MiB and 16 MiB for its test's processes, up to 256 directories.
A default job gets three. `hirsel test` runs at most that many tests at once, whatever `-j`
asks for. A job too small for one gets none, and its tests share the scratch space.

```bash
hirsel build hirsel-compute-worker --release \
    --grant Args --grant Stderr --grant Clock --grant Random --grant Tasks \
    --grant ReadOnlyDir=config --grant Dir=feed --grant Dir=outbox \
    --grant "Net=Listen $IP/32 $PORT-$PORT;Connect $DEPOT_IP/32 $DPORT-$DPORT;Tls $DEPOT $DPORT-$DPORT Roots=sha256:$ROOTS" \
    --grant 'Exec=exec.hdata broker' \
    --grant 'Secret:tls=file:tls.key tls_serve' --grant 'Secret:token=file:link mac' \
    --grant "Secret:cache=file:cache tls_send($DEPOT)" -o compute-worker
./compute-worker '--hirsel-exec=exec.hdata broker' "$IP:$PORT" "$NAME"
```

The first argument approves the Exec policy at launch. Without it the program exits 103.
The policy allows only the broker's client mode:

```hdata
exec_v1.Policy(profiles: [
    ("broker", Profile(
        image: "/usr/libexec/hirsel/job-broker",
        argv0: "job-broker",
        args: [[Lit("request"), Lit("/run/hirsel-job-broker/broker.sock"), Any, Rest]],
        env: [],
        dirs: [("work", "/")],
    )),
])
```

The built program carries its Exec helper, so the worker host needs no toolchain to start
the broker client. Startup requires an uncordoned broker and an exclusive custody probe.

## Evidence

`qualification.json` holds a list with one row for each activation that needs evidence:

* the active selection, while it is unfenced.
* a `prepared` or `refused` candidate that follows it, with the next epoch and the active
  generation as its previous one. If it is the active generation again, it counts only once
  that selection is fenced.

A row belongs to one candidate, epoch, previous generation and policy. Activation changes
none of these, so a candidate's row stays good when it becomes the selection. A new epoch is a
new activation, even of the same generation. It starts with no proof and needs a new build and
a new passing test, each started and ended under it.

A candidate's build and test come from a separate qualification client whose own
`rollout/active.json` names the candidate. The ordinary client reads the real selection and
refuses any generation that is fenced or not selected.

Only an ordinary build counts, never a release build. A release record's name depends on
values in the sealed result, which the worker never sees, so it cannot look the record up in
the Depot. The qualification client's configuration must therefore have no `release.policy`
or `release.audience`.

Every five seconds the worker replaces the rows for its own generation, or writes nothing if
any fact is missing. Fleet then sees the old ones expire. Workers of two generations can
share the file. Each takes `qualification.lock`, reads the rollout and the file again, and
keeps the other generation's row, with its own time, while that row is wanted and less than
30 seconds old. The lock is never held across a broker call and ends with its process.

* `build_record` and `test_record` are the broker's current copies of the launcher's
  records, for attempts this process ran itself.
* `depot_verified` means the worker read that build's signed record back from the Depot.
* `wrong_role_refused` means the build role said that a test request, which had passed under
  this activation, was for the other role. Only the launcher's status 76 with a drained record
  counts. A failed launch, a timeout, a malformed request or any other status shows nothing.
  The test role's refusal of a build request is a separate fact, which this row does not claim.
* `holder` is what the broker read: `cordon`, `exclusive` or empty for free. If the broker
  could not read it, no row is written.
* `drained` means the exclusive lease was free with nothing in flight. Only the candidate's
  own worker asks, and only while the selection it replaces is fenced. If the fence lifts
  before the row is written, the row is dropped.
  Whoever writes `rollout/active.json` must lift a fence only by activating the next epoch, never
  by clearing it under the same epoch, so a drained row can count for only one fence. Activation
  relies on this row and does not check the lease itself.

`at_ms` is the time of the row's oldest check, taken before the question was asked. The
rollout, the reservation, the cordon, the drain and both records are read again for every row.
The Depot lookup and the role probe cost more, so they are repeated once the older of the two
is ten seconds old, and `at_ms` is never later than either. If one gets no answer, its last time
stands and the row grows old. If it gets the opposite answer, the fact is gone and no row is
written until a later check restores it.

The pin's `run` is the node's Fleet incarnation, and the worker exits when that changes.
Restarting it discards its evidence, so run a build and a test again. The broker keeps the
old records, but they name an earlier process's attempts. Until the new ones pass, receipts
for that worker lapse, including those of the active selection.
