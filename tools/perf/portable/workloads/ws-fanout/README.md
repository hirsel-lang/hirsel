# WebSocket fan-out

Measures a hub that sends each message from one publisher to every subscriber. The Hirsel hub uses
`std.websocket`. The C hub in `peer.c` has its own handshake and framing and writes to one subscriber
after the other.

Run `bash hirsel-perf/run --rows ws-fanout` in a Linux x86-64 bundle with GCC and GNU Make. [Network
workloads](../../netload/README.md) says how the server is started and what is counted.

Messages hold 128 bytes, and there are 50 subscribers in `fanout-50` and 500 in `fanout-500`. A unit is
one message to one subscriber. Each takes one `send`, so nearly all of `server_ns` is the kernel's.
The rows stop at 500 because a server is started with a limit of 1,024 open files.

## Oracle

The handshake uses the key and the answer from RFC 6455, section 1.3. Each subscriber compares every
frame it receives with the bytes that were published. Before the clock starts, a message in
three fragments around a ping is sent one byte at a time. A closing handshake with every client
follows after it stops.
