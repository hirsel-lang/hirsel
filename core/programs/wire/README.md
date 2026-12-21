# WebSocket protocol fixtures

The `wire` member of the `core/programs` workspace contains native TCP
loopback laws and the echo, admission and migration executables. The laws
bind `127.0.0.1:0` and exchange real WebSocket frames using an independent
byte-level peer. Run them with a toolchain matching the checkout.

```sh
hirsel test core/programs/wire -j 2 --all --filter loopback_ \
  --package-store core/vendor --frozen --grant Tasks --grant Clock --grant Net --grant Random
hirsel test tools/tests/wire-finish --all --filter wire_finish_ --frozen -j 2 \
  --backend direct --grant Tasks --grant Clock --grant Net --test-timeout 10
hirsel test tools/ci/wire_autobahn --all --frozen -j 2
hirsel build core/programs/wire --entry hirsel.ai/wire@1/echo/main \
  --package-store core/vendor --frozen --release --set build.root_limit=268435456 \
  --grant Clock --grant Tasks --grant Stdout --grant 'Net=Listen 127.0.0.1/32 0-65535' -o echo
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

The [Linux CI Autobahn step](../../../.github/workflows/linux-ci.yml)
builds the Direct release echo and runs the pinned independent Autobahn
fuzzingclient in Docker, sections 1-7 and 9.
The client offers the `hirsel.17` subprotocol the wsock server requires. Every
case's behavior and close verdicts must be OK or INFORMATIONAL, and every case
pattern must produce verdicts. The UTF-8 section is split into bounded
invocations. The [Hirsel gate](../../../tools/ci/wire_autobahn/main.hirsel)
starts the echo inside the suite's private network namespace, writes each
configuration and checks the independent JSON case reports. Each run needs
a fresh report directory. Compression sections are excluded.

The test service in `session.hirsel` runs the runner Frame codec and
`runner.dispatch` on the same socket loop as the echo. Its responses are
deterministic Batches, Resets and service refusals. The independent peer
checks the bytes, including the 256 KiB boundary. The separate admission
fixture exercises the full runner listener, Store, owner faults and CLI.

W3c's `admission.hirsel` starts the shared ingress policy and real store head.
Build the admission and migration executables with their own grants.

```sh
mkdir -p target/wire/migration-store
hirsel build core/programs/wire --package-store core/vendor --frozen \
  --entry hirsel.ai/wire@1/admission/main --set build.root_limit=1610612736 \
  --grant Args --grant Tasks --grant Clock --grant Random --grant Telemetry \
  --grant Stdout --grant 'Net=Listen 127.0.0.1/32 0-65535' -o target/wire/admission
hirsel build core/programs/wire --package-store core/vendor --frozen \
  --entry hirsel.ai/wire@1/migration/main --set build.root_limit=1610612736 \
  --grant Args --grant Tasks --grant Clock --grant Random --grant Telemetry \
  --grant Process --grant Stderr --grant 'Net=Listen 127.0.0.1/32 0-65535' \
  --dir target/wire/migration-store -o target/wire/migration
```

Run `python3 tools/tests/wire_admission.py --server target/wire/admission`.
It uses a 1.5 GiB logical root
inside the unchanged 2 GiB process ceiling, covering the 32-session admission
law's reservations. The hand-written codec derives identities from PROG-9 and
fingerprints from SEM-10 schema bytes; store versions and reply sizes are fixed
by the spec. `--case` selects individual laws.

For the migration fixture, run `python3 tools/tests/wire_admission.py
--case cli_dry_run_conflict --compiler <hirsel> --server target/wire/migration`.
The harness seeds the directory and pins the supplied
CLI. The native `tools/tests/wire-migration` gate requires `store rehearse` and
`store snapshot`, compares the seeded files byte for byte after each phase,
and checks the plan and the rejection of a foreign format word. Its report
laws run independently with `hirsel test tools/tests/wire-migration --all
--filter migration_ --frozen`.
