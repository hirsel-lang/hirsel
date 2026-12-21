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
fixture exercises the full runner listener, Store and owner faults.

W3c's `admission.hirsel` starts the shared ingress policy and real store head.
Build the admission and migration executables with their own grants.

```sh
mkdir -p target/wire
mkdir -m 700 target/wire/migration-store
hirsel build core/programs/wire --package-store core/vendor --frozen \
  --entry hirsel.ai/wire@1/admission/main --set build.root_limit=1610612736 \
  --grant Args --grant Tasks --grant Clock --grant Random --grant Telemetry \
  --grant Stdout --grant 'Net=Listen 127.0.0.1/32 0-65535' -o target/wire/admission
hirsel build core/programs/wire --package-store core/vendor --frozen \
  --entry hirsel.ai/wire@1/migration/main --set place.n_place=1048576 --set build.root_limit=1610612736 \
  --grant Args --grant Tasks --grant Clock --grant Random --grant Telemetry \
  --grant Process --grant Stderr --grant 'Net=Listen 127.0.0.1/32 0-65535' \
  --dir . -o target/wire/migration
```

The [admission peer](../../../tools/ci/wire_admission/main.hirsel) starts
one server per case. It grants the fixture a 1.5 GiB logical root under the
2 GiB process ceiling. The [byte oracle](../../../tools/ci/wire_admission/oracle.hirsel)
uses literal PROG-9 identities, SEM-10 fingerprints, Store versions and
reply sizes. It imports neither the registry nor the Runner codec.
Run from the checkout root with a matching CLI on PATH.

```sh
hirsel test tools/ci/wire_admission --frozen -j 2 --all --filter admission_
w=target/wire
chmod 0500 "$w/admission"
cat > "$w/admission.hdata" <<EOF
exec_v1.Policy(profiles: [("admission", Profile(image: "$PWD/$w/admission",
sha256: "$(sha256sum "$w/admission" | cut -d' ' -f1)", argv0: "admission",
args: [[Rest]], env: [], dirs: [("work", "$PWD")]))])
EOF
hirsel build tools/ci/wire_admission --frozen --grant Args \
  --grant Stdout --grant Clock --grant 'Net=Connect 127.0.0.1/32 1-65535' \
  --grant "Exec=$w/admission.hdata admission" -o "$w/check"
"$w/check" "--hirsel-exec=$w/admission.hdata admission"
```

Append case names to the last command to select individual scenarios.
For example, `stale_schema` checks the refusal of an incomplete Hello and
the old query fingerprint alongside the current one. In `resend_same_p`
an independent subscriber observes the commit before the first caller
drops its unread reply and reconnects. Runner's `unrecovered_send_once`
law cuts the relay after a write and checks that the client reports
`LocallyUnknown` without retrying. The Place client checks CLI and MCP
recovery in `live_wire_recovery`.

The [migration gate](../../../tools/tests/wire-migration/main.hirsel)
pins the CLI, runs `store rehearse` and `store snapshot`, compares the seeded
files byte for byte and checks the plan and the refusal of a foreign format
word. Use a fresh target directory. The explicit Place size embeds the
launch section that the CLI checks. Run the CLI in the fixture directory
so the store and release arguments stay relative to its working directory.

```sh
hirsel test tools/tests/wire-migration --all --filter migration_ --frozen -j 2
w=target/wire
(cd "$w/migration-store" && ../migration seed)
store="$PWD/$w/migration-store"
cli=$(realpath "$(command -v hirsel)")
cat > "$w/migration-exec.hdata" <<EOF
exec_v1.Policy(profiles: [("hirsel", Profile(image: "$cli",
    sha256: "$(sha256sum "$cli" | cut -d' ' -f1)", argv0: "$cli",
    args: [[Lit("store"), Rest]],
    env: [("HOME", Fixed("$HOME")), ("PATH", Fixed("/usr/bin:/bin"))],
    dirs: [("work", "$PWD/$w")]))])
EOF
hirsel build tools/tests/wire-migration --frozen --grant Args --grant Tasks --grant Stderr \
  --grant "Exec=$w/migration-exec.hdata hirsel" --grant "ReadOnlyDir=$store" --dir "$w" -o "$w/migration-gate"
"$w/migration-gate" "--hirsel-exec=$w/migration-exec.hdata hirsel" migration-store migration
```
