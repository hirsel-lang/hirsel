# Target shells

On both Linux architectures, Network and Sim use the same bare Hirsel runtime. The
[startup table](shell-abi.txt) selects 213 or 297 entries.

For a host or installed Exec grant, the [compiler](../../compiler/hirsel-compiler/standalone.hirsel)
checks the same 297 functions as Sim and an additional Exec binding.
A separate read-only pointer immediately after the function table
binds `hirsel_core_os_exec_ops` to the [host loader](../hirsel-exec-loader/layout.hirsel).
The Linux build produces `exec.shell` and `exec-runtime.a` alongside the ordinary
shells. The extra pointer and three-word object live in RELRO. Use the ordinary Sim
shell for programs without an Exec grant.

The [shell builder](../hirsel-native-tests/direct_build.hirsel) also names files in
`hirsel-rt-kernel`, `hirsel-rt-reactor`, `hirsel-rt-tls` and `hirsel-rt-host-darwin`.
They serve both runtimes, so check both after editing one.
[mlkem.hirsel](platform/tls/mlkem.hirsel) adds one entry point for both ML-KEM sizes
to the shared ML-KEM code. The desktop companion archive has its own, ML-KEM-768 only.

## Unit transfer counters

The Linux diagnostic shell records one set of totals for each active
crossing in `hirsel prof`. The prefixes are `conn_send_`, `unit_input_`
and `unit_return_`. Each set covers only committed live sequence rows.
`accepted_bytes` equals `reused_bytes` plus `copied_bytes`, measured at
physical stride. `eligible_bytes` measures payloads meeting the ownership
and allocation checks. Admission still charges rounded logical sizes.

`adoptions` counts reused rows. `final_releases` counts tracked allocations
at their last adoption, even if a different task drops the value. Check
memory gaps before relying on release totals. The other row counts are
`fixed`, `spare_capacity`, `lent_or_uncertain`, `slab`, `incompatible`
and `empty`. `envelope_bytes`, `commits` and `refusals`
are separate from payload counts. Ordinary shells omit these probes.

## Site interpolation

For `host_io` operation 219 the caller lends a path header, a suffix buffer
with room for two colons and two decimal u64s, and the original site word.
`hirsel_core_site_text` borrows the path from the same immutable table that
reports root failures and writes the line and column into the suffix. With
no location, both parts keep their initial values. Lookup only runs while
formatting a site or reporting a failure.

## Directory views

A kind 0 slot of the form `\0installed-view:ro:RIGHTS:UP` or
`\0installed-view:rw:RIGHTS:UP` pins the directory UP levels above the
running executable's directory. Startup checks that the image reached
beneath that descriptor without symlinks is the running image. With
`read_root`, op 209 returns the absolute root and `host_io` 245 mode 0
returns the relative path as NUL-separated components without a trailing
NUL. The registry distinguishes Dir from Net before reading the operand.
`host_dir_entry` 246 exchanges two existing sibling directories with
one OS call. Unsupported filesystems return their error.

Build the [installed view law](tests/installed-view) as a standalone
package with its own workspace root. Put the executable at
`PARENT/NAME/Contents/MacOS/Demo` and pass the absolute physical PARENT
and NAME as arguments. Run again through a symlink after moving NAME
to a different parent. Both invocations check path bytes, attenuation,
exchange and a real listener in the same process.

A kind 0 directory slot carries a byte pointer and length. The explicit
`ReadOnlyDirView` spelling is `\0view:ro:read_link_data,classify_executable:PATH`,
with one leading NUL byte. An `InstalledDir` slot uses `\0in:PATH` to pin
a read-only directory beneath the executable. The writable `DirView` spelling is
`\0view:rw:RIGHTS:PATH` and also takes `create_executable`, `create_link` and `set_mode`.
Both take `discover_cwd`, `read_root`, `read_posix_metadata`, `read_effective_uid`, `read_volume` (512) and `read_host_processes` (1024). Any right may be omitted. The registry sets read-only
(bit 16) for `ro`, and `DIR_RIGHT_VIEW_INSPECT` (bit 17) with the selected low bits.
A plain path holds only `discover_cwd` (16), and a read-only view of it holds
nothing. `\0ro:PATH` has none of these rights. `set_mode` or a create right in a read-only
view, unknown names and repeated rights refuse launch.

A `ScopedDir` slot is `\0xdg-FORM:APP`, with FORM one of `config`, `cache`,
`data` or `state`. The launcher resolves it as `docs/spec/launch.md`
("Launcher-resolved directories") describes and adds no rights. It creates a
missing writable directory of this registry, one 0700 component at a time,
after every other entry grant is accepted, or before it reads a `file:` source,
and creates nothing for a describe launch, a Store operation or a prepare launch.
A grant it cannot open exits 103 with one line on stderr:

```text
not started: directory grant `xdg-config:APP` needs $XDG_CONFIG_HOME or $HOME set to an absolute path
not started: directory grant `PATH`: directory does not exist
```

A scoped grant adds its resolved path in parentheses after the grant. The other
reasons are `permission denied`, `not a directory` and `cannot be opened`. A
`UnixRoot` directory of a `Net` grant gives the same reasons after its label and path:

```text
not started: socket directory grant `LABEL` (PATH): directory does not exist
```

A `view:` slot that lists `read_root` accepts either a relative path or an absolute path in
UTF-8 without an empty, `.` or `..` part; an invalid absolute path refuses the start with that
reason. For an absolute path the shell copies the grant text into the directory's record; for a
relative path it resolves the real physical path once at start from the opened descriptor (via
`/proc/self/fd/N` on Linux or `F_GETPATH` on Darwin) and stores those raw bytes.
`hirsel_core_dir_root_io` marks support for `hirsel_core_host_io(ctx, 209, dir, operand, 0,
site)`. The operand is a destination and its room in bytes. Success returns the path's length
in `value` and writes it only when it fits. A directory without the right gives error 2, as
does one opened below or served by another program.

A program whose grant names `discover_cwd` needs `openat2` when it starts below that
directory. If the kernel or a sandbox filter refuses the call, the run exits 103 before
it starts, with one of these reasons. The shell tries the call first and reads the kernel
version only to choose the line:

```text
not started: directory grant `/`: needs Linux 5.6 or later (openat2)
not started: directory grant `/`: needs openat2, which is blocked here, for example by a container
```

Other directory grants start without `openat2`. Opening a nested name through them then
fails with `Other(38)`.

