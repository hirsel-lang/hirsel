# Embedded Exec on Linux and macOS

Build from the repository root with this checkout's runtime compiler and
the ARM64 libSystem SDK stub used by the [kit builder](../../tools/self-hosting/build_3target_kits.sh).
The helper entry is part of each unified runtime archive. The kit builder
installs it under `runtime/<triple>/<content hash>/hirsel-exec-helper`.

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

The same x86-64 client and child fixtures exercise both Linux helpers.
The wait failure test uses strace to inject EIO after the startup probe.
Use static QEMU with openat2, CLONE_PIDFD, waitid, execveat and TIOCGPTPEER
support (tested with 11.1.4). The helper requires an unprivileged user.
The embedder starts it with stdio on /dev/null, a private Unix stream on
descriptor 3 and default signal actions. Invalid descriptors give status 2.
No environment entry configures the helper. Child rlimits are inherited, except those of a
confined launch. On Darwin one optional argument gives the soft open-file limit
that the helper sets for itself first, as 16 letters `a` to `p` for the hexadecimal
digits, least significant first.

Linux uses clone with CLONE_PIDFD and SIGCHLD, which container filters
that refuse clone3 still allow. The helper probes confined opens,
credentials, close_range, no-new-privileges and pidfd waits before READY.
It runs as a subreaper, checks procfs for adopted children and sets
PDEATHSIG on the direct child before checking its parent again.
Darwin uses posix_spawn, a setsid and SETEXEC child for a PTY,
and kqueue process notifications with waitid. The embedder supplies
POSIX_SPAWN_CLOEXEC_DEFAULT. Darwin custody covers the process group.

Images must be regular executables. Reject parent traversal, final symlinks,
group or world write bits and owner write bits on non-root-owned images.
Root-owned 0755 system tools remain usable. Relative images open beneath
the transferred cwd. Linux executes the opened descriptor with execveat
and CLOEXEC. Darwin checks the opened file, then spawns it in place by path.

Frames use a little-endian u32 body size followed by a byte tag and fields.
Integers below are little-endian. A string has a u32 byte count. Each vector
has a u64 element count. A received descriptor batch belongs to byte zero of
the prefix. The transport limit is four. Each operation has a stricter count.

| Tag | Body after tag | Rights |
| --- | --- | --- |
| 01 | u64 id, u8 mode, two u64 I/O words, image string, argv and envp string vectors, then nothing or a [confine block](#confined-launches) | one cwd |
| 02 | u64 id, u8 signal (0 INT, 1 TERM, 2 KILL) | none |
| 03 | u64 id to release | none |
| 04 | u64 id to join after an exit or wait failure | none |
| 81 / 82 | READY identity string / refusal reason string | none |
| 83 | u64 id, u8 stdio mask | parent ends in mask order |
| 84 / 86 / 87 | u64 id, u64 errno for spawn / wait / signal or join (zero on control success) | none |
| 85 | u64 id, u8 signalled, u8 code or signal number | none |

Stream words are three booleans. Terminal mode 2 uses u16 columns and
rows and returns one master in bit zero.

The READY identity is `0.1.0-5d1f0c7ab3e64298`. The [Exec test](../hirsel-native-tests/exec.hirsel)
passes these 22 bytes to the [client](tests/client.hirsel) for comparison
with the helper's first frame. Change the protocol identity, helper and
[supervisor](../tests/fullstack/supervise.hirsel) together.

The session reserves 8 MiB per incoming frame including its prefix and
16 MiB for pointer vectors. Malformed or oversized frames end the session.
4096 outstanding children fit in the registry. Exhaustion replies ENOMEM.
Exit reports retain the process group leader with WNOWAIT until release.
Release, JOIN and EOF kill the group and reap the leader. JOIN replies
with tag 87 after cleanup. An unknown or premature JOIN ends the session.

## Confined launches

The confine block is u64 memory bytes, u64 CPU seconds, u64 open descriptors, u64 1 for
installed paths or 0, and a string vector of absolute `read` paths. It is refused with
terminal mode 2. Darwin refuses it with ENOTSUP. The [loader](../hirsel-exec-loader/reader.hirsel)
validates the policy record that it comes from.

The child applies [confinement](confine.hirsel) after its stdio, group, parent-death signal
and no-new-privileges are set, in this order:

1. A Landlock ruleset that handles every ABI 3 right. It grants read and execute on the open
   image and its ELF interpreter, and read on each path. Installed paths may cross no symlink.
2. A seccomp filter that reports `execveat` to a listener. The child sends the listener to the
   helper over a private socket that replaces the exec error pipe, then closes its own copy.
3. The CPU, address space and descriptor limits, soft and hard alike, and a core limit of 1.
   With a core limit of 0 the kernel still pipes a crash to a `core_pattern` handler.
4. The ruleset, then a filter that allows a fixed list of calls.

The helper answers one `execveat`, from the child it created, and closes the listener. The
kernel then fails every later `execveat` with ENOSYS, and `execve` is always refused. A second
listener could answer the program's own calls, so the filter also refuses `seccomp` and
`PR_SET_SECCOMP`. The launch succeeds only if the call was answered and the socket then closed
on exec. Any other outcome kills and reaps the child and replies with its errno.

The numbers in `confine_calls` are the kernel's own for each architecture. When a C library
needs another call, add a row only if the call can reach no file, process or socket.
