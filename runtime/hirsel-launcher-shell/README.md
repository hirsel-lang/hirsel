# Prepared launcher shell

Use a native `hirsel-runtime-build` with writable runtime globals and
two-word C returns. The [runtime driver](../README.md#runtime-build-and-test-driver)
builds the [shell](../tests/driver/launcher.hirsel) and runs
the [launcher tests](../tests/driver/launcher_tests.hirsel). Run from the
checkout root on Linux x86-64 with at least two available CPUs.

```sh
export HIRSEL="$HOME/.cache/hirsel/self-host/hirsel"
runner=target/runtime-tools
make -sf runtime/tests/Makefile HIRSEL="$HIRSEL"
builder=$runner/rt-build
"$runner/host" "$runner/driver" launcher runtime "$builder" linux-x86_64 /path/to/output
"$runner/host" "$runner/driver" launcher runtime "$builder" --verify /path/to/staged/hirsel /path/to/scratch /path/to/arm64-vm
```

The first command emits the objects, the runtime archive that the tests link, and the
unbound shell. Do not execute the shell before binding. `rt-build` compiles and links
every shell itself. A Linux shell is an executable at a fixed address (0x400000 on x86-64,
0x800000 on ARM64) that the system's own loader starts. It needs only `libpthread.so.0` and
`libc.so.6`, and no symbol newer than glibc 2.28, so name lookups load the host's NSS modules
into the host's own glibc.
Set `LIBSYSTEM_TBD` to the macOS SDK's `libSystem.tbd`, which must list every import.
The `--fixtures` and `--verify` modes also build this target. The binder writes the pool and
entry addresses into `main`: as two literals on ARM64, as an immediate and a rel32 jump on
x86-64.

The second command takes a trusted prepared x86-64 ELF and its sibling
toolchain. The test extractor verifies the 37 jumps against the source table,
restores the compiler's trap slots, and passes the code, pool and identity to
the repository's Hirsel ELF binder. No code from the old launcher enters the
shell. The test toolchain contains the core and task shells, descriptors,
schema and standard library inputs. Verification runs the bound CLI, compares
all three tables to linked symbols in compiler order, and calls the Linux
objects from independent Hirsel and C consumers. The driver prints the
fresh verification directory and retains the fixtures there.

The optional final VM directory selects full-system ARM64 QEMU. Supply a
Linux kernel at `linux`, `host/usr/bin/qemu-system-aarch64` and its host
libraries in `host/usr/lib/x86_64-linux-gnu`. The ARM64 sysroot must include
`root/usr/bin/{dash,true}` and `root/usr/lib/aarch64-linux-gnu/{libc.so.6,ld-linux-aarch64.so.1}`.
The driver builds an initramfs with `cpio`. Its [Hirsel init](tests/guest.hirsel)
runs the consumer as uid 1000 and reports success only after a clean exit.
Without a VM directory the driver uses `qemu-aarch64-static`. This requires
working `openat2` and target-compatible child executables. Exit 77 means
the required kernel interface is unavailable.

For individual steps use `"$runner/host" "$runner/driver" launcher runtime "$builder"` followed by one of these
argument lists. `OUT` holds the target shells under `host/`.

| Arguments | Action |
|---|---|
| `--fixtures OUT` | Build all three targets and extract their symbol tables for CI. |
| `--tables OUT` | Extract the linked symbols in compiler declaration order. |
| `--smoke CLI OUT` | Run five uncached binding laws, build and run the greeting with a bound CLI, check the default `hirsel test` width against `HIRSEL_JOBS`, `HIRSEL_MAX_JOBS` and `-j`, check refused and enforced `HIRSEL_JOBS` and `HIRSEL_MEMORY_LIMIT` values, and run a sealed `Cred` law only under its matching grant. |
| `--login OUT KIT` | On Linux, sign in with a finished kit staged with `fleet_ask` to test hosts on private sockets, read operations through the saved context, refuse a socket that another user serves (through `sudo -n -u nobody`), wait for them across lost connections, interrupt a wait, retire groups at a terminal across lost replies and changed saved requests, and check what a refused or cut-short login leaves behind. |
| `--worker CLI OUT` | Use a staged Linux x86-64 CLI and its pinned launcher shell to bind and run a worker. Check discovery, denial of other slot requests, that a failed job leaves its caller's failures alone, the one-job limit and the launch directory label. |
| `--build-slots OUT TARGET [LINK_ARGS...]` | Compile the bare Hirsel laws and link the Linux consumer. |
| `--slots OUT TARGET [--vm ARM64_VM] [LINK_ARGS...]` | Build and run the consumer in a fresh fixture, including the report and unit checks. On x86-64, run it again as `--old-kernel`, under a seccomp filter that refuses what Linux 5.11 and 6.3 added. |

The slots use the Direct ABI from `compiler/hirsel-compiler/native_launcher.hirsel`.
Each function returns two machine words for the scalar value and fault.
Aggregate results use an explicit output address first. Mutable operands
precede ordinary operands. The boot call runs once before the Direct entry.
Boot records the main pthread. The shell's file, view, lease, startup and
process slots reject helper calls with scalar zero and fault 13 before
touching their operands. A helper cannot rebind the boot thread.

## Installed language server

ABI03 slot 9 (`issue_installed`) inherits the caller's streams for an
LSP session or a one-shot merge. A session takes four NUL-terminated
spans, `hirsel-lsp STD serve RELEASE`. Merge takes ten,
`hirsel-lsp STD merge BASE LEFT RIGHT MERGED APPLY JSON RELEASE`.
Each tree path is relative to the workspace and must contain no `..`
component. Both flags are single ASCII digits, either `0` or `1`.

Slot 16 (`issue_piped`) mode 11 accepts only that merge form and empty
input. Pass the toolchain directory and six identity words
`[exe_dev, exe_ino, exe_size, 11, std_dev, std_ino]`. The child runs in
the current workspace with empty stdin and separately captured stdout
and stderr. Both slots check the installed executable and the matching
`lsp/std@1/src` directory before launch.

The server opens its packages beside its own image. macOS starts every
other helper from a private copy under `/private/tmp`, but starts the
server from its installed path after those checks.

## Sealed program

Slot 16 (`issue_piped`) with the two identity words `[dev, ino]` of an image from slot 0
(`seal_run`), which on Linux takes a static or a position-independent ELF program, starts it with
the workspace or the given directory as cwd, stdin of at most 512 MiB, and captured stdout and
stderr. The input is a sealed file in memory, so a program that takes a path can read it as
`/dev/stdin`, and nothing stays on disk when either process stops.

A resident passes a test program to the command that asked for it without a copy. Operation 9 of
a `HIRSEL_RESIDENT1` request (slot 26), with the identity words at 32, sends the last image from
slot 0 as an `SCM_RIGHTS` descriptor with one byte. The command calls slot 0 with a 32-byte
`HIRSEL_RESIDENT1` request instead of a program to receive it, and waits at most the milliseconds
at 24. It accepts only one sealed image, and the peer has the same user.

## The CLI started again

Slot 16 (`issue_piped`) mode 13 starts the running CLI again with the given
directory as cwd, piped stdin of at most 64 MiB, and captured stdout and stderr.
Pass the CLI's own file, argv `hirsel source-review-write WORDS...` or
`hirsel dev-step WORDS...`, and the identity words `[0, 0, 0, 13]`. The slot
refuses any other image or word. `hirsel dev` compiles in such a child so that a
stop can end the compile. That child's environment holds `HIRSEL_CACHE_DIR`, the
launcher's own cache directory, and the launcher's `HIRSEL_JOBS`, `HIRSEL_OFFLINE`,
`TMPDIR`, `HOME` and `XDG_CONFIG_HOME`. The review writer gets none of them.

## Linux resolver

When a sealed Direct image grants a Net parameter a Resolve rule or names a
DNS endpoint in an `sts:` credential source, the launcher reads its ceiling from the image's static grant pool. It gives the
child one private Unix stream at fd 4 and a fresh 16-byte instance encoded
as `HIRSEL_RESOLVER_INSTANCE`. A launcher thread checks the instance and
name against the sealed rules before calling the system resolver. It sends
distinct addresses in resolver order up to the requested capacity, then
closes the per-request reply socket. Closing the channel releases the
thread and its image mapping.

A credential lookup carries only the SHA-256 digest of its source. The
launcher compares it with the source in the image and takes the endpoint
name from there. The client cannot choose another host.

The smoke test checks raw startup refusal and a launcher-backed lookup.
A separate wire client uses the same compiled grant table to check wrong
instances and names outside the grant before a successful lookup. It repeats
this for an image whose only grant is a credential. An image with a Compiler
grant prints its limits with and without a settings file.

## Linux compiler workers

When a sealed Direct image takes a Compiler parameter, `os_start` calls
`hirsel_core_compiler_launch` from
[compiler_launch.hirsel](../hirsel-serving-linux/compiler_launch.hirsel) with the toolchain
directory and names the returned stream in `HIRSEL_COMPILER`. The supervisor is a detached
process that ends when the program closes that stream or on `SIGINT` or `SIGTERM`, and
removes its cgroup first. The launcher does not wait for it, but a systemd unit's stop
does. It finds the installed workers at `libexec/hirsel/` in or beside the toolchain directory.

`hirsel_core_issue_run` takes the session byte alone, or followed by the thirteen
little-endian u64 words of `compiler.Limits`. Out-of-range words fail the start with EINVAL.
A session byte of 5 or 7 (1 or 3 with 4 added) is followed by NUL-terminated environment
entries instead: `NAME=value` replaces the caller's variable and `NAME` removes it. The start
is refused when no entry follows or the last one has no NUL. One launch cannot carry both
entries and limits.
[Launcher services](../../docs/spec/launch.md#launcher-services) states the cgroup and
settings rules. Darwin starts no workers, so such a program refuses startup there.

## Pinned Place client on Linux

ABI03 `issue_libexec` (zero-based slot 10) reserves flags `5` for
`libexec/hirsel/place-client`. Both the 37-slot launcher table and the
Direct ABI stay unchanged. Darwin refuses this mode.

The prepared caller opens the installed helper, checks its ELF header and
SHA-256 pin, and passes the open file, toolchain root and workspace directory
as usual. The identity words are `[device, inode, byte_length, 5]`.

| Spec index | Contents |
|---|---|
| 0 | `libexec/hirsel/place-client` |
| 1 | Raw pin-verified ELF bytes, up to 256 MiB, in the usual target-directory position |
| 2 | `place-client` (child argv[0]) |
| 3–9 | Mode, WebSocket URL, credential variable name or empty, decimal timeout in ms, TLS profile, stream hex or empty, local manifest digest hex or empty |
| 10 | Canonical HTTPS Origin or empty |
| 11 onward | Remaining command arguments |

Terminate every string with exactly one NUL. Spec 1 is binary. The launcher
compares it with the open owner-only 0500 file and checks the installed
path and identity. It specializes a private copy, seals it and starts the
child with specs 2 onward, inherited stdin/stdout/stderr and the workspace
as cwd. It returns the usual child handle for `exec.wait`.

Build the helper with Stdin, Stdout, Stderr, Clock, Random, Tasks, one Net
grant containing 21 semicolon-separated copies of `Connect 192.0.2.1/32 1-1`,
and `Env=PLACE_CLIENT_CREDENTIAL`. No Dir is granted. The launcher replaces
all 21 rows before execution. Up to 16 distinct addresses receive Connect
for the selected port only. DNS names receive Resolve for that name with
answers fixed at launch. Only `wss` receives TLS System for the host and port.
The last three rows hold the host text outside the active rule list.

Use `ws://` or `wss://` with a DNS name, IPv4 address or bracketed IPv6
address. The port defaults to 80 or 443 respectively. The path may be
empty or absolute. The pinned client checks the standalone Wire route or,
with an Origin, the canonical surface path. The launcher refuses userinfo,
queries, fragments and dot segments. A nonempty credential selector must match
`[A-Za-z_][A-Za-z0-9_]*`. Only its exact value is exposed to Env under
`PLACE_CLIENT_CREDENTIAL`. An empty selector or missing variable leaves
that entry absent. A present empty value stays empty.

The Linux x86-64 `--slots` fixture exercises this boundary using a disposable
Direct program, loopback sockets and synthetic credentials. Refusals require
no child and empty output on both streams.

## Pinned Store helpers on Linux

Call `prepared_run.run_store_helper(launcher, name, dirs, argv, input)` with
directory paths in descriptor order and arguments excluding argv[0]. It returns
`Result[(u8, Bytes, Bytes), String]` with the exit status, stdout and stderr.
The installed helper name fixes the grants.

| Helper | fd 8 (also cwd) | fd 9 |
|---|---|---|
| `store_desk` | ReadOnlyDir | absent |
| `store_tool` | Dir | Dir |
| `store_control` | Dir | Dir |
| `store_retain` | Dir | absent |

ABI03 `issue_piped` (slot 16) uses flag 7. Pass the open executable and
toolchain root, binary stdin (up to 64 MiB) and these lists for N directories.

| Operand | Contents |
|---|---|
| Identity | Executable device, inode, byte length, 7, then N directory device/inode pairs |
| Spec 0 | `libexec/hirsel/<name>` |
| Spec 1 | Raw SHA-256 pin-verified ELF bytes, up to 256 MiB |
| Specs 2 through N+1 | Directory paths relative to launcher cwd or absolute |
| Specs N+2 onward | Helper basename as argv[0], then arguments |

Each text spec ends with exactly one NUL. The prepared caller holds the
selected directories through launch. The shell checks the installed 0500
file against the supplied bytes and executes a sealed copy. It opens each
directory without following links, rejects empty, dot and parent components,
and verifies the identity, effective owner and absence of group or other
write permission. The child inherits only the three captured streams and
the listed directory descriptors, with an empty environment.

Linux opens all directories with `O_RDONLY | O_DIRECTORY`. The pinned Direct
program binds its Dir grants through `/proc/self/fd`. Landlock additionally
restricts file writes, truncation, removal, creation and renames to writable
roots. A kernel without Landlock ABI 3 or later cannot start these helpers.
Darwin refuses this mode. The `--slots` Linux x86-64 check exercises the
kernel restrictions with a bare Hirsel child, including writes through links.

### Backup custody

Use `prepared_run.run_store_custody(launcher, name, dirs, argv, input, take key)`
for the two pinned backup entries. The caller resolves the verified epoch and
hands over an owned buffer. The return type matches `run_store_helper`.

| Helper | Directory grants starting at fd 8 | Key | Policy |
|---|---|---|---|
| `store_seal` | capture, target, custody | 48-byte Ed25519 PKCS#8 | `sign(ed25519)` |
| `store_open` | read-only source, destination, custody, staging | 64-byte opener seed | `store_restore` |

Slot 16 uses mode 12 with the same identity and path checks as mode 7.
The final spec is a private binary span excluded from argv. Sealing takes
two operands and empty stdin. Opening reads the public configuration on
stdin. The read-only source must be disjoint from all writable roots.

The launcher sends one version 1 right (set 4, ordinal 0) on fd 7 and
sets only `HIRSEL_SECRET_RIGHTS=<launcher pid>:7`. The driver clears its
buffer after issuance. Direct checks the parent, pipe, entire record and
declared sealed source before entry. It exposes only the resulting opaque
`Secret` and refuses a missing or surplus right.

## Sealed test credentials

`issue_test_rights` (slot 35) starts a selected test like `issue_piped`,
with a complete version 1 rights descriptor instead of stdin. The launcher
writes it to a pipe and closes the write end before spawn. The child gets
the read end at fd 7 and `HIRSEL_SECRET_RIGHTS=<launcher pid>:7`, the only
form the Direct child accepts. Any other version, an empty descriptor or one
over 64 KiB is refused before spawn.

## Writable directories

`open_test_space(path)` (slot 36) opens the file system that a job mounted for one test.
The test runner supplies exactly `/tests/<digits>`. The path
crosses no link, and names a directory that this user owns with mode 0700. A path that does not
exist is `NotFound`, and anything else is `Denied`.

The tape exporter uses the same slot with the distinct request `outputs:/absolute/parent`.
It opens that directory without following links. The exporter checks the leaf, stages
the files and publishes them through this handle. The replay receives no new grant.

## Test working directories

The test runner prefixes each launch with two empty spans and a workspace-relative
path under a fresh `.hirsel-test-` directory. The launcher opens the owned 0700
directory, uses it as the child's working directory and closes the descriptor
after spawn. The prefix precedes any test controls and never enters guest argv.
Each test and sweep ordinal gets a separate directory. The runner removes it
after the child exits, including on failure or timeout.

A test with a report control may write only beneath its private directory. Landlock
refuses writes through any other directory grant. A launch without the prefix may
write only in its report directory.

## A test's `places` service on Linux

`issue_piped` (slot 16) with flag 16 starts the pinned `places_harness` in the private directory
that its two identity words name, with its configuration on stdin. It returns when the harness
listens. It refuses a harness that does not listen within 30 seconds, and stops it.

The test control `HIRSEL_PLACES=<directory>` names that directory relative to the launcher's
cwd. The launcher requires the directory's owner and mode 0700, connects to its `places.sock`
and checks the peer's user. The test gets the stream as `HIRSEL_PLACES=<fd>:1`. This control
joins any other. Darwin refuses both.

## A test's variables

The test control `HIRSEL_TEST_ENV=<name>,<name>` names the caller's variables that the test's own
`env:` secret sources read. The launcher copies those entries from its own environment into the
test's, so no argument holds a value. It skips a name that is unset or starts `HIRSEL_` or
`LISTEN_`, and the test program then refuses that source by name.

## `hirsel run` sessions

`hirsel run` prefixes its launch with one argument of one byte, which never enters guest
argv. Bit 1 appends the caller's environment to the child's, without `HIRSEL_` and `LISTEN_`
names other than `HIRSEL_NETWORK_SETTINGS`. Bit 2, valid only with bit 1, writes guest stdout
and stderr to the caller's descriptors 3 and 4. Boot moves descriptor 3 aside before the
toolchain takes its place. A closed or unwritable descriptor, or one that is the launcher's
standard output, is refused before spawn.

The child leads its own session, on macOS only its own process group, and the launcher forwards
SIGHUP, SIGINT, SIGQUIT and SIGTERM to it where their action is the default. It does the same
for `libexec/hirsel/prof`, and at the third signal kills that helper's process group.
Both launchers give `prof` the caller's `HIRSEL_CACHE_DIR`, `XDG_CACHE_HOME` and `HOME`, for the
build that it starts. The Linux launcher also carries the variables of bit 1, each with a `=`
before its name. They have no effect on `prof` or the build. `prof run` removes the `=` and gives
the program these variables alone, with the ones it sets itself.

On Linux every child dies with the launcher. On macOS the launcher takes the same signals before
it starts its first child. The handler only passes the signal to a thread of its own, which kills
each running child's process group, removes the private copies and then ends the launcher by that
signal. An expired deadline goes the same way. SIGKILL can't be handled, so a killed macOS launcher
can leave a child running.

## Private Linux reactor test controls

The test launcher accepts the following pair together, separate from guest
arguments and grants. Direct removes both variables before guest entry.

- `HIRSEL_TEST_REACTOR_MODE_V1=epoll` or `HIRSEL_TEST_REACTOR_MODE_V1=2`
- `HIRSEL_TEST_REACTOR_REPORT_V1=.hirsel-test-<suffix>/report`

Use a fresh, empty, owned 0700 directory under the child's working directory. The
[same Landlock rules](#test-working-directories) as the sweep reports apply.
The guest needs no `Net` grant, but it must be a program
[with threads](../hirsel-direct-shells/README.md#threads). Darwin refuses this pair.
Direct selects epoll before the guest starts and publishes the snapshot
after the reactor thread joins. The report is exactly seven little-endian
64-bit unsigned integers (56 bytes).

| Offset | Field | Meaning |
|---|---|---|
| 0 | backend | 2 for epoll |
| 8 | slot | Watch slot of the last witnessed reassignment |
| 16 | previous_generation | Earlier generation on that slot and descriptor |
| 24 | generation | Later generation on a different socket |
| 32 | reused | Witnessed reassignments |
| 40 | submitted | Successful watch submissions |
| 48 | delivered | Results delivered to attached tickets |

A witness requires the same descriptor number and watch slot, an increased
generation and a different socket inode. Rearming a live socket leaves
`reused` unchanged. The bounded history can evict earlier registrations.
When no reassignment is witnessed, words at offsets 8 through 32 are zero.
Descriptor numbers, inodes and host pointers stay private.

## Compiler compute units

The private ABI03 table has 37 slots. Pass a 32-byte mutable buffer
starting with the 16 ASCII bytes `HIRSEL_UNITS_V01` to `startup_image`
(zero-based slot 26). On `Ok(32)`, read two little-endian u64 words at
offsets 16 and 24. They hold the worker count (slot 11, 1–32) and the
address of `hirsel_core_launcher_units`. Discovery only writes the reply.

On Linux x86-64, `hirsel self-host build-worker PACKAGE -o PATH` binds the
private `worker_startup_image` import to slot 26. Both workers keep standard
streams, skip CLI activation and accept only the units request.
`compiler/hirsel-build-worker` (mode 1) has `LaunchReadOnlyDir=toolchain`
and caps discovery and execution at two CPUs. `compiler/hirsel-packed-place`
(mode 2) takes Args and uses the assembly worker's memory-based job limit.
Both respect affinity, `HIRSEL_JOBS` and `HIRSEL_MAX_JOBS`.

`launcher run` accepts only PIE executables (`ET_DYN`) with a verified GNU
build ID; it refuses static `ET_EXEC` workers. Run the static worker directly
with `--hirsel-dir=toolchain /absolute/path --`.

Use the platform C ABI below. Unmarked words and addresses are u64.

```text
run(limit, width, root, data) -> u8
root(ctx, tasks, cores, data, ops) -> u8
bridge(child_ctx, result_ptr, input_ptr) -> u8
```

Call `run` synchronously on the boot thread. Width zero selects the detected
count. A larger width than detected, a null root, a nested or off-thread
call, or a limit below 352 bytes returns 103. The root costs 288 bytes plus
64 for the borrowed root Cores handle. The launcher grants only Tasks to
the kernel root, sets the kernel pool width and lends that many cores.
The pool starts on first spawn. The root returns its byte status through
`run` on normal completion. Runtime setup or execution faults propagate
the kernel status.

The `ops` vector holds these function pointers in order for this run.
Struct returns follow the target C ABI, including natural padding.

| Index | Call | Return |
|---|---|---|
| 0 | `spawn_unit_on(ctx,tasks,cores,n,input_ptr,entry_ptr,site)` | `{task,requested,available,status:u8}` |
| 1 | `join(ctx,task,dest,site)` | `{kind:u8,causes,status:u8}` |
| 2 | `try_join(ctx,task,dest)` | `{kind,causes}` |
| 3 | `cancel(ctx,task)` | void |
| 4 | `task_drop(ctx,task)` | u8 |
| 5 | `check_cancel(child_ctx,site)` | u8 |
| 6 | `cores_available(cores)` | u32 |
| 7 | `cores_split(ctx,cores,n:u32)` | `{ptr,requested,available}` |
| 8 | `cores_drop(ctx,split_handle)` | void |
| 9 | `raise_builtin(child_ctx,kind:u8,site)` | void |
| 10 | `cause_value(cell)` | address of `{data,length,capacity,site}` |
| 11 | `causes_drop(head)` | void |

Use the kernel's 160-byte unit entry. Words 0–1 hold the bridge address
and adapter. Input and result layouts at byte offsets 16 and 48 each hold
`{size,align,logical,clean}`. Input and result crossing descriptors start
at 80 and 120. For flat values use `{size,0,0,0,0}` and adapter zero.
Spawn borrows one core and charges `n + 288 + result.logical`. A capacity
refusal has task and status zero and leaves the input and loan intact.

Keep task handles, Cores and I/O in the root. Drop every split handle and
owned cause chain there. The launcher owns the root Cores handle. Helpers
compute on transferred inputs, store their result and return zero, or
return nonzero after raising a cause or observing cancellation. Long work
must check cancellation cooperatively. Join kinds 0, 1 and 2 mean success,
failure and cancellation. A pending try-join (3) or interrupted join
(nonzero status) retains the task. Consumption returns its core. Before
`run` returns the launcher cancels all remaining tasks, drops their results
and joins the pool. [The ABI consumer](tests/units.c) exercises this with
two simultaneous workers and a [Hirsel compute body](tests/slots.hirsel).

## Startup and report output

The private `startup_image` slot returns the image path length. An 8192-byte
buffer also gets the cache root on page two. A 12288-byte buffer adds three
little-endian words at offset 8192 for PID, report status and opaque token.
Status 0 means `HIRSEL_LAW_REPORT` is unset, 1 means the launcher holds an
append sink, and 2 means opening or validating the file failed. Only status 1
has a nonzero token. The first three-page request resolves the sink once.
The caller must pre-create the sink. A missing file stays absent and returns
status 2 for the rest of that boot. The launcher accepts only regular,
singly linked files owned by the caller without group or other write access.
The descriptor closes on exec, process exit or a new boot.

The same slot accepts `HIRSEL_LAW_REPORT_WRITE` followed by NUL and one
newline-terminated JSON record. The compiler supplies JSON. The launcher
checks the line framing and appends it with one write. Success returns the
record byte count including the newline and excluding the 24-byte prefix.
Missing sinks, invalid framing and short writes return an I/O error.

On Darwin the optional argument after the output directory supplies the target's
unified runtime archive. Without it, the build emits that archive alongside the
shell. A Linux shell leaves 112 zero bytes after its program headers for the
binder's two additional ones. The [kit inspection](../../tools/ci/check/kit_inspect/abi.hirsel)
checks the launcher table in the final CLI against the linked symbols.

### Deadlines

A request that starts with `HIRSEL_DEADLINE1` sets or reports on the command's wall-time
limits. The 16-byte key is followed by an operation word, a value word and text.
`native/deadline.hirsel` lists the operations. The launcher keeps the two limits, the
current package and phase, and one note for each compiler thread naming its function and
pass. One timer covers the nearer limit. When a limit is due, the launcher writes the
`timeout:` line, stops the processes it started and exits 71, whatever the compiler
threads are doing. A signal that arrives after its limit was moved or cleared sets the
timer again and the command continues. The signal reads one published copy of the table,
so the line never mixes two states. A new phase or package retires the older notes.
Changing a note takes no system call.

### Compile trace

A request that starts with `HIRSEL_TRACE__01` records a compile. The 16-byte key is followed
by an operation word, a value word, a third word and room for the log.
`linux/trace.hirsel` lists the operations and the record layout. Between two phases the
launcher records the user-space instructions of the whole process and the bytes the main
thread's heap holds. When the request asks for units, every compiler thread also records
each function and pass that crosses a multiple of 10 ms from the start, and each limit a
function reaches. The instructions come from `perf_event_open`, and a kernel that refuses
it leaves them unknown. Without a request a note costs one load. Linux Arm64 and macOS
launchers do not trace.

## Vault replies and sealed line input

A 65,824-byte slot 26 buffer starting `HIRSEL_VAULT__01` carries an operation
at 16, a payload length at 24, a name at 32 and the payload at 288. Success
clears the operation and returns 288 plus the payload size. Failure wipes the
payload and returns an I/O error. When a folder or file is the cause, the buffer then holds
`HIRSEL_REFUSED_1`, at 16 the failing entry (1 the state folder, 2 another folder, 3 a file),
at 24 the error and at 32 its zero-terminated path.

Every folder may have any owner or mode that lets the caller in and may be reached through
symbolic links. A file must be regular, the caller's, 0600 and single-link, and is opened
without following a link in its own name. Only `STATE/identity`, which operation 21 makes, must
be the caller's with mode 0700 and no link: the controller reads its keys there without checking
who owns the files.

Operation 18 prepares sealed input from descriptor 0. Its eight-byte payload is a limit
from 1 to 1024.

| Descriptor 0 | Result |
|---|---|
| Terminal | 288 plus the line length, with the line at 288 |
| No terminal | 288. Nothing was read, so the caller reads the exact bytes itself |

The terminal read turns echo off, then drops unread input and restores the
saved modes on return and on HUP, INT, QUIT or TERM. A signal with the default
action still ends the process. One caught by the launcher's watch cancels the
read. Other handlers and ignored signals are left alone.
An empty line, end of input, a line over the limit, a closed descriptor or
any terminal error refuses and wipes the payload. An empty payload only
checks that descriptor 0 is not a terminal.

## Local Fleet clients

The prepared CLI verifies the installed helper digest, then uses slot 16
with empty input and six identity words. They are the executable device,
inode and size, mode 5, and the state directory device and inode. The shell
reopens the state without following links and verifies ownership, no group
or other access, and the expected identity on the descriptor used for
`chdir`. A stale identity refuses the launch. The CLI captures both output
streams and renders one command envelope.

Mode 15 is the same launch for `fleet_ask publish DIGEST MODE`, with one release
of 1 byte to 64 MiB as its input. `DIGEST` is `-` or the revision the caller expects.

`fleet_ask` uses its existing local socket grants. In every mode the shell starts it with
`HIRSEL_OWN_SOCKETS=1`, so its runtime refuses a connected Unix socket whose peer has another
effective UID. A saved context may name a folder that other users can write. Readiness checks
`fleet.sock` and, unless `--fleet-only` was requested, `operator.sock`.
A bucket host must report node 1 enrolled and a ready journal. Polling
lasts up to 60 seconds, because a restarted controller first waits out the
last writer's hold on its bucket. It cannot attest to systemd process
liveness. Operator inventory and revocation require a verified local
catalog. Each request carries its pin. A context name never doubles as a
state path.

### Standalone Linux catalog

Use the existing pinned mode 3 `run_host_helper` path for
`libexec/hirsel/host-run`, with the private state directory as cwd. The argv words after the program name are

```text
STATE PORTS PLATFORM_MAIN WAITERS PUBLISHED TLS SETTINGS
STATE dev-launcher PLATFORM_MAIN SETTINGS PORT
```

The first form is `hirsel host run`. It binds or adopts the public ports and
requires a delegated cgroup v2 subtree. WAITERS and TLS (`host` or `proxy`)
go to ingress as its arguments. STATE is absolute, or relative to
the caller and already the cwd here. host-run creates `STATE/catalog`,
starts ingress, then the catalog and its workload launcher. Losing any of
them ends the host.

Mode 3 retains the running CLI image on descriptor 8 and the selected
`XDG_CONFIG_HOME` or `HOME` entry for host key lookup. For a start with sealed
grants, host-run executes that descriptor in STATE with a private Unix packet
socket on stdin. The request uses the entry rights format with each vault
name in place of its value. Slot 26 vault operation 30 checks the peer's
UID, parent PID and executable against the pinned host-run before reading
the request. The CLI opens just those names under one vault lock. Operation
31 replies on the same socket. The host checks every returned label and
policy against its request and wipes the reply after filling the child's
pipe. No workload inherits the CLI descriptor or its configuration.

The second form is the development host. It serves cleartext HTTP on PORT of
127.0.0.1 only and tracks its direct children by pidfd. STATE is an existing
owned 0700 directory with an absolute path.

The CLI starts it as a child through slot 16 with mode 14 and the state directory's device
and inode. The shell puts the child in its own session, forwards HUP, INT, QUIT and TERM to
it, and returns while it runs. The slot's input holds the sealed values, or is empty.

The development host takes an App's sealed values on descriptor 7, the read end
of a pipe that is filled and closed before host-run starts. Without values
descriptor 7 is closed, and no variable names it. The bytes are a version 1
[secret rights](../../docs/spec/launch.md) descriptor of set 8 records numbered
from 0. Each holds a sealed name where another set holds a policy, then its value.
host-run reads the pipe to its end and closes it before it starts a child, and
exits 78 on anything else.

At each start host-run reads the `sealed:` Secret and Cred grants in the checked
image. It writes only those values to a new pipe as set 4 and set 5 records under
the grants' own policies, and passes it as descriptor 3 with
`HIRSEL_SECRET_RIGHTS=<host-run pid>:3`. A grant whose name it was not given
refuses the start.

The launcher can also ask host-run to start `code_publish`, or `store_erase` for a
removed Place. host-run checks the installed file against its pin and passes the value named
`fleet_bucket` as the set 7 writer record, in the same kind of pipe. Without that
value the start is refused. The launcher receives neither the value nor a pipe, and
nor does any other child.

The third program it can ask for is `directory_fork`, which copies one Store's
captured directory into the directory of a fork. The request names those two
directories below `groups`. host-run opens them without following a link and passes
the first as descriptor 8, which the program may only read, and the second as
descriptor 9. This program gets no bucket value, no pipe and no network.

The last two are `read_fork_point`, which finds where a fork of a Store in a bucket
starts, and `found_fork_bucket`, which writes the first state of that fork. Their only way
to the bucket is a link to the journal helper. The launcher first asks for the links by
number. host-run makes one socket pair for the Place and, for a read, one for the code,
sends one end of each to the journal helper and keeps the others until the launcher starts
the program under the same operation or drops the offer. The request to start names the
bucket's endpoint, region and name and the Place's prefix. For `found_fork_bucket` it also
names a scratch directory below `groups`, which becomes descriptor 8. The links are
descriptors 10 and 11, and descriptor 3 is a pipe that names them and the Place as set 3
records. Neither program gets a bucket value or a network.

SETTINGS is `NAME=VALUE` rows separated by `;`, or empty. For a host joined to a Fleet
(`hirsel host run --joined`) the CLI adds `host.fleet.listen=IP:PORT` and
`host.bucket.cred=sealed:fleet_bucket` from the enrollment. host-run passes SETTINGS on unread. The
Catalog refuses an unknown name, a repeat, or a value out of range, names the
setting on stderr and exits 64.

Select only the fixed control and operator socket names under STATE. The
launcher supplies `HIRSEL_SERVING_PINS` from the kit. It concatenates the hex
digests of platform_main, the compiler, assembly-worker, packed-place,
code_publish, store_control, directory_fork, fleet_janitor, certs_host, fleet_link,
store_erase, read_fork_point and found_fork_bucket in that order. The last six come together or
not at all, and a digest of zeros stands for one of them that the kit lacks. The Catalog
publishes only as that compiler.

Under the state lock, host-run checks the pinned executable and starts it with
an empty environment in STATE as one of

```text
platform_main launcher UID STATE TARGET COMPILER_SHA256 SETTINGS
platform_main dev-launcher UID STATE TARGET COMPILER_SHA256 SETTINGS
```

The existing platform_main product grants are

```text
--grant Clock --grant Random --grant Tasks --grant Stdin --grant Stdout --grant Stderr
--dir /proc/self/cwd/catalog --dir /proc/self/cwd/assets --grant ReadOnlyDir=/proc/self/cwd/groups
--grant 'Net=UnixRoot ctl /proc/self/cwd;UnixConnect ctl launcher.sock;UnixConnect ctl custody.sock;UnixConnect ctl placement.sock;UnixListen ctl operator.sock;UnixConnect ctl launcher-operator.sock;UnixListen ctl fleet-link.sock;UnixListen ctl fleet-journal.sock;Connect 127.0.0.0/8 1-65535;Connect ::1/128 1-65535'
```

The control session accepts only that child's
PID and UID. The host runs 64 Places at once unless `host.places.running` says
otherwise, and takes the platform defaults for every setting it is not given. It provides revision save, update, review, decisions, status and
permission queries.

host-run answers the control session with a second process of the same pinned
image, started as `platform_main workloads` in STATE. It
reads `launcher.Request` frames on stdin and writes `launcher.Event` frames on
stdout. It decides launches, retries and inventory. It cannot start or signal
a process itself. It asks host-run over `STATE/custody.sock`, which accepts
only that process's PID and UID. The Catalog never receives this socket.

Custody frames in both directions have a 32-byte little-endian header:
`kind u32, body length u32, operation u64, a u64, b u64`.

| Request | Fields |
|---|---|
| 1 resolve | Body is the assembly digest in hex and NUL. |
| 2 start | `a` is 0 for no stream, 1 for a lifecycle stream on descriptor 4, 2 for an answer stream on stdin and stdout. `b` is the argument count and, in the high half, the environment count. Body is NUL-terminated words: assembly digest, group leaf, memory limit in decimal or empty, arguments, environment. |
| 3 signal | `a` is 15 or 9. |
| 4 ingress order | Body is one ingress control record. host-run adds its length and forwards it. |
| 9 start packed | Names a packed assembly and pool, with a lifecycle stream and optional Places stream. |
| 10 open assembly worker | Both words and the body length are zero. The operation names the private stream. |

| Report | Fields |
|---|---|
| 1 resolved | Body is the recipe digest. `a` is the Place width. |
| 2 started | |
| 3 failed | `a` is 1 record, 2 kind, 3 image, 4 directory, 5 stream or assembly worker already open, 6 process, 8 release files, 9 a missing sealed value, 10 the pool cannot take the Place, 11 wrong executor or 12 unavailable assembly worker. `b` is the errno for 6. When `pack-check` refused the assembly, `a` is 1, 3 or 11, `b` is 0 and the body is its reason, at most 240 bytes of UTF-8. Every other body is empty. For 10 its low byte is the check below and the rest is a value. |
| 4 exited | `a` is 0 for an exit code, 1 for a signal, 2 when unconfirmed. `b` is the value and, in the high half, the OOM kill count, all ones when unknown. |
| 5 ingress notice | Body is one ingress control record. |
| 13 pool room | `a` is the pool's memory limit, 0 when it does not run and all ones when it has none. `b` is the memory it uses and cannot give back. Body is one `u64`, what a Place costs the pool beside its allowance. |

Failure 10 names one check. host-run makes 1 to 7 and 17 to 19. The pool worker makes the others.

| Check | What refused the Place |
|---|---|
| 1 | The start names no pool or has no argument. |
| 2 | `pack-check` or its output cannot be opened. |
| 3 | `pack-check` did not start. |
| 4 | `pack-check` used 5 seconds of processor time or took 30 seconds. The value is the milliseconds of processor time. |
| 5 | host-run has no memory or descriptors for the Place. |
| 6 | The pool worker did not start. The value is the errno. |
| 7 | The pool worker stopped, or did not answer for 5 seconds, while it took the image. |
| 8 | The pool worker has no memory for the image, or part of the image is missing. |
| 9 | The pool worker has no descriptors or threads left. |
| 10 | The launch arguments are not valid. |
| 11 | A grant cannot be bound. The value is its number in the program, from 1. |
| 12 | The digest of the release files is not valid. |
| 13 | The Store seat or its journal streams are not valid. |
| 14 | The memory for each instance differs. The value is what the image needs, in bytes. |
| 15 | The run ended before it confirmed the start. |
| 16 | A root Prepare cannot open its export or read its arguments. |
| 17 | The image is quarantined, or the host could not check its marker (errno in the value). |
| 18 | The packed image file cannot be opened or stated. The value is the errno. |
| 19 | The packed image file changed while it was being checked. |
| 20 | The kernel refused to map the image's code. The value is the errno, 1 when the state directory is mounted `noexec`. |
| 21 | The pool worker did not answer when it was told to end a Place, and the host is ending it. |
| 22 | The pool worker does not support the version of the image plan. The value is that version. |

A start with a stream first opens another `custody.sock` connection and
writes the 8-byte operation number. Host-run checks its peer the same way.

The launcher opens one assembly stream on the first admission for a registered
group. Each frame has a little-endian u32 length and a launcher codec value.
The worker accepts only `Admit`, `AdmitData`, `AdmitEnd`, `Assemble`,
`AssembleDescribe`, `HoldAdmission` and `Release`. Another request ends the
session. Reports 2, 3 and 4 and signal request 3 use the session operation.
The launcher forwards events for open attempts only. Worker exit fails each
open attempt once. The next admission opens a fresh session.

For an attested upload the worker checks the recipe before returning `Need`.
The worker owns the object directory for the session and serializes reservation
and lookup. It sends at most 65,536 keys per part, including a final empty
part when the store already has everything. `AdmitData` carries the object
stream described in [Admission](../../docs/spec/launch.md). A zero tag and
`AdmitEnd` are both required. The worker verifies the closure before moving
staged files into place and syncing the recipe last. Attested Place recipes
use the same checks. For a packed template, `AssembleDescribe` checks the
description before publishing the assembly. Bucket uploads remain unsupported.
Cancellation, expiry and disconnect release staging. Before accepting requests
a new worker removes abandoned scratch and rolls back any interrupted install
using its list of previously absent keys.

On Linux x86-64 host-run checks both worker pins before launch. The worker
gets the private stream on stdin and stdout, a null stderr, read access to
the toolchain and write access under `STATE/objects`. It has no network,
custody connection, sealed values, Store or group directory.

An assembly is `objects/assemblies/DIGEST`, a 153-byte version 7 record for
a dedicated executable or a 145-byte version 6 record for a packed module.
The record names the digest of the image in `objects/images`. Custody checks
the record and image before starting the process or loading the module.

The main unit calls `startup_image` (slot 26) with a mutable byte buffer.
All lengths and pin words below are little-endian u64. The return value
on success is the output length. Failure uses the existing I/O outcome.

| First 16 bytes | Input after marker | Success |
|---|---|---|
| `HIRSEL_LOGIN_V01` | 4128-byte buffer, path length at 16, UTF-8 STATE at 24, absolute or relative to cwd | 32 bytes, marker and catalog hi/lo at 16/24. Saves active `local` after authenticating the socket and identifying the catalog. |
| `HIRSEL_CONTEXT01` | 4128-byte buffer, name length at 16, name at 24, zero padded. Zero length selects active. | `HIRSEL_CATALOG01`, hi/lo at 16/24, absolute state at 32. Holds one checked state descriptor. |

A refusal with a known reason leaves `HIRSEL_REFUSED_1` in the buffer, with the failing entry at
16 (1 the host's STATE, 2 its socket, 3 the `hirsel` folder, 4 `contexts.json`, 5 the named
context), the error at 24 and the folder's zero-terminated path at 32.

Login uses `$XDG_CONFIG_HOME/hirsel/contexts.json` or
`$HOME/.config/hirsel/contexts.json`. The `hirsel` folder, the host's STATE and the folders
above them may have any owner or mode that lets the caller in and may be reached through
symbolic links. The launcher opens each of the two once. Existing files must be owned, single-link and 0600. The
writer locks the directory, preserves the other entries, syncs and verifies a
temporary file, renames it and syncs the directory. Login checks the socket
inode, 0600 mode, ownership and peer UID.

### Saved requests

`release_file` operations 34 to 36 keep one file for each request that the
compiler sends to a host, in `$XDG_STATE_HOME/hirsel/operations` or
`$HOME/.local/state/hirsel/operations`. That folder follows the rule of the
contexts folder. A name is 1 to 200 lowercase letters, digits and dashes, and a
file holds 1 to 65536 bytes. No operation lists the folder, and the compiler
receives no path or directory handle.

| Operation | Effect | Answer |
|---|---|---|
| 34 | Save the data under a new name, synced with its folder. Creates missing folders with mode 0700. | 1 saved, 2 the name is taken |
| 35 | Read one file | 1 read, 2 absent, 3 a link or not the caller's single-link 0600 file |
| 36 | Remove one file if it still holds the given data | 1 removed, 2 absent, 3 as for 35, or other data |

Each answers 0 on any other failure, which includes a folder that cannot be
opened. A file that fails the check is never changed.

Answers 1 and 2 of a save and answer 1 of a read come after a sync of the
folder, because an earlier save may have stopped before its own. A save that
answers 0 can leave a complete record, so read the name before deciding what
happened. On a Mac each sync of these files and folders is `F_FULLFSYNC`. A
volume that refuses it can't save these files, and there is no fallback.

These operations add no permission. Operations 25 and 26 already replace and
delete a file by its absolute path in a private folder of the caller. Operations
34 to 36 are limited to the fixed folder, to names of the characters above and
to files that pass the check, and 36 needs the exact contents. The shell does
not tie a name to a command, so they work on any record whose name is given.

A save writes `.new` in the folder and renames it. No name can spell that file.
Save and remove hold a lock on the folder and first delete a `.new` that a
killed save left.

`--records OUT` runs these operations against real files after
`--fixtures OUT`. `--records SLOT BASE` runs the same cases with a built
`OUT/TARGET.record-slot`, which is how a Mac runs them. Run it as root to add
the cases with another user's files.

### Joined Linux workers

`up --join TOKEN --fleet-listen IP:PORT` creates the private Fleet directories, catalog key, link identity and join authority itself. It makes the vault root, authority and listen address durable before contacting the controller. The token and private key never appear in output. The verified enrollment then supplies the controller's recovery public key. Repeating the command with the same token finishes an interrupted join. A first attempt without `--fleet-listen` is refused and a retry with a different address is refused.

On restart the pinned join helper returns a SHA-256 digest of the verified
receipt before its public projection. The launcher checks the digest on
reread, the recipient, recovery key and envelope generation. Only the
worker's `fleet_bucket` value travels through slot 16 mode 3 to `host-run`
on fd 7, in the form that a host with its own vault uses. Plain startup still
uses slot 10. host-run gives the value only to `code_publish`,
`store_erase` and `fleet_janitor`. The Fleet link gets no bucket right.

A joined host then runs as any other host does. Its Catalog asks the launcher
for the Fleet link under each new incarnation, and host-run starts the pinned
`fleet_link` with the UDP socket on fd 3 and a stream to the Catalog on fd 6.
The Catalog accepts the signed enrollment through `fleet_ask ready joined`.

### Verification status

The following positive cases are **unsupported-pending-grant-design**.
A passing refusal law only verifies the absence of unauthorized effects.

| Positive case | Isolated test double | Required authority |
| --- | --- | --- |
| **Supported and verified on Linux** — active or named local context for operator list, revoke and served Store reads | `--contexts OUT` runs the prepared CLI and a pinned test client in an isolated tree, including changed pins and replaced state directories | `startup_image` slot 26 reads private `contexts.json` (0600, a single link, not a symlink; the folders are not checked) and returns only state and catalog pin. `issue_piped` slot 16 mode 6 checks the pin and held directory identity before launching `fleet_ask`. No home grant. |
| **Supported and verified on Linux and macOS** — `login STATE --local`, `op get host/CATALOG/REQUEST`, `status --group`, `ps`, `host show` and `host retire` | `--login OUT KIT` runs a finished kit against [test hosts](tests/operator_host.hirsel) on their own sockets with an empty `HOME`. It covers text and JSON reads, waits that end, fail, expire, lose their connection or are interrupted, foreign and missing replies, groups whose state is stale or unknown, a stopped host, retirements that are planned, approved, repeated or lose a reply, wrong owners and modes, links, damaged contexts, a second login and a write that is cut short. | `startup_image` slot 26 identifies the host over its owned 0600 `operator.sock`, then merges and replaces the private `contexts.json` under its lock. The command receives only the catalog identity. `issue_piped` slot 16 mode 6 runs the pinned `fleet_ask` for each read. |
| **Supported and verified on Linux** — `host pair FILE` and `up --invitation FILE` after host readiness | `--pair OUT FLEET_PAIR` stages the prepared CLI with the built `fleet_control/pair` helper, a readiness double and a disposable issuer. Both commands check exact bytes, mode, refusal output, races and cleanup. | ABI03 slot 16 mode 8 binds the selected local context or ready state to an owned 0600 `launcher-pair.sock` and checks `SO_PEERCRED`. Pinned `fleet_pair` checks the 2064-byte `HOPAIR03` record and catalog. Slot 17 mode 0600 publishes exclusively without following links or replacing a file. No activation or join authority. |
| **Supported and verified on Linux** — activate host or runner units and verify the service | `--activation OUT KIT MANAGER` runs the prepared CLI, pinned `host-units` renderer and synthetic runner kit with recording systemd and account doubles in private namespaces. It checks refusal without mutation and simulates live and dead main PIDs. | ABI03 `issue_piped` slot 16 mode 10 requires root and verifies the selected unit directory and managed files. Fixed operations check and provision service identities, reload, enable and start or restart Hirsel units. A pidfd check and a second manager lookup confirm the same active MainPID. No new kit pin or default grant. |
| **Supported and verified on Linux** — join, restart a joined host and apply enrollment on readiness | `fleet_join_custody` uses a disposable signer and reopened temporary store. `launcher_apply_join` checks the catalog and journal. `--slots` checks private creation, read-only restart and refusals. | ABI03 slot 16 mode 9 runs pinned `fleet_join` in owned 0700 `STATE/fleet`. Provision 0600 `key.der`, `cert.der` and `join.authority` (32 bytes each of seed digest, catalog public key and sealing recipient, then UTF-8 listen address). After pinned QUIC and signature verification it exclusively creates 0600 `enrollment`, syncs file and directory and verifies the record on reread. Only the signed public enrollment goes to the matching local catalog through `fleet_ask`. |

Unit-file installation alone reports pending activation. Controller launch
also needs founder state and credential custody. Local development commands
require explicit private state and starting the daemon needs a process owner.
