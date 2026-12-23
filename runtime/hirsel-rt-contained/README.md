# Contained runtime

This package has no production dependencies or grants. Its tests use the toolchain's
`std@1` property generator. From this directory run

```sh
hirsel test . --locked --laws --rerun -j 2 --test-timeout 300
```

The package executes a small, checked instruction set in Hirsel. The production
compiler does not yet emit it. None of the five Rust crates can be removed on
the strength of these tests alone.

## Execution boundary

`lifecycle.prepare` takes ownership of a descriptor and one instruction list per
export. It checks every body and the ordered import grants before creating an
opaque `ContainedEngine`. The caller must supply authoritative task, image and
generation identities, unique across engine lifetimes, and grants from the parent.
Never take grants or identity from a guest. Each engine owns a single task's
instances of one image. Instance IDs and callback nonces advance within that engine.

Use `call` with `Task`, `PerCall` or an `Owned` key from `instantiate`. A returned
task or owned instance retains memory. An entered call that stops discards its
instance. Per-call memory is always refunded. Only a live callback token permits
`read` and `write`. Supply the task's remaining allowance to `resume` after paying
for host work. Checkpoint tokens grant no memory access. Use `drop_owned` or
`close` to consume retained state. The engine executes scalar, vector, memory,
growth, import and trap operations in `compile.Op`. Exports take no words and
return one scalar. Imports take and return one scalar. A requesting import may
also stop the call. Fuel here counts decoded operations.

`native.ChildRun` is the parent protocol for a one-shot child. Bind it to the
parent's pidfd, then feed `admit` parent observations of the task, image, cgroup,
generation, data and stack limits, disabled core dumps and swap, and task count.
Only `Start` permits execution. `stage` keeps a bounded private copy. Publish only
through `reap` after a matching successful exit. On `Terminate`, the parent must
terminate and reap that pidfd. Cancellation and OOM discard the staged bytes.
This module performs no syscalls. Its tests exercise the protocol with supplied
observations. They establish no OS sandbox or machine-code execution.

## Linux child execution

Run the [native test driver](../hirsel-native-tests/README.md) in `contained`
mode on Linux x86-64 with a user systemd manager and delegated memory and
pids controllers. The driver builds a checked engine client in the runtime
workspace. It links a static supervisor and guest using only
bare Hirsel objects, the contained archive and the Linux host archive.
The worker group has memory.max 16 MiB, memory.swap.max 0 and pids.max 1.
The test checks refused identity and seal mismatches, a successful scalar,
ENOMEM under RLIMIT_AS, timeout, cancellation and another successful call.
It verifies ECHILD and the engine's full refund after each call.

Use `lifecycle.dispatch_child` on a parked PerCall U64 import. It acquires
an additional reservation from the engine's existing guest budget, blocks
other resume/access paths and emits nine little-endian u64 words in order
(task, image, generation, nonce, memory, stack, cgroup inode, timeout in ms,
argument). Send the record over a trusted parent channel. The supervisor
owns SIGCHLD, a pinned cwd, a dedicated cgroup v2 directory, an inert
stdio sink fd >=8, and an optional pollable cancellation fd (all ones for
none). Keep these and the admitted code immutable during the call.

* `hirsel_core_contained_pin(fd,size)` returns a new sealed executable fd
  >=8 or a raw negative errno. The caller owns both descriptors.
* `hirsel_core_contained_run(request,reply,image,cwd,group,sink,cancel)`
  borrows those descriptors and disjoint 72-byte input and 48-byte output
  buffers. It checks group identity, limits and occupancy, snapshots the
  local OOM kill count and uses clone3 with CLONE_PIDFD and CLONE_INTO_CGROUP.
  Where a container filter answers ENOSYS, a plain clone joins the group first.
  The child sets core, data, address space and stack limits before execveat.
  Only the argument reaches fd 3. Read one word and write one word there.
  Exit 0 for success or 12 for an allocation refusal. The supervisor requires
  a matching waitid result and exactly one word followed by EOF on success.
  Timeout and cancellation require a SIGKILL death through the pidfd.
* Pass the supervisor's reply (first four request words, errno, result) to
  `lifecycle.finish_child`. It validates the active identity before refund
  and resumes only on success. A stale record or lost wait ownership keeps
  the charge pending. Closing an active engine defers release until completion.

