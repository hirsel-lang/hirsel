# Simulation filesystem

`mount` starts serving an image (for example, `new()`) on a fresh `Dir`
with zero public `DirRight`s and no injected faults. `mount_with_rights` does
the same while granting the supplied `List[host.DirRight]` (rejecting duplicate
rights and host-path rights `DiscoverCwd` / `ReadRoot` with `Denied`). The port
is charged to the caller; the server runs on its own explicit task budget.
Finish using the directory and its file handles before joining the task. The
server returns the image and closes its port at run quiescence; the old handles
cannot reach a later mount. Joining the server of one mount leaves the other
mounts open. When every task waits and none of them joins an idle server, the
run ends one of the idle servers, which can be this one.

`power_cut` joins that task and applies `crash` with the supplied plan. Mount
the returned image to inspect what survived. For I/O faults or a cut while an
operation is in flight, use `provide.dir` and the lower-level `serve` variants.

`host.sync` makes the current file bytes and length durable. `host.sync_dir`
makes the direct children of that directory durable, and `host.sync_dir_at`
those of the directory it names. `crash` recovers the
durable state, the prefix of later file changes selected by the plan, and a
subset of the name changes inside that prefix. Directory entries point to
inodes, so saving a name and saving the bytes it names are independent.
Live entries, version history, `NameChange` leaves and `IoEvent` name maps use
exact byte names. A text path and byte component address the same entry when
their bytes match. Only diagnostic receipt paths are rendered as text: a path
that is not UTF-8 is `bytes:` followed by its full path bytes in hexadecimal.

A name change is a create, `mkdir`, remove or rename that no `sync_dir` of
its directory has made durable. `crash` first picks its cut and tears the
pending writes. Then, if any name change lies at or before the cut, one
`pick(3)` keeps none of them, all of them or a subset, and a subset takes
one `pick(2)` per change in operation order, keeping it on 1. A rename is
one change: both names move or neither does. A change is dropped all the
same when a name it touches no longer holds the inode it held when the
operation was issued, as when a rename's source was created by a change
the cut dropped. So a later change can survive without an earlier one, and
keeping all of them gives the image of a plain prefix cut. `name_changes`
returns each change the last `crash` reached, in operation order, as a
`NameChange`: the leaf names it removed (`from`) and installed (`to`), and
whether the image kept it.

Last, if two files hold unsynced changes or a buffered overwrite can tear,
one `pick(4)` chooses how buffered data reached the disk. On 0 it went in
order, and each file keeps its writes at or before the cut whole. Otherwise
each such file after the first draws its own cut, in inode order, and the
buffered overwrites that a file's cut keeps are torn by sector. These draws
come after every other, so other unsynced files never move the words by
which a script names the cut, a torn sector or a name change.

A plan applies faults by the zero-based order in which the server takes
operations, excluding release notices. `Eio` refuses the operation.
`SyncUnknown` reports EIO and uses the plan to decide whether the barrier
took effect. `WritebackError` on a nonempty buffered write leaves its new
bytes readable in cache and ineligible for persistence. The next `host.sync`
or `host.write_behind` with a nonzero offset on each handle that was open at the fault
reports EIO once, so a sync after a failed `host.write_behind` can succeed over the loss. Handles opened
later start with the error already observed. A clean retry can persist other
writes while the stranded bytes remain readable until a power cut. Rewrite
the range and sync to make its new bytes survive a cut. Closing releases the
file and its lock even when close reports EIO.

`Corrupt`, `Misdirect` and `LostWrite` acknowledge a nonempty write.
`Corrupt` flips one bit in the written range. `Misdirect` leaves the
intended range alone and writes the original bytes to an adjacent range in
the same file. `LostWrite` leaves the old bytes and length in place.
Reads and stats see the damaged version. The image keeps the intended
bytes separately, and sync and crash retain the damage with its version.
Later successful writes update both versions.

