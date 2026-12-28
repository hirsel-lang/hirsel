# Fleet witness histories

Run from the repository root with the [native CI runner](../../../hirsel-ci/README.md#build-and-run),
the matching CLI (`HIRSEL`) and a checkout of hirsel-lang/iroh (`IROH`).
Start with fresh `.hirsel-ci-inputs` and `.hirsel-ci-work` paths.
Staging copies Fleet's disruption reducer unchanged and verifies the
pinned QUIC package and its dependencies offline in the checkout's `core/vendor`.

```bash
set -euo pipefail
pin=006705ddb6efe15ac2cc350ede3d5ed668de6b5a
mkdir -m 700 .hirsel-ci-inputs .hirsel-ci-inputs/iroh@"$pin"
git -C "$IROH" archive "$pin" -- iroh tests/network_lab libs/paths libs/nat_traversal libs/path_driver \
  libs/relay_wire libs/relay libs/blake3 libs/relay_transport |
  tar -x -C ".hirsel-ci-inputs/iroh@$pin"
git apply --directory=".hirsel-ci-inputs/iroh@$pin" tools/tests/fixtures/iroh-quic.patch
hirsel_ci stage --package tools/tests/fixtures/fleet-witness
"$HIRSEL" test .hirsel-ci-work/fleet-witness/fleet-witness --all --rerun --no-cache-write \
    --frozen --package-store core/vendor --grant Random --grant Stdout -j 2 --test-timeout 300
```

Each case issues two probes for each of two silent targets. Network's lab
moves encrypted QUIC packets through in-memory routers. The fixture supplies
the underlay identities and cuts target traffic after authentication. Each
witness observes at least one committed send, a dropped packet and a full
timeout before returning the correlated answer on the controller stream.
The controller installs the two history projections before sampling replies.

The independent case rejects a counter that conflates typed keys with equal
numbers. The other cases reject a counter that accepts two timeouts without
checking transit. The shared-relay fault uses the same relay identity across
separate simulated connections. The live Fleet transport is outside this test.
