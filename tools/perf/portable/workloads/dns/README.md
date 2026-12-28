# DNS server

Measures an authoritative server for one name with an A, an AAAA and a TXT record, over UDP and TCP.
The Hirsel server uses [`hirsel.ai/dns`](https://github.com/hirsel-lang/dns/tree/f743c3ad00ae143aa7c26faf0d7e4fd542425b65)
and has a task for each transport. The C server in `peer.c` has its own codec, takes up to
64 datagrams with one `recvmmsg` and answers them with one `sendmmsg`.

Run `bash hirsel-perf/run --rows dns` in a Linux x86-64 bundle with GCC and GNU Make. [Network
workloads](../../netload/README.md) says how the server is started and what is counted.

Sixteen clients each keep one query under way in `udp-1` and eight in `udp-8`. A unit is one query.
The `tcp` row sends one query at a time over a persistent connection. The load sends all four
queries on that connection before starting the clock and then measures 4,096 exchanges.

Both tasks reuse their packet buffers and validate the entire request. The Hirsel server borrows
the question and selects a prepared answer section. It appends each reply to the UDP batch or
the TCP frame. The TCP reader keeps incomplete frames and processes pipelined queries in order.

## Oracle

Each reply is compared byte for byte with one of four written out from RFC 1035 and RFC 3596,
including a name that does not exist. Before timing any row, the same queries go over TCP one
byte at a time. Each measured query has one uncompressed lowercase question and no other records.

Outside this input set, the C peer lowercases echoed questions. Hirsel preserves their spelling
and compresses the answer owner against the echoed name. Both check the bounds of following
records. Hirsel also checks typed record data, OPT placement, count and version, and limits
pointers to earlier label boundaries or registered opaque data with at most 127 jumps per name.
C allows any backward target after the header and imposes no jump count limit.
