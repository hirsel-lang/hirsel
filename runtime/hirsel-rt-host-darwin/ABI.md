# Darwin arm64 host boundary

Build from the repository root with the native runtime compiler.

```sh
compiler/rt-build --runtime-build --target=darwin-arm64 --emit=archive \
    runtime/hirsel-rt-host-darwin/native >libhirsel_rt_darwin_arm64.a
```

The [format test](../tests/driver/runtime_build.hirsel) (`runtime-build-darwin`)
builds the same archive, checks the complete public symbol set, decodes every
instruction and runs the Mach-O reader laws. It does not execute Darwin code. Link with libSystem
on an arm64 macOS 26 host for native execution.

The bare units share one namespace. Export names start with
`hirsel_core_host_` before C name mangling. Arguments, addresses and
results are 64-bit words except for void operations. Keep storage live and
pinned for the entire call. Use native Darwin constants, sockaddr layouts
and C records unless specified below. Errors are negative words. The
boundary captures thread-local errno for sentinel returns. Pthread, Mach
and spawn status codes are negated directly. Counts may be short. The
caller owns grants, quotas, descriptor generations and launch exclusion.

## Channels and sockets

Hold spawn exclusion during descriptor creation, reception and setup.
Pair creates two nonblocking Unix stream sockets. Socket and accept4 take
the nonblocking request bit 0x800. New endpoints get FD_CLOEXEC and
SO_NOSIGPIPE. A connection whose peer is already gone keeps the listener's
SO_NOSIGPIPE and is accepted, so its data can be read. Peer checks socket type and Unix family before writing
LOCAL_PEERPID, uid and gid in 16 bytes. Orders checks fd 3. Authenticate
the creator before accepting any grants.

Message and send take 160 scratch bytes. Receive takes 224. Pass the
isolated first byte with up to 16 rights. The Darwin msghdr is 48 bytes,
with flags at 44. The iovec starts at 56, control at 72 and the first
descriptor at 84. Each control header is 12 bytes with four-byte alignment.
Read normalized refusal flags at 48, u64 count at 152 and owned i32 file
descriptors at 160. On truncation, unexpected control or failed adoption
the receiver closes collected rights, sets bit 8 and returns count zero.
Reject the frame on any refusal even when recvmsg returned data. Validate
the accepted batch as a unit or close it. Continue by the actual byte count.

Datagram batches take 64-byte slots containing native msghdr and msg_len
at 56. They exclude control buffers and recvmmsg timeouts. Use kqueue for
deadlines. Raw sendmsg and recvmsg expose native semantics including
responsibility for all received rights.

## Reactor and time

Kqueue returns an owned descriptor. Change takes queue, ident, filter,
flags, notes, data and token, checks EV_RECEIPT and returns a negative
error on refusal. `kevent` exposes the native 32-byte record. Ctl takes the
common ADD/DEL/MOD numbers 1/2/3 and read/write/read-closed bits 1/2/4.
It updates the two filters under one token and removes both on failure.
Cancel the token before dispatch resumes. A cleanup failure returns EIO
and requires retiring the queue. Wait writes up to 64 packed 12-byte
events per call with normalized readiness at 0 and token at 4. A token
may appear twice. Watch_child uses NOTE_EXIT, timer is one-shot in
nanoseconds, and waker/wake use EVFILT_USER with EV_CLEAR. The caller
serializes registration and wake coalescing.

Clock writes a Darwin timespec. Mach continuous time returns ticks.
Use mach_timebase_info's u32 numerator and denominator for checked
conversion. Getrandom accepts flags zero and fills the entire authorized
buffer via arc4random_buf. Pthread mutexes require native aligned storage,
single initialization and destruction after last use.

## Images and processes

Beneath requires O_RESOLVE_BENEATH and adds O_NOFOLLOW_ANY for links=0.
It repeats an EINVAL up to 64 times, because macOS 26 returns it while a
rename replaces a link on the path.
Use validated NUL-terminated leaf names with a pinned directory for
fclonefileat, mkdirat, readlinkat, symlinkat, linkat, set_times, unlinkat and exclusive
renameatx_np publication. Use a private 0700 directory, verify the clone
and its permissions, and keep it through reap. Sync, fsync and fdatasync
all issue F_FULLFSYNC. Flush the staged file before publication and the
directory afterwards. A directory flush error leaves visibility committed.
write_behind does nothing and returns zero, so fsync reports every
writeback error. The fcntl export accepts integer operands. The preadv2/pwritev2 forms
require zero flags and an explicit offset. The rt_sigprocmask form uses
operations 0/1/2, eight-byte masks and Darwin signal numbers.

Spawn takes a pinned clone **path**, working directory fd, optional report
fd, five u64 sources, limits, group, parent, argv, envp, four-byte pidfd
output and 128-byte scratch. Independent source duplicates must be at
least 8. Targets are 0–3 and optional 5. All ones omits telemetry or report.
A supplied report maps to 6 for the trusted child to close. Spawn sets
CLOEXEC_DEFAULT, a fresh process group, signal defaults and an empty mask.
It returns a PID, leaves pidfd at -1, and refuses requested cgroup,
parent-death or in-spawn limits with ENOTSUP. Supply group all ones,
parent zero and limits zero. A trusted child must call child_limits with
three soft/hard u64 pairs for CPU, DATA and NOFILE before running work.
That call also disables core dumps. Pass the live child PID to watch_child,
signal and reap. Reap returns waitpid's result and stores native status in
the first four bytes of the 128-byte info buffer.

There is no Linux io_uring, pidfd, cgroup, memfd sealing or signalfd
emulation. Use Darwin selectors, private clones and PID custody where the
requested policy permits them. Launcher admission, trusted child setup
and native service integration remain separate consumers.
