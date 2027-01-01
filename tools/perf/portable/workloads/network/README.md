# Loopback Place and wire requests

Run `bash hirsel-perf/run --rows app --rows network` to exercise both paths
through the same [server and client](../../../../../tools/self-hosting/place-client/load.hirsel).
Both fetch the application catalog and open an authenticated WebSocket over
loopback TLS. The client offers 500 requests per second for five seconds.

* [`app/place`](../app/workload.json) calls `echo_payload` using the call window.
* [`network/wire`](workload.json) subscribes to `read_payload` for each request.

The client checks the request number and bytes of each 1,024-byte reply.
Latency starts when the request was due. The first second warms up the
connection, leaving 2,000 measured requests and 2,048,000 delivered bytes.
The runner checks both those counts and the 2,500 total sends and replies.

The [shared setup](Makefile) uses the source revision of the bundled toolchain.
With a checkout it builds the client and server in the setup directory. An
offline bundle needs both binaries in `kits/systems` and a matching
`source` entry in `kit.manifest`. Both paths require GNU Make.