`Rot` damages bytes at rest. Before serving a request, the server draws
`sim.world.rest_fault` once if the plan's rot chance is nonzero and the site
has no scripted fault; a scripted `Rot` at the site needs no draw. On a rot
it picks one byte uniformly from the durable bytes of the files that have a
name, then one of its bits, and flips that bit in the bytes the disk
presents. The request is then served as usual. The flip is in the durable
version, so every later read sees it and `crash` keeps it; only a later write
of that byte hides it. A newer, unsynced version of the file presents the
flip too unless it has rewritten the byte. An image with no durable file byte
draws no byte and does not rot. A rot sends one receipt: `op` `"rot"`, the
inode and path, the byte offset as `at` and `landed`, `len` 1, `fault`
`Some(Rot)` and outcome `Rotted`. No `Undelivered` receipt withdraws it.

A write on a `Durable` or `Direct` handle has two events (docs/spec/core.md,
Host files). Its bytes are readable once the server takes it. They are
durable once its success is delivered, with any metadata needed to read
the written range back. The crash cut still chooses whether to keep earlier
buffered writes outside that range. When the write is refused with `Eio`,
or its success is never delivered, the bytes stay readable and the image
records the write as pending. Explicit `host.sync` of the file persists the
whole eligible image. A later successful durable write supersedes earlier
writes within its own range. `crash` tears a pending write
instead of cutting it whole: after its cut pick it calls `sim.fs_disk.tear`
for each pending write, in inode order and then issue order, which keeps a
drawn subset of the write's 512-byte sectors over the bytes the cut kept.
Pending records are charged to the simulation's memory budget. Exhaustion
fails the run rather than losing a write. With no pending write, no sector
choices are drawn.

`torn_writes(fs, mut out)` appends one `Torn` receipt to `out` for each
write the last `crash` tore. Each carries the serve and site of the write, its range, and a
`sim.world.Tear` naming the candidate extents and the extents kept. Its
`path` is the file's name after the cut, empty if the cut kept none.

`serve_tapped` serves like `serve` and also sends a `sim.world.Receipt` on
its tap for each fault it delivers and each damaged read it answers, before
the reply. A receipt names the serve (`mount`, counted per image), the fault
site, the operation, the inode and its path, the requested range and, for a
write, where its bytes landed, plus the image's operation count and crash
count for ordering. `Refused` is an Eio refusal or, without a
fault, a write a full disk refused, `Barrier(advanced)` a failed
sync, `Acknowledged` a damaging write, and `DamagedRead` a read or stat whose
answer differs from the intended bytes, reported once per inode version per
serve. When a reply that would show a fault is not delivered, an
`Undelivered` receipt for the same site follows. `Persisted` follows an
`Acknowledged` write on a `Durable` or `Direct` handle, and a sync that
advances a file holding write damage: that reply made the damage durable.
A `Refused` receipt for a write on a durable handle carries the range the
refused write left readable. Receipts are for test
oracles; the server never reads them back. `receipts_dropped` counts
receipts the server could not send because the tap was full or closed.

