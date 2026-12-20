# WebSocket protocol fixtures

The `wire` member of the `core/programs` workspace contains native TCP
loopback laws and the echo, admission and migration executables. The laws
bind `127.0.0.1:0` and exchange real WebSocket frames using an independent
byte-level peer. Run them with a toolchain matching the checkout.

```sh
hirsel test core/programs/wire --libraries core -j 2 --all --filter loopback_ \
  --package-store core/vendor --frozen --grant Tasks --grant Clock --grant Net --grant Random
hirsel test tools/tests/wire-finish --all --filter wire_finish_ --frozen -j 2 \
  --backend direct --grant Tasks --grant Clock --grant Net --test-timeout 10
python3 tools/tests/wire_build.py \
  --compiler <hirsel> --backend direct --output /tmp/wire-fixtures
python3 tools/tests/wire_autobahn.py \
  --echo /tmp/wire-fixtures/main-direct --reports /tmp/wire-autobahn
```

The laws check two simultaneous listeners, the exact upgrade response, Bearer
credentials, fresh client challenges, masking, frame order and expiry. The blocked-write
law raises the frame limit to 8 MiB for one Batch that exceeds the TCP send
window. It waits for server completion before reading, then checks the exact
partial prefix through EOF.

The echo endpoint accepts text and binary at `/hirsel`. Its protocol-suite
configuration sets max_frame to 16 MiB and the reader reservation to 96 MiB.
The runner's wsock.defaults remains 256 KiB. The endpoint has a one-item notice
channel and joins its reader and close timer before accepting the next session.
It releases pending admission at protocol upgrade because it has no runner Hello.

Linux CI runs `python3 tools/tests/wire_autobahn.py --compiler "$HIRSEL_BIN"`
to build the Direct release echo and run the pinned independent Autobahn
fuzzingclient in Docker, sections 1-7 and 9.
The client offers the `hirsel.17` subprotocol the wsock server requires. Every
case's behavior and close verdicts must be OK or INFORMATIONAL, and every case
pattern must produce verdicts. The UTF-8 section is split into bounded
invocations; `--reports <dir> --resume` keeps completed groups. Compression
sections are excluded.
The `--compiler` run uses `sudo -n nsenter` to run the echo inside a private
Docker network namespace. The manual `--echo` command above uses host networking.

The test service in `session.hirsel` runs the runner Frame codec and
`runner.dispatch` on the same socket loop as the echo. Its responses are
deterministic Batches, Resets and service refusals. The independent peer
checks the bytes, including the 256 KiB boundary. The separate admission
fixture exercises the full runner listener, Store, owner faults and CLI.

W3c's `admission.hirsel` starts the shared ingress policy and real store head.
Build with `wire_build.py --admission-only` and run `wire_admission.py --server
<output>/admission-direct`. It uses a 1.5 GiB logical root
inside the unchanged 2 GiB process ceiling, covering the 32-session admission
law's reservations. The hand-written codec derives identities from PROG-9 and
fingerprints from SEM-10 schema bytes; store versions and reply sizes are fixed
by the spec. `--case` selects individual laws.

For the migration fixture, build with `wire_build.py --migration-only`, then
run `wire_admission.py --case cli_dry_run_conflict --compiler <hirsel> --server
<output>/migration-direct`. The harness seeds the directory and pins the supplied
CLI. The native `tools/tests/wire-migration` gate requires `store rehearse` and
`store snapshot`, compares the seeded files byte for byte after each phase,
and checks the plan and the rejection of a foreign format word. Its report
laws run independently with `hirsel test tools/tests/wire-migration --all
--filter migration_ --frozen`.
