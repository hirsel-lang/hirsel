# Launch settings

<!-- `hirsel settings describe launch` prints this file. Each launch declaration has a row keyed by its qualified name (SET-5). -->

<a id="build-root-limit"></a>

## `build.root_limit`

Accepts a `u64` in bytes from 288 through 18446744073709551615. Development Place builds and the local dev Place profile default to 1610612736 bytes. Other development builds default to 67108864 bytes. The compiler accepts an omitted root limit in either profile.

Sets the executable's root allowance. The limit contributes to its identity. A managed Store writer funds its archive worker from this allowance.

<a id="build-native-instance-limit"></a>

## `build.native.instance_limit`

Accepts a `u64` in instances from 1 through 4294967295. Defaults to 65536 instances.

Bounds the number of reached instances in one source-native entry walk. Applies to build, run, native test, source tape replay and debug bundle. Recursive instantiation has its own bound.

<a id="build-workers"></a>

## `build.workers`

Accepts a `u64` in workers from 1 through 1024. Defaults to max(1, C - P), where C is the CPUs the process may run on when it starts and P is the pinned foreign interfaces in its reach.

Sets the worker count of a standalone executable's unit pool. Absent from the executable's identity, the recipe and every pass key. Recipes and embedded images ignore the manifest's worker count and refuse explicit assignments. Place launches use their host's worker settings.

<a id="tests-root-limit"></a>

## `tests.root_limit`

Accepts a `u64` in bytes from 288 through 18446744073709551615. A manifest test suite defaults to 67108864 bytes. Required for an ad hoc test run.

Sets the default root allowance of each isolated test child.

<a id="tests-runs-root-limit"></a>

## `tests.runs.root_limit`

Accepts a `u64` in bytes from 288 through 18446744073709551615. Inherits the suite's `tests.root_limit`.

Sets the root allowance for this named test alone.

<a id="place-n-place"></a>

## `place.n_place`

Accepts a `u64` in bytes from 1 through 18446744073709551614. Defaults to 16777216 bytes.

Sets the registration allowance used by Describe, install and serving. A build takes the package's `Place.n_place`, and `--set place.n_place` replaces it. The value must fit the root allowance. In a release it contributes to the recipe identity.

A macOS executable cannot carry the allowance. A macOS build does not use the package's value and refuses `--set place.n_place`. An `sdk` or `call` command that describes a built macOS executable uses its own `--set place.n_place`, or the default.

<a id="build-place-timeout-ms"></a>

## `build.place_timeout_ms`

Accepts a `u64` in milliseconds from 1 through 18446744073709. Defaults to 10000 milliseconds.

Bounds the local Describe child, or the Preview child of `hirsel build --manifest`. Expiry kills and reaps the child before returning.

<a id="cli-call-timeout-ms"></a>

## `cli.call_timeout_ms`

Accepts a `u64` in milliseconds from 1 through 18446744073709. Defaults to 30000 milliseconds.

Bounds manifest fetches, connections and calls for `hirsel call` and `hirsel mcp`. A timeout after a possible send leaves the remote outcome unknown.

<a id="host-idle-ms"></a>

## `host.idle_ms`

Accepts a `u64` in milliseconds from 1 through 18446744073709. Defaults to 30000 milliseconds.

Makes an idle Place eligible for passivation. Pending durable wake obligations still govern wakeup.

<a id="host-require-cgroups"></a>

## `host.require_cgroups`

Accepts `0` (the default) or `1`. With `1` a Linux host refuses to start
without a writable cgroup v2 delegation with memory control. With `0` the
host can start without cgroups. In that case the startup log and `hirsel status`
report that cgroup memory and CPU limits are not enforced. Swap limits, packed
worker memory accounting and OOM reports are unavailable. Shutdown uses
process groups, so descendants that leave their group can survive.

<a id="host-guest-max-ms"></a>

## `host.guest_max_ms`

Accepts a `u64` in milliseconds from 1 through 18446744073709. Defaults to 300000 milliseconds.

Bounds the lifetime of a new guest grant for a browser or a hosted reader.

