# Embedded Exec on Linux and macOS

Build from the repository root with this checkout's runtime compiler and
the ARM64 libSystem SDK stub used by the [kit builder](../../tools/self-hosting/build_3target_kits.sh).
The Linux helper is linked from its own sources, without a C library. The macOS
helper is linked from the unified runtime archive. The kit builder installs
them under `runtime/<triple>/<content hash>/hirsel-exec-helper`.

Build the [native test driver](../hirsel-native-tests/README.md) first.
Use its relative tool directory for the archives and an absolute CLI path.
The helper build runs `exec-inspect` on each linked image. Set `HIRSEL` to the
checked CLI. Run `exec` without an image to build and probe the standalone x86-64 helper.

```sh
set -eu
make -sf runtime/tests/Makefile HIRSEL="$H" RT_BUILD="$d/rt-build"
target/runtime-tools/host target/runtime-tools/driver build runtime "$d/rt-build" "$d"
HIRSEL="$H" target/runtime-tools/host target/runtime-tools/driver exec-helper runtime "$d/rt-build" "$d" "$d/helpers" "$LIBSYSTEM_TBD"
"$d/launch" "$d/driver" "$d" exec "$H" "$d/helpers/linux-x86_64/hirsel-exec-helper"
"$d/launch" "$d/driver" "$d" exec "$H" "$d/helpers/linux-arm64/hirsel-exec-helper" "$QEMU_AARCH64_STATIC"
```

Pass `linux-arm64` in place of the SDK stub to build both Linux helpers alone.

Run the Linux x86-64 decoder laws against a guard page to check every short
string alignment and the exact slot limit for both vectors.

```sh
helper=runtime/hirsel-exec-helper
"$d/rt-build" --runtime-build --emit=obj --entry=hirsel_core_wire_laws \
    "$helper"/*.hirsel "$helper/tests/wire_laws.hirsel" \
    runtime/hirsel-exec-loader/digest.hirsel runtime/hirsel-rt-tls/bare/sha256.hirsel > "$d/wire.o"
"$d/rt-build" --runtime-build --emit=archive runtime/hirsel-rt-host/native > "$d/wire-host.a"
ld -static -e hirsel_core_wire_laws "$d/wire.o" "$d/wire-host.a" -o "$d/wire-laws"
"$d/wire-laws"
```

The same x86-64 client and child fixtures exercise both Linux helpers.
The wait failure test uses strace to inject EIO after the startup probe.
Use static QEMU with openat2, CLONE_PIDFD, waitid, execveat and TIOCGPTPEER
support (tested with 11.1.4). The helper requires an unprivileged user.
The embedder starts it with stdio on /dev/null, a private Unix stream on
descriptor 3 and default signal actions. Invalid descriptors give status 2.
No environment entry configures the helper. Child rlimits are inherited.
The wire has no limit fields. On Darwin one optional argument gives the soft open-file limit
that the helper sets for itself first, as 16 letters `a` to `p` for the hexadecimal
digits, least significant first.

Linux uses clone with CLONE_PIDFD and SIGCHLD, which container filters
that refuse clone3 still allow. The helper probes confined opens,
credentials, close_range, no-new-privileges and pidfd waits before READY.
It blocks signals, resets their dispositions and sets no-new-privileges on
itself before READY, and its children inherit all three. It runs as a
subreaper and reads the list of adopted children from one open procfs file
on SIGCHLD and release. A child calls setsid, discards the terminal signals
that reached it before that, sets PDEATHSIG, checks its parent again and
unblocks signals just before exec. For a launch,
CLONE_VM and CLONE_VFORK suspend the single supervisor thread until exec or
exit. The child has a private descriptor table and writes setup failures
into shared scratch. The supervisor reaps a failed launch before replying.
Darwin uses posix_spawn, a setsid and SETEXEC child for a PTY,
and kqueue SIGCHLD notifications with waitid. The embedder supplies
POSIX_SPAWN_CLOEXEC_DEFAULT. Darwin custody covers the process group.

Images must be regular files with an execute bit. A launch may also refuse
symbolic links, scripts, and any file but a root-owned one with mode 0755.
Relative images open beneath the transferred cwd and may not leave it.
Linux executes the opened descriptor as /proc/self/fd/3, or with execveat where /proc is not mounted, and with CLOEXEC. Darwin checks the opened file, then spawns it in place by path.

A frame with an image SHA-256 starts only that file. Linux accepts a fully sealed
memfd or takes a read lease on the opened file, hashes it, checks that the lease still
holds and executes the same descriptor. The lease ends when the child has started, and
its break signal is SIGURG, which is ignored by default. A file open for writing gives
errno 26, other bytes give 74, and files that cannot be leased or sealed fail closed.
Pinned script launches also include and verify a 32-byte interpreter SHA-256 after the
interpreter path. Darwin refuses pinned frames with errno 22. A frame with a zero
SHA-256 starts any image.

Frames use a little-endian u32 body size followed by a byte tag and fields.
Integers below are little-endian. A string has a u32 byte count. Each vector
has a u64 element count. A received descriptor batch belongs to the first
13 bytes of a frame, which is the length of the shortest one. The transport
limit is four. Each operation has a stricter count.

| Tag | Body after tag | Rights |
| --- | --- | --- |
| 01 | u64 id, u8 mode, two u64 I/O words, 32-byte image SHA-256, image string, argv and envp string vectors | one cwd |
| 02 | u64 id, u8 signal (0 INT, 1 TERM, 2 KILL) | none |
| 03 | u64 id to release | none |
| 04 | u64 id to join after an exit or wait failure | none |
| 81 / 82 | READY identity string / refusal reason string | none |
| 83 | u64 id, u8 stdio mask | parent ends in mask order |
| 84 / 86 / 87 | u64 id, u64 errno for spawn / wait / signal (zero on signal success) | none |
| 85 | u64 id, u8 signalled, u8 code or signal number | none |
| 88 | u64 id, u64 peak resident bytes from the leader's wait4, zero if unavailable | none |

Stream words are three booleans. Terminal mode 2 uses u16 columns and
rows and returns one master in bit zero.

The READY identity is `0.3.0-c9b0d28ddbe27fe4`. The [Exec test](../hirsel-native-tests/exec.hirsel)
passes these 22 bytes to the [client](tests/client.hirsel) for comparison
with the helper's first frame. Change the protocol identity, helper and
[supervisor](../tests/fullstack/supervise.hirsel) together, with the
[pack host](../../tools/pack-host/host/helper.hirsel), which also sends these frames.

The session reserves 8 MiB per incoming frame including its prefix and
16 MiB for pointer vectors. Malformed or oversized frames end the session.
4096 outstanding children fit in the registry. Exhaustion replies ENOMEM.
Exit reports retain the process group leader with WNOWAIT until release.
Release, JOIN and EOF kill the group and reap the leader. JOIN replies
with tag 88 after cleanup. An unknown or premature JOIN ends the session.
