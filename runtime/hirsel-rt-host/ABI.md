# Host interface for Direct

`hirsel.ai/rt_host@1` is an authority-free policy library. The separate
`native/linux_amd64.hirsel` translation unit implements the Linux operations
below for the trusted runtime. Neither imports foreign symbols. The ordinary
checker excludes private kernels by design. The bare compiler accepts word
operations and cannot yet lower the package's maps, lists, sums or SHA-256
dependency. Linking both into the launcher requires that compiler support.

## Linux x86-64 archive

Run from this directory with the compiler's `hirsel-runtime-build` executable.

```sh
"$RT_BUILD" --runtime-build --emit=archive <native/linux_amd64.hirsel >host.a
bash tests/native.sh "$RT_BUILD"
```

The test links two static executables with ld. It requires cgroup v2 with
memory accounting, permission to clone into the current group, memfd exec,
openat2 and epoll_pwait2. It creates files only under a private temporary
directory. It exercises both pidfd-only and same-cgroup child placement.

The compiler primitives used in the archive are `@private_kernel`,
`rt.syscall`, `rt.load16/32/64`, `rt.store32/64`, `rt.zero` and `rt.copy`.
Each entry is a SysV AMD64 `hirsel_core_host_` symbol. Call it from a bare
unit via `c.hirsel_core_host_NAME` or `c_void.hirsel_core_host_NAME` for void.
Arguments and results are u64 words. Addresses must designate live, disjoint
storage of the indicated size. Unless specified, results are raw syscall
words. Negative errno must be handled before narrowing any result.

| Export without prefix | Memory and ownership contract |
| --- | --- |
| pair(out), peer(fd,buf), orders(buf), close(fd) | Pair writes two i32 CLOEXEC nonblocking endpoints. Peer requires a connected Unix stream and writes pid, uid, gid as three 32-bit words in 16 bytes. Orders probes fd 3 and sets CLOEXEC. Check credentials before admission. |
| message(buf,data,n), send(fd,data,n,fds,count,buf), receive(fd,data,n,buf) | Message initializes 160 bytes, void. Send borrows count i32 fds and 160 scratch bytes. Receive requires 224 bytes and positive n. Read u32 msg_flags at 48, u64 fd count at 152 and owned i32 fds at 160. Check flags even on a short read. |
| epoll(), ctl(ep,op,fd,flags,token,buf), wait(ep,events,count,timespec) | ctl uses native ADD=1, DEL=2, MOD=3 and the reactor interest bits. Each packed event occupies 12 bytes with normalized flags at 0 and token at 4. A null timespec waits indefinitely. |
| memfd(name), seal(fd), sync(fd), publish(dir,temp,name) | Seal returns the observed bit mask after fchmod and F_ADD_SEALS. Publish performs only the exclusive rename. Call sync at each policy step. |
| beneath(dir,name,flags,mode,links,buf), events(fd,out,room) | 24-byte open_how, links=0 refuses symlinks. Events is pread at offset zero. Refuse a full buffer until the complete record is known. |
| ids(out), clock(which,out) | IDs writes two u32 words, effective uid and gid, void. Clock writes a 16-byte kernel timespec. |
| spawn(image,cwd,report,sources,limits,group,parent,argv,envp,pidfd,buf) | Parent receives PID and a 4-byte pidfd. Supply 128 scratch bytes, private pinned image and report duplicates >=8, five u64 sources for targets 0,1,2,3,5 also duplicated >=8, three soft/hard u64 pairs for CPU, DATA, NOFILE, and NUL-terminated pointer vectors. All-ones means absent telemetry or no cgroup. Read the report pipe to EOF for exec, or a 4-byte positive errno for failure. Reap in either case. |
| signal(pidfd,signal), reap(pidfd,info,options) | pidfd_send_signal and waitid with WEXITED and 128-byte siginfo. WNOHANG with zero si_pid leaves the child live. |

## Calling convention

Direct needs target C layout (including unions, alignment, arrays and packed
epoll events), typed imports and function pointers, fixed-width integers,
borrowed input and exclusive output spans, transfer of pinned storage to an
asynchronous operation, explicit release, acquire/release atomics and a
non-elidable wipe. Keep addresses, raw calls and the target constants private
to the runtime. No application-callable generic syscall operation.

* Linux uses `rt.syscall(nr, args...)` with zero through six arguments.
  Sign-extend signed operands, zero unused words, preserve all 64 result bits.
  Only results in [-4095,-1] denote negated errno. Use the architecture's
  syscall numbers and UAPI structs. The child of clone3 must enter a
  precomputed, allocation-free exec sequence without re-entering the scheduler.
