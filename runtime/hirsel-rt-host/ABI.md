# Host interface for Direct

`hirsel.ai/rt_host@1` is an authority-free policy library. The separate
`native/linux_amd64.hirsel` translation unit implements the Linux operations
below for the trusted runtime. Neither imports foreign symbols. The ordinary
checker excludes private kernels by design. The bare compiler accepts word
operations and cannot yet lower the package's maps, lists, sums or SHA-256
dependency. Linking both into the launcher requires that compiler support.

## Linux x86-64 and arm64 archives

Run from this directory with the compiler's `hirsel-runtime-build` executable.

```sh
"$RT_BUILD" --runtime-build --emit=archive <native/linux_amd64.hirsel >host.a
```

From the repository root, run the [native test driver](../hirsel-native-tests/README.md)
in `host` mode.

The test links three static executables with ld and checks each for unresolved
symbols. It requires IPv4 loopback, sparse file support, cgroup v2 with
memory accounting, permission to clone into the current group, memfd exec,
openat2 and either epoll_pwait2 or epoll_pwait. It creates files only under a private temporary
directory. It exercises both pidfd-only and same-cgroup child placement,
TCP, UDP batches, events, signals, random, directory and positioned I/O.
Only ENOSYS or EPERM from io_uring_setup skips the ring test. Mapping,
registration, submission and completion errors fail the test.

The compiler primitives used in the archive are `@private_kernel`,
`rt.syscall`, sized loads and stores, `rt.atomic_load32`, `rt.atomic_store32`,
`rt.zero` and `rt.copy`.
For arm64, pass `--target=linux-arm64` to the same compiler and use AAPCS64.
The shared file uses x86-64 syscall IDs and compiler-selected UAPI layouts.
On x86-64 each entry is a SysV AMD64 `hirsel_core_host_` symbol. Call it from a bare
unit via `c.hirsel_core_host_NAME` or `c_void.hirsel_core_host_NAME` for void.
Arguments and results are u64 words. Addresses must designate live, disjoint
storage of the indicated size. Unless specified, results are raw syscall
words. Negative errno must be handled before narrowing any result.

