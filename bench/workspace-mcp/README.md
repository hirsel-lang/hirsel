# Registered workspace diagnostics over MCP

Run on Linux with a registered prefix containing the platform host and its
matching compiler workers. From a prepared checkout, assemble a disposable
prefix and run the benchmark with the build finished.

```sh
set -eu
prefix=$(mktemp -d)
install=$(.buck2/bin/buck2 build //:board-served-install --show-full-simple-output)
pair=$(dirname "$(.buck2/bin/buck2 build //:hirsel-compiler-pair --show-full-simple-output)")
cp -R "$install/." "$prefix/"
chmod -R u+w "$prefix"
cp "$pair/hirsel-worker" "$prefix/"
cp "$pair/libexec/hirsel/hirsel-read-source" "$prefix/libexec/hirsel/"
python3 -B bench/workspace-mcp/run.py "$prefix" --rounds 3
rm -r "$prefix"
```

The driver generates all inputs locally. A granted Place entry reads the
member files and content-addressed package bytes through its read-only
directory. All three members call every pin. The default is twelve pins.
Use `--pins 10` and `--pins 13` to compare adjacent sizes with the same
source generator. Each pin exports 240 functions and uses one of three
toolchain dependency sets. A single-member
control has no pins. Both open fresh snapshots with tests included and query
diagnostics. The entry checks the 20 s CPU, 20 s wall and 512 MiB compiler
grant. By default the client requires complete coverage for every member
and no diagnostics. Add `--test-error` to require one specific type mismatch
in a test source instead. Both modes reject dropped rows and missing members.

Each line measures one stdio MCP tools/call, including JSON encoding and
response parsing. The 10 s client timeout is explicit. Setup, manifest
discovery and MCP initialization happen before the control. For paired runs,
alternate prefixes with one round each. Compare the same call positions.

The client and Place measure durations on monotonic clocks. Their epochs
differ, so dispatch and delivery share an entry timestamp aligned to wall
time with 1 ms resolution. Dispatch includes argument encoding, connection,
authentication and entry dispatch. Limits
measures the compiler grant lookup. Acquire measures file reads and assembly.
Open includes snapshot serialization, host transfer, worker startup, checking
and snapshot return. Query includes the host diagnostics round trip. Delivery
includes entry assertions, result encoding and transport back to the reader.
Client and Place CPU are separate process clocks, excluding the worker.
The worker interval is a sample within open. The driver polls the Place's
worker every 2 ms and records its Linux VmHWM in KiB. Revision hashes
include compiler identity. The diagnostics digest covers only the returned
directories, coverage flags and diagnostic messages.