* Darwin arm64 uses typed SDK imports from libSystem. Both systems need
  typed libc imports where the interface is a library function. Use the exact
  header prototypes, including Darwin's variadic ABI for open, fcntl and ioctl.
  On an error sentinel capture errno immediately (__errno_location or
  __error). pthread and posix_spawn functions return their own error codes.
  Preserve short counts, EOF, EAGAIN and interruption separately. Never
  retry close on a reused number. CMSG_FIRSTHDR, CMSG_NXTHDR, CMSG_DATA,
  CMSG_LEN, CMSG_SPACE, major and minor are target layout operations.
* Bind each table to a unique owner and serialize its use through the call.
  Pin resolved fds from validation through submission. Treat returned raw
  numbers as ephemeral. A failed register/change must cancel the new token
  before dispatch resumes. Keep input, output, address, control, iovec and
  mapped queue memory live until the last matching CQE, including a zero-copy
  notification. A dropped completion is fatal. Never synthesize success.
* Supply argv and environment as bounded snapshots. Names and paths at
  the ABI are NUL-terminated byte strings with no interior NUL. Refuse an
  undecodable text field before handing it to a text policy.

## Pack-host calls

1. **Orders.** socketpair(AF_UNIX, SOCK_STREAM), fcntl(F_GETFD, F_SETFD,
   F_GETFL, F_SETFL), getsockopt(SO_TYPE), getpeername, getsockname,
   sendmsg, recvmsg, shutdown, close. Linux uses SOCK_CLOEXEC, SO_PEERCRED,
   MSG_NOSIGNAL and MSG_CMSG_CLOEXEC. Darwin uses getpeereid, LOCAL_PEERPID,
   SO_NOSIGPIPE and FD_CLOEXEC before publication under spawn exclusion.
   Check fd 3 before taking ownership. Authenticate the expected socket
   creator, whose PID can differ from a child inheriting an endpoint.
   Attach one SOL_SOCKET/SCM_RIGHTS vector to byte zero of the little-endian
   u32 length. Retry EAGAIN/EINTR without advancing. Advance only by a
   positive send count. Limit each recvmsg to `rights.wanted`, including
   the isolated first byte. Walk aligned control headers within the returned
   extent, check header and integral payload lengths, and pass every fresh
   descriptor in order. Treat MSG_CTRUNC, MSG_TRUNC, invalid or unexpected
   control as truncation. Close each returned refusal fd once. Abort on
   disconnect. On complete frames probe types and install the entire batch
   or close it. The launcher permits 16 rights and the exec helper four.
2. **Spawn.** getpid, getppid, getpgid, getrlimit, setrlimit, pipe/pipe2,
   fcntl(F_DUPFD_CLOEXEC), dup2, dup3, fchdir, setsid, signal, sigaction,
   sigprocmask, read, write, close, kill, waitid, waitpid, execve, _exit.
   Duplicate every mapped source above the last target before any dup2,
   including crossed mappings. Pack inherits 0–3 and optional telemetry 5.
   Slots 6 and 7 hold the close-on-exec report and image, sources start at
   8. Close all holes and the tail. Validate against hard limits, lower CPU,
   data, open-file and core limits before running untrusted work. Report
   setup errno through the pipe, then _exit. An incomplete
   error record fails the launch.
   * Linux adds capget, clone3(CLONE_PIDFD plus CLONE_INTO_CGROUP for a
     managed child), prctl(PR_SET_PDEATHSIG with SIGKILL, PR_SET_DUMPABLE,
     PR_SET_NO_NEW_PRIVS, PR_SET_CHILD_SUBREAPER), rt_sigprocmask, close_range,
     execveat(AT_EMPTY_PATH), pidfd_open, pidfd_send_signal and
     waitid(P_PIDFD). Recheck the parent after setting the death signal.
     Reapply no-dump at image entry because exec can reset it. Never migrate
     a running child into a group as a substitute for atomic placement.
     Read /proc membership and mountinfo, enable +memory through
     cgroup.subtree_control when requested, pin the group directory, sample
     memory.events before spawn, and recheck identity. Write 1 to cgroup.kill,
     pread cgroup.events and poll POLLPRI to the monotonic deadline before
     unlinkat(AT_REMOVEDIR). Missing counters are unknown.
   * Darwin uses posix_spawn with posix_spawn_file_actions_{init,addopen,
     adddup2,addfchdir_np,destroy} and posix_spawnattr_{init,setflags,
     setpgroup,setsigdefault,setsigmask,destroy}, CLOEXEC_DEFAULT, a new
     process group, proc_pidinfo, proc_pidpath, csops, EVFILT_PROC/NOTE_EXIT
     and waitpid. Keep the clone alive through reap. Apply per-child limits
     in the trusted child entry. No cgroup or PR_SET_PDEATHSIG equivalent is
     claimed. Refuse required guarantees the selected host cannot enforce.
