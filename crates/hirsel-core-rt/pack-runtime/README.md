# Packed worker runtime

Use a workspace dependency on `local/pack_runtime` major 0 with authority
`[Foreign]`. Grant `Foreign=local/pack_runtime@0/runtime/Host` only to the
trusted supervisor. The package has native process authority. It does not
install signal handlers, change the parent's signal mask, start native threads,
retain Hirsel loans, load executable code or enter guest code on a Foreign call.
Keep one serialized owner per child, group and slot. The C names are the
declarations in [native.hirsel](native.hirsel) prefixed with `hpr_`.

## Processes

[The worker example](integration/probe.hirsel) nests `pack_ops.consume_image`
and `with_descriptor` around [runtime.spawn](runtime.hirsel). Borrow all
mapping sources through the call. Supply argv including argv[0] and the entire
environment. The C ABI takes NUL-terminated vectors and source/destination
pairs. A missing descriptor stays closed. Both platforms create a process group.
Linux requires a sealed executable and clone3. Supply a live group for atomic
placement. The creating OS thread must outlive the child for Linux parent death.
Run `harden` at worker entry before handling any secrets. Linux resets
dumpability at exec. Core size is always zero. Nonzero data and file limits
set soft and hard limits together. Darwin applies limits at worker entry and
refuses nonzero pre-exec requests. It uses the checked private clone path,
posix_spawn and a kqueue process event.

`observe(child, interrupt_fd, ms)` watches a borrowed interruption source
(e.g. the runtime stop relay, or -1 to omit it). It leaves both the interruption
and the child status unconsumed. `stop` selects TERM or KILL. `reap` returns
usage once. Dropping an unreaped child kills it and waits. OS errors are positive
errno values at the Hirsel boundary. -1 denotes a local argument or resource refusal.

Pass a trusted delegated directory fd and one leaf to `group`. Serialize name
changes under this delegation. Use `inspect` for device/inode, controller masks,
population and the cumulative oom_kill count (take a baseline before spawn).
`enable` accepts memory 1, pids 2 and cpu 4 as bits. `limit` accepts one of
these for memory.max, pids.max or cpu.max quota. Use `with_group` for nested
delegation. On shutdown use `kill_group`, `wait_empty`, `remove` then drop
the group. Dropping a borrowed existing group never destroys it.

## Execution

Before worker startup, install a process-lifetime [PackRuntime](pack_exec.h)
once with `hpr_install`. Use `HIRSEL_PACK_KERNEL_OPS` for grants, admission,
stop, close and Unit operations. The trusted installer supplies the checked
image loader, pinned registration and lease operations and the running Unit
lookup. Ordinary CLI launches have no installation and refuse these calls.
An offer is a worker-local identity for an already admitted image and its
authority. Never convey raw pointers or entry addresses through orders.
The loader compares the admitted plan and image and pins the same entry,
epoch and resident mounts until release. It must enforce the pool-wide
retired-code limit as well as the slot reservation enforced here.

`PackLaunch` borrows a LaunchPlan, an Arc<Execution> from the registered
pool, an Option<ExecutionRefusal> output cell and a HostPool. Its inputs
transfer a Box<(PackScope, EntryRights)> to
[hirsel_core_pack_open](../../hirsel-rt-host/src/entry_grants.rs).
Use a fresh contained execution for each attempt, including refused attempts.
The loader must keep all host storage alive until the last release. Dispatch
registration on the owning contained worker. Publish checks predecessor,
registration and lease in the same commit, including revocation. A failed
publish retains the registration for abandon. A final blocking retirement
must finish after outstanding checkouts leave and cannot fail. The Unit lookup
returns the current funded operation's context and class ceiling only inside
that operation. It must be nonblocking and deny ordinary tasks and recordings.

[exec.hirsel](exec.hirsel) exposes `open_serving` (includes initial staging),
`registration`, `publish` at head 0 and lease 0, then `admit_entry`.
`open_prepare` binds Prepare fields and isolated grants, then goes directly
to admission. For later generations use `stage_replacement` (lease 0) or
`stage_candidate` (nonzero lease), then `publish` or `abandon`. `collect`
reaps retired registrations and reports head version, outstanding retired
bytes and any completion, including an immediate exit. Use `drain` for the
Process grant, `request_host_stop` to stop the execution and `retire` to
consume the slot. Keep root reservations until retirement. Pass
`widen_unit_root` and `give_back_unit_root` to the host's lending callbacks.

## Checks

Use the full CLI with native Foreign support. Run `./test.sh` in a delegated
Linux subtree (or set DELEGATED_PARENT), `./integration.sh`, and
`hirsel test . --grant Foreign=local/pack_runtime@0/runtime/Host --rerun --filter /runtime/`.
The integration script runs the shipped spawn archive first and builds a
temporary archive with a test-only loader for execution. The runtime
`packed_prepare_takes_only_its_control_once` law runs the kernel and grant
functions independently. Rebuild pins with `./build.sh` using Clang and
llvm-ar 21, Linux glibc headers for both targets and DARWIN_HEADERS set to
Zig 0.15.2's lib/libc/include/any-macos-any.
