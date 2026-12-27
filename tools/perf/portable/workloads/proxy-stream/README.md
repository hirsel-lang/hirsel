# Streaming reverse proxy

Measures an HTTP/1.1 proxy that passes on bodies while they arrive. The Hirsel proxy joins
`std.http` to `std.http_client`. The peer is `peer.c`, one thread around epoll, so that a machine
needs no nginx.

Run `bash hirsel-perf/run --rows proxy-stream` in a Linux x86-64 bundle with GCC and GNU Make. [Network
workloads](../../netload/README.md) says how the server is started and what is counted.

Sixty-four clients fetch bodies of 64 KiB in `stream-64k` and of 1 MiB in `stream-1m`. A unit is one
response. Both proxies keep up to 64 idle connections to the origin, which runs inside the load
program and sends chunks of 16 KiB.

The C proxy reads a chunked body only as far as it must to find its end, and sends on the bytes it
received. The Hirsel proxy takes the chunks apart, hands the body over and frames it again.

## Oracle

Every body is compared with the origin's. A first request shows that the proxy streams: its origin
holds back the second chunk until the client has the start of the first. Fields that hold for one
connection must not pass in either direction, and the clients count the connections the origin saw.