3. **Images and publication.** geteuid, getegid, fstat, fchmod, openat,
   mkdirat, pread, write, fsync, unlinkat. Linux adds memfd_create with
   MFD_ALLOW_SEALING and MFD_CLOEXEC, fcntl(F_ADD_SEALS, F_GET_SEALS) for
   SEAL, SHRINK, GROW and WRITE, and renameat2(RENAME_NOREPLACE). Darwin
   adds mkdtemp, fclonefileat, renameatx_np(RENAME_EXCL) and F_FULLFSYNC
   for durable files. Require a private 0700 directory and single-link
   0500 clone, verify the bytes after sealing or cloning, and pin the same
   image through exec. A Darwin private copy relies on exclusive directory
   custody. Publish a distinct staged file in an exclusively controlled
   directory on the destination mount. Check its identity immediately before
   the exclusive rename. A stat comparison cannot secure a writable shared
   namespace. Flush the file before rename and the directory after it.
   A failed directory sync leaves visibility committed and durability unknown.
4. **Time and events.** clock_gettime(CLOCK_REALTIME, CLOCK_MONOTONIC,
   CLOCK_BOOTTIME on Linux), mach_timebase_info and mach_continuous_time on
   Darwin. Use checked nanoseconds. Seed bounds from an authorized clock,
   then intersect each observation with the interval advanced by elapsed
   time on the same clock. Refuse unavailable or inconsistent samples.
   Readiness, timer and wake operations use the selector imports below.

## Remaining source-to-boundary mapping

The left column names source families in hirsel-rt-reactor and hirsel-rt-host.
The middle column assigns work to Hirsel, including work outside this library.
The right column names extra native imports beyond the calls above. Direct
may lower libc-equivalent Linux operations to syscall6.

