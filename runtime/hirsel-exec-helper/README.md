# Embedded Exec on Linux x86-64

Build with the bare runtime compiler and the adjacent host archive. Run
from this directory with an absolute path in `RT_BUILD`.

```sh
set -eo pipefail
"$RT_BUILD" --runtime-build --emit=archive <../hirsel-rt-host/native/linux_amd64.hirsel >host.a
cat ./*.hirsel | "$RT_BUILD" --runtime-build --emit=obj >helper.o
ld -static -e hirsel_core_exec_main helper.o host.a -o hirsel-exec-helper
bash tests/native.sh "$RT_BUILD"
```

The embedder starts a fresh process with stdio on /dev/null, a connected
Unix stream on descriptor 3 and default signal actions. The helper ignores
argv and the environment. It closes descriptors above 3, refuses invalid
startup with status 2 and runs the unprivileged UID, capability, openat2,
clone3, pidfd, no-new-privileges and subreaper probes before READY.
It uses Linux procfs for orphan adoption and AF_ALG SHA-256 when a pinned
regular file's stamp changes. Failure of the hash provider refuses that spawn.

Frames use a little-endian u32 body size followed by a byte tag and fields.
Integers below are little-endian. A string has a u32 byte count. Each vector
has a u64 element count. A received descriptor batch belongs to byte zero of
the prefix. The transport limit is four. Each operation has a stricter count.

| Tag | Body after tag | Rights |
| --- | --- | --- |
| 01 | u64 id, u8 mode, two u64 I/O words, u8 pin flag, optional 88-byte string, image string, argv and envp string vectors | one cwd |
| 02 | u64 id, u8 signal (0 INT, 1 TERM, 2 KILL) | none |
| 03 | u64 id to release | none |
| 81 / 82 | READY identity string / refusal reason string | none |
| 83 | u64 id, u8 stdio mask | parent ends in mask order |
| 84 / 86 / 87 | u64 id, u64 errno for spawn / wait / signal (zero on signal success) | none |
| 85 | u64 id, u8 signalled, u8 code or signal number | none |

Stream words are three booleans. Terminal mode 2 uses u16 columns and
rows and returns one master in bit zero. Pin bytes are seven u64 stamp
fields (device, inode, size, mtime and ctime in seconds and nanoseconds)
followed by 32 digest bytes. The READY test calculates the client fingerprint
over wire, serve and client sources in order. Change both endpoints together.

The session reserves 8 MiB per incoming frame including its prefix and
16 MiB for pointer vectors. Malformed or oversized frames end the session.
4096 outstanding children fit in the registry. Exhaustion replies ENOMEM.
Exit reports retain the process group leader with WNOWAIT until release.
Release and EOF kill the group and reap the leader. The single-threaded
subreaper checks adopted children on each poll turn and at shutdown.
The test requires an unprivileged account, procfs, PTYs, AF_ALG, /bin/cat
and the host operations above.