| Export without prefix | Memory and ownership contract |
| --- | --- |
| pair(out), peer(fd,buf), orders(buf), close(fd) | Pair writes two i32 CLOEXEC nonblocking endpoints. Peer requires a connected Unix stream and writes pid, uid, gid as three 32-bit words in 16 bytes. Orders probes fd 3 and sets CLOEXEC. Check credentials before admission. |
| message(buf,data,n), send(fd,data,n,fds,count,buf), receive(fd,data,n,buf) | Message initializes 160 bytes, void. Send borrows count i32 fds and 160 scratch bytes. Receive requires 224 bytes and positive n. Read u32 msg_flags at 48, u64 fd count at 152 and owned i32 fds at 160. Check flags even on a short read. |
| epoll(), ctl(ep,op,fd,flags,token,buf), wait(ep,events,count,timespec) | ctl uses native ADD=1, DEL=2, MOD=3 and the reactor interest bits. Supply 16 scratch bytes per event on arm64 and 12 on x86-64, including for ctl. After wait each packed event occupies 12 bytes with normalized flags at 0 and token at 4. A null timespec waits indefinitely. On ENOSYS, epoll_pwait rounds up to milliseconds and refuses intervals above INT_MAX milliseconds. |
| memfd(name), seal(fd), sync(fd), publish(dir,temp,name) | Seal returns the observed bit mask after fchmod and F_ADD_SEALS. Publish performs only the exclusive rename. Call sync at each policy step. |
| beneath(dir,name,flags,mode,links,buf), events(fd,out,room) | 24-byte open_how, links=0 refuses symlinks. Events is pread at offset zero. Refuse a full buffer until the complete record is known. |
| ids(out), clock(which,out) | IDs writes two u32 words, effective uid and gid, void. Clock writes a 16-byte kernel timespec. |
| spawn(image,cwd,report,sources,limits,group,parent,argv,envp,pidfd,buf) | Parent receives PID and a 4-byte pidfd. Supply 128 scratch bytes, private pinned image and report duplicates >=8, five u64 sources for targets 0,1,2,3,5 also duplicated >=8, three soft/hard u64 pairs for CPU, DATA, NOFILE, and NUL-terminated pointer vectors. All-ones means absent telemetry or no cgroup. Read the report pipe to EOF for exec, or a 4-byte positive errno for failure. Reap in either case. |
| spawn_limited(image,cwd,report,sources,limits,group,parent,argv,envp,pidfd,buf) | Same descriptor contract as spawn. Supply two additional pairs at byte offsets 48 and 64 for RLIMIT_AS and RLIMIT_STACK. The child installs both with prlimit64 before exec. |
| signal(pidfd,signal), reap(pidfd,info,options) | pidfd_send_signal and waitid with WEXITED and 128-byte siginfo. WNOHANG with zero si_pid leaves the child live. |
| socket(domain,kind,protocol), bind(fd,addr,size), connect(fd,addr,size), listen(fd,backlog), accept4(fd,addr,size,flags), shutdown(fd,how) | New descriptors always have CLOEXEC. Request NONBLOCK in kind or flags as appropriate. Bind and connect take a byte count. Accept returns an owned descriptor and uses a u32 in/out length pointer. |
| getsockname(fd,addr,size), getpeername(fd,addr,size), setsockopt(fd,level,option,value,size), getsockopt(fd,level,option,value,size) | Getters take a pointer to a u32 capacity and return the actual length there. Check for truncation. The setter takes a byte count. |
| socket_send(fd,data,n,flags), recv(fd,data,n,flags), sendto(fd,data,n,flags,addr,size), recvfrom(fd,data,n,flags,addr,size) | Ordinary send and recv use null addressing. The separate send above carries rights. All sends force MSG_NOSIGNAL. recvfrom uses a u32 length pointer. A zero-byte datagram is a packet. |
| sendmmsg(fd,messages,count,flags), recvmmsg(fd,messages,count,flags,timeout) | Mutable 64-byte mmsghdr array. Read msg_len at 56 only for returned messages. Receive forces MSG_CMSG_CLOEXEC. Supply a nullable mutable timespec. |
| read(fd,data,n), write(fd,data,n), eventfd2(initial,flags), timerfd_create(which,flags), timerfd_settime(fd,flags,value,old), poll(fds,count,millis) | Event and timer counters are 8 bytes. Timer settings are 32-byte interval then expiry pairs, old may be null. pollfd stride 8. New descriptors have CLOEXEC. |
| signalfd4(fd,mask,flags), rt_sigprocmask(how,mask,old), kill(pid,signal), gettid(), getrusage(who,usage), getrandom(data,n,flags) | Kernel masks are 8 bytes. Block before creating the CLOEXEC signalfd, drain 128-byte records, restore the previous mask. rusage occupies 144 bytes. Charge only the returned random byte count. |
| leaf(dir,name), statx(dir,name,flags,mask,result), fstatfs(fd,result), readlinkat(dir,name,data,n), symlinkat(target,dir,name), mkdirat(dir,name,mode), unlinkat(dir,name,flags) | Pin the parent and keep names immutable. Leaf returns zero or -EXDEV for an invalid parent number, slash, empty name, dot or dot-dot. These name operations and both publication names enforce that check. statx forces NOFOLLOW for a leaf and also accepts an empty string with AT_EMPTY_PATH. Supply 256 bytes for statx and 120 for statfs. readlinkat omits a terminator. |
| getdents64(fd,entries,size), flock(fd,operation), lseek(fd,offset,whence), preadv2(fd,vectors,count,offset,flags), pwritev2(fd,vectors,count,offset,flags), fdatasync(fd), getcwd(data,size) | Parse only the returned directory bytes. Each iovec is 16 bytes. The entire signed 64-bit offset goes in argument four on x86-64, with a zero fifth word before flags. getcwd counts the trailing NUL. |
| io_uring_setup(entries,params), io_uring_register(fd,opcode,arg,count), io_uring_enter(fd,submit,minimum,flags,arg,size), mmap(addr,size,prot,flags,fd,offset), munmap(addr,size), madvise(addr,size,advice) | Raw Linux UAPI. Supply 120 bytes for params. The caller owns successful mappings. Keep registration arguments live as required by their specific opcode. |

### Single-owner ring

* `ring_init(r,entries)` takes 176 fresh, eight-byte aligned bytes. It returns
  zero after mapping both queues and the SQEs. It honors SINGLE_MMAP and
  unwinds partial mappings on failure. The first 120 bytes are the returned
  parameters, followed by the fd at 120. Keep this storage exclusive.
