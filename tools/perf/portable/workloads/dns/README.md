# DNS server

Measures an authoritative server for one name with an A, an AAAA and a TXT record, over UDP and TCP.
The Hirsel server decodes and encodes with `hirsel.ai/dns` and has a task for each transport. The C
server in `peer.c` has its own codec, and takes up to 64 datagrams with one `recvmmsg` and answers
them with one `sendmmsg`.

Run `bash hirsel-perf/run --rows dns` in a Linux x86-64 bundle with GCC and GNU Make. [Network
workloads](../../netload/README.md) says how the server is started and what is counted.

Sixteen clients each keep one query under way in `udp-1` and eight in `udp-8`. A unit is one query.
The Hirsel decoder builds a whole message with owned names and records, and the encoder compresses
names again. The C codec works in place on the packet and knows only what this zone needs. Much of the
gap in instructions is that difference, and allocation is its largest part.

## Oracle

Each reply is compared byte for byte with one of four written out from RFC 1035 and RFC 3596, one of
them a name that does not exist. Before the clock starts, the same queries go over TCP one
byte at a time.
