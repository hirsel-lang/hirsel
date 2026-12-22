# Wicket

Wicket carries one-way streams and small calls over one reliable, ordered byte
connection. It is a research driver for the [mixed traffic cases](../mixed/README.md),
not a transport that any product uses.

```sh
hirsel build tools/perf/portable/wicket --release -o wicket
./wicket --scenario "$PWD/tools/perf/portable/mixed/scenario.json" --case calls --trace "$PWD/trace.json"
```

A `virtual` case runs both ends on a simulated clock and link. Any other case
runs them over a TCP socket. Both use the same `wicket.hirsel`, which does no I/O.

## Protocol

Every frame starts with 16 bytes: kind, flags, two reserved bytes, the
connection's epoch, an id and the length of the body. The length is checked
against the limits before anything is allocated for it.

| Rule | Effect |
|---|---|
| Each end states its limits in its first frame | Budget, streams, calls, and the largest request and reply |
| Ids count up by one | An old, repeated or skipped id is refused, and a reused slot has a new id |
| A grant is a total, not an increment | A late or repeated grant adds nothing |
| A slot is free only when both ends have retired it | Bytes still on their way keep their credit until then |
| Every call slot is paid for up front, request and reply | A stalled stream cannot stop a call |

## Budget

An eighth of the budget, at most 1 MiB for each stream slot, is promised to the
slots however idle they are. The calls are paid for next. The rest is a pool lent
to streams that are being read:

- The pool is shared evenly between principals, then between a principal's streams.
- A stream's share follows what its reader takes in a round trip.
- A stream may borrow at most seven eighths of what the others leave. A stream
  that took the pool and then stalled cannot give it back, so this is what lets a
  later stream grow beside it.

`WicketCredit.lean` in `proofs/runner` proves that the promises never exceed the
budget. `WicketClose.tla` checks how slots close and are reused.

## Sending

Calls, replies and grants go first. Streams take turns of one 16 KiB frame, by
principal and then by stream. A call may name a stream that its answer waits for.
That stream then goes ahead of other bulk for up to 256 KiB, charged to the
call's principal.

Two limits keep a call from waiting in the socket:

- `TCP_NOTSENT_LOWAT` lets at most 32 KiB wait there to be sent.
- Once the kernel's send buffer has stopped growing, streams leave its last
  sixteenth free. On a long path one window otherwise fills the buffer, and a
  call waits most of a round trip before it can even be written.

## Results

Measured on 2026-12-22 on two i9-13900 hosts, each under an exclusive lease,
with one fast core per driver and an emulated path in its own network namespace.
Each case ran two or three times per host, side by side with the others. Rates
are MB/s in the last phase and latencies are the p99 of the calls in that phase,
as the range over all runs. Both hosts still had load from earlier work when
their window began.

| Case | Wicket | Two sockets | HTTP/2 | Yamux | Iroh |
|---|---|---|---|---|---|
| `calls`, 150 ms and 1 Gbit/s | 24–25, 151–156 ms | 25, 151–155 ms | 0.4, 156 ms | 1.7–1.8, 152–155 ms | 12–16, 157–269 ms |
| `prolific`, 150 ms and 1 Gbit/s | 24, 153–191 ms | 25, 151–153 ms | 1.4, 305–307 ms | 20, 330–443 ms | 14–16, 0.9–1.7 s |
| Held out, 100 ms and 400 Mbit/s | 59–66, 124–160 ms | 58–65, 137–170 ms | 2.0, most calls missing | 7.8, 101–103 ms | 29–32, 391–461 ms |

- Two sockets carry the calls on one connection and the streams on another, with
  the same total budget. Wicket matches them once the path is warm. While the
  congestion window still grows, its calls have a p99 of 280–291 ms against
  155–160 ms. With both directions loaded it has 245–252 ms against 155 ms. Two
  sockets stay the better choice where a second one is free.
- Leaving a sixteenth of the send buffer free took the p99 of calls beside a
  stream from about 285 ms to 151–160 ms and raised the stream from 18.5 to
  24.4 MB/s.
- Shortest stream first, fixed priority, fair turns and fair turns with donation
  were compared. They were alike until each call had to wait for a 64 KiB stream.
  Donation then had a p99 of 302–304 ms, fair turns 416–427 ms, shortest first
  386–406 ms and fixed priority 397–411 ms. Only donation is kept.
- HTTP/2 is [`mixed-h2`](../../mixed-h2/README.md) through Runner at `7bc19403b4`,
  run later, twice, on one of the hosts. Runner fixes its windows at 64 KiB a
  stream and 256 KiB a connection, so its rates belong to that budget and not to
  the case's. On the held-out case one run answered 1 of 1000 calls in the burst
  and 275 of 750 after it, and the other ended when Runner refused a stream.
- None of the four runs of the Iroh driver at 60 ms gave a usable trace: three
  reported calls past their deadline as answered, and one ended with an unknown
  stream.