<a id="host-browser-handoff-ms"></a>

## `host.browser_handoff_ms`

Accepts a `u64` in milliseconds from 1 through 18446744073709. Defaults to 30000 milliseconds.

A browser sign-in code expires after this interval or when its grant expires, whichever comes first. Redeeming a code consumes it.

<a id="host-operator-rollback-revisions"></a>

## `host.operator.rollback_revisions`

Accepts 1 through 4294967295. Defaults to 8, including the current revision.
A value of 1 keeps the current revision alone for new rollback requests. A pending
rollback retains its original window until the head settles, even across a restart.
Running releases remain collection roots independently of this setting.


<a id="host-front-drain-ms"></a>

## `host.front_drain_ms`

Accepts a u64 in milliseconds from 1 through 18446744073709. Defaults to 30000 milliseconds.

A change to a Place class allows an existing Front connection this long to finish if it no longer fits the new ceiling. A grant end or an earlier expiry still closes it first.

<a id="host-operator-require-approval"></a>

## `host.operator.require_approval`

Accepts `0` or `1`. Defaults to 0.

Set it to 1 on the host that controls deployments. Each deployment then waits for one [decision](spec/cli.md#deciding-a-held-deployment) on all its members, also when only code changed. The installed releases keep serving until then. A release that an operator [parked](spec/fleet.md#unattended-releases) was decided when it was parked and does not wait again.

<a id="host-operator-admission-ms"></a>

## `host.operator.admission_ms`

Accepts a `u64` in milliseconds from 1 through 18446744073709. Defaults to 600000 milliseconds.

Bounds a new admission from its first Begin while source, recipe or confirmation input is arriving. Once input is complete, the deadline is `admission_ms` after the last completed worker step. Each valid completed step report resets it. The launcher and the assembly worker apply the same interval between completed steps of an assembly. The launcher also stops a Describe, Preview or Prepare of a deploy that makes no progress for that long; the deploy fails and the old version keeps serving. A looping or live-but-silent worker does not extend the deadline. Reattachment keeps the recorded deadline. A build that a new launcher session or a host restart stopped gets the whole interval again from that session. The time a deploy [waits for an admission slot](spec/launch.md) does not count. On a Fleet's controller host the value also bounds how long another host may take without progress to prepare an App before a move.

<a id="host-operator-cutover-pause-ms"></a>

## `host.operator.cutover_pause_ms`

Accepts a `u64` in milliseconds from 1 through 18446744073709. Defaults to 2000 milliseconds.

Binds the pause in the durable deploy row. A retry uses the same pause.

<a id="evolve-pause-rows"></a>

## `evolve.pause_rows`

Accepts a `u64` in source rows from 0 through 18446744073709551615. Defaults to 4096 source rows.

Maximum dirty source rows a prepared deployment may evaluate while writes are paused.

<a id="evolve-rounds"></a>

## `evolve.rounds`

Accepts a `u64` in rounds from 1 through 18446744073709551615. Defaults to 4 rounds.

Maximum catch-up attempts for a prepared row build, counting renewals and drift.

<a id="host-operator-source-bytes"></a>

## `host.operator.source_bytes`

Accepts a `u64` in bytes from 1 through 16777216. Defaults to 4194304 bytes.

Bounds the total file content of a new source tree. Source and manifest must fit the launcher frame together.

<a id="host-operator-manifest-bytes"></a>

## `host.operator.manifest_bytes`

Accepts a `u64` in bytes from 1 through 16777216. Defaults to 1048576 bytes.

Bounds the encoded source manifest before decoding. The complete request must also fit the catalog and transport.

<a id="host-operator-reply-bytes"></a>

## `host.operator.reply_bytes`

Accepts a `u64` in bytes from 1 through 4294967295. Defaults to 67108864 bytes.

Bounds one complete logical reply. The host accounts for its wire headers and the client funds ordered reassembly.

<a id="host-operator-workload-page"></a>

## `host.operator.workload_page`

Accepts a `u64` in groups from 1 through 4294967295. Defaults to 64 groups.

Limits the catalog rows scanned per workload page. The cursor resumes after the last scanned group.

<a id="host-operator-event-retention"></a>

## `host.operator.event_retention`

Accepts a `u64` in events from 1 through 4294967295. Defaults to 256 events.

Reserves the volatile lifecycle history at host open. A cursor older than the first retained event reports a gap.

<a id="host-operator-event-page"></a>

## `host.operator.event_page`

Accepts a `u64` in events from 1 through 4294967295. Defaults to 64 events.

Limits matching lifecycle events per page. The cursor advances through the scanned events.

<a id="host-restart-backoff-first"></a>

## `host.restart.backoff_first`

Accepts a `u64` in seconds from 1 through 18446744073. Defaults to 1 seconds.

Sets the first delayed retry after an immediate retry. It must fit host.restart.max.

<a id="host-restart-max"></a>

## `host.restart.max`

Accepts a `u64` in seconds from 1 through 18446744073. Defaults to 300 seconds.

Bounds the doubling delay between eligible retries. Deployment identity still gates every retry.

<a id="host-restart-healthy-reset"></a>

## `host.restart.healthy_reset`

Accepts a `u64` in seconds from 1 through 18446744073. Defaults to 300 seconds.

A healthy run of this length resets the next retry to immediate.

<a id="host-gc-interval"></a>

## `host.gc.interval`

Accepts a `u64` in seconds from 1 through 18446744073. Defaults to 300 seconds.

Schedules a collection after reconciliation. Roots and live reservations govern each deletion.

<a id="host-gc-publication-grace"></a>

## `host.gc.publication_grace`

Accepts a `u64` in seconds from 1 through 18446744073. Defaults to 86400 seconds.

Protects recently published code objects during collection. Reachable or reserved objects remain protected at any age.

<a id="host-places-running"></a>

## `host.places.running`

Accepts a `u64` from 1 through 10000. Defaults to 64.

Bounds how many Places the host runs at once. A sleeping Place is not counted, so a host can hold more Places than it runs. A room reserved for a Place that moves in is counted. At the bound the host refuses to start another Place with `the host runs at most N Places at once (host.places.running=N)`; the Places that run stay up, and a Place that is due to wake waits until one of them sleeps. Refuses a reopen below the number of Places the Catalog has running.

<a id="host-places-delegation-depth"></a>

## `host.places.delegation_depth`

Accepts a `u64` from 1 through 64. Defaults to 16.

Bounds the number of grants derived in a chain from a direct Place reference.
Passing on a reference beyond that depth answers `DelegationDepth`.
A local attenuation counts when it first backs a delegation.

<a id="host-places-key-bytes"></a>

## `host.places.key_bytes`

Accepts a `u64` in bytes from 1 through 4294967295. Defaults to 256 bytes.

Bounds the application key of `places.ensure`. A longer key is refused `Full(KeyBytes(n))` before the catalog is read.

<a id="host-places-seed-bytes"></a>

## `host.places.seed_bytes`

Accepts a `u64` in bytes from 1 through 4294967295. Defaults to 65536 bytes.

Bounds the seed of `places.ensure`. A longer seed is refused `Full(SeedBytes(n))` before the catalog is read.

<a id="host-places-image-bytes"></a>

## `host.places.image_bytes`

Accepts a `u64` in bytes from 1 through 9223372036854775807. Defaults to 134217728 bytes.

Bounds the assembled executable and packed serving module of one open class template.

<a id="host-places-workspace-bytes"></a>

## `host.places.workspace.bytes`

Accepts a `u64` in bytes from 1 through 9223372036854775807. Defaults to 67108864 bytes.

The room each pack host keeps unspent for its packed Places' recovery, cut, checkpoint and reclaim phases. It widens a Place's root limit for one phase, never past the Place's `memory_bytes`, and takes the bytes back when the phase ends.

<a id="host-places-workspace-reserve"></a>

## `host.places.workspace.reserve`

Accepts a `u64` in bytes from 0 through 9223372036854775807. Defaults to 16777216 bytes.

The part of `host.places.workspace.bytes` only the closes of Places the pack host is stopping may take. It must be less than `host.places.workspace.bytes`.

<a id="host-places-workspace-hold-ms"></a>

## `host.places.workspace.hold_ms`

Accepts a `u64` in milliseconds from 1 through 18446744073000. Defaults to 60000 milliseconds.

How long a packed Place may hold workspace bytes. A Place holding them longer is stopped and returns by a claim.

<a id="host-places-import-mask"></a>

## `host.places.import_mask`

Accepts a `u64` from 0 through 127. Defaults to 79. Add the bits for the classes the pool may import. Pure is 1, metered 2, task 4, provider 8, foreign 16, exec 32 and launch 64.

A zero mask allows only modules with no imports. Each row still needs a host implementation and the applicable grants and installation authority. Fleet node status shows the configured mask under `settings`.

<a id="host-places-quarantine"></a>

## `host.places.quarantine`

Accepts 0 or 1. Defaults to 1. A packed Place failure or code fault blocks the same
image on this host until the operator lifts quarantine. Run
`pack-check unquarantine IMAGE_DIGEST` from the host state directory, using the
64 hexadecimal digits after `quarantine-` in the marker name. The command removes
that one marker and syncs the directory. Another fault can quarantine the image again.
A start that quarantine blocks says so, with how the earlier run ended while the host still
knows it.

Setting this to 0 ignores existing markers and stops recording new ones. Returning to 1
restores any remaining blocks. The host checks image integrity and format in both modes.

<a id="host-places-pack-processes"></a>

## `host.places.pack_processes`

Accepts a `u64` in processes from 0 through 4294967295. Defaults to 64 processes.

Caps the pack host processes one launcher runs across every serving pool, counting starting, serving and draining hosts until the operating system has reaped each. A start that needs another pack host when all are held is refused and retried; it never spills into another pool's host. Zero disables packed starts: an owner-pool Place then runs in its own process and a required pool is refused.

<a id="host-places-publish-slots"></a>

## `host.places.publish.slots`

Accepts a `u64` in admissions from 1 through 3. Defaults to 3 admissions.

Caps concurrent open class publications and reserves at least one launcher admission slot for operator requests.

<a id="host-places-publish-cpu-seconds"></a>

## `host.places.publish.cpu_seconds`

Accepts a `u64` in seconds from 1 through 18446744073. Defaults to 120 seconds.

Limits processor time (`RLIMIT_CPU`) per Source publish build child and law-gate child.

<a id="host-places-publish-memory-bytes"></a>

## `host.places.publish.memory_bytes`

Accepts a `u64` in bytes from 1 through 9223372036854775807. Defaults to 1073741824 bytes.

Bounds the memory (`HIRSEL_MEMORY_LIMIT`) of each Source publish build child and law-gate child.

<a id="host-places-publish-wall-ms"></a>

## `host.places.publish.wall_ms`

Accepts a `u64` in milliseconds from 1 through 18446744073709. Defaults to 300000 milliseconds.

Bounds the wall-clock time of each Source publish build child and law-gate child, inside `host.operator.admission_ms`. For the image build and Describe it bounds the time between completed steps, and each completed step starts it again. Expiry kills the child's whole process group.

<a id="host-fleet-move-refusals"></a>

## `host.fleet.move_refusals`

Defaults to 8. The controller remembers this many recent destination refusals per Place.
The count starts at 1. The host checks the Place row limit, and the controller checks
the space left in its Store after the move outbox, history and fixed fields.

<a id="host-fleet-host-lost-ms"></a>

## `host.fleet.host_lost_ms`

Accepts a `u64` in milliseconds from 2000 through 18446744073709. Defaults to 6000 milliseconds.

Sets how long an enrolled host can stay silent before the Fleet controller moves its Places to
other hosts. A smaller value shortens the outage after a host dies and moves Places on shorter
interruptions. The Store claim decides who may write, so no value lets two copies write. The
controller reads this number from its local host when the founder enrolls. A controller without
a local host, or whose local host does not answer at that moment, uses the default.

<a id="host-fleet-pack-gc"></a>

## `host.fleet.pack_gc`

The Fleet controller reads these numbers from its local host when the founder enrolls.
A controller without a local host uses the defaults. All values are unsigned integers.

Each setting below is one part of this group.

<a id="host-fleet-pack-gc-grace-ms"></a>

## `host.fleet.pack_gc.grace_ms`

Accepts a `u64` in milliseconds from 1 through 18446744073709. Defaults to 900000 milliseconds.

The minimum interval between two sightings of an unused object before its deletion. It must exceed the staging deadline.

<a id="host-fleet-pack-gc-staging-deadline-ms"></a>

## `host.fleet.pack_gc.staging_deadline_ms`

Accepts a `u64` in milliseconds from 1 through 18446744073709. Defaults to 60000 milliseconds.

The time a cut can remain in staging.

<a id="host-fleet-pack-gc-cut-quota-bytes"></a>

## `host.fleet.pack_gc.cut_quota_bytes`

Accepts a `u64` in bytes from 0 through 18446744073709551615. Defaults to 1073741824 bytes.

The space available for staging cuts.

<a id="host-fleet-pack-gc-max-deletes"></a>

## `host.fleet.pack_gc.max_deletes`

Accepts a `u64` in items from 1 through 18446744073709551615. Defaults to 32 items.

The combined deletes and upload aborts per round.

<a id="host-fleet-pack-gc-period-ms"></a>

## `host.fleet.pack_gc.period_ms`

Accepts a `u64` in milliseconds from 1 through 18446744073709. Defaults to 60000 milliseconds.

The interval between rounds.

<a id="host-fleet-pack-gc-lists-per-s"></a>

## `host.fleet.pack_gc.lists_per_s`

Accepts a `u64` in requests per second from 1 through 18446744073709551. Defaults to 10 requests per second.

The rate of bucket list requests.

<a id="host-fleet-pack-gc-worker-bytes"></a>

## `host.fleet.pack_gc.worker_bytes`

Accepts a `u64` in bytes from 1 through 134217728. Defaults to 8388608 bytes.

The memory budget of the background task.

<a id="host-fleet-background"></a>

## `host.fleet.background`

Accepts a `u64` in items from 1 through 64. Defaults to 1 items.

Sets the concurrent items of the Catalog's shared background scheduler.

<a id="host-recording-retention-days"></a>

## `host.recording.retention_days`

Accepts a `u64` in days from 1 through 213503982334601. Required when registering a recorded group.

Sets the requested tape pin lifetime. The host verifies that the absolute expiry fits before starting a recording.

<a id="host-remote-down-s"></a>

## `host.remote.down_s`

Accepts a `u64` in seconds from 1 through 18446744073. Defaults to 180 seconds.

The build host pauses reads and uploads to that remote for this long after a transport failure, including a refused connection or timeout. An HTTP 5xx response pauses them for at most 15 seconds. The first request after the pause tries the remote again.

<a id="host-remote-connect-s"></a>

## `host.remote.connect_s`

Accepts a `u64` in seconds from 1 through 18446744073. Defaults to 5 seconds.

The build host binds this when opening a remote cache. Bounds each HTTP connection attempt.

<a id="host-remote-read-s"></a>

## `host.remote.read_s`

Accepts a `u64` in seconds from 1 through 18446744073. Defaults to 30 seconds.

The build host bounds each HTTP read by this interval. After sending the request it waits at most 4 seconds for a lookup's first byte or 10 seconds for an upload's first byte, even if this interval is longer. Later reads use the full interval.

<a id="host-remote-record-bytes"></a>

## `host.remote.record_bytes`

Accepts a `u64` in bytes from 1 through 9223372036854775807. Default: required.

The build host binds this when opening a remote cache. Bounds each record received from or written to a depot.

<a id="host-remote-blob-bytes"></a>

## `host.remote.blob_bytes`

Accepts a `u64` in bytes from 1 through 18446744073709551615. Default: required.

The build host binds this when opening a remote cache. Bounds each blob received from or written to a depot, and the entries of each pack written, so a whole std side.

<a id="host-remote-work-bytes"></a>

## `host.remote.work_bytes`

Accepts a `u64` in bytes from 1 through 18446744073709551615. Default: required.

The build host binds this when opening a remote cache. Bounds the entries one lookup receives (a record and its blobs, or a whole std side) and each catalog and pack index. Must cover host.remote.blob_bytes.

<a id="host-remote-drain-s"></a>

## `host.remote.drain_s`

Accepts a `u64` in seconds from 1 through 18446744073. Defaults to 30 seconds.

The build host binds this when opening a remote cache. Bounds how long a request that exits waits for its uploads; the uploads left are dropped.

<a id="host-dev-rescan"></a>

## `host.dev.rescan`

Accepts a `u64` in milliseconds from 1 through 18446744073709. Defaults to 2000 milliseconds.

Sets the interval between workspace rediscovery passes.

<a id="host-dev-poll"></a>

## `host.dev.poll`

Accepts a `u64` in milliseconds from 1 through 18446744073709. Defaults to 20 milliseconds.

Sets the interval between child status polls.

<a id="host-dev-stop-grace"></a>

## `host.dev.stop_grace`

Accepts a `u64` in milliseconds from 1 through 18446744073709. Defaults to 5000 milliseconds.

Allows a signaled child this long to exit before forced termination and reap.

<a id="host-dev-ready"></a>

## `host.dev.ready`

Accepts a `u64` in milliseconds from 1 through 18446744073709. Defaults to 10000 milliseconds.

Bounds the wait for a Place open reply. Only the expected reply proves readiness.

<a id="host-dev-desk-timeline-bytes"></a>

## `host.dev.desk.timeline_bytes`

Accepts a `u64` in bytes from 0 through 1073741824. Defaults to 16777216 bytes.

Bounds in-memory history for one dev session across active and draining Places. Capture grants, transfers, retained snapshots and receipts share the bound. Oldest entries evict first. Zero disables history. Production hosts retain no history.

<a id="host-compiler-evaluate-steps"></a>

## `host.compiler.evaluate_steps`

Accepts 0 through 1099511627775. Defaults to 50000000. Sets the largest evaluation
step budget a workload can request through the Compiler grant.

<a id="host-compiler-evaluate-bytes"></a>

## `host.compiler.evaluate_bytes`

Accepts 0 through 536870912. Defaults to 16777216. Sets the largest evaluation
memory budget a workload can request. The input counts toward this budget.
The worker still enforces its process limits.

<a id="host-compiler-resident-idle-exit"></a>

## `host.compiler.resident.idle_exit`

Accepts a `u64` in seconds from 1 through 18446744073. Defaults to 600 seconds.

Exits after this idle interval once all launched clients have disconnected.

<a id="host-compiler-resident-collect-after"></a>

## `host.compiler.resident.collect_after`

Accepts a `u64` in seconds from 1 through 18446744073. Defaults to 1 seconds.

Returns free allocator pages after this idle interval.

<a id="host-compiler-resident-budget"></a>

## `host.compiler.resident.budget`

Accepts a `u64` in bytes from 0 through 18446744073709551615. Defaults to a quarter of the inherited memory limit.

Sets the resident byte threshold between requests. Eviction spares the current working set. An explicit threshold must fit the inherited limit.

<a id="host-compiler-resident-pressure"></a>

## `host.compiler.resident.pressure`

Accepts a `u64` in bytes from 0 through 18446744073709551615. Defaults to half the inherited memory limit.

Sets the resident byte threshold during a request. Only other working sets can be evicted. Past it, a request's link is not retained for incremental linking. An explicit threshold must fit the inherited limit.

<a id="host-compiler-resident-remembered-links"></a>

## `host.compiler.resident.remembered_links`

Accepts a `u64` in bytes from 0 through 18446744073709551615. Defaults to 268435456 bytes or the inherited memory limit, whichever is smaller.

Bounds the total executable and object bytes retained for incremental linking between requests. A link larger than the allowance is not retained. An explicit allowance must fit the inherited limit.

<a id="host-registry-min-age-s"></a>

## `host.registry.min_age_s`

Accepts a `u64` in seconds from 0 through 18446744073709551615. Defaults to 259200 seconds.

Minimum verified age for automatic selection. An exact version still needs valid inclusion and status proofs.

<a id="host-registry-witness-fresh-s"></a>

## `host.registry.witness_fresh_s`

Accepts a `u64` in seconds from 0 through 18446744073709551615. Defaults to 86400 seconds.

Maximum age of either current witness signature. Future timestamps refuse.

<a id="host-registry-worker-silence"></a>

## `host.registry.worker_silence`

Accepts a `u64` in seconds from 1 through 18446744073. Defaults to 60 seconds.

Bounds each wait to connect to a registry, to send to it and to receive its next TLS record. A request may take longer than this while the registry keeps answering.

<a id="build-recording"></a>

## `build.recording`

Defaults to false. Applies to a local source build or run. True selects the recording shell with capture initially off, for qualified standalone programs on Linux x86-64. Elsewhere it fails with `build.recording=true requires a local Linux x86-64 recording-capable target shell`. It is not a manifest field.

<a id="host-control-listen"></a>

## `host.control_listen`

The UDP address of the local Fleet controller. Defaults to `127.0.0.1:7443`.

<a id="host-operator-listen"></a>

## `host.operator_listen`

Accepts an `IP:PORT` at launcher startup and has no default. With an operator socket, the launcher binds operator and pairing QUIC profiles on UDP at this address.

<a id="host-edge-tls"></a>

## `host.edge.tls`

Says who ends TLS for connections to the plain HTTP port. `host`, the default, means this host does, so the plain port never opens a created Place by its birth label and answers an empty `403`. `proxy` is the operator's statement that a TLS proxy stands in front of the port. The port then takes direct Wire openings, browser asset requests and handoffs for `<birth>.<suffix>` as if they had arrived over TLS. The host infers nothing from a request header such as `X-Forwarded-Proto`. `proxy` needs `--ports HTTP` alone and refuses the start with an HTTPS port. In `host_v1.Host` it is `edge: Some(host_v1.EdgeSettings(kek: [], tls: Some(Proxy)))`.

With `proxy`, credentials cross the network unencrypted if anything but the proxy can reach the port. Bind or firewall it so that only the proxy can.

<a id="host-fleet-listen"></a>

## `host.fleet.listen`

Accepts an `IP:PORT` at launcher startup and has no default. Binds only with an operator socket. The port cannot be 0. On an enrolled host the launcher runs the Fleet link helper `fleet_link` on this UDP address; without it the host runs no link endpoint. `hirsel host run --joined` takes the address from the enrollment and refuses another one.

<a id="host-fleet-region"></a>

## `host.fleet.region`

Sets the host's optional, case-sensitive Fleet region label for reader placement. The label must be 1 to 128 UTF-8 bytes. The launcher reserves `-` for no label. Set it once, either in `host_v1.Host` or with `--set host.fleet.region=LABEL`. It requires an operator socket. The Catalog pins the label at enrollment and refuses a different label at startup.

<a id="host-bucket-cred"></a>

## `host.bucket.cred`

Says that the host holds the Fleet bucket's key. The only value is `sealed:fleet_bucket`: any other value, or a second row, refuses the launch by name. It has no default, but `hirsel host run --joined` sets it. The launcher never receives the key: host-run opens the sealed value `fleet_bucket` for each `code_publish` it starts, and without that value the deploy is refused with `CodeMissing`. Without this setting the catalog refuses a bucket-backed order with `NoCredentials` before recording its generation.

<a id="host-journal"></a>

## `host.journal`

`host.journal` holds a `store.StreamPlan` document for a streamed Fleet host, paired with `host.journal.op_ms` (positive milliseconds), `host.journal.lanes` (`COUNT,BYTES`, both positive: the helper's own client; the plan's `pool.lanes` sizes the lane pool that serves seats' object links), and `host.journal.janitor_share` (positive Store opening bytes). None has a default; setting any requires all four, an operator socket, and `host.bucket.cred`.
