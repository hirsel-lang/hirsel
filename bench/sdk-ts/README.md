# Node SDK loopback

From a Buck2-prepared checkout with Node 25.2.1 on PATH, run
`python3 bench/sdk-ts/run.py`. Add `--profile-dir <dir>` for a separate
CPU-profiled run of each workload.

The release CLI emits the SDK for the packed consumer fixture. Each Node
process opens one client with MemoryStorage and calls the generated compute
or recovered transact binding. A scripted Wire peer grants credit and sends
the fixture's native reply bytes. The client checks every decoded reply.
The transact calls share the SDK's default ordered queue.

Each round warms up for 4,096 calls and measures 16,384 calls with 32 callers.
CPU includes user and system time on all process threads, including the peer.
Allocated bytes come from V8's cumulative JS heap allocation counter. GC
counts and durations come from Node performance entries. The throughput
ceiling includes the peer and excludes network and backend work. The runner
prints three independent rounds and their medians for each workload.

## Real WebSocket

Prepare the keynote2 Place and client workload with the hirsel-benchmarks
store-bench build recipe (revision `0dd02ac`). Use the SDK under test to run
`hirsel sdk ts "$STORE_BENCH_BUILD/bin/hirsel-keynote2" -o "$STORE_BENCH_BUILD/keynote2-sdk/main"`.
Use a dedicated STORE_BENCH_DATA directory matching the Place's directory grant.
On the measurement host, run

    python3 bench/sdk-ts/websocket.py /path/to/store-bench/tools/keynote2_diag.py --out /path/to/results

The keynote2 driver starts a fresh Place each round. Its 32 clients in one Node
process call `null_transfer` with matched MemoryStorage, first with one call and
then with 40 calls outstanding per client. Each cell warms up for 10 seconds
and measures for 60. The script prints median client CPU and throughput over
three rounds and keeps the original per-cell results.
