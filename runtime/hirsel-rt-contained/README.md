# Contained runtime

This package has no production dependencies or grants. Its tests use the toolchain's
`std@1` property generator. From this directory run

```sh
hirsel test . --locked --laws --rerun -j 2 --test-timeout 300
```

The package executes a small, checked instruction set in Hirsel. The production
compiler does not yet emit it.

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
  buffers. A null reply prevents launch. A null request clears the reply
  identity and result and reports EFAULT. The supervisor checks group
  identity, limits and occupancy, snapshots the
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

## Remaining gaps

1. **Compiler and code admission.** The local instruction set has no producer. It
   needs verified bytes, decoded instructions, actual signatures, indirect targets
   and immutable image identities from the compiler. The Hirsel admission package has
   separate `contained_wasm` and `compute_wasm` entry points in
   [wasm_component.hirsel](../../compiler/hirsel-code-admission/wasm_component.hirsel).
   Neither is called here. Control flow, calls, conversions, the other scalar and
   SIMD operations, table growth and initialization are incomplete. Fuel is not yet
   derived from the admitted operator schedule. There is no executable image cache.
2. **Native Compute.** The Compute linker, driver and CLI are not connected to the
   checked profile, descriptor extraction, target product symbol, private arena or
   emitted frame maps. Install recursion counters before trusting guarded edges.
3. **Runtime and kernel.** The core runtime does not use the typed interface. A
   consumer must supply task-global reentry exclusion, authoritative generation
   allocation, image pin lifetime and handle cleanup. Attach each growth debit to
   its actual payer. Couple checkpoints, scheduling, cancellation and nonlocal
   teardown to the kernel. A pool here owns logical buffer charges, separate from
   process memory and OS mappings.
4. **Host.** The Linux import path carries one scalar. The full product ABI, syscall
   and capability restrictions for hostile code, page protection, stack faults,
   cancellation races and Darwin isolation are not qualified.
