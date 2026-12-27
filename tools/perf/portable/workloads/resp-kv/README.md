# Key-value server

Measures a server for a subset of RESP, the Redis protocol: `PING`, `HELLO`, `SET`, `GET`, `MGET`
and `INCR`. In Hirsel one task owns the map. Each connection's task sends it the bytes it received over a
channel, and gets the replies back over another. The C server in `peer.c` does the same work in one
thread around epoll.

Run `bash hirsel-perf/run --rows resp-kv` in a Linux x86-64 bundle with GCC and GNU Make. [Network
workloads](../../netload/README.md) says how the server is started and what is counted.

Sixteen connections send batches of one command in `pipeline-1` and of 16 in `pipeline-16`. A unit is
one command. With one command to a batch, the row measures waking tasks and handing over buffers.
With 16, more of it is parsing, the map and allocation.

## Oracle

The load knows every reply in advance and compares each byte. Before the clock starts it sends a
command one byte at a time, values that hold NUL and CRLF, values from 0 to 16,384 bytes, and reads
one connection's writes from another.