* `reactor.prepare` reserves a unique token and pins the target handle.
  Remove watches and drain outstanding requests before preparing Close.
  Its reservation prevents further resolution until rejection or retirement.
  Supply the resulting fields to `ring_queue(r,op,fd,addr,len,offset,token)`.
  Nop (0), Fsync (3) and Close (19) require zero addr, len and offset.
  Read (22) and Write (23) take a buffer, u32 length and file offset.
  OpenAt2 (28) takes a pinned directory, a path in addr, length 24 and a
  pointer to an immutable open_how in offset. Require CLOEXEC and the same
  resolution values as beneath. Pin all operands until the matching CQE.
  On queue failure call `reactor.rejected` to return the unused reservation.
  A full ring returns -EAGAIN without publishing the SQE.
* `ring_submit(r,minimum)` derives the submission count from the shared head
  and tail. A positive minimum requests GETEVENTS. The return value counts
  submissions. After interruption or a short submission, submit again
  without requeuing. Never roll back a published operation.
* `ring_reap(r,out)` copies one 16-byte CQE and returns one, or returns zero
  for an empty queue. Pass token, raw u32 result and flags to `reactor.finish`.
  Treat dropped entries, overflow, unknown tokens and malformed completions
  as fatal. Close consumes the descriptor even on error. Adopt successful
  OpenAt2 results or close them. `ring_destroy(r)` refuses outstanding work
  with -EBUSY, otherwise closes and unmaps once.

The policy library has no ambient grants. Feed `net.authorize` an exact
endpoint grant from the launcher and check SO_ERROR before completing a
pending connect. Use `confine.leaf` with the observed parent identity and
`confine.entries` for text directory views. Serialize wake reservation with
the eventfd write. Clear it on a failed write or after draining the event.
Observe actual byte counts when settling `events.drawn`.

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
  syscall numbers and UAPI structs. The child of a clone must enter a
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
   * Linux adds capget, clone(CLONE_PIDFD), or clone3 with CLONE_INTO_CGROUP
     for a managed child. Container filters answer ENOSYS to clone3. Only
     then, use clone and have the child write itself to the group's
     cgroup.procs before anything else, reporting a failure without exec.
     Linux also adds prctl(PR_SET_PDEATHSIG with SIGKILL, PR_SET_DUMPABLE,
     PR_SET_NO_NEW_PRIVS, PR_SET_CHILD_SUBREAPER), rt_sigprocmask, close_range,
     execveat(AT_EMPTY_PATH), pidfd_open, pidfd_send_signal and
     waitid(P_PIDFD). Recheck the parent after setting the death signal.
     Reapply no-dump at image entry because exec can reset it. Never migrate
     a child from outside, or once it runs anything else.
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

## Remaining gaps

* The [reactor](../hirsel-rt-reactor/README.md) handles multi-completion
  operations, cancellation, ancillary data and shared waiters above the simple
  host ring. Resolver integration, broader endpoint policy and handoff remain.
* The [Exec helper](../hirsel-exec-helper/README.md) owns Linux PTY setup.
  Launcher integration, mount policy and environment snapshots remain.
* The Linux TLS test uses explicit DER trust. Other targets need native
  trust enumeration and interoperability tests.
* The package and archive have independent tests. The compiler
  still needs to lower the policy types and provider calls into the same
  executable before the launcher, scheduler and replay paths can switch.

## Source-to-boundary mapping

The left column names source families in hirsel-rt-reactor and hirsel-rt-host.
The middle column assigns work to Hirsel, including work outside this library.
The right column names extra native imports beyond the calls above. Direct
may lower libc-equivalent Linux operations to syscall6.