| Source family | Hirsel responsibility | Native operations |
| --- | --- | --- |
| ready, reactor/{epoll,kqueue,dispatch,shared,plan,terminal}, host/{linux,darwin} | Backend probes, token and generation tables, interest masks, shared waiter lists, fairness, timeouts, wake coalescing | epoll_create1, epoll_ctl, epoll_wait, epoll_pwait2, eventfd, timerfd_create, timerfd_settime, poll, kqueue, kevent (READ, WRITE, PROC, VNODE, USER, TIMER), uname, sysconf, sysctlbyname |
| reactor/{uring,transmit}, host/linux/{path,file}, os/write | SQ/CQ encoding, credit and buffer accounting, ring wake and cancellation, notification retirement, short writes | io_uring_setup, io_uring_register, io_uring_enter, mmap, munmap, madvise. Required SQEs are Nop, PollAdd, PollRemove, AsyncCancel, MsgRingData, Send, SendZc, RecvMulti, Read, Write, Writev, WriteFixed, Fsync, Close, OpenAt2, Statx, MkDirAt, RenameAt, UnlinkAt |
| reactor/{tcp,socket_addr,socket_send,udp_group}, udp, tcp_allowance, net, udp_net, unix_net, os_net, host/{tcp_*,unix_*,ingress,front_rights,link_rights,handover} | Grant checks, addresses, receive queues, ancillary timestamps, UDP GRO/GSO, ECN, TCP options and pressure, shared socket handoff | socket, bind, connect, listen, accept/accept4, setsockopt, send, sendto, recv, sendmmsg, recvmmsg, ioctl, pthread_fchdir_np, proc_pidfdinfo. Use sendmsg/recvmsg loops on Darwin |
| os_resolve, resolve, host/resolver, cred/sts | Instance-bound resolver wire, address filtering, deadlines, credential lifetimes | Launcher or Apple embedding only uses getaddrinfo/freeaddrinfo. A standalone Place uses its inherited Unix channel at fd 4 or refuses the grant |
| os, host_file, host_ops, host/{directory_view,linux,darwin}, os/{directory_grant,launcher_paths,entries,metadata,write} | Directory grants, protected ancestor identities, mount classification, symlink policy, enumeration, locks, charged I/O and publication | open, openat2, fstatat, fstatfs, statx, readlinkat, symlinkat, renameat, fdopendir, dirfd, readdir, closedir, flock, lseek, preadv2, pwrite, pwritev, writev, fdatasync, realpath, getcwd. Require RESOLVE_BENEATH plus NO_MAGICLINKS or NO_SYMLINKS, or Darwin O_RESOLVE_BENEATH with O_NOFOLLOW_ANY for strict opens. No weaker retry |
| host/{exec_*,pty}, stdin*, term_restore, stop_signals, env, entry*, os/random | Child custody, helper framing, terminal restore, signal drain, process grants, random draw accounting | getuid, getresuid, getenv, unsetenv, _NSGetArgc, _NSGetArgv, _NSGetEnviron, posix_openpt, grantpt, unlockpt, isatty, tcgetattr, tcsetattr, signalfd, sigemptyset, sigfillset, sigaddset, sigdelset, pthread_sigmask, raise, getrandom, getentropy |
| host/*/prof_sampler, reactor resource probes, kernel host services | Sampling, admission, resident memory and scheduler state | getrusage, proc_pid_rusage, gettid, pthread_threadid_np, task_threads, thread_info, thread_suspend, thread_resume, thread_get_state, mach_vm_read_overwrite, mach_port_deallocate, vm_deallocate, mach_task_self_. Linux profiling is external. mallopt, malloc_trim and test-only seccomp probes are allocator/test concerns |
| os_tls, tls*, host/trust, secret, media, signature, scram, argon2id, sha*, crc*, crypto_packet, xxh3, zero | Profile and key policy, transcript and record scheduling, peer evidence, replay, ticket/cache lifetimes, packet framing, hashing, wiping | Provider contract below, CPU intrinsics and secure zeroization |
| abi_*, driver_host, provider, places, port, runner_bindings, native_kit, host/compiler, recording, sim_world, work | Driver and foreign entry tables, scheduling, charging, launch metadata, compiler calls, tape encoding, simulation | Direct runtime entry, allocation, thread/park/wake and compiler exports. No operating-system shortcut for these contracts |

## Provider and link requirements

An audited non-Rust TLS provider needs a memory-only client/server interface.
Use opaque handles, explicit bounded input and output spans, consumed and
produced counts and a tagged status (need input, need output, ready, closed,
alert, error). The required operations are context creation with protocol,
roots, ALPN and client-auth policy, key import, client/server creation,
handshake step, record seal/open, peer chain and negotiated parameters,
session import/export, ticket issue/accept, close_notify and destruction.
Keep socket ownership in the driver. Linux and macOS need native root
enumeration. iOS uses CFDataCreate, CFArrayCreate, CFStringCreateWithBytes,
CFDateCreate, CFDateGetAbsoluteTime, CFErrorGetCode, CFRelease,
SecCertificateCreateWithData, SecCertificateCopyNotValidBeforeDate,
SecCertificateCopyNotValidAfterDate, SecPolicyCreateSSL,
SecTrustCreateWithCertificates, SecTrustSetVerifyDate,
SecTrustSetNetworkFetchAllowed, SecTrustEvaluateWithError,
SecTrustSetAnchorCertificates and SecTrustSetAnchorCertificatesOnly.

The Rust dependency graph has more edges than libc and io-uring. The reactor
uses hirsel-config-schema, hirsel-core-net and hirsel-core-layout. The host
uses the reactor, hirsel-rt-kernel, hirsel-core-net, hirsel-core-ids,
hirsel-core-layout, hirsel-compiler and optional hirsel-tape-format. Their
Hirsel equivalents must supply native stack/spawn layout, allocation and
task ownership, grants, ABI exports, compiler services and replay. twox-hash
supplies XXH3, zeroize supplies wiping, and hirsel-tls, rustls, aws-lc-rs,
rustls-native-certs and ring supply authentication and crypto. The private
ring AES/GCM assembly imports must disappear with that backend. Key generation,
signing, verification, key agreement, KDF and packet AEAD require existing
verified implementations even when TLS is external. hirsel-guard,
hirsel-test-platform and hirsel-client are test/fault-only dependencies here.

The runtime kernel and core evaluator still use the reactor. Core runtime,
launcher, CLI, operator, pack, exec helper and store retention still link the
host. Removing those build edges requires their native consumers and provider
contracts. A raw syscall instruction alone cannot link them.
