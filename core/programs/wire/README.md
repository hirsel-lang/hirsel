# WebSocket protocol fixtures

The fixtures are the `core/programs` workspace member `wire` (`hirsel.hcfg`).
`wire_build.py` builds entries with `hirsel build core/programs/wire --libraries
core` from the current checkout, adding each entry’s grants and
a 256 MiB logical root for the echo fixtures. The finish laws use a loopback
peer in the test process and need no separately built fixture.

```sh
hirsel test tools/tests/wire-finish --all --filter wire_finish_ --frozen \
  --backend direct --grant Tasks --grant Clock --grant Net --test-timeout 10
python3 tools/tests/wire_build.py \
  --compiler <hirsel> --backend direct --output /tmp/wire-fixtures
python3 tools/tests/wire_wsock.py \
  --echo /tmp/wire-fixtures/main-direct \
  --client /tmp/wire-fixtures/client_probe-direct \
  --idle-echo /tmp/wire-fixtures/idle_probe-direct
python3 tools/tests/wire_autobahn.py \
  --echo /tmp/wire-fixtures/main-direct --reports /tmp/wire-autobahn
```

Each test script starts and stops only its own direct children. The loopback fixtures
use kernel-assigned ports and report their bound port to the checks. The echo
check runs two copies together and checks which process owns each connection.
Its test-only accept4 interposer reduces
the accepted socket's send buffer to force real prefix sends and blocked output.
The protocol endpoint and normal provider retain their normal socket options.

The echo endpoint accepts text and binary at `/hirsel`. Its protocol-suite
configuration sets max_frame to 16 MiB and the reader reservation to 96 MiB.
The runner's wsock.defaults remains 256 KiB. The endpoint has a one-item notice
channel and joins its reader and close timer before accepting the next session.
It releases pending admission at protocol upgrade because it has no runner Hello.

`//:core-wire-autobahn` builds the LLVM echo and runs the pinned independent
Autobahn fuzzingclient in Docker, sections 1-7 and 9 (Linux CI: every scheduled
and dispatched run, and pull requests touching std WebSocket or this package).
The client offers the `hirsel.17` subprotocol the wsock server requires. Every
case's behavior and close verdicts must be OK or INFORMATIONAL, and every case
pattern must produce verdicts. The UTF-8 section is split into bounded
invocations; `--reports <dir> --resume` keeps completed groups. Compression
sections are excluded.
That check and the TLS ingress check use private Docker network namespaces.
They use `sudo -n nsenter` to run the local peers in those namespaces.

W3b's dormant runner session has a service fixture in `session.hirsel`. Build it
with the same compiler, runtime and linker, using `wire_build.py --session-only`
and either native backend. It listens on loopback under a 64 MiB
logical root. Run `wire_wsock.py --session <output>/session-<backend>` for
concurrent upgrades, strict Frame decoding, blocked output and bounded Close.
Add --idle-session <output>/session-idle-<backend> to check idle Ping and Close;
--session-codes-only selects just the text and idle Close-code cases.
Its test service returns deterministic Batches and Resets and refuses Hello;
the production service is exercised by the W3c fixture below.


W3c's `admission.hirsel` starts the shared ingress policy and real store head.
Build with `wire_build.py --admission-only` and run `wire_admission.py --server
<output>/admission-<backend>`. It uses a 1.5 GiB logical root
inside the unchanged 2 GiB process ceiling, covering the 32-session admission
law's reservations. The hand-written codec derives identities from PROG-9 and
fingerprints from SEM-10 schema bytes; store versions and reply sizes are fixed
by the spec. `--case` selects individual laws. The shared runner harness's
`--part admission` checks the exact outcome reserve and Reset retention on all
engines. `//:core-runner-r1-admission` runs those state laws.

For the migration fixture, build with `wire_build.py --migration-only`, then
run `wire_admission.py --case cli_dry_run_conflict --compiler <hirsel> --server
<output>/migration-direct`. The harness seeds the directory and pins the supplied
CLI. The native `tools/tests/wire-migration` gate requires `store rehearse` and
`store snapshot`, compares the seeded files byte for byte after each phase,
and checks the plan and the rejection of a foreign format word. Its report
laws run independently with `hirsel test tools/tests/wire-migration --all
--filter migration_ --frozen`.