A served `Dir` from `provide.dir` or `mount` starts with no public rights.
`plant_link(mut fs, path, target)` adds a durable symbolic link, dated 0, to an
image between two servers. Every simulated inode tracks its owner `uid: u32`
(default `1000`), permission bits `mode: u16` (`0..=0o777`, masked by the
image's `umask`, default `0o022`, on creation), and a deterministic monotonic
`changed_ns` driven by the simulated clock and mutation counter. POSIX metadata
returns the same inode as `stat`, device 1 and group 1000. Between servers,
`set_effective_uid(mut fs, uid)` configures the `euid` reported by
`dir.effective_uid` and assigned to new entries, `set_umask(mut fs, mask)`
configures the creation umask, and `set_metadata(mut fs, path, uid, mode)` sets
an existing entry's owner and permission bits (using `""` or `"."` for the root).

Use `serve_observed(mut fs, mut out, mut plan, c, take port)` to append
completed file reads, file changes, whole-file persistence, renames and directory
syncs to `out` in serving order. `FileRead(inode, offset, count)` records
the bytes delivered by a read at its starting offset. Renames and directory
syncs include the directory's current names and their inode identities.
A failed sync does not enter this trace, even if its persistence outcome
is unknown to the caller. The server returns when the mount closes.

`serve_tapped_gated(mut fs, mut plan, c, take port, take tap, take gates, ops)`
serves like `serve_tapped` and accepts `ServeGate` commands (`ArmStop(after,
scope, fired)` and `Disarm`) on `gates` to freeze the mount before served op
`after` within `GateScope` (`AllOps`, `WriteOrBarrier`, `BarriersAndRenames`,
or `SyncDirs`, covering `rename`, `sync`, `sync_dir`, and `sync_dir_at`), replying `Closed`
to op `after` and later ops, signaling `true` on `fired`, and publishing
cumulative `GateCounts` to `ops`.

Send `Unmount` and issue a directory operation to wake the port. The server
returns its image before applying that operation. Old handles see a sealed
port. Other nodes and their clocks keep running. Apply `crash` to the returned
image before mounting it again to simulate power loss.

`serve_scheduled(mut fs, mut plan, c, take port, take schedule, take tap,
take gates, take ops)` serves like `serve_tapped_gated` through one bounded
scheduler. `Schedule(tasks, wake, holds, limit)` names the tasks that run its
timers and hold waiters, the root `Dir` paired with `port` (`wake`), an
optional channel of `Hold`s, and the most requests that may wait at once.
Each read, write and sync draws a service time from the plan's
`sim.world.Latencies` (`set_latencies`; reads, writes, and `sync`/`sync_dir`
each have a `Latency(min, mean)`); a request with no hold and no delay is
served at once, as by `serve`. Waiting requests finish in order of due time
and then arrival, so independent requests complete out of order. A write
waits behind an earlier issued write whose byte range it overlaps on the same
file. A `close` of a handle waits for that handle's requests. All other
operations keep being served.

A write that waits is issued first: its bytes are readable, and a `sync` of
the file covers it, while its reply is owed. Its success is delivered when it
falls due, which makes it durable as an immediate delivered write would; a
`sync_dir` does not cover it. A withdrawn or refused reply leaves it pending
for `crash` to tear.

A `Hold(scope, stage, release)` on `holds` is taken by the next write it
matches: `AnyWrite`, or `Appends` (a positioned write on a `Direct` handle or
at a nonzero offset on a `Durable` one). The server sends a release sender on
`release` and the write waits until `()` arrives. `BeforeIssue` holds the
request unapplied: a release applies it if its caller is still live, and a
dropped release or a cancelled caller answers it `Closed` with no effect.
`BeforeReply` issues the write first and holds only its reply: a dropped
release answers `Closed` and leaves the write pending. After the mount ends,
`holds_applied(fs)` counts holds that held a write and `holds_skipped(fs)` the rest.

A request that would wait when `limit` already wait is refused with
`Other(11)` (`EAGAIN`), never queued past the limit; `queue_exhausted(fs)`
counts those refusals. When the mount stops, every waiting request is
answered `Closed`; an issued durable write stays pending, so a `crash` of
the returned image may tear it.

## Cross-Unit simulated world (`hirsel test --all --sim`)

When `d` is a world-level simulated `Dir` bound by `hirsel test --all --sim`,
these operations control its `WorldSimFs` mount directly across Units and
record each mutation as a crossing point:

- `crash_dir(d)` applies a seeded crash cut to the mount backing `d`.
- `power_cut_dir(d)` rolls back all unsynced file and directory changes strictly
  to their last `host.sync` / `host.sync_dir` barriers and tears pending durable
  writes; `torn_writes_dir` names the extents each tear kept.
- `rot_dir(d)` flips one seeded bit of a durable file byte and returns whether
  any durable named file byte existed.
- `torn_writes_dir(d, mut out)` appends `Torn` receipts from the last crash or
  power cut.
- `receipts_dir(d, mut out)` appends every diagnostic `Receipt` recorded on the
  mount.
- `name_changes_dir(d)` returns the pending `NameChange` records reached by the
  last `crash_dir`.
