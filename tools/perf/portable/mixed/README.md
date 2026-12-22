# Mixed traffic on one connection

Several streams share one connection while their readers speed up, slow down,
stop and leave. [`scenario.json`](scenario.json) defines every case. A driver
runs one case over its own transport and writes a trace. The trace states what
happened, and the results are computed from it in one place, so every transport
is measured the same way.

The first case follows [MetalBear's rammux
experiment](https://metalbear.com/blog/rammux/), and the questions it asks come
from its [transit
rules](https://github.com/Razz4780/rammux/blob/13e538f3bd69aa2db87fa3dbd6d3789f03c81a04/TRANSIT_CONTROL.md).
Nothing here uses their code. The results in that post belong to its own
programs, limits and machines, and are not a baseline for these.

## Cases

| Case | Question |
|---|---|
| `budget` | Five 10 s phases under a 16 MiB receive budget: A alone, B joins, A is read at 100 Mbit/s, A is not read, A closes |
| `defaults` | The same phases at the transport's own limits |
| `slow-resume`, `reset` | A is read again at 100 Mbit/s, or its sender resets it, instead of closing |
| `budget-down` | The same phases with the server sending |
| `admit-32`, `admit-128` | The same budget divided among more admitted streams |
| `calls`, `calls-defaults` | 100 small calls a second beside the phases |
| `blocked` | A is not read until all of B has arrived |
| `latecomers` | Streams that join a busy connection |
| `bidirectional` | Both peers sending |
| `idle` | One busy stream among 64 idle ones |
| `prolific` | One stream against 64 from one opener |
| `callers`, `callers-defaults` | Three callers with a stream each and one of small calls, against a caller with 64 streams, then a newcomer |
| `virtual-*` | Short schedules for a simulated clock and link |

A `real` case runs on a real clock and network, a `virtual` one on a simulated
clock and link. The two are never compared.

## Result classes

A row's name starts with its class: `CLASS/DRIVER/CASE`. `classes` in the
scenario file says what each class verifies. Compare rows only within one class,
because the classes do different work and time different intervals. A difference
between two of them is not the cost of a layer.

| Class | Rows |
|---|---|
| `mixed` | The cases below on the link they name |
| `lab-mixed` | The same traffic on one live connection under a network lab impairment |
| `lab-baseline` | The upstream lab's own connection and ping outcomes under that impairment |
| `stock-iroh`, `stock-noq` | Unmodified upstream bulk programs, for an iroh endpoint and for its QUIC layer alone |
| `checked-bulk` | One-way bulk transfers whose bytes are all checked |
| `swapped-peer` | Transfers between two implementations, in both roles |

A `stock-*` row shows neither payload integrity nor interoperability, whatever
its throughput. Only `mixed` and `lab-mixed` runs write the trace described here.

## Running a case

```sh
DRIVER --scenario scenario.json --case budget --trace trace.json [--server-address 127.0.0.2]
```

`--server-address` is where the server binds and what the client connects to. A
driver that runs both peers in one process needs it to use an emulated path.

Exit 0 means the trace is complete. Exit 3 means the case does not apply
to this transport, as with packet loss on a carrier that has no packets. Any
other status is a failure. Both print the reason on stderr. A case that does not
apply is reported as that, never as a pass. A driver never changes a case. Drivers outside this
repository read this file at a named commit and put its SHA-256 in the trace.

### Fields

- Time zero is when both peers have finished the handshake and agreed to start.
  Each peer follows the actions on its own clock from there.
- `link` is the path the case needs. `up` is client to server. `rtt_ms` is the
  whole round trip. `credit_delay_ms` is added to flow control messages.
- `receive_budget_bytes` bounds the payload one receiver may be made to hold on
  the connection: every guaranteed stream window for `admitted_streams` plus
  every shared pool. Both are `null` when the transport's own limits apply. A
  transport whose protocol fixes another bound runs the case with the nearest one
  it can keep and records that.
- A driver for a simulated link may pace bytes below its transport to give the
  link its rate, and hold flow control messages back to delay them. Replies are
  not held with them, and neither hook belongs in the transport itself.
- An action runs at `at_ms`, or once the receiver has consumed the last byte of
  the stream named by `after`. Actions with the same time run in file order.
- The streams of one `open` belong to one caller, and the calls to another. A transport
  that shares by caller learns it from that and nothing else.
- `phases` name the intervals that are reported.
- At the end of the last phase every sender finishes its open streams cleanly
  and every reader reads at full rate. All of it must arrive within `tail_ms`.

| Action | Side | Effect |
|---|---|---|
| `open` | `sender` | Opens `count` streams and sends on each at full rate. `bytes` ends the stream cleanly after that many. With `hold` it stays open and silent until the end. The client opens a stream on which the server sends if the protocol needs that |
| `drain` | receiver | Reads at most `bps` payload bits a second, `null` for full rate, 0 for not at all. A stream starts at full rate |
| `close` | both | The sender finishes cleanly, and the reader leaves and discards what it has not read |
| `stop` | receiver | Abandons the stream, as with a QUIC STOP_SENDING, or a reset by the receiver where the protocol has only that |
| `reset` | sender | Resets the stream |

With `count` 1 the stream has the name given. Otherwise the names are `P0`, `P1`
and so on. Streams are numbered from 0 in the order the file opens them.

Byte `i` of stream `k` is `(13 i + 31 k + 19) mod 251`. The receiver checks every
byte it consumes. Headers a driver adds to tell its streams apart are not payload
and are not counted.

### Calls

Call `n` is due at `from_ms` plus `n` periods, whether or not earlier ones have
finished, until `to_ms`. Each one opens a stream on the same connection, sends
its request with the end of the stream and reads the reply to its end. Request
`n` uses the bytes of stream `n`, its reply those of stream `n + 128`. The
timeout runs from the due time. A call that could not be sent before its timeout
is `missed`.

## The path

[`../link`](../link/main.hirsel) measures a path over TCP before a run and prints
the four fields of `link`. Build it once, start `serve` at the server's address,
then `probe` from the client:

```sh
hirsel build tools/perf/portable/link --release --grant Args --grant Stdout --grant Stderr \
  --grant Tasks --grant Clock \
  --grant 'Net=Listen 0.0.0.0/0 1-65535;Connect 0.0.0.0/0 1-65535' -o link
./link serve 127.0.0.2:47811 &
./link probe 127.0.0.2:47811 > link.json
```

It takes about 20 s, and `serve` returns after one probe. It counts payload, so a
1 Gbit/s link reads as about 956 Mbit/s.

A private network namespace emulates the 150 ms, 1 Gbit/s path on one machine.
Traffic to 127.0.0.2 is the way up and traffic to 127.0.0.1 the way down. In a
root shell from `sudo unshare -n`, whose settings vanish with it:

```sh
ip link set lo mtu 1500 up
ethtool -K lo tso off gso off gro off
tc qdisc add dev lo root handle 1: prio bands 3
tc qdisc add dev lo parent 1:1 handle 11: netem delay 75ms rate 1gbit limit 200000
tc qdisc add dev lo parent 1:2 handle 12: netem delay 75ms rate 1gbit limit 200000
tc filter add dev lo parent 1: protocol ip u32 match ip dst 127.0.0.2/32 flowid 1:1
tc filter add dev lo parent 1: protocol ip u32 match ip dst 127.0.0.1/32 flowid 1:2
```

Run the probe and the driver there as an ordinary user, and name the medium
`emulated-wan`. The queues are deep enough that they drop nothing. `tc -s qdisc
show dev lo` shows whether that held.

## The trace

One JSON object. Times are whole microseconds from time zero, and sizes are
payload bytes unless said otherwise. A driver that did not measure an optional
value writes `null`. It never writes an estimate or a zero in its place.

| Field | Content |
|---|---|
| `schema` | `hirsel.perf.mixed.trace/1` |
| `scenario_sha256`, `case` | The file and case that ran |
| `class` | `mixed` or `lab-mixed` |
| `impairment` | The lab condition and its seed for `lab-mixed`, `null` for `mixed` |
| `driver`, `revision` | The transport's name and the commit of the measured code |
| `clock` | `real` or `virtual` |
| `same_clock` | Whether both peers' times come from one clock |
| `route` | `kind`: `direct` or `relay`. `carrier_ordered`: whether what carries the connection delivers in order, as TCP does. `medium`: `loopback`, `lan`, `emulated-wan`, `remote` or `simulated` |
| `link` | `rtt_us`, `up_bps` and `down_bps` as measured on this path before time zero, and `method`. Optional, because the judge can be given it separately |
| `receive_budget_bytes` | The bound the receiver really had, `null` if nothing bounded it or the case has none. A run whose bound is not its case's is the row `CLASS/DRIVER/CASE@BYTES` and is not compared with the others |
| `limits` | `stream_window`, `connection_window` and `max_streams` in force after negotiation, as seen by the sender. Optional |
| `end_us` | When the last stream finished |
| `actions` | For each action in file order, the time it took effect |
| `streams` | One entry for each stream in number order |
| `calls` | One entry for each call that was due, or `[]` |
| `credit` | `updates`, `bytes`, `packets` and `small_packets` over the run. A small packet carries at most 100 bytes above its transport header. Optional |
| `buffers` | Peaks for each peer. Optional |
| `cpu_us` | User and system time of `client` and `server` from time zero to `end_us`. Optional |
| `lost_events` | Events the driver's own recording dropped |

Each stream:

| Field | Content |
|---|---|
| `name`, `sender` | As in the scenario |
| `connection` | `[client, server]`: the connection's identity as each peer reports it. Equal on every stream and call of one run |
| `opened_us`, `ended_us` | On the receiver's clock |
| `end` | `finished`, `closed`, `stopped` or `reset` |
| `sent` | Bytes the transport accepted from the sender |
| `received`, `consumed`, `discarded` | Bytes that reached the receiving peer, that its application read, and that it dropped unread. `received` and `discarded` may be `null` on a stream that did not finish |
| `bad` | Consumed bytes with the wrong value |
| `consumed_bins` | Bytes consumed in each bin of `bin_ms` (`virtual_bin_ms` on a virtual clock) from time zero |
| `sent_bins` | The same for `sent`, on the sender's clock. Optional |
| `held_bins` | Most bytes received and not consumed during each bin. Optional |
| `blocked_us` | Time the sender had data and could not send, by cause: `stream_window`, `connection_window`, `congestion`, `socket`, `scheduler`. Optional, as is each cause |

Bins after the last nonzero one may be left out.

Each call is `[due, sent, done, outcome, client, server]`. `sent` and `done` are
`null` if they never happened. The outcome is `ok`, `timeout`, `refused`,
`missed`, `reset` or `mismatch`, and the last two are its connection's identity.
The server's is `""` for a `timeout` that never reached it.
`done` is when the last reply byte was checked.

`buffers` holds `client` and `server`, each with `reserved` (receive credit
promised), `held` (payload received and not consumed), `metadata`, `send_queue`,
`kernel_send`, `kernel_receive`, `application` and `rss`. A bound on held payload
says nothing about `rss`.

A transport's acknowledgement means that bytes reached the peer's transport. Only
`consumed` means that the application read them.

## What makes a run invalid

- A stream, action, call or phase that is missing, or an action more than 250 ms
  from its time. On a virtual clock it must run exactly on time.
- A stream without a byte count that finished before the last phase ended. A run
  whose streams all had one may end early.
- Streams or calls on more than one connection.
- A wrong byte. A finished stream whose `sent`, `received` and `consumed` differ.
  Any stream where `received` is known and is not `consumed` plus `discarded`, or
  where either exceeds `sent`, or whose bins do not add up.
- A reader that consumed more than its rate allows, or anything while stopped.
- `held` or `reserved` above the receive budget the run recorded.
- Calls in a case where none overlapped bulk traffic.
- A real `mixed` run whose measured link is missing, or more than 10% from the
  case.
  `loopback` runs check a driver and are never results.
- Recording that lost events.

Slow, starved or timed-out traffic is a result, not an invalid run. So is a caller whose
streams were all admitted only after the last phase.

## Judging a trace

```sh
hirsel run tools/perf/portable/mixed -- judge /abs/scenario.json /abs/trace.json [/abs/link.json]
```

It prints one JSON object, or refuses the trace with the reason and exits 1.
`link.json` holds the four fields of `link` when the driver did not measure them.

| Field | Meaning |
|---|---|
| `bytes_per_s` | Consumed bytes over the whole phase |
| `callers` | `bytes_per_s` of each `open` in the phase |
| `least_share_permille` | The least that a caller with nothing in the case to limit it got, in thousandths of an equal share among those callers. `null` with fewer than two |
| `starved_us`, `longest_starved_us` | Bins in which the reader wanted bytes all along and got none, in all and in a row |
| `peak_outstanding_bytes` | Most bytes sent and not consumed at the end of a bin. Known only when both peers share a clock and `sent_bins` was recorded |
| `ramp_us` | From a late stream's opening until it is read, over one round trip, at half its equal share of the link |
| `recovered_us` | From an action that slows or ends a stream until the streams still read at full rate reach nine tenths of `undisturbed_bytes_per_s`, before the next action. `null` if they did not |
| `undisturbed_bytes_per_s` | The rate over the second half of the first phase |
| `unsent` | What was left of a stream's byte count when the last phase ended. `null` without one |
| `unread` | Bytes sent that the application never read |
| `p50_us` to `worst_us` | Time from when a call was due to its checked reply. A call that did not finish ranks slower than every one that did, so a percentile that falls on one is `null`, as is one with no slower call to bound it |
| `cpu_us_per_mib` | CPU time of both peers for each MiB consumed |

A measurement that was not made is `null` here too.