This is resource containment for trusted, admitted executables. The caller
must bind the pinned image to the granted import. There is no syscall
allowlist, filesystem namespace or protection against hostile native code.

## Source audit

Counts are physical lines, including comments and whitespace, at base
`74dac7d1`. Production counts exclude test-only files, inline test modules,
test-only declarations and instrumentation. Each Hirsel line is counted once.
The fuel ledger at the beginning of `meter.hirsel` belongs to core-contained.
The remaining meter lines belong to compiler measurement. Counts describe
source scope and say nothing about semantic equivalence.

| Crate | All Rust | Production Rust | Production Hirsel | Assigned files |
| --- | ---: | ---: | ---: | --- |
| hirsel-rt-contained | 8,173 | 3,028 | 1,030 | lifecycle, direct, proof, slots |
| hirsel-core-contained | 4,421 | 3,870 | 997 | compile, frames, stack, continuation, native, meter lines 1–133 |
| hirsel-rt-crash-model | 579 | 442 | 465 | crash_model, damage, spool |
| hirsel-meter | 1,485 | 1,485 | 257 | meter lines 134–210, observations |
| hirsel-guard | 2,437 | 1,989 | 310 | guard |
| **Total** | **17,095** | **10,814** | **3,059** | **1,369 additional Hirsel test lines** |

Paths below are relative to each crate's `src/`. A grouped row names all
production sources that share a destination. Helpers for loans, allocation,
Compute validation, host observations and reporting are independently callable.
They still need the consumer connections described below.

### hirsel-rt-contained

| Rust source | Hirsel destination and scope |
| --- | --- |
| lib.rs, owned.rs | lifecycle, direct — mode selection, retained state, execution, traps, capacity and teardown |
| driver.rs | continuation, meter — entry, polling, task handoff, dispatch charge and checkpoints |
| image.rs | lifecycle.prepare, proof — owned code, image and generation matching. No executable image cache |
| imports.rs | proof, lifecycle.resume — ordered scalar bindings, requesting rights, canonical replies |
| guest.rs | continuation.access, lifecycle.read/write — nonce-scoped access, bounds and copy debits |
| loans.rs | proof.layout/lend/publish — aligned buffers, copy charges, exclusive copy-back and float canonicalization |
| result.rs | proof.stage, native.stage/reap — packed byte spans and delayed publication |
| allocator.rs | slots.heap/allocate/finish_input — allocator policy, disjoint ranges and transient input |
| slots.rs | slots — live linear and stack buffers, growth, refunds and scrubbed idle cache |

Rust `imports.rs` includes `lifecycle.rs` only under test configuration. The same
holds for `proof.rs` and `measure.rs` in `lib.rs`, `slots/reservations.rs` in
`slots.rs`, `outcomes.rs` under lifecycle and the named test files. Their subjects
appear in the engine, boundary, accounting and property tests. OS guard-page,
fault injection and native scheduling cases still require a real host.

### hirsel-core-contained

| Rust source | Hirsel destination and scope |
| --- | --- |
| lib.rs, compile.rs, load.rs | lifecycle.prepare, compile.verify, native — checked typed code and parent lifecycle. No Wasmtime configuration, precompiler or executable mapping |
| continuation.rs, ledger.rs | continuation, meter — ready/polling/parked/stopped, callback identity, 16 fuel per step, 16,384-unit checkpoint and trap surcharge |
| compute_run.rs | native.rest — canonical v2 idle, held and retired record decoding |
| compile/compute.rs | compile.compute — decoded fixed memory, closed table, data bounds, descriptor count and exact seven exports |
| compile/compute/stack.rs | stack.analyze in frames and stack.bound — fixed SP patterns, indirect edges, iterative components, weighted paths, missing frames and guarded cycles |
| compile/native.rs, compile/native/abi.rs | compile, native — arena extents and v2 control checks. Product emission remains external |
| compile/native/function.rs | compile.verify, lifecycle.drive — typed operand stack, result shape, stack limit and dispatch |
| compile/native/memory.rs | compile.address, direct — widened scalar access bounds and little-endian loads and stores |
| compile/native/scalar.rs | direct, proof — integer addition, unsigned division, float addition and boundary canonicalization |
| compile/native/simd.rs, compile/native/simd/integer.rs | compile, direct — vector shapes, wrapping lane addition and extraction |
| compile/native/simd/float.rs | direct.float_add in lifecycle — canonical f32/f64 addition per lane |
| compile/native/simd/memory.rs | compile.extent, direct — full, extended, splat, zero and lane extent checks. Execution supports whole-vector loads and stores |

