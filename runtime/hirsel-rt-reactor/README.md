# Linux reactor

The single-owner Linux driver in `native/` links against the existing
[host archive](../hirsel-rt-host/ABI.md). It uses the host's mappings, raw
syscalls and submission helper. It owns SQE publication and CQE accounting
because the host's simple queue assumes one completion per submission.
The ordinary `hirsel.ai/rt_reactor@1` package exposes scheduling, transmission,
UDP and TCP telemetry policy. Both are written in Hirsel. The bare compiler
only lowers private word functions, so the two are tested independently.

## Checks

Run `hirsel test . --rerun -j2 --test-timeout 300` from this directory.
Then run the [native test driver](../hirsel-native-tests/README.md) in
`reactor` mode from the repository root.

The driver builds host and reactor archives and links two static
ELFs with no interpreter or unresolved imports. Both exercise nonblocking
TCP and abstract Unix streams, refused connections, UDP batches including
an empty packet, GSO/GRO, ECN, RX and TX timestamps, partial and stalled
sends, TCP_INFO, an eventfd write from a second thread, timerfd deadlines,
signalfd, pidfd, full queues, cancellation and shutdown. A separate automatic
selection in each process exercises a funded ring and a budget fallback.
The ring process also runs every opcode below, including real file effects
under an inherited temporary directory, a registered write, buffer starvation
and return, and shutdown with a file write outstanding. The shell checks
the final file independently. Missing kernel operations, insufficient locked
memory, denied clone or ring setup, and missing loopback support fail the run.

## Bare calling convention

All symbols have the prefix `hirsel_core_reactor_`. Only the operations below
are driver entry points. The compiler also exports internal helpers. All words
are u64. Test for a raw negative errno before interpreting a successful result.
Use nonblocking descriptors authorized by the embedding runtime. Keep every
descriptor, path, vector, address and buffer pinned through its terminal
result. An accepted or opened fd transfers to the receiver. Close consumes its
fd even on a reported close error. Serialize all access except `wake`.

* Allocate `bytes(n)` aligned bytes for 1 to 2,097,152 requests. Zero size means
  invalid. Call `init(r,n,mode,quantum)` with a positive stream byte quantum.
  Modes 0, 1 and 2 select automatic, required io_uring and required epoll.
  `plan(r,n,mode,quantum,budget)` additionally limits SQ entries. The ring
  needs the next power of two covering two entries per slot and two for the
  timer and its removal. Automatic mode falls back on funding, setup or
  probe failure. The selected mode and fallback errno are at offsets 176
  and 456. Ring-only requests return -EOPNOTSUPP on epoll.
* Supply a unique nonzero token below 2^62 per live request. A slot has
  a distinct kernel ID, whose low 21 bits address the slot and whose rest
  is a generation. Bit 63 tags cancellation acknowledgements
  and bit 62 tags inbound ring messages. Slot exhaustion returns -EAGAIN.
  Calls to `turn(r,out,limit,block)` process one batch and return a count up
  to a positive limit. Use block 0 for polling and 1 to wait. Loop on zero
  for internal progress, including a partial send or a cancel acknowledgement.
  Each result occupies 40 bytes, in order token, result or negative errno,
  committed stream prefix, flags, and data pointer. A control completion
  cannot retire the original operation. Treat a failed turn as fatal and
  keep outstanding buffers pinned.
* `socket(domain,kind)` creates a nonblocking CLOEXEC socket. Bind and listen
  with the host operations. `submit(r,token,action,fd,data,len,aux)` queues
  one of the actions below. The selector merges epoll interests for the same
  fd and uses one-shot POLL_ADD per ring waiter. A ring write watch whose peer
  has only half-closed is held as multishot until there is room. The ready list
  drains before another blocking wait. A canceled connect may already have reached the peer.
* `deadline(r,token,ns)` uses absolute monotonic nanoseconds, with zero due
  immediately. Use `now(r)` to sample that clock. A 64-spoke wheel stores
  exact sorted deadlines and programs one timerfd for the earliest expiry.
  `wake(eventfd,scratch)` uses a private eight-byte word per writer. A full
  counter already denotes pending work. Block signals before creating a
  signalfd and restore the old mask after draining it. Reap after pidfd
  readability. These resources remain caller-owned.
* `cancel(r,token)` requests removal. A completed file or send can win the
  race. Check its actual result. `stop(r)` refuses new work, cancels watches,
  deadlines and multishot receives, and drains submitted files and sends.
  Drive turns while `pending(r)` is nonzero, give back all receive buffers,
  then `destroy(r)`. Early destruction returns -EBUSY. Quiesce external
  writers and MSG_RING senders before shutdown.

| Action | Operands and result |
| --- | --- |
| 1, 2 | Read or write readiness. Flags are host READ 1, WRITE 2, READ_CLOSED 4, HANG_UP 8, ERROR 16 and CHANGED 32. Use 1 for pidfd. |
| 3 | Accept with optional sockaddr at data and u32 length pointer in aux. Returns a nonblocking CLOEXEC peer. |
| 4 | Connect to data with length len. In-progress connects complete through SO_ERROR. |
| 5, 11 | One recv or send with buffer data and capacity or size len. Zero is a valid datagram. |
| 6 | Stream send. Advances only by the accepted prefix and yields after each quantum. |
| 7, 8 | Receive or send up to len Linux mmsghdrs. Returns message count. For 7, aux may select MSG_ERRQUEUE (8192). |
| 9 | Read data up to len bytes. Use 8 for eventfd or a multiple of 128 for signalfd. |

