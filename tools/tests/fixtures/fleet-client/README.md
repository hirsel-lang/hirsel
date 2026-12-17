# Native client for the two-Hub fixture

Build in a fresh directory outside any Hirsel workspace. Use the same supplied
kit as the launchers and the staged holder. The driver compiles the sibling
`fleet-holder` package, generates its Hirsel SDK and links the client against
that SDK. It accepts an optional `--runner PATH` prefix for each CLI command.

```sh
python3 tools/tests/fixtures/fleet-client/build.py "$KIT" "$BUILD"
"$KIT/hirsel" test "$BUILD/workspace/client" --backend cranelift --exact local/fleet_client@1/main/work_log
```

Set `client` in the harness's `launch.json` to the absolute path of
`$BUILD/fleet-client`. Keep `fleet-client.json` beside it. The launcher checks
the binary and kit inventory hashes for accidental changes. Stage the synthetic
TLS roots in `run/client/roots.pem`. Supply two independently configured Wire
routes in `launch.json`. These example names require matching Front routes and
certificates.

```json
{
  "kit": "/absolute/kit",
  "client": "/absolute/build/fleet-client",
  "group": "group:holder@1",
  "collection": "effects",
  "routes": {
    "primary": {"hub": "hub-b", "name": "withdraw.test"},
    "sibling": {"hub": "hub-a", "name": "survive.test"}
  }
}
```

The client takes four arguments in order, the primary socket address and TLS
name followed by the sibling socket address and TLS name. Both use port 8443
and `/hirsel`. The client uses anonymous SDK sessions. The names select routes
and confer no grant identity.

The harness supplies one line on stdin per active phase and waits for the
corresponding `client-ready PHASE` line before sampling the Store. The client
opens both sessions at `session`. At `work` it issues blue at sequence 0, green
at stale sequence 0, then unchanged blue at sequence 1. Both sessions remain
open through withdrawal. At `sibling` it issues amber at sequence 1 on the
other session. At `reconnect_before` and `reconnect_after` it opens the primary
route with the original SDK resume position.

Reserve `work-1` through `work-4` for these four operations across the run.
The client writes a `client-attempt` JSON line before each call and a
`client-answer` only for a terminal application reply. A barrier establishes
ordering only. The holder supplies independent session and reconnect decisions,
and Store rows establish application.
