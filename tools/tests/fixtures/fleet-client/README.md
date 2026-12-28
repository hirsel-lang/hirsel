# Native client for the two-Hub fixture

Build in a fresh directory outside any Hirsel workspace. Use the same sealed
kit as the launchers and the staged holder, including its installed core packages.
The [native fixture builder](../../fleet-build/main.hirsel) compiles the sibling
`fleet-holder` package, generates its Hirsel SDK and links the client against it.
Run from the checkout root with an absolute `KIT` path and the inventory
`kit.sha256` in its parent. The Exec profile names the supplied compiler.

```bash
set -euo pipefail
BUILD=$(mktemp -d)
mkdir -p target
cat >target/fleet-exec.hdata <<EOF
exec_v1.Policy(profiles: [("hirsel", Profile(
    image: "$KIT/hirsel", argv0: "$KIT/hirsel",
    args: [[Lit("lock"), Rest], [Lit("build"), Rest], [Lit("sdk"), Rest]],
    env: [("HOME", Fixed("$HOME")), ("PATH", Fixed("/usr/bin:/bin"))],
    dirs: [("build", "$BUILD")]))])
EOF
"$KIT/hirsel" build tools/tests/fleet-build --frozen --grant Tasks \
  --grant "Exec=target/fleet-exec.hdata hirsel" --grant "ReadOnlyDir=$PWD/tools/tests/fixtures" \
  --grant "ReadOnlyDir=$(dirname "$KIT")" --dir "$BUILD" --grant Stdout --grant Stderr \
  -o target/fleet-build
target/fleet-build "--hirsel-exec=target/fleet-exec.hdata hirsel" client "$PWD/core/vendor"
"$KIT/hirsel" test --all "$BUILD/workspace/client" --package-store core/vendor \
  --exact local/fleet_client@1/main/native_denial
```

For a runner prefix, pin the runner as the profile image and argv0, use its
digest, and prepend `Lit("$KIT/hirsel")` to each argument form. Pass
`"$KIT/hirsel"` as the final builder argument for both client and receipt.

Keep `fleet-client.json` beside `$BUILD/fleet-client` to identify the binary and
kit. Put the synthetic TLS roots in `roots.pem` in the client's working
directory. Configure independent primary and sibling Wire routes with matching
Front routes and certificates.

The client takes four arguments in order, the primary socket address and TLS
name followed by the sibling socket address and TLS name. Both use port 8443
and `/hirsel`. The client uses anonymous SDK sessions. The names select routes
and confer no grant identity.

Supply one line on stdin per active phase and wait for the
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

## Direct Wire control

The native caller accepts an owner-provided endpoint, paired target, direct
address, reservation and lease callback. For each of the two bindings call
`native.route`, pass the routes to `client.run_iroh` and serve the corresponding
inboxes concurrently. Each dial needs a fresh `native.serve` call with a current
binding, a fresh endpoint and a monotonic deadline. Select distinct client ports
for simultaneous sockets. The callback must keep the scoped lease alive through
the write. Neither the route nor the SDK supplies a grant.

The standalone network control uses the generated holder SDK and two synthetic
Wire listeners with no call credit. It exchanges fresh public IDs through pipes,
checks the requested recovered entry, opens each session, then closes it. The
listeners have no holder or Store. The test only measures transport. Its
synthetic bindings must never be used for the launcher run.

From the repository root, use a local Iroh checkout, the built
[fleet holder](../fleet-holder/hirsel.hdata) as `HOLDER` and the [native CI runner](../../../hirsel-ci/README.md#build-and-run).
Start with fresh `.hirsel-ci-inputs` and `.hirsel-ci-work` paths. The SDK
package takes its name from the output directory. The runner
copies the client entry into the fixture and locks the workspace offline.

```bash
set -euo pipefail
pin=006705ddb6efe15ac2cc350ede3d5ed668de6b5a
mkdir -m 700 .hirsel-ci-inputs .hirsel-ci-inputs/iroh@"$pin"
git -C "$IROH" archive "$pin" -- iroh libs/paths libs/nat_traversal libs/path_driver libs/relay_transport tests/network_lab |
  tar -x -C ".hirsel-ci-inputs/iroh@$pin"
git apply --directory=".hirsel-ci-inputs/iroh@$pin" tools/tests/fixtures/iroh-quic.patch
"$HIRSEL" sdk hirsel "$HOLDER" -o place_sdk
mv place_sdk .hirsel-ci-inputs/place_sdk
hirsel_ci stage --package tools/tests/fixtures/fleet-client/native
WS=.hirsel-ci-work/native
hirsel build "$WS/native" --offline --frozen --package-store "$PWD/core/vendor" \
  --entry local/fleet_native@1/native/main \
  --grant Clock --grant Random --grant Tasks --grant Stdin --grant Stdout \
  --grant 'Net=UdpBind 10.77.0.3/32 7340-7340;UdpBind 10.77.0.1/32 7339-7339;UdpBind 10.77.0.2/32 7339-7339;UdpSend 10.77.0.1/32 7339-7339;UdpSend 10.77.0.2/32 7339-7339;UdpSend 10.77.0.3/32 7340-7340' \
  -o "$WS/wire-probe"
```

Run separate copies of `wire-probe` with the arguments `hub-a`, `hub-b` and
`client` on hosts with addresses 10.77.0.1, 10.77.0.2 and 10.77.0.3 respectively.
Relay the raw `iroh.ID_BYTES` public IDs between the client's and each listener's
stdout and stdin over private pipes. Pair hub-a first, then hub-b after the
client prints `client-ready hub-a`. Each exchange has a five-second deadline.
Read the intervening `client-network` JSON lines separately. Count only the
datagrams written in `LegWrite` records as sends. A successful client prints
`client-ready hub-b` and exits with status zero.
This probe exercises transport only. Testing withdrawal also requires the
receiving Wire service, the owner's scoped bindings and independent
[receipt evidence](../fleet-receipt/README.md).
