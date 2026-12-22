# Mixed traffic over HTTP/2

Runs the cases in [`../portable/mixed`](../portable/mixed/README.md) through
Runner's HTTP/2 front. Client and server share a process and one TCP connection.
Runner comes from the compiler's own packages, so the result describes the kit
that built the driver.

```sh
hirsel build tools/perf/mixed-h2 --release --package-store core/vendor -o mixed-h2
./mixed-h2 --scenario "$PWD/tools/perf/portable/mixed/scenario.json" --case virtual-asymmetric \
  --trace /tmp/trace.json --revision "$(git rev-parse HEAD)"
```

| Option | Value |
|---|---|
| `--scenario`, `--trace` | Absolute paths |
| `--case` | A name from the scenario |
| `--revision` | The commit of the kit that built the driver, since that holds the Runner it measures |
| `--server-address` | Where the server binds, 127.0.0.1 by default |
| `--medium` | What a real case runs over: `loopback` by default, or `emulated-wan` inside the network namespace from [The path](../portable/mixed/README.md#the-path) |

Exit 3 means the case does not apply. That covers `virtual-loss`, since TCP
hides losses from HTTP/2.

- Runner fixes its limits at 65,535 bytes a stream and 262,144 a connection.
  Upload cases record them in place of the budget they ask for, so their
  rows belong under `CASE@262144`. Run `defaults` and skip `budget`, which would
  repeat it.
- When the server sends, the client is the receiver and applies the case's
  budget itself.
- Runner admits at most 256 streams a connection. Calls that find none free
  before their timeout are `missed`.
- A virtual case holds WINDOW_UPDATE frames and paces bytes between the two
  peers. Runner has no part in either.
