# Network workloads

`resp-kv`, `ws-fanout`, `dns` and `proxy-stream` each measure a server against a C server under the
same C load program. This directory holds what they share: the package that starts the load from
Hirsel, the C helpers in `net.h`, and the `Makefile` that builds all three programs offline.

The server is the measured command. It listens on a free port of 127.0.0.1, starts the load with that
port, and stops when the load ends. The load dies with the server, so neither outlives a sample.

## What is counted

The server is pinned to one CPU. The load moves to the others, away from that CPU and the one that
shares its core. It counts total instructions and cycles, including kernel work, plus branch misses
and cache misses for its control group on the server's CPU, from the first measured request to the
last reply. A counter that shared its hardware with others fails the row, because its count is an
estimate. `server_ns` is how long the server ran there, in user space and in the kernel, without the
time it waited for the CPU. Both servers are counted this way.

The counters need a control group that holds nothing but the sample. A row that records `peak_memory`
gets one from the runner, so every row here records it. It includes the load's memory. Started by
hand from a login session, the load reports 0 for each counter, because that session's group also
holds the other programs of the login.

These servers spend most of their time in the kernel, where `hirsel prof` takes no samples. Their
profiles hold far fewer than the 2,000 samples the miner aims for, so read a function's share of such
a profile as a rough guide, and the counters as the measure.