### hirsel-rt-crash-model

| Rust source | Hirsel destination and scope |
| --- | --- |
| lib.rs, crash module | crash_model, damage — independent inode and directory durability, clean cuts, overwrite, truncate, range sync, seeded damaged restarts and explicit sector subsets |
| lib.rs, lock_spool module | spool — run ownership, consecutive per-stream positions, global issue order and FIFO delivery |

### hirsel-meter

| Rust source | Hirsel destination and scope |
| --- | --- |
| lib.rs | meter — stage and substage samples, elapsed time, observer overhead and missing counters |
| cache.rs | observations in meter — local and remote counters, miss reasons, transferred bytes, per-scope deltas and rebuild time |
| law_report.rs | meter, observations — phase records and slowest 32 lookup samples |
| trace.rs | observations — timestamped boundaries and nested assembly work totals |

### hirsel-guard

| Rust source | Hirsel destination and scope |
| --- | --- |
| lib.rs | guard — checked byte-limit parsing and job limits |
| admission/mod.rs, admission/budget.rs | guard — owner classes, host headroom, split, join, growth, largest reservation and peak |
| admission/owners.rs | guard — owner-checked allocation tickets, shared retention and final refund within a budget |
| host/mod.rs, host/linux.rs | guard.isolated, native — policy matching and child lifecycle. Linux kernel calls live in bare/linux.hirsel |
| host/darwin.rs | guard — shared logical allowance only. Darwin arena and fork handling remain external |
| output.rs | guard.output_error — interrupted, blocked, broken pipe and resident refusal decisions |
| thread.rs, worker.rs | guard — nested recorder sections and inherited worker limits |

## Cutover dependencies

1. **Compiler and code admission.** Replace the Wasmtime engine cache and
   precompile call in `hirsel-code-admission-host/src/contained.rs`. Feed verified
   bytes, decoded instructions, actual signatures, indirect targets and immutable
   image identities from the compiler. The existing Hirsel admission package
   has separate `publication.contained_wasm` and `publication.compute_wasm`
   entry points. Neither is called here. The local instruction set needs a
   producer or integration with those entry points. Complete control flow,
   calls, conversions, remaining scalar and SIMD operations, table growth and
   initialization. Derive fuel from the admitted operator schedule.
2. **Native Compute.** Connect the Compute linker, driver and CLI to the checked
   profile, descriptor extraction, target product symbol, private arena and
   emitted frame maps. Install recursion counters before trusting guarded edges.
   Complete begin/run/detail/release/close and retired-memory wiping. Test actual
   products against the Compute SDK including held-state and failure records.
3. **Runtime and kernel.** Move the core runtime's contained feature, v4 call,
   instantiate, own, drop, scoped memory and bounded operations consumers to
   the typed interface. Supply task-global reentry exclusion, authoritative
   generation allocation, image pin lifetime, handle issue/rollback/orphan
   cleanup, multi-lane wrappers, allocator growth callbacks, loans and staged
   results. Attach each growth debit to its actual payer. Couple checkpoints,
   scheduling, cancellation and nonlocal teardown to the kernel. A pool here
   owns logical buffer charges, separate from process memory and OS mappings.
4. **Host.** Extend the Linux scalar import path to the full product ABI.
   Enforce syscall and capability restrictions for hostile code. Qualify
   page protection, stack faults, cancellation races and Darwin isolation
   separately.
5. **Consumers and removal.** Connect Store simulation providers, compiler
   counter and clock sources, trace and law-report serialization, allocator
   ownership hooks, worker inheritance, output capture and platform limit
   reporting. Run real consumer journeys before deleting Rust sources, feature
   edges, build targets and Wasmtime dependencies together. This package leaves
   the current consumers and both build graphs untouched.