| Source family | Hirsel responsibility | Native operations |
| --- | --- | --- |
| ready, reactor/{epoll,kqueue,dispatch,shared,plan,terminal}, host/{linux,darwin} | Backend probes, token and generation tables, interest masks, shared waiter lists, fairness, timeouts, wake coalescing | epoll_create1, epoll_ctl, epoll_wait, epoll_pwait2, eventfd, timerfd_create, timerfd_settime, poll, kqueue, kevent (READ, WRITE, PROC, VNODE, USER, TIMER), uname, sysconf, sysctlbyname |
| reactor/{uring,transmit}, host/linux/{path,file}, os/write | SQ/CQ encoding, credit and buffer accounting, ring wake and cancellation, notification retirement, short writes | io_uring_setup, io_uring_register, io_uring_enter, mmap, munmap, madvise. Required SQEs are Nop, PollAdd, PollRemove, AsyncCancel, MsgRingData, Send, SendZc, RecvMulti, Read, Write, Writev, WriteFixed, Fsync, Close, OpenAt2, Statx, MkDirAt, RenameAt, UnlinkAt |
| reactor/{tcp,socket_addr,socket_send,udp_group}, udp, tcp_allowance, net, udp_net, unix_net, os_net, host/{tcp_*,unix_*,ingress,front_rights,link_rights,handover} | Grant checks, addresses, receive queues, ancillary timestamps, UDP GRO/GSO, ECN, TCP options and pressure, shared socket handoff | socket, bind, connect, listen, accept/accept4, setsockopt, send, sendto, recv, sendmmsg, recvmmsg, ioctl, pthread_fchdir_np, proc_pidfdinfo. Use sendmsg/recvmsg loops on Darwin |
| os_resolve, resolve, host/resolver, cred/sts | Instance-bound resolver wire, address filtering, deadlines, credential lifetimes | The launcher, Apple embedding and a raw executable with a Resolve rule use getaddrinfo/freeaddrinfo. The raw executable finds them with dlsym at its first lookup, so no shell imports them. Every other standalone start uses its inherited Unix channel at fd 4 or refuses the grant |
| os, host_file, host_ops, host/{directory_view,linux,darwin}, os/{directory_grant,launcher_paths,entries,metadata,write} | Directory grants, protected ancestor identities, mount classification, symlink policy, enumeration, locks, charged I/O and publication | open, openat2, fstatat, fstatfs, statx, readlinkat, symlinkat, renameat, fdopendir, dirfd, readdir, closedir, flock, lseek, preadv2, pwrite, pwritev, writev, fdatasync, realpath, getcwd. Require RESOLVE_BENEATH plus NO_MAGICLINKS or NO_SYMLINKS, or Darwin O_RESOLVE_BENEATH with O_NOFOLLOW_ANY for strict opens. No weaker retry |
| host/{exec_*,pty}, stdin*, term_restore, stop_signals, env, entry*, os/random | Child custody, helper framing, terminal restore, signal drain, process grants, random draw accounting | getuid, getresuid, getenv, unsetenv, _NSGetArgc, _NSGetArgv, _NSGetEnviron, posix_openpt, grantpt, unlockpt, isatty, tcgetattr, tcsetattr, signalfd, sigemptyset, sigfillset, sigaddset, sigdelset, pthread_sigmask, raise, getrandom, getentropy |
| host/*/prof_sampler, reactor resource probes, kernel host services | Sampling, admission, resident memory and scheduler state | getrusage, proc_pid_rusage, gettid, pthread_threadid_np, task_threads, thread_info, thread_suspend, thread_resume, thread_get_state, mach_vm_read_overwrite, mach_port_deallocate, vm_deallocate, mach_task_self_. Linux profiling is external. mallopt, malloc_trim and test-only seccomp probes are allocator/test concerns |
| os_tls, tls*, host/trust, secret, media, signature, scram, argon2id, sha*, crc*, crypto_packet, xxh3, zero | Profile and key policy, transcript and record scheduling, peer evidence, replay, ticket/cache lifetimes, packet framing, hashing, wiping | Provider contract below, CPU intrinsics and secure zeroization |
| abi_*, driver_host, provider, places, port, runner_bindings, native_kit, host/compiler, recording, sim_world, work | Driver and foreign entry tables, scheduling, charging, launch metadata, compiler calls, tape encoding, simulation | Direct runtime entry, allocation, thread/park/wake and compiler exports. No operating-system shortcut for these contracts |

## Provider and link requirements

The [shared C boundary](../include/hirsel_rt.h) declares the TLS pump callbacks.
The Linux reactor owns TCP and passes only memory spans to the provider.
Hirsel owns the TLS handshake and record layer. The reactor only needs
opaque connection handles, bounded input and output spans, consumed and
produced counts and a tagged status (need input, need output, ready, closed,
alert, error). It calls drain, handshake, seal and open.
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