| `host_dir_entry` op | Required bit | Handle | Name and data | Success value |
| --- | --- | --- | --- | --- |
| 81 | none | Dir | Relative path of one or more components and null data | HostFile open for reading on a regular file, reached without following a symlink in any component. A path of 4096 bytes or more gives Other(36) |
| 82 | 2 | HostFile | Both null | 1 if the open file has owner execute permission (0100), otherwise 0 |
| 83 | 1 | Dir | Single component and mutable output buffer | Byte count appended from the link itself |
| 84 | 4 | Dir | Single component and null data | HostFile open for writing on a new file with mode 0777 less the umask. If that leaves no owner execute bit (0100), the error has `written` 1 |
| 85 | 8 | Dir | Single component and link target | 0 after creating the symlink |
| 86 | none | Dir | Relative path (nested segments, `.`, or empty) and null data | 0 after opening beneath `Dir` without following symlinks, calling `fsync` / `F_FULLFSYNC`, and closing the temporary descriptor |
| 87 | 64 | Dir | Relative path of one or more components and seven output words | 0 after filling the words from one `fstatat` of the last component that follows no link there: `uid`, with the mode from bit 32 and the kind from bit 48, then size, modification and change times in nanoseconds, inode, device and group ID. The mode is `st_mode & 07777`, and the kind is 0 file, 1 directory, 2 symlink, 3 other |
| 88 | 64 | HostFile | Null name and seven output words | 0 after filling the words as op 87 does, from one `fstat` of the open file. The rights are those that its directory held at the open |
| 89 | 128 | Dir | Null name and null data | The effective user ID, from one `geteuid` |
| 90 | 256, and 4 for an execute bit | Dir | Single component, and the mode in place of the data pointer | A HostFile open for writing. The creation is exclusive and gives it the mode less the umask |
| 91 | 256, and 4 for an execute bit | HostFile | Null name, and the mode in place of the data pointer | 0 after `fchmod` and an `fstat` that shows exactly that mode. `Other(5)` if it differs. The rights are those that its directory held at the creation |
| 97 | 256 | Dir | Relative path and mode through 03777 in place of the data pointer | 0 after exclusive creation and descriptor mode verification. An existing name gives `Exists`. A mismatch gives `Other(5)` and the host attempts to remove the empty directory |
| 247, 248 | none | Dir, HostDir respectively | Relative path and null data | HostDir pinned without following any link, with the parent's rights below the root |
| 249 | none | HostDir | Single component and null data | Read-only HostFile as for 81 |
| 250 | none | HostDir | Optional relative path and null data | Independent HostEntries on the pinned directory or a descendant |
| 251, 252 | none | Dir, HostDir respectively | Relative path and six output words | 0 after writing kind, size, 512-byte blocks, inode, device and modification nanoseconds without following links |
| 253 | none | HostEntries | Mutable output buffer and null data | Count of [metadata records](../../core/std/api/dir.md#entry-metadata) from the listing descriptor |
| 254 | 64 | HostDir | Single component and seven output words | As for 87 on the pinned directory |
| 255 | 64 | HostEntries | Mutable output buffer and null data | Count of [POSIX records](../../core/std/api/dir.md#posix-entry-metadata) under the listing’s opening rights |

Ops 247 through 255 require a live local registry record of the indicated kind.
Dropping a HostDir removes its record and closes the descriptor. These operations
neither retain grants nor forward requests to a served directory.

Ops 82 to 85, 87 to 91 and 254 to 255 require `DIR_RIGHT_VIEW_INSPECT` and return `Denied` without the selected
right. Ops 84, 85 and 90 also refuse a read-only view and return `Exists` for
a taken name. A short output buffer gives `NoSpace` without modifying the buffer.
Op 86 (`host.sync_dir_at`) validates the path against escape or traversal,
rejects symlinks in any component, returns `Result[(), IoError]`, and never
retains a file descriptor across the call.
Ops 87 and 88 write nothing unless they succeed. For op 87 a single component takes one system call. A
nested path also opens and closes its parent, by the rule for `host_stat` 46.
Ops 90 and 91 refuse a mode above 0777 before any system call. The registry marks a file
record as created (bit 18) only when `CreateNew`, op 84, op 90 or op 119 made it, and op 91 needs that mark.
Op 119 creates a temporary file at 0600. Op 91 can change that mode under the same rights as any exclusive creation.
Child directories and files inherit the opening view without its `read_root`. `host_dir_restrict`
accepts only a subset of the low rights. An empty subset drops inspection
and preserves read-only access. The original view and open files keep their
own rights.

`host_dir_cwd_relative(ctx, dir, buf, cap, site)` requires bit 16. It gives the
physical working directory below `dir` as raw components separated by NUL, and
no bytes for `dir` itself. The value is the length needed. A shorter buffer is
left alone. The launcher finds `dir` by device and inode while climbing from
the working directory, then opens the components beneath `dir` without
following symlinks and compares the identity again. A working directory that
is outside `dir`, unlinked or unverifiable is `Denied`, and so is a served
`Dir`. No error carries a path. `hirsel_core_host_getcwd` stays private to the
runtime.

A local `Dir` also serves `host_op` 6 (mkdir), 7 (temporary directory), 8
(remove), 9 (remove tree), 17 (sync), 44 (open a listing), 45 (next entries)
and 119 (temporary file), and `host_dir_entry` 14 (rename) and 214 (rename
without replacing). Names may be nested. A symlink before the last component
is followed while it stays below the `Dir` and is `Denied` when it leaves,
which the kernel decides. Op 14 moves or replaces a final regular file or
symlink itself, with `CreateLink` required when its source is a symlink.
Op 214 and the path form of 17 refuse every symlink. Listing and sync work on
every view. The others return `Denied` on a read-only one. Removing a tree
unlinks symlinks without following them.

`host_op` 0 (open) and `host_stat` 46 take nested names under the same rule. Open
follows a symlink in the last component too, so a dangling one is `NotFound` or
names the file to create, and `CreateNew` returns `Exists` for any link. Stat
describes the link itself. Open takes every kind of entry. A named pipe never
waits for its peer to open, and without a reader it gives `Other(6)` when opened only
for writing. Its later reads and writes hold the calling thread. A directory opens for
`Read` but gives `Other(21)` when read or opened for writing. `ReadDevice` opens nothing and
returns `Other(0x40000001)` for an entry that exists. A protected secret file is
`Denied` before the open, so a pipe there never meets its peer. `host_dir_entry` 81 (regular open) follows no
symlink and takes only regular files. A read-only view opens files only for
reading.

## Scheduler operations

The native launcher binds one kind 23 parameter for `Cores=N` with mask bit 23
and a 64-bit `N + 1` at input byte 304. Zero encodes an absent grant, one
grants zero cores. The run owns the root handle. Only splits have a caller
drop. Both launch paths reject inconsistent grants before entry.

The frozen `host_io(ctx, op, handle, operand, mode, site)` slot carries these
operations. The request words below are 64 bits each.

| Op | Handle | Mode | Operand | Success value |
| --- | --- | --- | --- | --- |
| 32 | Stdin (7) | 0 | address of the mutable Bytes header, Never | bytes appended |
| 32 | Stdin (7) | 1 | address of `[Bytes header address, clock, absolute monotonic ns]` | bytes appended |
| 182 | Stdin (7) | 0 | address of the policy Bytes header, Never | Secret handle |
| 182 | Stdin (7) | 1 | address of `[policy header address, clock, absolute monotonic ns]` | Secret handle |
| 248 | Clock | 0 | monotonic deadline in ns | 0 |
| 249 | Cores | 0 | 0 | available count |
| 249 | Cores | 1 | unsigned 32-bit count | new split handle |
| 249 | split Cores | 2 | 0 | 0 |
| 249 | Cores | 3 | address of `[tasks, budget, input, entry]` | task handle |
| 255 | 0 | 0–14 | completion operands below | outcome tag |

Op 255 uses `[handle, argument, timed, clock, deadline, destination]`. Only
the words required by a mode need be present. Mode 0 takes capacity in word
zero and returns the new set in `written`, or tag 1 with requested bytes in
`written` and available bytes in word zero. Mode 1 adds a task to the set
and returns its ordinal in `written` or tag 1 and the refused task. Mode 2
removes by ordinal and returns tag 1 and the task if present, tag 0 otherwise.
Mode 3 requests cancellation of all members. Modes 4 and 5 take a ready result
without and with waiting. Mode 6 waits on a single task. A take writes the
ordinal to word zero and uses the ordinary join tags and result layout.
Tags 3, 4 and 5 mean pending, empty and expired. Mode 7 takes the set address
itself and abandons it. Mode 8 returns the member count.
Mode 9 creates a WaitSet using the same operands as mode 0. Modes 10, 11 and 12
take `[set, source, key]` for a receiver, inbox and task set respectively. Mode
13 takes the set and deadline words. Its tags 0, 1 and 2 mean ready (key in
`written`), timed out and empty. Mode 14 takes the WaitSet address itself and
retires the registrations.

Publication and withdrawal of task slots share the registry lock. Each ready
queue is intrusive and reuses its reserved slots. A watched source holds one
word under its own lock or unit ownership. A nonzero word points at a slot
until cleanup unlinks it. Plain channels alone need no queue lock. The first
source that can post from another unit activates the guard before publishing
its slot. Producers take the source lock before the queue guard. Selection
only takes the queue guard. A recording shell drains pending helper arrivals
in registry order at registrations, local publications and wait decisions.

Op 32 reads return the count in both `value` and `written`. The reactor
watches fd 0 for readiness without changing descriptor flags. Copies of
Stdin serialize the final readiness check and read. On failure both counts
are zero, `status=0`, and the buffer stays unchanged. The low byte of
`error` is 1 for Aborted, 2 for TimedOut or 3 for Other with errno in the
upper 32 bits.

On Linux `hirsel_core_os_run` reserves SIGHUP when the only program argument is
`--serve`, the Stdin parameter is named `reload_wake`, Process and Net are
granted, and a Net rule is `UnixListen control reload.sock`. It blocks SIGHUP
before any thread starts and op 32 reads a signalfd instead of fd 0. Each read
with 128 bytes of spare capacity appends one `signalfd_siginfo` record. Signals
sent while one is pending coalesce into the first. SIGHUP stays blocked after
main returns, so a pending reload cannot change the exit status. Every other
launch keeps ordinary SIGHUP delivery. While reload is reserved, a held
stop subscription receives no HangUp. The other three signals still queue.

Op 182 returns an opaque handle only after restoring the terminal. The
low byte of `error` is 1 NotTerminal, 2 Busy, 3 Empty, 4 TooLong, 5 Eof,
6 TimedOut, 7 Aborted, 8 Other or 9 Policy. The high 32 bits carry errno
for Other and 1 Invalid or 2 Capacity for Policy. Capacity returns the
requested and available charges in `value` and `written`. The host charges
the full 1024-byte line limit regardless of how many bytes the caller types.

A cancelled op 248 wait returns `error=7` (Aborted) with `status=0` and leaves
the request pending. Ordinary sleeps raise Cancelled. On capacity refusal,
split and spawn return zero with `error=requested` and `written=available`.
Spawn propagates the task status. Dedicated helpers run on a private worker
until completion. Join, successful try-join or cleanup reaps that worker
and returns its loan to the nearest live handle.

### Reactor diagnostics

Trusted probes linked with the runtime archive can call this function inside
an active run. It has no startup table slot, argument or environment setting.

```c
uint64_t hirsel_core_direct_reactor(uint64_t ctx, uint64_t mode, uint64_t *out);
```

Call with mode 2 before the first wait to force epoll on Linux or kqueue on
Darwin. Mode 1 requires io_uring. Mode 0 opens the default backend on demand.
Mode 3 only observes and returns `-ENOENT` if the run has no reactor. An
incompatible request after initialization returns `-EBUSY`. The return word
is zero on success or a negated error number.

Pass null or space for six 64-bit words. On success they hold the selected
backend (1 io_uring, 2 epoll, 3 kqueue), backend fd, last registered socket fd,
last watch identity `(generation << 21) | slot`, registrations and deliveries.
The descriptors are borrowed. A recorded socket may already have retired.

## Standalone Runner bindings

The [binding bridge](kernel/bindings.hirsel) uses `host_io` mode 0.
Op 128 receives the borrowed `BoundTable` address as the handle and its
PROG-9 fact descriptor as the operand. Each descriptor starts with a signed
byte offset from itself to its adapter. Successful adoption returns an
execution-local handle in `value`. Op 129 releases that handle with operand
zero. Runner keeps captures and declarations alive until all callers join
and release completes.

For row calls, pass the adopted handle and the address of these 64-bit words.
The adapter writes to the typed result place at `out`.

| Op | Adapter | Operand words |
| --- | --- | --- |
| 116, 117 | Compute, granted | `[out, ordinal, input]` |
| 118–122 | Transact local, serve, resume, trigger, attempt | `[out, ordinal, draft, indexes, operands]` |
| 123 | Query | `[out, ordinal, declarations, operands]` |
| 124 | Fenced attempt | `[out, ordinal, draft, indexes, operands]` |

Propagate `status` before reading any output. Stale handles, wrong row
kinds and mismatched query declarations raise `NoEntry`. Releasing an
unknown handle does nothing. Installed and staged generation handoffs
require a separate host lease and type witness.

## Linux

Run from the checkout root on Linux x86-64 with GNU binutils, a C compiler,
and OpenSSL 3 development files. Keep the output directory relative to the checkout so
the [native test driver](../hirsel-native-tests/README.md) can read it.
The runtime driver bootstraps the [Hirsel builder](../hirsel-native-tests/direct_build.hirsel)
and launcher from the checkout. `rt-build --runtime-link`
[links the shells](../../compiler/hirsel-runtime-build/README.md#linux-links). The [Linux driver](../hirsel-native-tests/direct_linux.hirsel)
checks the slot signatures, symbol tables and startup refusal
for each shell. The build directory may also be an absolute path outside
the checkout when only the shells are needed.

For qualification, build the [runtime test driver](../README.md#runtime-build-and-test-driver)
for TLS and the dispatch launcher and driver below once for all targets.

```sh
runner=target/runtime-tools
cli=$HOME/.cache/hirsel/self-host/hirsel
out=target/direct-x86_64
d=target/runtime-laws
mkdir -p "$d"
make -sf runtime/tests/Makefile HIRSEL="$cli"
rt_build=$runner/rt-build
"$runner/host" "$runner/driver" direct runtime "$rt_build" "$out" "$cli"
cat runtime/hirsel-native-tests/launcher.hirsel runtime/tests/native/posix.inc runtime/tests/native/posix.hirsel runtime/tests/native/linux.hirsel > "$d/launcher.hirsel"
"$rt_build" --runtime-build --emit=obj < "$d/launcher.hirsel" > "$d/launcher.o"
cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_native_tests "$d/launcher.o" -o "$d/launch"
"$cli" build runtime/hirsel-native-tests --frozen -o "$d/driver"
"$d/launch" "$d/driver" "$out" dispatch x86_64
"$cli" build compiler/hirsel-compiler --frozen -o "$d/compiler"
"$d/launch" "$d/driver" "$out" store-launch x86_64 "$PWD/$d/compiler"
"$d/launch" "$d/driver" "$out" observation x86_64
"$runner/host" "$runner/driver" tls "$out"
"$d/launch" "$d/driver" "$out" linkage x86_64
```

For builds that modify the assembled sources, use the native driver
with an existing work directory. The private fault fixtures replace
selected functions between assembly and linking. `components` also accepts
the builder, to compile the four ordinary units into `runtime.o` and
the Exec loader into `loader.o` in one step. Pass its absolute path.

```sh
"$d/launch" "$d/driver" "$d" components "$work" --assemble linux-x86_64
# Keep loader.o separate when combining the other units into runtime.o
"$d/launch" "$d/driver" "$d" link "$work" x86_64 "$PWD/$rt_build"
# Or build runtime.o from unmodified sources
"$d/launch" "$d/driver" "$d" components "$work" "$PWD/$rt_build" x86_64
```

The [dispatch driver](../hirsel-native-tests/direct.hirsel) checks the
resolver ABI and rejects every libc resolver import except `getaddrinfo` before
running the launcher and served Net cases. Run [linkage](../hirsel-native-tests/direct_link.hirsel)
after dispatch and TLS to include their binaries and link maps.
[Observation](../hirsel-native-tests/direct_observation.hirsel) compares
the in-memory report with the saved file and checks the v2 counters and
exit statuses.

The [Store launch test](../hirsel-native-tests/direct_images.hirsel) compiles
Runner releases and checks which files they can change. For a release with
only writable `Dir(".")` and standard streams, the launcher sets the working
directory from the open Store handle. The runtime requires the absolute Store
argument to equal the physical working directory and never opens that argument.
The directory must belong to the effective user and exclude group and other
access. Explicit repair allows group and other read and search access, but
still rejects writes by either. Prepare follows the same rule with the export as its
working directory, or takes an explicit absolute grant. Its read-only directories stay
closed, so they may have any path.

The TLS test connects a Hirsel client and server in separate processes for
X25519 and X25519MLKEM768. It then tests both roles against the external
[interop oracle](tests/peer/main.c). It shares the runtime's ML-KEM implementation.
The dispatch test also runs a [client-certificate oracle](tests/tls_request.c).
Only these test peers link OpenSSL 3.

For the [stage check](../hirsel-native-tests/direct_images.hirsel), run
`"$d/launch" "$d/driver" "$out" stage "$cli"` from a scratch checkout.
It checks the Sim binding and digest, verifies that a truncated shell
leaves the kit unchanged, then checks removal of the binding on restage.
The driver removes the test kit on success.

Run the HTTP/1 laws with a CLI built with the Sim shell under test.
Twenty laws use simulated I/O. The TCP FIN and duplex cases use live loopback.

```sh
"$cli" test core/std/tests --all --filter local/stdtests@1/ \
    --grant Tasks --grant Clock --grant Net --rerun -j 2 --test-timeout 300
```

### RSA signer checks

Two harnesses check the [RSA signer](bare/rsa_sign.hirsel) in the `runtime.o` built above. Both
link a test copy of it that exposes the signer's local functions, and make
their keys at run time. They are Linux x86-64 only. They are test evidence,
not an audit, and support no claim of production security.

Build the pinned OpenSSL once.

```sh
url=https://github.com/openssl/openssl/releases/download/openssl-3.5.5/openssl-3.5.5.tar.gz
sum=b28c91532a8b65a1f983b4c28b7488174e4a01008e29ce8e69bd789f28bc2a89
curl -fsSLo target/openssl.tar.gz "$url"
echo "$sum  target/openssl.tar.gz" | sha256sum -c
tar -xzf target/openssl.tar.gz -C target
(cd target/openssl-3.5.5 && ./Configure linux-x86_64 no-shared no-tests no-apps no-docs no-module no-engine && make -sj"$(nproc)" build_libs)
ssl=target/openssl-3.5.5
```

The arguments of `rsa-fuzz` are the OpenSSL directory, a seed and a number
of rounds. Those of `rsa-fault` are the directory, a seed, the number of
data and of control faults, and the stride through the bits of the 3072 and
4096-bit sites. With these arguments each takes under a minute on four cores.

```sh
"$d/launch" "$d/driver" "$out" rsa-fuzz x86_64 "$ssl" 1 1
"$d/launch" "$d/driver" "$out" rsa-fault x86_64 "$ssl" 1 500 8
```

[rsa-fuzz](tests/rsa_fuzz.c) draws 6000 keys and documents a round, valid
and malformed, and gives each to the signer and to OpenSSL. PKCS#1 v1.5
signatures must be identical and PSS signatures must verify both ways. An
optional last argument names a program that answers as the `oracle` mode of
`ring-rsa` in hirsel-benchmarks does, which adds ring. A failure prints its
seed and case. `"$out/rsa_fuzz" SEED =CASE` runs that case again.

The signer refuses these documents, which OpenSSL accepts. Any other
document that OpenSSL accepts and the signer refuses fails the check.

| Refused | Reason |
| --- | --- |
| A modulus outside 2048 to 4096 bits | Shorter keys are weak. The buffers hold 4096 bits. |
| `e` below 3 or at least 2^33 | The verifier's bounds. They also bound the cost of checking each signature. |
| `d` not below `n` | RFC 8017 requires it, and `d` is read at the width of `n`. |
| A prime wider than half the modulus | Each half runs at that fixed width. |
| A prime that is 1 modulo 2^64 | The exponent check strips the factors of two from the low word of `p - 1` only. A random prime has this form with a chance near 2^-63. |
| More than 2560 bytes | A two-prime key of 4096 bits fits. The run lock is held while the document is read. |
| A PKCS#8 or RSA version above 0 | No separate public key and no third prime. |
| An algorithm other than rsaEncryption with NULL | The signer does not apply the limits that an RSASSA-PSS key sets. |
| Bytes that are not the DER of the key | One encoding per key. OpenSSL also reads BER. |

It accepts two kinds that OpenSSL refuses. It does not test primality, so a
key with a composite factor loads. Such a key signs only when the result
verifies. It also skips the contents of the PKCS#8 attributes.

[rsa-fault](tests/rsa_fault.c) debugs its own process and flips one bit once,
after `rsa_private` starts and before it begins to verify.

* A site fault hits a value that a CRT half or the recombination hands on:
  the q half when computed and when held, the p half, its difference from the
  q half, that times `qInv`, that times `q`, and the signature.
* A data fault hits the working memory, `out`, the key, or, once the first
  half has read it, `input`, before a random instruction.
* A control fault hits a general register or another live stack word.

After a site or data fault the call must return the exact signature, or
return false with `out` wiped. A control: the refused value reveals a prime
through `gcd(s^e - m, n)` for each fault in one half. The site faults also run
through `hirsel_core_secret_sign` and both roles of a TLS 1.3 handshake, whose
OpenSSL peer must receive no CertificateVerify.

A control fault can also move an address or a length. It may crash or hang the process, send
a store into the caller's buffer, or spoil the copy of a result that passed
the check. The run counts these. It fails if a released signature
reveals a prime or a refused call leaves a piece of the faulty one.

Faults in the verification or after it, in `input` before both halves have
read it, in vector or flag registers or in code, and two or more faults are not covered.

## Threads

A Linux program runs through `hirsel_core_os_run_unthreaded` when its grants and
operations cannot need a second thread, and then does not link `libpthread.so.0`. The
compiler decides from the launch and the imports. These need threads:

| Needs a thread | For |
| --- | --- |
| Tasks, `spawn` | the reactor thread, which watches descriptors once several threads or a datagram group can wait on them |
| Cores, `spawn_unit` | dedicated and pooled workers |
| Foreign | helper threads and lanes |
| Net | datagram groups, shared receive and name lookup |
| `provide_clock` | waits against a supplied clock |

Secret, Cred, Compiler, Places, PlaceRef, Seed, Telemetry, tests, and observed or
recorded runs also keep threads. The entry without threads refuses a launch with one of
these grants, or with the reactor test controls, with status 103. In programs without
threads the root task waits on its own descriptors.

`hirsel_core_os_run` and the other run entries call `install_threads` in
[threads.hirsel](kernel/base/threads.hirsel). It is the only function that names the
library. Everything else starts and joins threads through the pointers it stores, so the
shell linker finds the library only behind those entries. Keep it that way: a direct call
would link `libpthread.so.0` into every program that reaches it.

## Cross-building executables on Linux x86-64

Use a prepared host CLI with a current host Tasks shell. The Linux arm64
builder runs the compiler's `shell-descriptor` command on the Sim shell.
Its descriptor covers the ELF image, ABI and layout. The build also makes
the small shell, which programs without live effects link. Install both shells
and their descriptors from the same build into a private copy of the kit.
The released Linux x86-64 kit already holds all four.

```sh
cli=$kit/hirsel
linux_arm=target/direct-aarch64
"$runner/host" "$runner/driver" direct runtime "$rt_build" "$linux_arm" "$cli" aarch64
arm=$kit/toolchain/targets/aarch64-unknown-linux-gnu
mkdir -p "$arm"
install -m400 "$linux_arm/sim.shell" "$arm/tasks-shell"
install -m400 "$linux_arm/sim.shell.descriptor" "$arm/descriptor"
install -m400 "$linux_arm/small.shell" "$arm/shell"
install -m400 "$linux_arm/small.shell.descriptor" "$arm/shell.descriptor"
```

For Darwin use the [Darwin ARM64 build](#darwin-arm64) below and the original Zig
stub pinned in `tools/native-toolchain/native.lock.json`. The stage installs
both import stubs and these files under
`toolchain/targets/aarch64-apple-darwin/`.

| Runtime | Shell | Descriptor | Archive |
|---|---|---|---|
| Sim | `tasks-shell` | `descriptor` | `libhirsel_direct_sim_v1.a` |
| Exec | `exec-shell` | `exec-descriptor` | `libhirsel_direct_exec_v1.a` |

`Exec` beside `Tasks`, beside a scoped grant or with a profile that allows a
terminal embeds `hirsel-exec-helper`, the last argument of the stage. Without it the kit refuses only those programs.
`rt_libs` is the directory that holds the desktop runtime archives.

```sh
"$runner/host" "$runner/driver" exec-helper runtime "$rt_build" "$rt_libs" "$out" "$zig_tbd"
"$runner/host" "$runner/driver" stage-darwin runtime "$rt_build" "$kit" "$out/mac" "$zig_tbd" \
    "$out/darwin-arm64/hirsel-exec-helper"
"$d/launch" "$d/driver" "$out" cross-build "$cli" "$arm/tasks-shell" "$PWD/$out/mac/network.shell"
"$cli" build my-package --target aarch64-unknown-linux-gnu -o linux
"$cli" build my-package --target aarch64-apple-darwin -o mac
```

`--runtime FILE` selects a regular shell file. An installed target descriptor
must match it. Without an installed descriptor, a Linux cross
shell needs the compiler's hex digest in `FILE.descriptor`. Darwin
checks the complete slot object against its built-in inventory and still
uses the installed link inputs. A build for this machine takes only the
shells its own toolchain pins. A recipe takes the shells that a source build for its
target takes.

## Creation modes

A create uses mode 0666 for a file and 0777 for a directory or an executable,
less the process umask. `mkstemp` always gives 0600. `mkdtemp` and the
directories made for a launch grant always give 0700. The compiler sets bit 60
of the `OsConfig` grant mask when a program can open a Store. Startup then sets
umask 077 before it creates anything, so everything that program and its
children create is private to its owner.

A program without a scoped launch follows the same rules. Its entry calls the
`private_umask` routine in `tools/self-hosting/*.s` instead of reading bit 60.

An image assembled from a recipe sets bit 60 by the code its entry reaches: Store
code that leads to a host call, or to a call whose target the assembler can't
name. A recipe can't show what a loaded program holds, so one with a `Loader`
always sets it. A recipe that only keeps a Store in memory doesn't. In a runtime
of `hirsel-core-rt`, bit 60 removes the group and other permissions from what the
program itself creates and leaves the umask alone, so a program it starts through
`Exec` inherits the caller's umask.

## Teardown at process exit

A run returns every mapping it made, so one process can run many roots without
leaks. A standalone program instead calls exit straight after its only run. The
compiler sets bit 58 of its `OsConfig` grant mask to say so. The root then leaves
its stack, slabs, cached pages and context to process exit. It still wipes its random
generator state. Everything else happens as usual: secret blocks are wiped when
freed, children and threads are joined, and output and reports are written. A host
that keeps running after the call must leave bit 58 clear.

## Logical charge reports

The runtime records retention, region slack and checkpoints when the launch
requests a report or sets `HIRSEL_LOGICAL_CHARGE_MARK`. Native callers
using `OsConfig` request a report by setting bit 63 of the grant mask and
putting a NUL-terminated path pointer at byte offset 312 in the extended
configuration. Ordinary launches still account for every reservation and
refund. They skip per-block observation.

For `--logical-charge-report FILE`, call
`uint8_t hirsel_core_write_memory_report(const char *path)` on the launching
thread after the run. Pass a NUL-terminated path. It creates or truncates
the file and returns 0 on success or 105 on failure. Preserve a nonzero run
status. The same bytes are available from
`const uint8_t *hirsel_core_memory_report(size_t *len)` until the next run
finishes on that thread.

The JSON object has `observation_mode: true`, `metric_version: 2`,
`peak_root_reserved_bytes`, `charged_bytes`, `peak_charged_bytes`,
`retained_bytes`, `peak_retained_bytes`, `slack_bytes`, `peak_slack_bytes`
and `phases`. Each phase has a string `name` and the same six current and
peak fields. All byte counts are unsigned 64-bit integers. Retention counts
live task allocation requests across the run, excluding unused budgets,
stacks, allocator padding and report buffers. Slack counts unassigned
region chunk tails, including tails left behind on refill.

`run_start` precedes root task admission. A started task records `startup`
before the entry callback and `main` when it returns. `run_end` follows
cleanup and settlement of queued refunds. Phase peaks cover the interval
since the previous checkpoint, including any explicit checkpoints.

Leave `HIRSEL_LOGICAL_CHARGE_MARK` unset for ordinary reports. Set it at
execution to `main` or to a decimal spawn byte bound such as `33554432`.
The selected task's first successful explicit cancellation check records
`subscribed`. An otherwise successful run returns 105 for an invalid
selector, a missing or repeated check, or a spawn selector matching
anything other than one successful spawn.

## Memory points

`HIRSEL_MEMORY_REPORT=FILE` makes a run with Tasks append one record per
memory point to `FILE`. [Memory points](../../docs/spec/profiling.md#memory-points)
defines the figures, and `core/hosts/prof_image/memory_points.hirsel` reads the
records. The launcher takes the variable once every inherited
descriptor is accounted for, and the first run in the process gets the file.
Such a run records no phases, so its logical charge report lists none.

Two entries of the Sim and Exec tables serve `core.prof` in every build:

- `hirsel_core_memory_point(name, len, count)` writes a record.
- `hirsel_core_memory_cache(name, len, bytes, capped, cap)` sets the row of a
  named cache. `cap` is read only if `capped` is not 0.

A checkpoint writes a record too, with a `count` of 0. Writing one allocates
nothing. Its buffer is mapped when the run starts and counts as unattributed.

## Linux ARM64

Use `aarch64-linux-gnu-gcc` and static QEMU with the
`/usr/aarch64-linux-gnu` sysroot. The Exec probe requires `openat2`,
`CLONE_PIDFD`, `waitid` and `execveat`. The [native toolchain](../../tools/native-toolchain/native.lock.json)
pins a compatible QEMU. If the system emulator lacks these calls, set
`QEMU_AARCH64_STATIC` to the absolute path of the pinned executable.
The TLS check needs the native peer from the x86-64 run.

```sh
linux_arm=target/direct-aarch64
"$runner/host" "$runner/driver" direct runtime "$rt_build" "$linux_arm" "$cli" aarch64
"$d/launch" "$d/driver" "$linux_arm" dispatch aarch64 "" "${QEMU_AARCH64_STATIC:-qemu-aarch64-static}"
"$d/launch" "$d/driver" "$linux_arm" observation aarch64
"$runner/host" "$runner/driver" tls "$linux_arm" "$PWD/$out/peer"
"$d/launch" "$d/driver" "$linux_arm" linkage aarch64
```

## Darwin ARM64

On a Darwin ARM64 host, bootstrap from the checkout root. The default
native target uses the macOS SDK from xcrun.

```sh
make -sf runtime/tests/Makefile HIRSEL="$cli"
target/runtime-tools/host target/runtime-tools/driver direct runtime target/runtime-tools/rt-build "$out" "$cli"
```

On Linux, use the native builder above, the kit CLI and an
absolute path to an arm64 macOS 26 libSystem text stub. The [Darwin builder](../hirsel-native-tests/direct_darwin.hirsel)
uses the kit CLI to build the checkout's compiler in its temporary directory.
It runs the same checks as `darwin-link` in the output directory.

```sh
"$runner/host" "$runner/driver" direct runtime "$rt_build" "$out/mac" "$cli" darwin-arm64 "$sdk"
```

The compiler emits one Mach-O branch and relocation per slot. Network has
213 slots. Sim and Exec share 297 ordered names. Exec uses the ABI header
`hirsel-direct-exec-v1 darwin-lp64 live` so its pool has a distinct pin.
Only the Exec archive includes the loader and `__hirsel_atom_exec_binding`,
an eight-byte pointer to `_hirsel_core_os_exec_ops`. The pointer and table
link into `__DATA_CONST,__const` outside the 297 slot exports.

The cross-link checks the complete slot export list of each library and
the libSystem, CoreFoundation and Security dependencies of each library and scoped HKDF
executable. `rt-build` links both with `--system-trust`. The Exec link uses
the Sim program object and explicitly requires the binding. Execution
requires macOS.

The [NSString probe](tests/apple-string) sends `alloc` to `NSString`, initializes
the returned object from UTF-8 bytes and reads the bytes back through the
typed Objective-C session. Run it on Apple Silicon with a kit containing
the shell under test. From the repository root, build it as a standalone
package outside the runtime workspace.

```sh
probe=$(mktemp -d)
cp -R runtime/hirsel-direct-shells/tests/apple-string "$probe/"
(cd "$probe/apple-string" && "$cli" lock --offline && "$cli" build . --frozen -o probe && ./probe)
```

## Telemetry

The global function `hirsel_core_telemetry_io` marks support for
`hirsel_core_host_io(ctx, 235, 0, operand, mode, site)`. Every operand
points to borrowed u64 words, including the single word for open.
Zero-extend the u32 event name and the u32 cell index for add.
Data is a byte pointer, writable for drain. Dispatch allocates nothing.

| Mode | Operation | Operand words in order | Outcome.value |
|---|---|---|---|
| 0 | emit | name, data, len | 0 |
| 1 | open | span | 0 |
| 2 | close | span, name, data, len | 0 |
| 3 | add | cell, n | 0 |
| 4 | drain | region_id, at, data, cap | bytes drained |
| 5 | cell | region_id, at, cell | u64 cell value |

A nonzero handle, null operand, unknown mode, oversized u32 field or
nonempty null or wrapping byte range returns error 1 without calling
the observer. All other outcome fields are zero except the values shown
above. Without an observer, operations return zero except for the clock
query (cell 1 in region `UINT64_MAX`).

## Host I/O operations

Call `hirsel_core_host_io(ctx, op, handle, operand, mode, site)`. Ops 220 and 241
take a Net handle. Op 224 mode 4 and ops 232, 234, 236 mode 0 and 239 require handle zero.
Other op 224 modes ignore the handle. Op 237 takes a moved X25519 KeyShare.
Op 233 takes a stream id or zero for live output and requires a zero
operand. Op 240 takes a direct buffer pointer in modes 0 and 1 and a
scalar mask in mode 2. Other operands are arrays of u64 words. A star denotes a borrowed native buffer descriptor
(data, length, capacity). Lists of strings or bytes contain descriptor
pointers. TLS keys are borrowed Secret designations.

| Op | Mode | Operation | Operand words in order | Outcome.value | Outcome.written |
|---|---|---|---|---|---|
| 185 | 0 | env.get, with the Env handle | the name's descriptor, not an array | the value's descriptor, or 0 when unset | 0 |
| 185 | 4 | env.get_bytes, with the Env handle | the name's descriptor, not an array | the value's descriptor, or 0 when unset | 0 |
| 220 | 0 | connect | socket, name*, trust, roots*, alpn*, until, clock, deadline, profile, receipt-out, peer-out[4] | TLS socket | selection |
| 220 | 1 | connect_presenting | same 14 words, chain*, key | TLS socket | selection |
| 220 | 2 | connect_over | read half, name*, trust, roots*, alpn*, until, clock, deadline, 0, receipt-out, peer-out[4], write half | TLS socket | selection |
| 220 | 3 | connect_over_presenting | first 14 words of mode 2, chain*, key, write half | TLS socket | selection |
| 224 | 0 | hello | socket, until, clock, deadline | owning Hello | 0 |
| 224 | 1 | server_name | hello, out* | out* | name bytes |
| 224 | 2 | alpn_offers | hello, out* | out* | offer count |
| 224 | 3 | accept | hello, chain*, key, alpn*, until, clock, deadline, profile, receipt-out | TLS socket | selection |
| 224 | 4 | accept_with_tickets | hello, chain*, key, alpn*, until, clock, deadline, profile, receipt-out, keys* | TLS socket | selection |
| 224 | 5 | accept_verified | hello, chain*, key, alpn*, until, clock, deadline, profile, receipt-out, net, roots*, identity, name*, peer-out[4] | TLS socket | selection |
| 224 | 6 | verified_name | write half, out* | out* | name bytes |
| 232 | 0 | mldsa65.verify | key*, msg*, sig* | 1 valid, 0 invalid | 0 |
| 233 | 8 / 9 | stdout / stderr terminal query | 0 | terminal word | 0 |
| 234 | 0 | ML-KEM-768 KeyGen | seed* (64), ek_out* (1184), dk_out* (2400) | 1 on success | 0 |
| 234 | 1 | ML-KEM-768 Encaps | ek* (1184), m* (32), ct_out* (1088), key_out* (32) | 1 on success | 0 |
| 234 | 2 | ML-KEM-768 Decaps | dk* (2400), ct* (1088), key_out* (32) | 1 on success | 0 |
| 234 | 3 | ML-KEM-1024 KeyGen | seed* (64), ek_out* (1568), dk_out* (3168) | 1 on success | 0 |
| 234 | 4 | ML-KEM-1024 Encaps | ek* (1568), m* (32), ct_out* (1568), key_out* (32) | 1 on success | 0 |
| 234 | 5 | ML-KEM-1024 Decaps | dk* (3168), ct* (1568), key_out* (32) | 1 on success | 0 |
| 236 | 0 | argon2.id | password*, salt*, key*, data*, memory_kib, passes, lanes, len, out* | 0 or requested | 0 or available |
| 237 | 0 | secret.agree | peer* (32), uses* | Secret handle or requested bytes | available bytes on Capacity |
| 238 | 0 | scram_sha256 | key, secret, client_first*, server_first*, before*, after*, floor, ceiling, kind, clock, deadline | owning Scram | 0 |
| 238 | 1 | scram_final_len | key, client_first*, server_first*, floor, ceiling | client-final byte length | 0 |
| 238 | 2 | scram_verify | server_final* | 1 valid, 0 invalid | 0 |
| 238 | 3 | scram_close | 0 | 0 | 0 |
| 239 | 0 | resource_alloc | n, alignment, storage, grant | pointer or requested bytes | available bytes on Capacity |
| 239 | 1 | resource_free | p, storage | 0 | 0 |
| 239 | 2 | finalizer_begin | p, slot* (56), kept until the end | 0 | 0 |
| 239 | 3 | finalizer_end | p, the same slot* | 0 | 0 |
| 239 | 4 | channel_sender | p | retained sender | 0 |
| 239 | 5 | check_begin | bytes | check frame, or 1 when none may start | 0 |
| 239 | 6 | check_end | frame | 0 | 0 |
| 240 | 0 | places.link_send | frame* | link status | 0 |
| 240 | 1 | places.link_recv | out* | link status | 0 |
| 240 | 2 | places.link_close | mask (1 in, 2 out, 3 both) | link status | 0 |
| 240 | 3 | places.link_accept | room, out* | link status | 0 |
| 240 | 4 | places.link_open | net, target*, base*, room, out* | link status | 0 |
| 241 | 0 | net.denials | nine writable u64 words | 0 | 0 |
| 242 | 1 | launcher_take_listener | role | Listener or 0 | 0 |
| 242 | 2 | launcher_take_stream | role | Socket or 0 | 0 |
| 242 | 3 | launcher_take_udp | role | UdpSocket or 0 | 0 |
| 243 | 0 | connect_probe | address* | 1 if allowed, 0 otherwise | 0 |
| 243 | 1 | launch_word | index | launch word or 0 | 0 |
| 243 | 2 | launch_emit | byte count | 1 on complete write, 0 on failure | 0 |
| 244 | 0 | provide.secret | zero-based secret index | shared Secret handle | 0 |
| 245 | 0 | host.listen_with | writable address, backlog, five option words | Listener | 0 |
| 246 | 0 | net.tcp_options | writable TcpEffectiveOptionsAbi[6] | 0 | 0 |
| 246 | 1 | host.tcp_set_option | selector, a, b, c | 0 | 0 |
| 246 | 2 | host.tcp_quick_ack | null | 0 | 0 |
| 246 | 3 / 4 / 5 | net.info / read_info / write_info | writable TcpInfoAbi[13] | 0 | 0 |
| 246 | 6 | host.recv_stamped | buf*, max, until, clock, deadline, RxStampAbi pointer | bytes read | bytes appended |
| 246 | 7 | host.connect_with | address, 0, five option words, stamp clock, until, clock, deadline | Socket | 0 |
| 246 | 8 | host.listen_with | writable address, backlog, five option words, stamp clock | Listener | 0 |
| 246 | 9 | net.udp_options | writable UdpEffectiveOptionsAbi[3] | 0 | 0 |
| 246 | 10 | net.listener_options | writable TcpEffectiveOptionsAbi[6] | 0 | 0 |
| 247 | 0 | host.open_datagram | null | UnixDatagram | 0 |
| 247 | 1 | host.bind_datagram | root*, path* | UnixDatagram | 0 |
| 247 | 2 | host.connect_datagram | root*, path* | 0 | 0 |
| 247 | 3 | host.send_datagram | bytes*, until, clock, deadline | 0 | 0 |
| 247 | 4 | host.send_to | root*, path*, bytes*, until, clock, deadline | 0 | 0 |
| 247 | 5 | host.recv_datagram | buf*, until, clock, deadline | whole packet length | bytes appended |
| 250 | 0 | places.call | input*, start, timeout_ms, output* | call status | 0 |
| 250 | 1 | places.ref | generation, birth*, entry* | Ref | 0 |
| 250 | 2 | places.manage | input*, output* | management reply tag | 0 |
| 250 | 3 | places.attenuate | rights, validity_ms, credits | Ref | 0 |
| 250 | 4 | places.revoke | the operand is timeout_ms | call status | 0 |
| 250 | 5 | places.delegate | generation, birth*, rights, validity_ms, credits, request*, timeout_ms, output* | call status | 0 |
| 250 | 6 | places.withdraw | grant, timeout_ms | call status | 0 |
| 251 | 0 | packet.seal_into | seq, src*, from, dst*, aad_at, extra* | bytes appended or requested bytes | available bytes on Capacity |
| 252 | 1 to 4 | compiler_open | 0 | call Socket | producer Socket in mode 3, otherwise 0 |
| 253 | 0 to 2 | host.command (path, search, shell) | the [host command](#host-commands) block | Proc | 0 |
| 253 | 3 | exec.spawn with a `Delivery` stdin | the [Exec delivery](#exec-delivery-starts) block | Proc | 0 |

See [Place references](#place-references), [Places management](#places-management) and [Compiler calls](#compiler-calls).

The global ELF function `hirsel_core_net_listen_with_io` marks op 245.
Pass the Net in `handle` and an 8-byte-aligned pointer to ten writable
little-endian u64 words in `operand`. Success replaces bytes 0–31 with
the bound address, including the assigned port. Failure leaves the block
unchanged. Use zero for absent fields. Each pair below packs the first
u32 in the low half and the second in the high half.

| Byte offset | Contents |
|---|---|
| 0, 8, 16, 24 | family (0 IPv4, 1 IPv6), IP high, IP low, port (u16) |
| 32 | backlog (u16) |
| 40 | bits 0–3 respectively select nodelay, quick_ack, keepalive present, stamps present |
| 48 | recv_bytes, send_bytes |
| 56 | user_timeout_ms, notsent_lowat |
| 64 | busy_poll_us, keepalive.idle_s |
| 72 | keepalive.interval_s, keepalive.count |

The default option words are `[1, 0, 0, 0, 0]`. For a paced listener
with `notsent_lowat = 16384`, set the word at 56 to `16384 << 32`.
Live listeners apply options before bind and keep a copy for each accept.
Served Net receives `ListenWith` (tag 32) with all five option words.

The error word follows the ordinary Net encoding. Invalid mode, malformed
address block or denied authority returns 1. Invalid option scalars return
`Other(22)` (`0x1600000008`). Stamps, unsupported socket options and
Darwin quick ACK, user timeout or busy polling return
`Other(net.OPTION_UNSUPPORTED)` (`0x4000000200000008`). Linux has
a default zero busy-poll allowance. Exceeding it returns `Exhausted` (13).
A kernel buffer clamp succeeds and readback reports the actual value. A failed option
closes the newly opened descriptor, leaving an existing listener usable.

### TCP and datagrams

The ELF markers `hirsel_core_net_tcp_io` (246) and
`hirsel_core_net_datagram_io` (247) use `hirsel_core_host_io` at zero-based
slot 50 on Network and 77 on Sim and Exec. The export counts are
213/297/297. Each non-null operand points to 8-byte-aligned little-endian
u64 words. Brackets give word counts. Pass `[0, 0, 0]` for Never and
`[1, clock, deadline_ns]` for At. Caller-owned output buffers and result
blocks stay unchanged on refusal.

Op 246 takes a Socket in modes 0, 1 and 3, ReadHalf in 2, 4 and 6,
WriteHalf in 5, Net in 7 and 8, UdpSocket in 9 and Listener in 10. Modes 7 and 8 start with the ten
words of op 245. Set the backlog to zero for connect. Only listen writes
the bound address back. The eleventh word is a Clock handle when stamps
are present and zero otherwise. The flags word retains bits 0–3 above
and adds bits 4–9 in order for hardware domain, rx, tx_sched, tx_sw,
tx_hw and tx_ack. Bits 12 and 13 are reuse_port and cork. Live Linux requires
the hardware allowance and a provider with a hardware clock for hardware stamps.
Use op 246 mode 8 for stamped listeners. Op 245 lacks a stamp clock.
Under a recording provider, ops 245 and 246 on a live Net accept only default
listen and connect options. Other calls return code 0x40000003 without a host call.
UDP open and bind return the same code for a busy poll, port sharing or timestamps.

Modes 0 and 10 write six words. Each pair packs the first u32 low.
Mode 9 writes the two buffer pairs in order followed by a reuse_port boolean.

| Word | Effective options |
|---|---|
| 0 | flags as above, with bit 1 indicating quick ACK support |
| 1 | recv_bytes requested, actual |
| 2 | send_bytes requested, actual |
| 3 | user_timeout_ms, notsent_lowat |
| 4 | busy_poll_us, keepalive.idle_s |
| 5 | keepalive.interval_s, keepalive.count |

Mode 1 uses the NetOp 33 selectors. Zero every unused argument.

| Selector | Option | a | b | c |
|---|---|---|---|---|
| 0 | Nodelay | 0 or 1 | 0 | 0 |
| 1 | QuickAck | 0 | 0 | 0 |
| 2 | Keepalive off | 0 | 0 | 0 |
| 3 | Keepalive on | idle_s | interval_s | count |
| 4 | UserTimeoutMs | milliseconds | 0 | 0 |
| 5 | NotsentLowat | bytes | 0 | 0 |
| 6 | Cork | 0 or 1 | 0 | 0 |

Modes 3–5 write the same 104 bytes as shared_info. Mode 6 writes the
same two words as shared_take_stamped, `[present | domain << 8 |
quality << 16, ns]`. Software and Hardware are 0 and 1. Exact, Coalesced
and Unavailable are 0, 1 and 2. EOF writes two zeros. A socket without
RX stamping returns Other(22) before consuming any bytes.

Op 247 takes a Net in modes 0 and 1 and a UnixDatagram in modes 2–5.
Root and path point to separate String descriptors. The root is a label.
Live Linux pins the destination beneath its launch directory. Mode 5
consumes one packet even at zero room. Construct Received with
`len = value` and `truncated = value > written`. Served Net uses tags
12–17 and stages the bytes until the reply matches both the length
and truncation flag. Drop each handle with `hirsel_core_socket_drop`.

UDP uses the existing shell entries. Slots are zero-based and unmarked
scalar arguments are u64.

| Network | Sim / Exec | Function and arguments | Result |
|---|---|---|---|
| 56 | 80 | `hirsel_core_host_udp_bind_group(ctx, net, family:u8, hi, lo, port:u16, opts*, members:u16, steer:u32, out*, site)` | AddressOutcome |
| 61 | 85 | `hirsel_core_host_udp_try_recv(ctx, socket, buf*, packets*, site)` | Outcome |

UDP options occupy four words. Pack slots and slot_bytes, recv_bytes and
send_bytes, busy_poll_us and stamp flags as low/high u32 pairs, followed
by the stamp clock. Bit 2 of the UDP flags enables reuse_port. Live explicit
buffer requests reserve the nominal sizes. Mode 9 reads the granted sizes. The live
group binds once and appends member handles in index order for Hash (0)
or Quic (1). The address result carries the assigned port. Try-receive
returns packet count in value and appended bytes in written, both zero
when the queue is empty or no packet entries remain. It never parks.

The global ELF function `hirsel_core_call_secret_io` marks op 244. Pass
the held call ID in `handle` and the index in `operand`. Drop the returned
share with `hirsel_core_secret_drop`. A withdrawn call or missing index
returns cancellation status 1. Nonzero modes return error 1.

The global ELF function `hirsel_core_launch_io` marks modes 1 and 2 for
trusted Runner calls. The two scalar arguments occupy `handle` and
`operand`. Mode 1 takes a field and index. Mode 2 takes a data pointer
and byte count, writes to fd 1, and retries interrupted and partial writes.
Both return zero in `error` and `written`. Mode 0 retains the Net handle.

`hirsel_core_os_run` borrows the launcher's argument views (excluding the
executable), target view and optional 32-byte revision through task teardown.
It consumes the [private prefix](../../docs/spec/launch.md) and exposes the
remaining arguments verbatim through `args_len` and `args_get`. An explicit
`--hirsel-n-place=16777216` sets field 16 even though field 0 then equals
the default. Describe sets field 5. Preview also supplies fields 6–8 from
stdin, bounded by the allowance. Field 37 is 1 when the launch keeps
read-only asset directories closed. Place Store and Prepare paths must match
the first supplied directory. Unknown fields, out-of-range byte indices
and absent metadata (including retention, embedded input and the macOS image digest)
return zero. No additional import slot is required.

Both entry adapters consume leading `--hirsel-set=KEY=VALUE` arguments. An
unknown or repeated key, or a value that is not a decimal u64 in range,
refuses the launch with status 103.

| Key | Range | Default |
| --- | --- | --- |
| `host.foreign.helper_width` | 1 to 2^63 - 1 | 4 |
| `host.foreign.helper_stack` | 2,097,152 to 2^63 - 1 | 8,388,608 |
| `host.foreign.wasm_stack` | 1 to 1,048,576 | 1,048,576 |

The helper pool starts at the first waiting foreign call that needs a helper.
A solitary root makes its own ([FFI-7](../../docs/spec/foreign.md#ffi-7-host-stack-and-waits)).
Setting the pool's width or stack in a program granted Foreign starts it before main. A host that
cannot start every helper refuses that run with `foreign helpers: errno N`
and status 103. A pool that starts at a call stops the run with the same line
and status 102. Stacks round up to 16 KiB.

The global ELF function `hirsel_core_launcher_right_io` marks op 242 for
trusted Runner calls on Linux. Pass the index in `handle` and the scalar
role in `operand`. Zero means None. Each nonzero result moves one socket
into Runner. A second take returns zero. The normal socket drop applies.

| Role | Index | Right |
|---|---|---|
| 0 | 0 | Ingress or Journal control session |
| 1 | transfer | Start ingress attachment (optional listener) or Journal triple (data stream) |
| 2 | transfer | Place stream or Journal control stream |
| 3 | 0, 1 (listener mode) | HTTPS, HTTP |
| 3 | transfer (stream mode) | Journal object stream |
| 4 | 0, 1 | Edge UDP, Fleet UDP |
| 7 | 0 or transfer | Inherited Fleet route or transferred route |
| 8, 9, 10 | 0 | Journal data, control and object stream from the rights descriptor |
| 16, 17 | transfer | Fork Place, optional code stream |

Start each transfer with a strictly increasing nonzero index. Take its
remaining streams in order before starting the next transfer. The runtime
validates the entire datagram before releasing any right. A listenerless
attachment still needs the role 2 take. Ingress and Fleet require Net.
Journal passes connected streams only and supplies bucket authority separately.

Modes 4 to 9 of op 242 read the rights descriptor instead. Zero is None.

| Mode | Index (`handle`) | Role (`operand`) | Value |
|---:|---|---|---|
| 4, 5 | 0 | 0 | Bucket Net and bucket Cred |
| 6 | position | 0 | A share of the public Secret at that position |
| 7 | position | 0 | The label of the same Secret |
| 8 | label | 0 | A share of a private Secret |
| 8 | label | 1 | A private Cred |
| 9 | bytes | 0 | Widen the Unit's root limit |
| 9 | bytes | 1 | Take bytes back from it |

Modes 10 to 14 join two children of the launcher with a connected pair of
stream sockets. An `end` is the key of a whole Socket.

| Mode | Index (`handle`) | Role (`operand`) | Value |
|---:|---|---|---|
| 10 | out* | 0 | One end. `out` gets the other. Always zero on macOS |
| 11 | end | 0 | Another Socket for the same end |
| 12 | end | 0 | 1 after both directions are shut down for every copy |
| 13 | end | 0 | 1 once the other end is gone or the pair was cut |
| 14 | WriteHalf | [end, byte]* | 1 if the byte went out with a copy of the end, 2 if the stream is full, 0 if it is over |

No mode waits. A process that dies does not end a pair while the launcher
keeps a copy of its end, so the launcher cuts the pair with mode 12.

Modes 6 and 7 walk one sequence of set 1 and 2 records in descriptor order.
It has no gaps and never changes. Private rights are not counted in it. Mode 8
needs the exact label and the matching kind: `3 << 32 | 16` for the
checkpoint key, or a set 6 or 7 label for a Cred. It never finds a public
right or an entry parameter. Drop each Secret share with
`hirsel_core_secret_drop`. A Cred stays valid for the run.

Mode 9 answers 1 when done and otherwise 2 plus the bytes still available, with
nothing changed. A widen never takes the root limit past the seat's ceiling. It
answers 0 for a seat without a ceiling and in a Unit the program spawned.

The global ELF function `hirsel_core_net_denials_io` marks op 241. It snapshots
the underlying provider's snapshot across all its narrowed Nets without
allocation or a scheduling point. The output is `missing_rule, has_last, direction, family, hi, lo, port`. Before the first
missing rule the last six words are zero. Otherwise `has_last` is 1 and
directions 0–3 mean Connect, Listen, UdpBind and UdpSend. Family 0 stores
IPv4 in the low 32 bits of `lo` with zero `hi`. Family 1 stores IPv6 as two
network-order numeric halves. An invalid Net, mode or null operand returns
error 1 without writing the output.

The global ELF function `hirsel_core_place_link_io` marks op 240. Modes
0–2 take the run's link ordinal. Closing each half is idempotent and
allocates nothing. Accept takes a ServingEntry issued by the trusted
native startup through `hirsel_core_place_serving_bind(ctx, reader, intake)`.
[Serving startup](adapters/serving.hirsel) runs when `HIRSEL_CONTROL_FD` is
`4`, `HIRSEL_HOST_IMAGE` is the hex SHA-256 digest of the image, which the launcher checked, and
`HIRSEL_LOG` is the custody operation of the start in 16 hex digits. With it, declared output is
written to descriptor 2 as [records](adapters/log.hirsel), as in a pack worker. It binds one entry and admits the lifecycle stream
on fd 4, the Front stream on fd 7 and the working directory as scratch.
Each is taken once with that entry, and an untaken one closes with the run.
The start of a program that is no Place passes the same checks and binds no entry, so
its descriptors all close with the run.
A Prepare holds only the lifecycle stream and binds no entry. It takes the stream once
through `hirsel_core_prepare_session(ctx)`, which returns 0 when it has none.
Ordinary Places grants cannot accept. Open takes a manager Places grant,
a target containing the 41-byte birth and one policy byte, and a base
covered by Net. The launcher checks the designation and base over
`HIRSEL_PLACES`. Policy 0 checks scope only, 1 permits a same-process
queue pair and 2 also permits a Unix stream passed by the launcher.

Output buffers start empty. On success, open writes the ordinal, target
birth and registration. Accept writes the ordinal, kind byte, registration
and source byte, followed by the 41-byte birth for a child source. Ordinals
and registrations are little-endian u64. Receive writes one frame.

Link statuses in `value` are 0 success, 1 Public, 3 Gone, 4 Denied,
5 Unavailable, 10 Busy, 20 Deadline and 21 TooLarge. These have zero
`error` and `written`. Cancellation sets `status` to 1. Each end reserves
`2 * room + 12288` bytes before issue. Capacity returns error 2 with
requested and available bytes in `value` and `written` respectively.

#### Place references

A Ref names one entry of one birth in one namespace generation. A kind 21
launch parameter is a Ref, and repeated parameters are separate grants.
Kind 22 is refused at startup. Mode 1 makes a Ref from a Places handle with
the open right. The generation must be the one bound to that handle. It sends nothing. The claim travels when the Ref is first
used and the launcher decides then. Births are 41 bytes and entries are 1 to
1,024 bytes of UTF-8. Modes 1 and 3 return error 1 for an invalid handle or
operand and error 2 on capacity. The other modes return a call status.

Rights are 1 Call, 2 Wake and 4 Delegate. A call with start 0 needs Call and
one with start 1 needs both Call and Wake. Credits bound the unanswered
calls of a Ref and its descendants. The launcher confirms rights, credits
and at most 300,000 ms of validity, which the runtime counts from the time it
asked. While that holds, a call sends one frame and makes no other request.
The runtime asks again after expiry and after Gone or Denied, but never repeats
the call that was answered. A confirmation that names a different birth or grant
closes the Ref for good. An older fence never replaces a newer one.

Attenuation makes a descendant with fewer rights. Zero validity_ms or
credits adds no limit of its own. Revocation closes the Ref and its
descendants at once. Its parent and siblings keep working. It returns 0 when
every request already sent through them has been answered, 20 if the timeout
passed first and 24 if the stream broke with a request unanswered. The Ref
stays closed in each case. Repeat the revocation to wait again.

Delegation needs Delegate and gives another birth a durable grant of the same
entry under the same or tighter limits. Before exporting a local attenuation,
the runtime registers each unregistered parent, oldest first. Calls through the
branch then use its closest registered binding. Revoking it withdraws that
binding and its entire subtree. `request` is a 16-byte operation identity. Reuse it to ask
again after InDoubt. `output` needs eight spare bytes and receives the u64
grant. Withdrawal ends that grant and everything delegated from it.

Inputs and replies are each limited to 65,536 bytes and timeouts to 10
seconds. Zero timeout returns Deadline. Requests share the link sequence and
its eight outstanding slots. Cancellation keeps the slot and the credits
until an answer. A timeout or disconnect after the whole request was sent
returns InDoubt. Call statuses are the link codes above except Public, plus
22 Malformed, 23 Failed, 24 InDoubt, 25 DelegationDepth, 26 HostFull and
27 TenantFull.

Frames on `HIRSEL_PLACES` are a u64 length and that many bytes. Integers are
little-endian and unpadded. Requests start with a u8 opcode, u64 id, u64
parameter index and u32 milliseconds left.

| Opcode | Request | Remaining fields |
| --- | --- | --- |
| 22 | confirm | u64 claim length, claim |
| 23 | call | binding, u8 start, u64 input length, input |
| 24 | delegate | binding, u64 generation, birth, u32 rights, u32 validity_ms, u32 credits, request |
| 25 | withdraw | binding, u64 grant |

A binding is u64 generation, birth, u64 grant and u64 fence. A launch
parameter has an empty claim. An entry claim is u64 generation, birth, u64
entry length, entry and the Places trailer. A local scope claim is u64 zero,
the parent's binding, u32 rights, u32 credits and the absolute u64 deadline
in Unix milliseconds (zero adds no deadline). Renewal repeats the scope's
own binding with all three limits zero. Answers use opcode 128 with the
id, a u8 status and a payload. A confirmation's payload is the binding, u32
rights, u32 validity_ms and u32 credits. An entry claim carries the generation bound to
the handle. The binding that answers it has the same birth, in the generation that holds
the target, and every later frame repeats that binding. No frame names the caller. The
launcher stamps it from the attachment and must check the grant and fence on
every frame.

#### Places management

Mode 2 takes a Places handle, a borrowed request View and an empty reply
Buffer. A namespace request is a u8 opcode, the u64 namespace generation bound to the
handle and the fields below. Any other generation returns tag 4 unsent. A field is a u64 length and its bytes. The runtime appends the
trailer: u64 parameter index, u64 prefix count, each prefix as a field, then
nine zero bytes.

On the stream a request frame is u8 27, u64 id and the request. Its answer is
u8 130, the id, a u8 tag and a payload. Ids share the link sequence. Up to 8
requests are in progress at once, apart from the eight call slots, and answers
come in any order. A request that finds all 8 taken waits at most 10 seconds
and then returns tag 27 unsent, with an empty payload. The launcher returns tag 27 with a u64
length and a text when it did nothing because an earlier change of the same
Place had no answer in 10 seconds. Tag 28 has the same payload, for opcodes 16
and 26 only: the birth has a different exposure, which the text describes.
Tag 30 has the same payload for the same opcodes: the version the birth runs
does not serve the protocol that the text names. Tag 26 for these opcodes has
no payload: the host has no room for another publication.
Tag 29 carries one length-prefixed UTF-8 diagnostic for opcode 5 when the host
could not finish the build and the caller can retry the same publication.

| Opcode | Request | Right | Fields |
| --- | --- | --- | --- |
| 1 | ensure | 1 | key, seed, 16-byte operation, template |
| 2 | remove | 4 | key, birth, 16-byte operation |
| 3 | list | 2 | u8 0 or u8 1 and the key to start after, u64 limit |
| 5, 14 | publish, assets | 8 | body |
| 6 | upgrade | 16 | key, birth, 16-byte operation, body |
| 7, 8 | resolve a cut, fork | 32 | key, then the fork fields |
| 15 | inspect | 2 | key, optional birth |
| 16 | expose | 64 | body |
| 17 | grant | 128 | body |
| 18 | end | 256 | body |
| 19 | status | 512 | body |
| 20 | control | 1024 | body |
| 21 | hosted App exchange | 8192 | body only, without generation or trailer |

Right 2048 opens links and 4096 makes a Ref. Keys, seeds and bodies are
length-prefixed. Births and operations are not. Bodies need a handle with
no prefix. A template is u8 0, or u8 1 and a 32-byte hash as a field. It
also ends an inspect answer and each row of a list answer. Denied requests
return tag 4 unsent. When the stream breaks
before the answer, opcodes 3 and 15 return 5, opcodes 5 to 8 return 25 and the
rest return 24. Tags 24 and 25 mean that the outcome is in doubt. A stream that
broke before the request was sent returns 5. Nothing sends a request again.

The global ELF function `hirsel_core_resource_io` marks support for op 239.
The compiler lends the operand words for the call. A nonzero handle, null
operand, unknown mode, zero or non-power-of-two alignment, or null object
pointer returns `(value, error, written) = (0, 1, 0)`. Status and kind are
always zero. Success sets error and written to zero.

Mode 0 allocates `n` bytes and charges `storage + 32 + grant`. Capacity
returns `(requested, 2, available)` from the allocator. Modes 2 and 3 enter
and leave the resource's finalizer grant. Mode 1 consumes the allocation
and requires its original storage charge. Mode 4 borrows a live channel
pointer and returns a sender reference that the caller must drop.

Modes 5 and 6 bracket the check a test build runs on a dropped value. Mode 5
opens a scope of `bytes` that no other scope pays for, lifts the step limit,
hides a cancellation and stops sweeps from counting. It returns 1 and opens
nothing while a failure is pending or a check already runs in this context.
Mode 6 takes the frame from mode 5 and restores the interrupted scope. The
caller runs it on every exit from the check, a failure included.

The global function `hirsel_core_scram_io` marks support for op 238 (TLS-6).
Modes 0 and 1 require a zero handle and a verified TLS write half as
`key`. Mode 0 checks the Secret's `tls_send` policy, charges the iteration
count in steps, admits 32 bytes and sends the framed proof with the
ordinary TLS deadline. Served streams allow only sealed secrets and
offer each remaining suffix as a Send prefix with an empty tail. They
have no channel binding. Live clients use the verified leaf's RFC 5929
digest when it is SHA-256. Mode 1 excludes framing and needs no Secret.
Modes 2 and 3 consume the Scram handle. The signature is wiped and
refunded on either verdict, close, failed send or run exit.

The error tags are 1 Denied, 2 Transcript, 3 Iterations, 4 Binding,
5 Net and 6 Capacity. Net preserves the code in the high 32 bits and
returns the network tag in `written`. Capacity returns requested bytes
in `value` and available bytes in `written`. Cancellation uses `status`.

The global ELF function `hirsel_core_argon2id` marks support for op 236.
Only `out*` is mutable. Its spare space must be disjoint from the inputs.
Success appends exactly `len` bytes of Argon2id v0x13, advances the output
length and returns an all-zero outcome. Invalid parameters return
`(value, error, written) = (0, 1, 0)` before checking spare capacity.
Insufficient spare or working memory returns `(requested, 2, available)`
in bytes. Cancellation or step exhaustion sets `status = 1`. All failures
leave the output unchanged.

The runtime charges one call step, including on refusal. Invalid parameters and
insufficient spare cost nothing more. It rounds `memory_kib` down to a multiple of
`4 * lanes` for the working block count, charges `passes * blocks` additional steps,
then admits `1024 * blocks` bytes. A call refused for working memory has therefore
paid for its blocks, as mode 5 of op 236 has.
The initial hash uses the original memory request. The runtime wipes the
workspace after hashing and refunds the allocation before returning.

The global ELF function `hirsel_core_secret_agree` marks support for op 237.
The call consumes and wipes the share on every outcome, including malformed
operands and cancellation. The peer and policy headers are borrowed.
The policy accepts derived uses (mac, verify, kdf, digest, aead and open).
Invalid policies and invalid peer keys return Invalid (2). A stale handle
or a conflict with a TLS schedule returns Denied (1). Capacity (4) reports
112 bytes for the Secret and the agreement reservation together.

The global ELF function `hirsel_core_mlkem_io` marks support for op 234.
The caller supplies the random inputs (seed = d followed by z, or m)
and disjoint buffers of the exact byte lengths shown, including outputs.
The operation needs no grant or allocation and leaves the headers unchanged.
Invalid arguments and noncanonical encapsulation keys return zero.
Implicit rejection of a ciphertext still returns one and writes the
replacement shared secret. Cancellation uses the ordinary outcome status.

The global ELF function `hirsel_core_terminal_query` marks support for
op 233. A nonterminal returns zero. A terminal returns
`(1 << 32) | (rows << 16) | cols`, keeping bit 32 even without a size.
Live queries use the selected output descriptor. Provided streams retain
their terminal word after the serving port closes, and return zero once
its limit ends. Queries allocate
nothing and neither enqueue nor consume requests. A mismatched stream id
or kind, unsupported mode or nonzero operand returns error 1.

The global ELF function `hirsel_core_mldsa65_verify` marks support for
op 232. It verifies with an empty context, a 1952-byte public key and a
3309-byte signature. All three Bytes inputs are borrowed. Verification
needs no grant, allocation or output buffer. A null operand or descriptor,
wrong length, nonzero mode or nonzero handle returns zero. Cancellation
uses the ordinary outcome status.

`until` is 0 for Never or 1 for At(clock, deadline). Trust 0 reads
system PEM roots and ignores roots*. Trust 1 uses only the supplied PEM
and checks its SHA-256 pin. Selection is the one-based index in the
caller's ALPN list, or zero for no protocol. Profile 0 leaves the receipt
zero. Profiled calls write
`version | group << 16 | cipher << 32 | auth << 48 | resumed << 56 | client_certificate << 58`
in word 9 on connect or word 8 on accept. Auth is 1 for System, 2 for
Roots and 3 when the server has no client certificate. Client words 10
through 13 or verified server words 13 through 16 hold the four big-endian
words of the SHA-256 digest of the peer leaf DER when present. Net errors use
`Outcome.error`, with TLS encoded as `9 | ((failure | detail << 8) << 32)`.

Connect consumes an outbound socket. Hello consumes an accepted TCP
socket. Both views write borrowed descriptors valid until accept consumes
the Hello or `hostfile_drop` declines it. Split the successful socket to
use ordinary plaintext receive and send operations. Only a stream with a
verified name can send secrets. The registry retains the TLS session
through split and join and wipes it on final drop.

Mode 4 borrows the full `List[tls.TicketKey]` descriptor in word 9.
Its data points to contiguous 16-byte rows of two u64 words, the opaque
`tls_ticket` Secret designation and issuance time in Unix milliseconds.
Both accept modes consume the Hello on every result. The caller retains
every key. A null descriptor, missing nonempty backing, unauthorized key or
a profile other than 0 and PublicWeb1 returns Denied.

An empty list requests a full handshake without tickets. For clients
offering PSK with ephemeral Diffie-Hellman, the newest key younger than
12 hours issues two stateless tickets. Supplied keys younger than 24 hours
can resume sessions. Future keys are ineligible. Tickets authenticate the
leaf SHA-256 digest and key timestamp. A missed ticket, changed SNI or
changed suite falls back to a full handshake. A bad binder on a matching
ticket fails the handshake. The server never advertises or accepts early data.

A live client that presents no certificate keeps the TLS 1.3 tickets it
receives and offers the newest usable one on a later connect. A ticket is used
once. It serves only a connect with the same verified name, trust source, exact
root bundle, profile, certificate depth, TLS nesting depth and ordered ALPN offer. The address and port do not matter.
It expires with its lifetime, after seven days or with the first certificate
of the verified chain to end. Every offer asks for ephemeral key agreement and
none carries early data. A server that declines the ticket gets a full
handshake with certificate checks. A resumed session reports the leaf digest
and channel binding of the handshake that verified the certificate.

`host.tls.ticket_cache` bounds the tickets of a run in bytes. It defaults to
16 MiB, 0 disables resumption and 67108864 is the most. The runtime reads it at the
first live client connect and refuses a malformed or excessive value before
sending. A ticket that does not fit after expired ones are dropped is discarded
and counted. With `HIRSEL_XSTATS` set, the end of a run that opened the cache
prints `tls_cache_refused=N` to standard error. Tickets never enter a recording.

Public handshakes prefer TLS 1.3. Plain clients also offer TLS 1.2.
Presenting clients and servers allow TLS 1.2 only by explicit choice.
TLS 1.2 requires ECDHE with AES-GCM or ChaCha20-Poly1305 and extended
master secret. It uses full handshakes, refuses renegotiation and signs
the transcript through ClientKeyExchange. Its client certificate is public
on the wire. Bridge profiles always require TLS 1.3.

The request profile word is zero for unprofiled calls. Otherwise it is
`128 + 16 * depth + profile` with bit 2 for AllowTls12 and bit 3 for
AllowMissing. The profile ordinal is 0, 1 or 2. Depth counts the leaf
and up to 15 more certificates per chain, default 8. Receipt bit 58
indicates a client certificate in either role. Calls with a client
credential or a certificate request never resume.

Public clients advertise X25519, P-256
and P-384, send an X25519 share first and accept one HelloRetryRequest
for P-256 or P-384. The retry keeps the original client random, echoes any cookie
and binds the final ServerHello to the selected suite and group. Public
servers prefer X25519, then P-256, then P-384 among the offered shares.
They take the first suite in the client's list that they support.
A client that offers a supported group without a share gets one
HelloRetryRequest for it. Its second ClientHello must repeat the first
one's version, suites, groups, signature schemes, name and protocols.
Bridge profiles keep their single X25519MLKEM768 or ML-KEM-1024 group.

Clients verify and offer ECDSA P-256/SHA-256 and P-384/SHA-384, RSA-PSS
with SHA-256, SHA-384 or SHA-512, and Ed25519. RSA keys span 2048 to 8192
bits. Leaf-first DER chains may also carry RSA PKCS#1 v1.5 signatures and
pair any of the three hashes with either curve. Servers and presenting
clients sign with P-256, Ed25519 or 2048 to 4096-bit RSA keys. Unsupported certificate
algorithms and unhandled critical extensions fail verification. A presenting
client requires a CertificateRequest unless AllowMissing permits an unused credential.

On Linux, `Trust.System` uses only `SSL_CERT_FILE` when set, even if the
value is empty or the file is missing. Otherwise it tries the files in
[`system_paths_for(Linux)`](../../core/hosts/trust/trust.hirsel) in order,
starting with `/etc/ssl/certs/ca-certificates.crt`,
`/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem` and
`/etc/pki/tls/certs/ca-bundle.crt`. Only a missing file advances the search.
If no file exists or the selected bundle is unreadable or invalid, the
handshake fails with `UnknownIssuer`.

On macOS, `Trust.System` checks the leaf and then passes the peer's DER chain,
verified name and the same wall-clock sample to SecTrust. SecTrust applies the
Keychain's SSL server trust settings with network fetches disabled. Each connection
performs a full handshake so changes to trust settings take effect immediately.
There is no fallback to a file. `Trust.Roots(b)` uses only the PEM certificates in
`b` on both platforms.

`accept_verified` asks for a client certificate. AllowMissing permits only
a well-formed empty list to finish anonymously, with no bound name. Identity 0 takes the
leaf's only DNS or IP name and identity 1 requires `name`. The Net must
grant `TlsClient` for the listener's local port, the exact root
bundle and the certified name. An ungranted port or bundle returns Denied,
empty roots return MissingTrustRoots, and an invalid expected name returns
InvalidServerName. The client then receives `internal_error`. The chain is
checked before the name, and the name before the grant. A refused client
receives `certificate_required`, `unknown_ca`, `bad_certificate`,
`certificate_unknown`, `access_denied` or `decrypt_error`. The peer words
hold a digest only for a verified client. An extended key usage on the client's
root must include `clientAuth`.

On served Net this mode issues Verify (internal op 28). The Net must come from
the provider that accepted the socket. Word 5 is the 253-byte name room, word 6
the profile and word 7 the length of the canonical expected name. Fields 1
through 4 are the chain, ALPN, roots and expected name. The provider fills the
ten receipt bytes when word 6 is nonzero, then the client's name, and replies
Secured. The name must be canonical, covered by one rule and equal to any
expected name. A bad name fails the provider and gives the program Reset. A
bad receipt gives UnsupportedProfile. Served handshakes reject nondefault
settings and refuse resumption on a request or presentation.

SCRAM on a verified stream, live or served, checks the secret's `tls_send`
patterns against the client's name. A `p=` header gives Binding, since a server
stream has no channel binding.

On served Net, internal op 6 with nonzero word 5 exposes Present (tag 30).
Word 5 is the byte count of field 4, a sequence of little-endian u32
lengths followed by each DER certificate. Neither key material nor the
key designation crosses the port.

The capability symbols are `hirsel_core_tls_connect_live`,
`hirsel_core_tls_connect_presenting`, `hirsel_core_tls_connect_over`,
`hirsel_core_tls_connect_over_presenting`, `hirsel_core_tls_server`,
`hirsel_core_tls_accept_with_tickets` (op 224 mode 4),
`hirsel_core_tls_accept_verified_v2` (op 224 mode 5) and
`hirsel_core_tls_verified_name` (op 224 mode 6).
All modes use the existing host_io slot.

`verified_name` fills `out*` with a view of the peer name the handshake
verified, printed as DNS text or an address. An ordinary server stream and a
plain socket give the empty name. The view lives as long as the write half.
Any other handle returns Denied.

## SharedReceive

Call `hirsel_core_host_io(ctx, 221, handle, operand, mode, site)`. Mode 0
takes a borrowed `Sender[u64]` channel as the handle. All other modes take
the returned set id. The standalone marker `hirsel_core_host_shared_receive`
has the same result as mode 0 and takes `(ctx, channel, note, site)`.
The existing shell table needs only `host_io`.

The operand points to the listed consecutive native u64 words, or is null
for an empty row. A star means one pointer word. Buffers and lists use
`{data, len, capacity}`, counted in elements. Success has zero status,
kind and error. The last two columns give the other `Outcome` fields.

| Mode | Operation | Operand words | value | written |
|---:|---|---|---|---|
| 0 | shared_receive | note | set | 0 |
| 1 | shared_add | half, key | 0 | 0 |
| 2 | shared_add_credit | half, key, credit | 0 | 0 |
| 3 | shared_credit | key, credit | 0 | 0 |
| 4 | shared_remove | key | 0 | 0 |
| 5 | shared_detach_reader | key, residual* | half | 0 |
| 6 | shared_take | buf* | key | bytes |
| 7 | shared_hints | keys* | keys appended | more (0 or 1) |
| 8 | shared_take_selected | key, buf* | key | bytes |
| 9 | shared_take_stamped | buf*, rx* | key | bytes |
| 10 | shared_add_writer | half, key | 0 | 0 |
| 11 | shared_remove_writer | key | 0 | 0 |
| 12 | shared_abort_writer | key | 0 | 0 |
| 13 | shared_detach_writer | key | half | 0 |
| 14 | shared_send | key, prefix*, tail* | bytes | 0 |
| 15 | shared_send_stamped | key, prefix*, tail* | bytes | u32 sequence |
| 16 | shared_tx_stamp | tx* | 0 | 0 |
| 17 | shared_tx_stamps_dropped | | count | 0 |
| 18 | shared_info | key, info* | 0 | 0 |
| 19 | shared_commit | key, prefix*, tail* | 0 | 0 |
| 20 | shared_writable | | key | committed bytes |
| 21 | shared_watch | inbox, key | 0 | 0 |
| 22 | shared_reserve | client, room, key | 0 | 0 |
| 23 | shared_forget | key | 0 | 0 |
| 24 | drop | | 0 | 0 |
| 25 | parked_sockets | note, limit | parked set | 0 |
| 26 | parked_add | socket, tag, until | socket | 0 |
| 27 | parked_take | now, ready* | socket | 0 |
| 28 | parked_due | | ns, or u64 max | 0 |

Use mode 24 or `hirsel_core_socket_drop(ctx, set)` once. The set owns its
own sender and consumes every added half, including on refusal. Only modes
5 and 13 return ownership. Modes 6, 8 and 9 append bytes. Mode 7 appends
u64 keys. The output pointers for rx, tx and info address the 2, 3 and 13
u64 words of `RxStampAbi`, `TxStampAbi` and `TcpInfoAbi` respectively.
An absent RX stamp is two zero words. The standard Net error word uses 6
for TimedOut, 14 for NoSpace, 5 for Reset and `8 | (code << 32)` for Other.
Drain reads and writable wakes through TimedOut before parking for a note.

Mode 25 takes a channel like mode 0. Its set holds idle plain sockets without a
task, and only modes 24 and 26 to 28 apply to it. Mode 26 names the socket in
`value` even when it refuses, and the socket then stays the caller's. The two
`ready` words are the tag and the reason: 0 to read the socket, 1 for an end
with nothing before it, 2 for the deadline. A served socket waits on its
provider's `Ready` and never gives reason 1. Its call is the one allocation of
mode 26. Mode 25 charges the set for `limit` such calls, so mode 26 admits
nothing. When a served socket leaves the set before its server has answered, at
its deadline or by a drop, the server may still hold the call. That withdrawn
call is outside the charge until the server consumes it, also while the set is
alive, as in a receive set. Dropping the set closes the sockets it holds. A tape
cannot replay the order in which sockets wake, so mode 25 returns the error of
an operation that recording does not support.

The runtime uses nonblocking live TCP and Unix sockets and asynchronous served
Net calls. Mode 19 returns Other(EINVAL) on plain and provided streams.
SharedReceive refuses live TLS halves before lending the underlying descriptor.
Linux timestamps require socket options set before lending. The runtime uses
the defaults of 256 queued completions and 64 drained per socket at a time. An
idle stamped writer waits for its error queue and costs no turns.

## Sealed TCP writes

`tcp.send_secret` passes bit 7 of the deadline kind to `hirsel_core_host_send_secret`.
Only a live plain TCP write half and secrets with the exclusive `tcp_send` use
are eligible. The shell finishes short writes, reports any spent prefix on
failure and erases the entire rendered allocation before freeing it. Ordinary
deadline kinds retain the verified TLS and served-provider paths.

## HSE1

Call `hirsel_core_host_io(ctx, 222, handle, operand, mode, site)`. The
standalone symbol `hirsel_core_hse1_io(ctx, handle, operand, mode, site)`
identifies support without adding a shell slot. Each operand points to
consecutive native u64 words. A star means one pointer to a pinned
`{data, len, capacity}` byte buffer, including for single-word operands.

| Mode | Operation | Handle | Operand words | value | written |
|---:|---|---|---|---|---|
| 0 | recipient | Secret | public* | 1568 | 0 |
| 1 | open | Secret | fields*, headers* | Opening | 0 |
| 2 | open_chunk | Opening | index, proof*, chunk* | plaintext length | 0 |
| 3 | seal | Random | fields*, publics*, plaintext length, headers* | Sealer | 0 |
| 4 | seal_chunk | Sealer | chunk* | sealed length | 0 |

Mode 3 takes the whole object's length. Its fields contain a purpose byte
(5 or 6), generation and epoch, then deployment, tenant, namespace and
object, each prefixed by its byte count. All those integers after purpose
are big-endian u64. An optional fifth length-prefixed field supplies the
exclusive HSE1 use label. Omission selects `store_restore`. Mode 1 appends the three 48-byte commitment digests
to the same fields in header, recipients, root order. Public keys are
concatenated 1,568-byte ML-KEM-1024 keys. Proofs contain 48-byte siblings
from the leaf up. See [HSE1 sealed objects](../../docs/spec/core-crypto.md#hse1-sealed-objects).

Modes 0 and 1 borrow a 64-byte HSE1 Secret. Mode 1 requires its exact label. Modes 0 and 3
append to the output buffer. Modes 2 and 4 replace the chunk in place
and update its length. Drop each returned handle with
`hirsel_core_hostfile_drop(ctx, handle)`. The first authentication failure
on a chunk ends that Opening. Later calls return Tampered.

Success has zero status, kind and error. KeyError refusals have zero
status and kind. The error word is 1 Denied, 2 Invalid, 3 Tampered or
4 Capacity. Only Capacity sets value to requested bytes and written to
available bytes. Refusals leave output unchanged. Cancellation has status 1.

## Virtual Random tapes

Call `hirsel_core_host_io(ctx, 226, 0, src, 0, site)` with a pointer to a
`[data, len, capacity]` byte buffer. The provider copies the first `len`
bytes. Success returns the virtual Random handle in `value`, with all other
fields zero. Admission refusal returns error 1, requested bytes in `value`
and available bytes in `written`. The global ELF function
`hirsel_core_host_random_tape` marks support for op 226. Older shells already
exported the underlying `hirsel_core_provide_random_tape` provider.

X25519 key shares draw exactly 32 bytes from the supplied Random. A short
tape raises Bounds at the call site and leaves the public output unchanged.
Use a tape for deterministic fixtures. Production key generation needs a
live Random grant.

## Signing public keys (TLS-5)

Call `hirsel_core_host_io(ctx, 227, key, operand, 0, site)`. The operand
points to two native u64 words `[alg, out*]`, where `out*` points to a
mutable `[data, len, capacity]` byte buffer. The global ELF function
`hirsel_core_secret_public_key(ctx, key, alg, out, site)` marks op 227
support. Neither op 226 nor op 227 adds an import slot.

Success appends the Ed25519 public key (alg 0, 32 bytes), uncompressed
P-256 point (alg 1, 65 bytes) or ML-DSA-65 public key (alg 3, 1952 bytes)
and returns the appended length in `value`.
Other fields are zero. No Random is required. The operation checks, in order,
the matching signing permission (error 1 Denied), the PKCS#8 document
(error 2 Invalid), and spare room (error 4 Capacity, with requested bytes
in `value` and available bytes in `written`). A TLS-only grant cannot export
a public key. Refusals and cancellation (status 1) leave the buffer unchanged.

## Plain HMAC-SHA512

`hirsel_core_secret_hmac_sha512(ctx, key, data*, out*, site)` and
`hirsel_core_secret_verify_hmac_sha512(ctx, key, data*, tag*, site)` mark
support without adding import slots. Programs call the existing
`secret_jws_hmac_sign` and `secret_jws_hmac_verify` slots with algorithm 6.
The rights, work and outcomes match HS512, but any key length is valid.
Success writes 64 bytes. A shell without support raises Bounds.

## Credential fetch (TLS-7)

The runtime accepts one named `Cred:parameter=sealed:NAME kdf` grant. The
kind-14 entry parameter must match the name in the OsConfig row at byte
200 (count at 208). Before opening other grants the host consumes
`HIRSEL_SECRET_RIGHTS=PPID:FD` and closes the inherited pipe. Its version-1
descriptor starts with that entry Cred (set 5, ordinal 0) with the grant's
exact policy text, when one is granted. Then comes each sealed Secret in
parameter order (set 4, its place among the Secret parameters), and then the
labelled records. Missing or mismatched rights refuse launch with status 103.
There is no served Cred.

Any other source text is live and takes policy `mac` or `kdf`. The
[provider](bare/cred_live.hirsel) alone parses it, as `imds`,
`imds:<ipv4>:<port>` or `sts:...`. A misspelt source, a rights designation
beside a live source or `imds_ttl_s` outside 1 through 21600 in
`HIRSEL_NETWORK_SETTINGS` refuses launch with status 103. An STS endpoint
given by name also needs the launcher's resolver channel. The request on fd 4
is tag 2, u16 length 48, the 16-byte instance and the 32-byte source binding.
The shell zeroes the token file, requests and replies before freeing them.

A version-2 descriptor for the Fleet controller holds two Creds, then the
endpoint, region, bucket and prefix as `u32` length and bytes. Labelled
records may follow in either version, in any order:

| Set | Number | Policy | Value |
|---:|---|---|---|
| 1 | any | `wrap` | 32-byte key |
| 2 | any | one `tls_send(...)` | bearer |
| 3 | see below | | |
| 6 | any | `kdf` | permanent key document: empty `Token`, `never` |
| 7 | 0, 1 | `kdf` | key document |

Set 3 is a closed list, defined in `../hirsel-launcher-shell/native/seat_rights.hirsel`. A
bucket holder is a version-2 seat.

| Number | Policy | Value | Seat | Read through |
|---:|---|---|---|---|
| 0 to 3 | `text` | endpoint, region, bucket, prefix | streamed, fork worker | text 0 to 3 |
| 10, 11, 13 | `fd` | data, control and object stream | streamed | op 242 roles 8 to 10 |
| 12 | `text` | erase job, 1 to 2048 ASCII bytes | bucket holder | text 4 |
| 14 | `text` | root limit ceiling, decimal `u64` | streamed, optional | op 242 mode 9 |
| 15 | `text` | protected opener, exactly `1` | bucket holder | text 5 |
| 16 | `sign(ed25519)` | checkpoint key, 48-byte PKCS#8 | bucket holder, journal helper | op 242 mode 8 |
| 17, 18 | `text` | deployment and tenant, 1 to 255 bytes | bucket holder, journal helper | text 6, 7 |
| 19 | `text` | the checkpoint key's public half in hex | bucket holder, journal helper | text 8 |
| 20, 21 | `fd` | place and code fork link | fork worker | op 242 roles 11, 12 |

Numbers 16 to 19 come together, and 19 must match 16. The journal helper holds
right 7:1 and no seat, and a launch without that right or with a seat is refused
the key. A streamed seat has all
three streams and its coordinates and no bucket Cred. A fork worker has its
coordinates, a place link and maybe a code link, and no Cred, stream or ceiling.
Both need a `--hirsel-wake` launch. Each stream or link is a distinct,
connected, unnamed Unix stream above descriptor 7, written as a canonical
decimal. The launch closes the ones no one takes.

Op 243 mode 1 reads the texts through fields 35 (length) and 36 (byte). An
absent text has length zero. Any other set, number, policy or value refuses
launch, as does a repeated label. That includes the entry binding sets 4 and
5. Labelled records need Linux.

The global ELF function `hirsel_core_cred_fetch` marks support for op 223
without adding an import slot. It takes the host C arguments
`(ctx, cred, key_id*, token*, until_kind, clock, deadline_ns, site)`.

Call `hirsel_core_host_io(ctx, 223, cred, operand, 0, site)`. The operand
points to five native u64 words, in order, `[key_id*, token*, until_kind,
clock, deadline_ns]`. Each star points to a mutable String header
`[data, len, capacity]`. Until kind 0 is Never. Kind 1 is At with a granted
Clock and a monotonic deadline in nanoseconds.

| Outcome error tag | Meaning | value | written |
|---:|---|---|---|
| 0 | Success | fresh opaque Secret handle | Unix expiry in ns, or u64::MAX for never |
| 1 | Room | required key ID bytes | required token bytes |
| 2 | Net | 0 | NetError tag (6 for TimedOut) |
| 3 | Token | 0 | IoError tag |
| 4 | Status | HTTP status | 0 |
| 5 | Malformed | 0 | 0 |
| 6 | Invalid, including wrong authority and a key over its class | 0 | 0 |
| 7 | Admission refused | requested bytes | available bytes |

The low 32 bits of error hold the tag, the high 32 bits the nested error
code when present. Only live sources give Token and Status. A cancel seen
during a live exchange gives Net with Aborted (7). Status and kind are
zero except for cancellation at issue (status 1).
Only success appends both public fields, without growing either buffer.
The fetched Secret charges 32 bytes independent of key length.
Release it with `hirsel_core_secret_drop`.

## Protected calls (SECRET-2)

[PROTECTED.md](PROTECTED.md) describes op 254: its modes, the qualified table, child rights
and the synthetic issuer.

## Signing keys from sealed seeds

Call `hirsel_core_host_io(ctx, 225, seed, operand, 0, site)`. The operand
points to three native u64 words `[alg, uses*, public*]`. Each pointer
addresses a buffer header `[data, len, capacity]`. The global ELF function
`hirsel_core_secret_sign_key_from_seed(ctx, alg, seed, uses, public, site)`
marks support without adding a shell import.

| alg | 32-byte seed policy | child policy | public bytes | child charge |
|---:|---|---|---:|---:|
| 0 | `seed(ed25519)` | `sign(ed25519)`, optionally with `tls_serve` | 32 | 80 |
| 3 | `seed(mldsa65)` | `sign(mldsa65)` | 1952 | 88 |

Success appends the public key and returns a fresh Secret handle in
`value`. The child inherits the seed's opacity. Both handles can be
dropped independently with `hirsel_core_secret_drop`. A missing or
mismatched seed returns Denied (1). Unsupported algorithms, invalid
child policies and incorrect seed lengths return Invalid (2). Capacity
(4) reports required and available bytes in `value` and `written` for
either public room or child admission. Cancellation sets status 1.
Failures leave the public buffer unchanged.

## Sealed derivation and reusable agreement keys

The global ELF function `hirsel_core_secret_derive_io` marks modes 1 to 7 of
op 236. Call `hirsel_core_host_io(ctx, 236, key, operand, mode, site)`. The
operand points to native u64 words. A star marks a pointer to a buffer header
`[data, len, capacity]`, except `out*` in mode 1, which points to 20 bytes.

| Mode | Operand words | Right | Result in `value` |
|---:|---|---|---|
| 1 HMAC-SHA1 | `data*, out*` | `mac` | 0 |
| 2 HMAC-SHA1 verify | `data*, tag*` | `mac` or `verify` | 1 or 0 |
| 3 digest | `alg, inner, prefix*, suffix*, uses*` | `digest` | Secret |
| 4 Base64 | `prefix*, suffix*, uses*` | the child's uses | Secret |
| 5 Argon2id | `salt*, kib, passes, lanes, len, uses*` | `kdf` | Secret |
| 6 agreement key | `group, public*` | Random in `handle` | key |
| 7 agree | `peer*, uses*` | agreement key | Secret |

Mode 3 hashes prefix, value and suffix with MD5 (0) or SHA-256 (1). `inner`
1 encodes the value as Base64 first. The child holds 16 or 32 bytes and
cannot have `digest` or `kdf`. SHA-256 of the raw value alone is refused,
because it equals the key HMAC-SHA256 uses for a long value.

Mode 4 encodes prefix, value and suffix together. Its child may only hold
`tls_send` scopes the parent already covers. Prefix and suffix total at most 1024 bytes. A
value over 2048 bytes is refused. The charge is always 4128 bytes, so it
does not show the value's length.

Mode 5 takes the limits of mode 0 and a `len` from 16 to 8160. It charges the
child and the workspace, and wipes the workspace.

Mode 5 takes one step for each block compression. The caller charges the call
step of modes 3 to 5. They return error 1 for a refusal and 2 for Capacity, with
requested bytes in `value` and available bytes in `written`.

Mode 6 takes the groups of op 237's shares: X25519 (0), P-256 (1) and P-384
(2). It appends the public key and returns a key that mode 7 borrows any
number of times. No outcome of mode 7 consumes it. The one-shot agreement
and TLS schedule operations refuse it. Mode 7 refuses a shared secret that a
TLS schedule already used, and a later schedule refuses one that mode 7
released. An older one-shot share keeps 48 charged bytes per agreement for that
check. The key itself keeps 48 for each schedule agreement made after it. Errors are those of op 237. Free the key with
`hirsel_core_media_drop`.

## Secret charges

Seal and unwrap charge `round_up_8(patterns + len + 32)`. `patterns` counts 32
for each `tls_send` and `mtls_client_id` pattern, plus the bytes of its name.
Every narrow makes a new designation with a new handle and charges
`round_up_8(patterns + 32)`. It keeps the charge of the sealed bytes held until
the last designation of them drops. That drop zeroes the bytes and any key cached
from them. A narrow never copies the bytes, so its charge and a refusal show
nothing of their length.

A `file:`, `env:` or `dotenv:` grant holds `tls_serve` alone, or any of `wrap`,
`mac` or `verify`, `kdf`, one `sign(<alg>)`, `tls_send` and
`mtls_client_id`. A missing or empty value refuses
before `main` with exit 103. `SecretSource` on stderr names the source. Each refusal here
names the parameter instead when `--hirsel-secret` gave the source.

First, startup compares every `env:` source with the entry's Env patterns. A program
with such a source needs a kind 7 row for each Env parameter, after the entry's
bound rows and in any order with the kind 26 rows. Its second word points to a slot
(pointer, length) holding the comma-separated patterns. The row has no mask bit and
matches no handle. A recipe's kind 7 row has mask bit 7 and the patterns at offsets 152
and 160 of `OsConfig`, and op 185 reads its variables. A covered variable refuses with exit 103, and `EnvSecretOverlap`
on stderr names it. No pattern covers a
[reserved name](../../docs/spec/launch.md#child-environments). The global ELF function `hirsel_core_launch_sources` reads each
source and marks a shell that does all this.

Startup opens every Dir root and the regular file of every `file:` or `dotenv:`
source. It takes the type and identity of a named pipe without opening it. The `+link`
forms follow a final symbolic link to a regular file. Only `+fd` takes an inherited
descriptor, such as `file+fd:/dev/fd/3`, for a bounded nonblocking read. Then
it compares each root's device and inode with the source's directory and all
those above it. A root that matches, or an identity it cannot read, refuses with
exit 103 before any source is read. A pipe is opened and read last, after every
check here and after the directories are created. `DirSecretOverlap` on stderr names the Dir parameter and the source.
On Linux, a program with an `env:` source refuses the same way when a root is on a proc
file system or is `/`.

Startup also opens the ordinary Dirs of the entry wrapper that have a kind 26
parameter row. A program with a `file:` or `dotenv:` source needs a row for each
of them, after the entry's bound rows. Its second word points to a slot (pointer,
length) holding `path`, `\0ro:path` or `\0in:path`, and its names row holds the Dir
parameter. The row has no mask bit and its grants word matches no handle. The slots stay out of the
directory table, which also decides which Store paths a command line may name.

Config offset 408 points to one word for each kind 26 row, in row order. A word
is one more than the descriptor. The global ELF function `hirsel_core_launch_roots`
marks this table. The wrapper borrows each descriptor, adds the parameter's
read-only right, and refuses a zero word with exit 103. Startup owns the
descriptors, which are close-on-exec, and closes them after every task has joined
or on refusal. The check and the program so use the same directory, whatever its
path names later.

A missing `path` is created under the
[creation rule](../../docs/spec/launch.md#launcher-resolved-directories). With a
source in a file that is after the first comparison, and the new root is compared
too. Otherwise it is after every other grant is accepted. A describe launch, a
Store operation and a prepare launch create nothing. For a missing `path`, a
describe launch holds a closed directory, on which each operation fails with
`Closed`. In the other two the word stays zero. A missing `\0ro:path` refuses. The operations `release-snapshot`
and `snapshot-dry-run`, a describe or preview launch and a prepare launch never open a `\0ro:path`, and its word stays zero. Each operation on a
`Dir` grant with such a path then fails with `Closed`. `\0in:path` starts at the running
image's directory. That directory must still hold the running image, and no link or
`..` may leave it. Any other failure refuses with exit 103 before a source is read.
Without a source, stderr names the path as for a `ScopedDir`.

`srtp_import(send)` and `srtp_import(receive)` seal, narrow and refuse other
uses as `traffic_import` does. A narrowed import key refers to the original
bytes and their spent mark, so one import spends every designation of them.

## Constant time and leftover secrets

After building the [test driver](../README.md#runtime-build-and-test-driver),
build both architectures and check them from the repository root on x86-64
Linux with Valgrind, the AArch64 cross compiler and QEMU.

```sh
tools=target/runtime-tools
"$tools/host" "$tools/driver" direct runtime "$tools/rt-build" target/direct-x86 "$HIRSEL"
"$tools/host" "$tools/driver" direct runtime "$tools/rt-build" target/direct-arm64 "$HIRSEL" aarch64
"$tools/host" "$tools/driver" constant-time "$HIRSEL" target/direct-x86 target/direct-arm64
```

The driver first builds a small program with `$HIRSEL` for each architecture. The program
declares its own `secret fn`s. The driver runs it: equal and unequal secrets give the right
answers, and a secret that another kernel sealed is refused. Both test programs map the
comparison kernel from its file and run that code.

[protected.c](tests/protected.c) checks the protected calls. It calls the comparison kernel
directly: equal values match, and a change to any single bit does not. The kernel doesn't take
more stack than its descriptor states. A kernel that fills its frames and registers with a
mark leaves none, on success and on refusal.

[secrets.c](tests/secrets.c) runs each key operation with portable code and
with the CPU's AES and field instructions. On both architectures it searches dead
stack frames and freed blocks for every secret, on success and on refusal. It
also searches the mappings that a run with mask bit 58 leaves to process exit.
Under Valgrind, on x86-64, it marks the secrets undefined, so a branch or
an address that depends on one fails. [secrets.supp](tests/secrets.supp) lists
the functions that may branch on such a value, with the reason for each group.
A new entry needs a reason why the value is public or its timing gives nothing away.

The [audit](../tests/driver/constant_time.hirsel) then reads the machine code of
both architectures, and of the kernels in that program, and
refuses division, square roots and other instructions whose time depends on their
operands. Valgrind does not run the VAES code or any ARM64 code, so only the audit
covers their timing.

## Frame reports

The same build checks `hirsel build --report-frames` on both architectures, in dev and
release. [frame_report.hirsel](../tests/driver/frame_report.hirsel) compares the vector stack
accesses it lists with those `objdump` finds in the image:

```sh
"$tools/host" "$tools/driver" frame-report "$HIRSEL" target/direct-arm64/sim.shell
```

## Process identity and liveness

Request 99 on a granted Process returns its own process ID. A provided Process
returns 1. A Dir with `read_host_processes` admits request 100 with an output
buffer for host name bytes and request 101 with a positive signed 32-bit process
ID. The latter uses signal zero, treats EPERM as running and ESRCH as absent.
On a served directory these are operations 44 and 45, answered by Count (3)
and Running (16). The recording shell accepts a read-only view holding just
this right and records the answers without opening its filesystem path.

## Process stops

Entry with Process catches one SIGINT or SIGTERM. A second takes its
default action until the first subscription takes over the queue. After
the last drop, no handler is installed again until another subscription.

Op 29 on a granted Process (handle 9) or a provided Process returns an
owned subscription. Op 30 on that subscription consumes one pending
signal or parks. Its value is 0 for SIGINT, 1 for SIGTERM, 2 for SIGHUP
and 3 for SIGQUIT. The live queue holds one bit per kind and serves the
lowest bit first. A wake is issued only when a bit becomes pending.
`hirsel_core_hostfile_drop` releases one subscription. The last release
discards the queue, restores the dispositions and closes the wake pair
after any handler still using it has returned.

Op 31 consumes a live subscription. Its operand is the same signal index
as op 30 returns. It restores the default disposition and unblocks and
sends the signal to the process. A virtual subscription raises Bounds.

The global ELF function `hirsel_core_provide_process` marks support for
`hirsel_core_host_io(ctx, 228, 0, 0, 0, site)`. Success returns a Process in
`value` and its StopTrigger in `written`. The current limit pays 448 bytes.
Capacity refusal returns error 1, `value = 448` and `written = available`.

Call `hirsel_core_host_io(ctx, 228, trigger, 0, 1, site)` to queue Interrupt.
Firing is allocation-free and coalesces until a wait consumes it.
`hirsel_core_hostfile_drop` closes the trigger without firing it.
When the creating limit ends, its cells are withdrawn and refunded.
Parked waits and later calls on either handle raise Bounds at the call site.
Dropping a withdrawn trigger succeeds.

The global ELF function `hirsel_core_packet_seal_into` marks support for op 251.
The PacketError codes match `hirsel_core_packet_seal`. A refusal changes neither
the destination nor the sealer's counter.

## Schedule retirement

The global ELF function `hirsel_core_schedule_retire` marks support for
`hirsel_core_host_io(ctx, 229, schedule, space, 0, site)`. The space tags
are Initial (0), Handshake (1), Application (2), Rtp (3) and Rtcp (4).
Only a TLS 1.3 schedule's Handshake space can be retired. Success returns
zero in every field and wipes that epoch without allocating. Application
traffic and resumption derivation remain available.

The ScheduleError codes are Denied (1), Invalid (2), Issued (3), Spent (4)
and Capacity (5, with requested and available in `value` and `written`).
Retirement denies a missing schedule or unsupported mode, returns Invalid
for an inapplicable space and returns Spent on repeated retirement.
Both operations use the existing host I/O slot.

## Media schedules

These entries take the context first and the call site last. The startup table
lists each of them.

| Symbol suffix | Arguments | Success |
|---|---|---|
| `schedule_import_srtp` | profile, secret | schedule |
| `schedule_import_sframe` | suite, secret | schedule |
| `schedule_srtp` | DTLS 1.2 schedule, profile | SRTP schedule |
| `schedule_sealer_pair` | schedule, first space, second space, domain, first floor, second floor | first sealer, second in `written` |
| `schedule_sframe_sealer` | schedule, steps, KID, counter floor | sealer |
| `schedule_sframe_opener` | schedule, steps ahead, KID | opener |
| `schedule_sframe_ratchet` | schedule, steps | 0 |
| `schedule_sframe_send_overlaps` | schedule, first KID, count | 1 or 0 |

SRTP profiles are AES-128-CM-SHA1-80 (0), AES-128-GCM (1) and AES-256-GCM (2).
The only SFrame suite is AES-128-GCM-SHA256 (0). Errors use the ScheduleError
codes above. An import refused with Denied, Invalid suite, Spent or Capacity
sets bit 32 of the error and leaves the secret with its caller. Wrong key
length consumes the secret. Every alias of an imported secret is spent.

`schedule_sealer_pair` takes two distinct spaces of any schedule. It admits
both sealers together, and a refusal issues neither.

## Served Exec and Places prefixes

The global ELF function `hirsel_core_provide_exec_op` marks support for
`hirsel_core_host_io(ctx, 230, 0, n, 0, site)`. The operand is a byte count,
including zero. The existing `hirsel_core_provide_exec` charges a saturating
`n + 672`. Success returns a virtual Exec in `value` and its port in `written`.
Capacity returns zero in `value` and the available bytes in `written`.
The kind 7 port models a child entirely in the run. Spawn words 6 through 8
select stdin, stdout and stderr (0 for Discard, 1 for Piped). A terminal puts 2
in word 6 and its columns and rows in words 7 and 8, and its Started issues an
input and an output id but no error id. Every 16-bit size is accepted, as the
host's helper accepts it. A host grant takes the same words. Its two halves are
separate descriptors of one terminal. Started reserves
32 bytes per issued id in one operation, including the eventual Released
notice. The caller pays 8 bytes per handle. A served reply can issue only
logical ids. The port cannot supply a native descriptor.

Use `hirsel_core_host_send_pair` for stdin and `hirsel_core_host_recv_bounded`
for either output. Drop halves with `hirsel_core_socket_drop` and the Proc
with `hirsel_core_media_drop`. A deadline or cancellation withdraws an
outstanding wait without releasing custody. An observed status is cached
while the Proc retains the right to signal the group. Proc release asks the
supervisor to kill the group and reap its leader.

### Terminal resize

`hirsel_core_exec_resize_io` marks support for `hirsel_core_host_io(ctx, 75,
proc, size, 1, site)`. The size holds the columns in its low 16 bits and the
rows in the next 16. A native child's size is set through either open half and
the call does not wait. It returns `Other(25)` for a child started with streams
or after both halves are dropped. A served Exec receives `Resize` and its
`Done` or `Failed` is the result.

### Exec narrowing

`hirsel_core_exec_narrow_io` marks support for `hirsel_core_host_io(ctx, 75,
exec, rule, 0, site)`. The rule is a tag and two words: Programs (0) with its
names, Form (1) with the program and the token list, EnvKeys (2) and Dirs (3)
with the program and its names, NoTerminal (4) with the program. Success
returns the narrowed Exec in `value`, and an invalid rule returns error 1.

The result is one record on the run's list of narrowed grants. It holds the
whole logical grant after every rule so far, so one check covers the chain.
`hirsel_core_exec_spawn` finds it by searching that list and checks it before it
allocates, admits a handle or calls the provider. The provider still applies its
own rules and owns the process and its pipes. The caller's limit pays
[EXEC-2](../../docs/spec/exec.md#exec-2-launch-profiles-and-narrowing)'s logical
size until the run ends, as for a narrowed Net.

### Host Exec binding

The optional kind 13 grant (mask bit 13, handle 14) requires one
`OsConfig.exec_bindings` entry and a trusted `exec_ops` table. The runtime
refuses startup when this grant lacks its loader. The table is three
machine words, version `0x31434558454c5248`, `prepare` and `finish`.
The [Direct ABI](direct_abi.inc) and [loader plan](../hirsel-exec-loader/plan.hirsel) describe the layouts. The
ordinary Network and Sim export tables are unchanged.

When the mask holds this grant, each run entry checks it with
`hirsel_core_host_exec_ready` before it opens a descriptor or starts a thread. A
refusal writes one line to stderr and returns 103 ([EXEC-7](../../docs/spec/exec.md#exec-7-a-run-granted-exec-keeps-its-children-out-of-its-private-state)).

| Verdict | Linux | macOS | Line |
|---:|---|---|---|
| 0 | The run becomes non-dumpable. | No setting changes. | none |
| 1 | The real, effective or saved user ID is 0, or the permitted or effective capability set is not empty. | The real, effective or saved user ID is 0. | `Exec requires an unprivileged run` |
| 2 | A probe child lacks `CLONE_PIDFD`, `close_range` or no-new-privileges. | Not used. | Before Linux 5.9: `Exec requires clone with CLONE_PIDFD and close_range (Linux 5.9 or later)`. Otherwise: `Exec requires clone with CLONE_PIDFD and close_range, and one is blocked here, for example by a container` |

The helper repeats these checks for itself.

The launcher checks the exact `--hirsel-exec=FILE NAME[,NAME]` approval
before enabling the grant. Bit 55 of the grant mask at offset 40 marks a
grant that needs no approval, which a packed Place sets. A leading
`--hirsel-exec=` word then ends the private options and reaches the program. At
offsets 176, 184 and 192 of `OsConfig` it sets the binding pointer, count 1
and table pointer. The 64-byte entry contains two pointer/length pairs
(request and base) and 32 raw SHA-256 bytes for the canonical policy. The
request is `FILE NAME[,NAME]`. The base concatenates these fields without
padding or terminators.

1. The form. An installed policy is relative to the running executable's directory.

   | Header | Policy | Field 3 |
   | --- | --- | --- |
   | `.` | host | helper path |
   | `\0install:` | installed | helper path |
   | `\0embed:` | host | helper image |
   | `\0install-embed:` | installed | helper image |

   `\0` is one NUL byte.
2. The 32-byte SHA-256 of the policy source.
3. A little-endian u32 byte length, then the helper path or the bytes of the
   helper executable. Relative paths start at the executable's directory.
   The kit installs `runtime/<triple>/<sha256>/hirsel-exec-helper`. An empty
   or truncated image is `Denied`.
4. The [canonical policy](../../compiler/hirsel-compiler/native_process.hirsel)
   starting with `hirsel.exec-policy.v3`, including the target and file
   table for an installed policy. The loader refuses any other domain, including the retired
   `hirsel.exec-policy.v4`.

* `prepare(binding, fields, mask, plan)` receives the binding pointer,
  five borrowed buffer headers by pointer (program, args, env, dir, path),
  and a mask word. Its low three bits are the piped streams in stdin to stderr
  order. Bit 3 alone asks for a terminal, with the columns in bits 8 to 23 and
  the rows in bits 24 to 39. The loader must
  verify the grant, argument form, environment, image file and cwd beneath
  the chosen root on every launch. On refusal the loader releases its temporary
  resources and the runtime closes and reaps any session it supplied.
  All ones is `Denied` when the policy or the caller's data refuses the call.
  Any other nonzero value is the errno that the runtime returns as `Other(errno)`.
  Zero gives the runtime exclusive use of a connected Unix stream.
* The first plan word holds the 32-bit stream fd and a byte for `reusable` at
  offset 4. The next four words hold the borrowed cwd fd, body pointer,
  byte length and loader token. The runtime sets the sixth before `prepare` to the soft
  open-file limit that the helper and its children start with, plus one, or zero to inherit it. Both descriptors must be above 2. The
  body is the [helper](../hirsel-exec-helper/README.md) spawn tail starting
  with the length-prefixed 88-byte pin, then image, argv and envp. The runtime
  checks READY once per connection and supplies a new request id and stream fields. Only byte
  zero carries rights, one cwd on send and one fd per set mask bit in
  ascending order on success.
* A standalone Linux process (mask bit 58) sets the plan's `reusable` flag and
  may supply an idle stream and token. The loader clears the flag for a helper
  named by path. Hosts embedding a run and Darwin launches always use fresh sessions.
  When supplying an idle session the shell can lend a request buffer immediately
  after the plan. On input, `body` and `length` describe the whole buffer including
  the 30-byte header. The buffer stays live through `finish`. The loader uses it
  only if the checked policy and caller data bound the entire request, the helper
  is embedded and neither a file pin nor installation needs separate scratch.
  Otherwise it maps the ordinary request arena. Both paths verify the policy
  and reopen the cwd on each launch.
* The runtime calls `finish(plan)` after the handshake, including failure, to
  release the body and cwd. Each live Proc owns its session exclusively. Once
  the exit is observed and the release is fully sent, the run may retain the
  stream and wait token in one of 16 idle slots. The helper processes the
  release and scans for adopted children before handling the next launch.
  A short send, an unobserved exit or a full pool closes the session. Run
  teardown closes all idle streams. Each close is followed by `finish` with
  just the token to reap the helper.

Bit 54 of the grant mask marks a program that was assembled from a recipe, and bit 52 a native
program. The address and length of the image record of either follow the 64-byte entry. Before the
check above, the run calls `prepare` with no fields, which checks every image and writes the line
of [EXEC-1](../../docs/spec/exec.md) for it. An untrusted image ends the run with 103, and so does
a record that is missing or malformed. The [loader](../hirsel-exec-loader/approval.hirsel) gives
the record's layout. A native program's entry then verifies its [installed
files](../../docs/spec/exec.md#installed-profiles) before `main` and does not write the image lines
again. No recipe is linked for macOS.

When starting a helper from an embedded image, Linux writes the image
to a sealed memory file and executes that descriptor. If the system refuses to
create or execute it with ENOSYS, EACCES or EPERM, the loader writes a 0500 file
with a random name in `$TMPDIR`, or `/tmp` unless that is an absolute path.
Darwin always writes the file, and clones a helper named by path into a private
directory in `/tmp`. macOS kills a process whose image is unlinked before it has
loaded, so `finish` removes the file or clone after the handshake. A failed
`prepare` removes it at once. A run killed between the two leaves it.

The [dispatch probe](tests/exec.c) uses the real loader, helper and a
worker. It also starts a run as user ID 0 and one that holds capabilities, each in its own
user namespace, and prints a line for each case that the host cannot set up.
Run just this probe with `"$d/launch" "$d/driver" "$out" direct-exec x86_64`.
The next argument selects an existing build-host helper image. Pass an
empty string to build the helper locally. On ARM64 the following argument
selects the emulator, as in the [dispatch command](#linux-arm64).

### Open-file limit

`hirsel_core_os_run` raises the soft `RLIMIT_NOFILE` to the hard limit. Darwin stops at the
lower `kern.maxfilesperproc`, or at 10240 when that value is unknown or refused. Startup
continues when the system refuses. The first raise keeps the soft limit the process started
with. A Linux child and a Darwin host command restore it before exec. The Darwin Exec
[helper](../hirsel-exec-helper/README.md) receives it as an argument.

### Host commands

The global function `hirsel_core_host_command_io` marks support for
`hirsel_core_host_io(ctx, 253, 28, operand, mode, site)`. Mode 0 runs a path,
1 searches the child's `PATH` and 2 runs `/bin/sh -c`. No mode retries as
another. [EXEC-10](../../docs/spec/exec.md#exec-10-a-host-command-runs-a-program-the-user-chose) gives the semantics.

The kind 27 parameter (mask bit 27, handle 28) grants the op. The compiler sets
the bit and the `{27, 0}` row in `OsConfig`, which keeps its 320 bytes. The words at 176, 184 and
192 must be zero and bit 13 clear, because one run holds fixed profiles or host
commands. Startup binds the working directory and the environment, and refuses with one
line on standard error and status 103.

Before it opens a descriptor, startup also checks for gained privilege, a kernel
without `close_range` and a closed standard stream. Such a run starts without the binding, and
op 253 returns error 1 for every launch in it. An ordinary root run passes the check.

Startup refuses any launcher state that it can see. `hirsel run`, `test` and
`deploy` must still refuse `Exec=host` themselves, since a launch that passes
no such state looks like a standalone start.

The operand is an 8-byte-aligned block of fourteen u64 words. A text or list is
the address of a borrowed `{pointer, length, capacity}` header, and a list's elements are such headers.

| Byte offset | Contents |
|---|---|
| 0 | program* text: the path, the name or the shell text |
| 8 | args* list of texts, without `argv[0]` |
| 16 | 1 inherits the startup environment, 0 starts empty |
| 24 | set* list of 48-byte name and value pairs |
| 32 | remove* list of names |
| 40 | cwd* text, empty for the startup directory, otherwise taken from it |
| 48, 56, 64 | stdin, stdout, stderr: 0 caller, 1 pipe, 2 discard. Stdin also takes 3, a pipe that carries a [delivery role](PROTECTED.md#delivery) |
| 72 | 1 gives the command the terminal, otherwise 0 |
| 80, 88, 96 | on success, the stdin, stdout and stderr pipe handles, or 0 |
| 104 | role* text for stdin 3, otherwise 0 and not read |

Success returns the Proc in `value`. A failure leaves the three pipe words
unchanged. Every handle is owned: use `hirsel_core_exec_wait` and
`hirsel_core_exec_signal`, drop the Proc with `hirsel_core_media_drop`, and use the pipe
exports of [Exec](#served-exec-and-places-prefixes). The wait value is the
exit status, or 256 plus the signal number. Wait kinds 0 and 1 retain the
leader. Kind 2 consumes the Proc and releases the group. Its value after a
successful wait is the peak resident size in bytes, or zero when unavailable.

| `error` | Cause |
|---|---|
| 1 | no grant, another handle, a zero operand, an unknown mode, a role without a disclosure, or a run that may not launch host commands |
| 3 | the task is cancelled |
| 5 | no memory within the task's budget |
| `4 \| (7 << 32)` | over 65536 arguments or `PATH` entries, 4096 changes, or 8 MiB of text or candidates |
| `4 \| (22 << 32)` | a malformed operand |
| `4 \| (errno << 32)` | any other failure, including the child's own `execve` |

A recording run returns the unsupported outcome before it reads the operand.
Terminal entry and exit are part of the launch and the wait, and have no op.

The [host-command probe](tests/command.c) covers the modes, environment,
streams, terminal and refusals. Run it with `"$d/launch" "$d/driver" "$out" direct-command x86_64`.
Run the built `$out/command` again as root, on the host and in a container with the default
seccomp filter, to cover root launches and raised IDs.
On macOS, link the capabilities, kernel, core and platform objects with
`-framework Security -framework CoreFoundation`.

### Exec delivery starts

Op 253 mode 3 starts an `Exec` child whose stdin carries a
[delivery role](PROTECTED.md#delivery). The handle is 14 or a narrowed Exec whose root is 14.
Every other start of an Exec child is `hirsel_core_exec_spawn`. The operand is an 8-byte-aligned
block of eleven u64 words, and each text or list is a header as above.

| Byte offset | Contents |
|---|---|
| 0, 8, 16, 24, 32 | program*, args*, env*, dir* and path* of the launch |
| 40, 48 | stdout and stderr: 0 discard, 1 pipe |
| 56 | role* text |
| 64, 72, 80 | on success, the stdin, stdout and stderr pipe handles, or 0 |

A served Exec, a role without a disclosure and another stream value return error 1, and no
child starts. A recording run returns the unsupported outcome. The other errors are those of
`hirsel_core_exec_spawn`.

### Places prefixes

The global ELF function `hirsel_core_places_within` marks support for
`hirsel_core_host_io(ctx, 231, parent, bytes, 0, site)`. The operand borrows
a Bytes header. The new Places in `value` retains a copy of the binary
prefix, its parent and the original provider until run teardown. Its
operation mask is empty when the prefix conflicts with any ancestor. A
shorter or empty prefix cannot widen authority.
The current limit pays 48 bytes plus the new prefix length. Capacity
returns error 2 with requested and available in `value` and `written`.
An invalid parent or null header returns error 1. Mode 1 takes a mask of
the [management rights](#places-management) and returns a Places that keeps
only those its parent also has. It adds no prefix: the launcher receives only
the prefixes that mode 0 added, and the runtime refuses the dropped operations.

Mode 2 with a zero operand is `places.generation`. It returns the namespace
generation bound to the handle in `value` and sends nothing. An invalid
handle, or one with no bound generation, returns error 1. A narrowed handle
keeps its parent's generation.

A kind 17 launch parameter needs the launcher's connected Unix stream in
`HIRSEL_PLACES`. The requirement index selects the provider parameter.
The value is `<fd>:<generation>`: the descriptor and the nonzero u64
namespace generation, both decimal. Every kind 17 parameter of the run is
bound to that generation. The launch row does not carry it, because the row
is part of the image, and `--hirsel-generation` is unrelated: it numbers the
serving child. A bare `<fd>` binds none. Such a handle still opens links, but
makes no Ref and sends no management request. A malformed value refuses
startup with status 103. The runtime removes the variable before guest code runs.
The runtime addresses the provider by the parameter's position. The host keeps
the class or entry that a parameter names, and the runtime does not see it.
Narrowing performs no stream I/O. All three modes reuse the existing host I/O
slot.

### Compiler calls

A kind 15 launch parameter needs the launcher's connected Unix stream in
`HIRSEL_COMPILER`, a decimal descriptor above 2. The runtime takes the variable and
the descriptor before guest code runs. A missing, malformed or unused stream
refuses startup with status 103 and the lines of
[Launcher services](../../docs/spec/launch.md#launcher-services). The grant is
handle 16.

The global ELF function `hirsel_core_compiler_open` marks op 252.
`hirsel_core_host_io(ctx, 252, 16, 0, operation, site)` opens one call. It makes
a Unix stream pair and sends the operation as one byte on the bound stream,
with the supervisor's end as an `SCM_RIGHTS` descriptor. Operation 3 makes a
second pair and sends `[call, producer]`. The program's ends return as Sockets.
Another handle, a nonzero operand or an unknown operation returns error 1 and
sends nothing. Other failures use the Net error encoding, with a gone
supervisor reported as Reset. The op waits only while the bound stream is full.
The supervisor works outside the run, so `clock.idle` does not return while a
task waits in the op or on either Socket.

| Operation | Call | Request on the call Socket |
|---|---|---|
| 1 | limits | empty |
| 2 | check | the check request |
| 3 | library input | the library manifest |
| 4 | archive | u64 reply limit, u64 request length, request, archive |
| 5 | guest evaluation | u64 request length, the request's SHA-256, request |

A request is a u64 length and its bytes. The reply is a tag byte, a u64 length
and its bytes, then end of stream. Every integer is little endian. The limits
reply is tag 0 and the thirteen u64 words of `compiler.Limits`. Closing the call
Socket stops the call.

On the producer Socket the supervisor sends a credit, the byte 1, once the
manifest is admitted. The program then sends u32 lengths, each from 1 to 65536
and followed by that many bytes, with 0 at the end of an extent. Each of those
frames earns another credit. `0xffffffff` ends the input and earns none. A
refused call closes this Socket.
The [supervisor](../hirsel-serving-linux/compiler_service.hirsel) serves the other ends.

## File maps

`hirsel_core_host_dir_entry` ops 102 to 104 read an open file through a read-only private mapping.
The name operand is a file offset. The data operand points to two words, a length and a third value.

| Op | Operation | Third value | Error |
|---|---|---|---|
| 102 | map the range | 0 | `Exists` if the file has a map, `Other(12)` above 1 TiB, `Other(0x40000005)` where no map is possible |
| 103 | append the bytes to a buffer | the buffer | `Other(0x40000006)` if the file no longer reaches the end of the read |
| 104 | advise the kernel | 0 normal, 1 random, 2 sequential, 3 will need | none from the kernel |

- One file has at most one map. Closing or dropping the file unmaps it.
- The caller lends the file to the call alone until it returns. The call takes no hold on the file record, so a close
  or a second call on the same file must not run beside it.
- No pointer into the mapping leaves the runtime, because another process can change the file at any time.
- `rt.guarded_copy` makes the copy. `DirectContext.mapped_read` names the copy that is under way on the thread, with its
  mapping and the address where it continues after a fault. Nothing in the copy can yield.
- `receive_fault` continues the copy only for a fault that the kernel raised inside that mapping. Every other fault goes
  to the Wasm guest or to the handler that was installed before.
- A read of a page that is not in memory stops the thread until the disk answers.
- Bytes past the end of the file in its last page read as zero, as the kernel defines it.
- Served and simulated files, recorded runs and embedded runtimes answer `Other(0x40000005)`. Their caller reads with
  op 37 instead.

## Wasm modules

A WebAssembly module of FFI-12 to FFI-15 is compiled into the image ahead of
time. The runtime instantiates it, meters it and stops it. The compiler emits
the guest code, one constant image descriptor per module and the call,
module and import rows of [FFI-15](../../docs/spec/foreign.md).

Every field below is a 64-bit word unless stated. Fields without a listed
meaning are zero.

### Guest context

Generated code addresses one `GuestContext`, `vm`. Exported functions, the
start function and every helper take it as their first C argument. Generated
code keeps it in R14 on x86-64 and X28 on AArch64. Both are callee-saved, so
helpers preserve them. The entry point saves and restores them like any C
function.

| Byte | Field | Meaning |
| --- | --- | --- |
| 0 | memory | base of linear memory, constant for the instance |
| 8 | size | bytes of linear memory, changed only by `memory_grow` |
| 16 | fuel | signed. Negative while prepaid units remain |
| 24 | stack | bytes of frame allowance left |
| 32–63 | reserved | not touched by generated code |
| 64–167 | helpers | the 13 pointers below |
| 168–255 | spare | zero |
| 256 + 8g | globals | one slot per global, 32-bit values in the low half |
| 256 + 8G + 16t | tables | slots pointer, then length in elements |

`G` is the number of globals. A table slot holds zero for null or the address
of a constant function row, `{code, canonical type}`. An indirect call checks
the index against the length, then the row for null, then the type id. Equal
signatures in one module share an id. `table_grow` moves the slots, so reload the
pointer and length after any call.

Helpers use the C ABI. They may clobber all caller-saved registers. Pass
indices and lengths zero-extended from 32 bits. Results are zero-extended
from 32 bits.

| Byte | Helper | Effect |
| --- | --- | --- |
| 64 | `trap(vm, tag)` | ends the entry with tag 0–8 and never returns |
| 72 | `checkpoint(vm)` | settles fuel and rearms it |
| 80 | `memory_grow(vm, delta)` | old size in pages or `0xffffffff` |
| 88 | `table_grow(vm, table, value, delta)` | old length or `0xffffffff` |
| 96 | `memory_fill(vm, dst, value, n)` | |
| 104 | `memory_copy(vm, dst, src, n)` | |
| 112 | `memory_init(vm, segment, dst, src, n)` | |
| 120 | `data_drop(vm, segment)` | |
| 128 | `table_fill(vm, table, dst, value, n)` | |
| 136 | `table_copy(vm, dst_table, src_table, dst, src, n)` | |
| 144 | `table_init(vm, table, segment, dst, src, n)` | |
| 152 | `elem_drop(vm, segment)` | |
| 160 | `import(vm, ordinal, words)` | calls the import row and replaces `words[0]` |

The bulk helpers check their whole range before writing and trap with tag 1
for memory or 2 for tables. They charge no fuel. `words` holds one word per
parameter and has room for at least one.

### Obligations of generated code

An exported function, the start function and `_initialize` have the C
signature `entry(vm, words)`. Parameters come from `words` and a result goes
to `words[0]`. A loan occupies two parameters, its guest address and its
element count. Only the low half of a 32-bit word is significant.

* **Fuel.** Add an operation's units to `fuel` and call `checkpoint` when the
  result is zero or positive. Prices and check points come from `wasm_meter`
  in [code admission](../../compiler/hirsel-code-admission/wasm_program.hirsel),
  applied to the module's operations before optimization. Bulk operations and
  growth add their dynamic units and check before calling the helper. The slot
  must be current at every helper call, trap and return. An instruction that
  can fault may leave it at the last stored count, less than one checkpoint
  interval old.
* **Stack.** The prologue subtracts the function's charge, `WasmBody.frame`,
  from `stack` and traps with tag 8 if less remains. The epilogue adds it
  back. The machine frame, including the return address and saved registers,
  must fit in the charge. Each entry starts with `host.foreign.wasm_stack`
  bytes, 1,048,576 by default, on a stack of 2 MiB. The remainder holds helper frames and signal frames.
* **Memory.** The reservation is 4 GiB of addresses and 32 MiB of guard. An
  access needs no check when its 32-bit address is zero-extended and its
  static offset plus width is at most 32 MiB. The fault becomes tag 1 if its
  instruction lies between the image's `text` and `text_end`. Otherwise
  compare against `size` and mask the address by the comparison. The first
  instance with a memory installs SIGSEGV and SIGBUS handlers, which pass every
  other fault to the handlers installed before.
* **Speculation.** Mask a table or `br_table` index after its bounds check, by
  CMOV on x86-64 or CSEL and CSDB on AArch64, before the dependent load.
* **Traps.** Compare for division, conversion and `unreachable` traps and call
  `trap`. The runtime converts no arithmetic or illegal-instruction signals.

### Image descriptor

The module descriptor's artifact address points to 17 words. Its length is
at least 136. Another version or a shorter length fails with
`Fail("invalid Wasm descriptor")`.

| Byte | Field |
| --- | --- |
| 0 | version, 1 |
| 8, 16 | text start and end of this module's generated code |
| 24, 32, 40 | whether there is a memory, then its minimum and maximum pages |
| 48, 56 | initial globals, one word each, and count |
| 64, 72 | tables, `{minimum, maximum}`, and count |
| 80, 88 | element segments, `{table, offset, items, count}`, and count |
| 96, 104 | data segments, `{offset, bytes, length}`, and count |
| 112, 120 | exports, `{name, length, kind, entry}`, and count |
| 128 | start function's entry, or 0 |

A passive segment has all bits set in `table` or in a data segment's `offset`.
A declared element segment is passive with no items. Maximums are at
most 65,536 pages and `0xffffffff` elements. Exports have kind 0 and list
only the functions named by the call descriptors, the loan area and
`_initialize`. Instantiation applies active segments in order, then calls the
start function and `_initialize`.

### Call descriptors

The 64-byte call descriptor holds the address of the 144-byte module
descriptor (0), the export's name and length (8, 16), parameter rows (24),
type bytes (32), the argument count (40), the
kind descriptor of a new handle (48), the result byte (56) and the release
byte (57), 0 or 1. Bytes 58 and 59 are zero.
For packed bytes, the last four bytes hold the unsigned byte limit.
Parameter rows have 16 bytes. A handle's row starts with its kind descriptor.
Type rows have two bytes, a type and a loan's scalar element tag (1–9).
Arguments have 16 bytes. A loan uses both words, its address and element
count. Every other argument uses the first.

| Tag | Argument | Result |
| --- | --- | --- |
| 0 | | unit |
| 1, 2, 3 | `u8`, `u16`, `u32` | 32-bit, 64-bit, `f32` |
| 4, 5 | `i8`, `i16` | `f64`, new handle |
| 6 | `i32` | packed bytes (`OffsetLow`) |
| 7 | 64-bit | packed bytes (`LengthLow`) |
| 8 | `f32` | instantiate an owned instance |
| 9 | `f64` | |
| 10, 11, 12 | view, exclusive loan, handle | |

`out` receives one word on success, zero for unit. A release consumes the
first handle and clears the in-flight marks on any other handle arguments.
A kind descriptor holds 2 in the byte at offset 8 and the release call
descriptor's address at 16, or
zero without a release. [FFI-15](../../docs/spec/foreign.md) gives the import
rows and packed stop word.

### Module descriptors

The module descriptor has eighteen words. Every entry refuses one with another
version, size or convention with `invalid Wasm descriptor`, before it
reads any other field.

| Offset | Field |
| --- | --- |
| 0, 8 | version, 5, and size in bytes, 144 |
| 16 | convention |
| 24, 32 | image and its length |
| 40, 48 | loan area export's name and length |
| 56, 64 | import rows and count |
| 72, 80 | `_initialize` export's name and length |
| 88 | import slot of the bound allocator, or all bits set |
| 96, 104, 112, 120 | allocator's base, start, end and alignment |
| 128, 136 | input placement and memory growth flags (0 or 1) |

A convention names the instance a call enters and whether the caller's frame
carries callbacks.

| Instance | Without callbacks | With callbacks |
| --- | --- | --- |
| the task's | 1 | 2 |
| a fresh one for each call | 3 | 4 |
| owned | 5 | 6 |

An owned call takes its instance key as an argument. Without one it reads the
key's address from the generated frame, after the arguments, the state word
and one word for each import.

The archive exports `hirsel_core_wasm_call_v4`,
`hirsel_core_wasm_instantiate_v4`, `hirsel_core_wasm_own_v4`,
`hirsel_core_wasm_drop_v4` and `hirsel_core_instance_drop`. Import
wrappers reach guest memory through `hirsel_core_guest_size`,
`hirsel_core_guest_read`, `hirsel_core_guest_read_into`,
`hirsel_core_guest_write` and the `hirsel_core_load_u32`, `load_u64`,
`store_u32` and `store_u64` functions. The startup table lists each of them.

### Accounting

One step buys 16 units. A slice prepays at most 16,384 units. An entry
settles its units rounded up to a step. It settles before an import, and
the unused part of the last step carries over. An import costs one step.
A trap adds 16,384 units or whatever is left. If the units
used before the trap exceed the limit, exhaustion wins. A checkpoint also
yields to other tasks and observes cancellation. A stop requested by an
import adds no units. Copying loans costs a step per 16 KiB of each loan, and
the same again on return from an exclusive one.

Memory and table slots, at 8 bytes each, are charged to the limit in force
and refunded when the instance ends. A refused charge makes growth return
`0xffffffff`. A refused initial charge raises Capacity. The process
prints `run stop: HostMemory` and exits with status 102 if the host can't supply
pages that the limit has granted.

The [probe](tests/wasm.c) runs hand-written guest functions through this
interface on x86-64 and AArch64.
