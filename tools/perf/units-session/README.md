# Units A1 loopback diagnostic

`units-session PORT RATE` runs one open-loop load point against the real session and tool server. RATE is offered turns per second. PORT and PORT + 1 must be free on loopback. Use a fresh directory per point on the filesystem you want to measure. The eight synced partition logs are part of the workload.

## Build on Linux

Set `U` to the absolute path of `hirsel-public-benchmarks/bench/units` and `R` to a new absolute scratch directory. Start in this workspace. The commands read the benchmark checkout without writing to it.

```sh
set -eu
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel" HIRSEL="$HOME/.cache/hirsel/self-host/hirsel"
"$HIRSEL" test . --all --exact local/units_session@1/main/arrivals_survive_reordering_loss_and_deadlines
mkdir -p "$R/bin" "$R/api/toolsrv" "$R/gen"
"$HIRSEL" build . --release --grant Exec=host -o "$R/bin/units-session"
cp trace.hirsel client.hirsel "$R/gen/"
cp loadgen.hdata "$R/gen/hirsel.hdata"
awk '/^type TurnSpec |^fn connect_client\(/ { emit = 1 }
     /^fn read_epoch\(|^fn sat_sub\(/ { emit = 0 }
     emit' "$U/loadgen/main.hirsel" > "$R/gen/inputs.hirsel"
cp "$U"/hirsel.hdata "$U"/hirsel.lock "$R/api/"
cp "$U"/toolsrv/hirsel.hdata "$U"/toolsrv/hirsel.lock "$R/api/toolsrv/"
for file in session_u.hirsel toolsrv/main.hirsel; do
    sed 's/task\.spawn_unit(/task.try_spawn_unit(/g' "$U/$file" > "$R/api/$file"
done
(cd "$R/api" && "$HIRSEL" build . --release --dir . --grant Tasks --grant Clock \
    --grant Stderr --grant Args --grant 'Net=Listen 127.0.0.1/32 1-65535;Connect 127.0.0.1/32 1-65535' \
    -o "$R/bin/session")
(cd "$R/api/toolsrv" && "$HIRSEL" build . --release --set build.root_limit=1073741824 \
    --approve sha256:b6f7a42914cfac767e05f68322866bca7e5387ae39f3da2dfbeaf7902d4f0812 \
    -o "$R/bin/toolsrv")
(cd "$R/gen" && "$HIRSEL" build . --release \
    --approve sha256:55023624d7eff14a7f12cecb4e020862a7766b3e52178b88384578f7179b0e8b \
    -o "$R/bin/loadgen")
for rate in 250 1000 2500 5000; do
    mkdir "$R/$rate"
    ln "$R"/bin/* "$R/$rate/"
    (cd "$R/$rate" && ./units-session "$((30287+rate))" "$rate" >summary.json 2>stderr.log)
done
```

The benchmark at `57a82b1869940dc169b831fba3b0cb85497ac95d` unwraps a fallible `task.spawn_unit`. The rolling kit names that operation `task.try_spawn_unit`. Only the generated server build inputs receive this spelling change. The tool server reserves 960 MiB across its workers. The two approval digests cover the tool server's loopback listener and the generator's loopback connections.

The stock load generator has no standalone manifest. Its entry point uses a foreign dispatcher and exports aggregates and selected slow turns. The build takes its turn construction, digest table, connection and ready handshake functions verbatim. [client.hirsel](client.hirsel) supplies the Hirsel scheduler and retains all offers and replies. No peer binary or performance ratio is included.

## Read the measurements

For two seconds of intended arrivals, the client uses the uniform-session SplitMix64 Poisson schedule with seed 1, 16 sessions, no burst, churn or shared calls and one to three serial tool calls per turn. It fixes the entire schedule before starting the clock. Each connection waits only for its own next arrival and previous reply. The session runs with one owner per connection, eight committers and timed 400 µs batches. The two tool workers hold each call for 1,000 µs in precise mode.

In `a1/trace.json`, the index in `offers` is the turn ID. Join `replies` by ID, never by position. The JSON uses decimal strings for unsigned 64-bit values. Timestamps are monotonic nanoseconds in the generator process. Each offer carries its session, intended arrival, call count and independently computed digest. Replies include the outstanding request ID, wire ID, digest, measured total hold, send start and full-reply completion.

- `intended_p99_ns` measures completion minus intended arrival. Only this p99 is tested against 5 ms.
- `queue_p99_ns` measures send start minus intended arrival, including scheduler delay and waiting for earlier turns.
- `service_p99_ns` measures completion minus send start, including loopback, tool holds, hashing and sync. The two component percentiles need not add to the total percentile.
- `in_window` counts verified replies before the end. The nearest-rank percentiles include drained replies. The deadline is one second after the offer window.

The program prints a summary only after the generator and session exit zero and the long-running tool server is stopped and reaped with SIGTERM. Invalid observations produce a nonzero exit. They include missing, duplicate, wrong or late replies, timeouts, I/O errors, impossible timestamps, a total hold outside the requested minimum and observed service time, or extra bytes before EOF after closing the write half. A valid trial can still miss the latency target. Check `meets_target` separately. These short single-host points are diagnostic and do not establish an offered ceiling.