`tcp_info(fd,p)` fills 248 bytes. The returned kernel prefix occupies up to
232 bytes. The u32 length, saturated byte cwnd and byte ssthresh follow at
232, 236 and 240. Only decode the returned prefix with `tcp_info.linux`.
`udp(fd,ipv6,gro,scratch)` enables TOS reception, path-MTU probing and
optional coalescing. `control(msg,p,ipv6,tos,segment)` uses 48 bytes for
outbound controls. `metadata(msg,capacity,out)` rejects truncated controls
and writes six words. The first is a presence mask for ECN (1), GRO segment
size (2), software ns (4), hardware ns (8) and TX stage with sequence (16).
The next five hold these values in that order. The sequence is the upper u32.

### Ring submissions

Use `issue(r,token,opcode,fd,addr,len,off,arg)` for the following operations.
Zero unused fields. Leave the first 176 bytes of the driver, including the
ring fd at 120, under the driver's exclusive control.

| Opcode | Contract |
| --- | --- |
| 0, 3, 19 | Nop, Fsync, Close. Close refuses another live use of the descriptor. |
| 2, 5, 22, 23 | Writev, WriteFixed, Read, Write. File position in off. Writev uses iovec count in len. For WriteFixed use arg as index into `register(r,iovecs,count)`. Unregister with zero pointer and count after quiescence. |
| 21, 28 | Statx uses a pinned leaf, mask in len, output in off and NOFOLLOW. OpenAt2 needs a pinned path, len 24, open_how pointer in off, CLOEXEC and the host's beneath resolution. |
| 35, 36, 37 | RenameAt uses old leaf in addr, destination directory in len and new leaf in off with NOREPLACE. UnlinkAt takes AT_REMOVEDIR or zero in arg. MkDirAt takes mode in len. |
| 26, 47 | Send and SendZc. The result is a single accepted prefix. SendZc holds the slot through any notification and retries pin refusal once by copy. |
| 27 | RecvMulti uses group zero. Call `pool(r,ring,data,count,stride,loans)` once with page-aligned ring storage of count × 16 bytes, count × stride payload bytes and count loan bytes. Count is a power of two up to 32768. Retain all three until destroy. For each BUFFER result call `give(r,flags >> 16)` once after consuming data. MORE keeps the token live. Exhaustion parks the receiver until space returns. |
| 40 | MsgRingData uses the destination ring fd, payload in len and destination token in off. Incoming tokens retain bit 62. |
| 6, 7, 14 | PollAdd, PollRemove and AsyncCancel are managed by submit, cancel and stop. |

## Source coverage and remaining integration

| Area | Source and scope |
| --- | --- |
| Driver | [Turns and completion accounting](native/driver.hirsel) cover terminal, multishot and notification CQEs. IDs address slots directly, and tokens and descriptors are hashed. Scheduler slot publication, descriptor handoff and runtime diagnostics remain. |
| Readiness | The [selector](native/selector.hirsel) sizes the backend and dispatches bounded batches. Each epoll registration carries the ID of a live waiter, so events left from an earlier use of a descriptor number are ignored. [Timers](native/timers.hirsel) use the host epoll API. Configuration binding and PTY ownership remain with callers. |
| Shared sockets | [Waiter policy](shared.hirsel) and [native queues](native/shared.hirsel) coalesce readiness, defer removal during borrows and track credit. Cross-place group routing and scheduler migration remain. |
| TCP | [Socket operations](native/socket.hirsel), [control messages](native/control.hirsel) and [TCP info](tcp_info.hirsel) cover connection setup, readiness sends, cancellation, metadata and normalization. Buffer tuning, socket handover and per-send timestamp selection remain. |
| UDP | [Window and segment policy](udp.hirsel) bounds batches. The socket and control modules handle GRO, GSO, ECN and committed prefixes. Per-member storage, group demultiplexing, timestamp queues and delivery statistics remain. |
| Transmission | [Transmit policy](transmit.hirsel) accounts for suffixes, credit, notification lifetime and held payloads. OS socket memory accounting and sparse buffer caching remain. |
| Ring | [Ring setup](native/ring.hirsel) uses host mappings and probes opcodes. [File operations](native/file.hirsel) queue registered writes. [Receive](native/receive.hirsel) owns buffer loans and the starvation queue. The driver detects dropped work. Separate issuer mailboxes and recovery after dropped CQEs remain. |
| Darwin | [Control](darwin/control.hirsel) reads TCP connection information and ECN. [Kqueue](darwin/kqueue.hirsel) handles registration, fanout, wake, timer, signal and child events. See the [Darwin ABI](../README.md#darwin-arm64). |

The launcher and provider bind TLS settings. Library receiver transfer
and integration with scheduler, grant and replay consumers remain.
