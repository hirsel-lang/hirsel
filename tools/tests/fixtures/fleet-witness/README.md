# Fleet witness histories

Run from the repository root with the [native CI runner](../../../hirsel-ci/README.md#build-and-run),
the matching CLI (`HIRSEL`) and a checkout of hirsel-lang/iroh (`IROH`).
Start with fresh `.hirsel-ci-inputs` and `.hirsel-ci-work` paths.
Staging copies Fleet's disruption reducer unchanged and verifies the
pinned QUIC package and its dependencies offline in the revision's `vendor`.

```bash
set -euo pipefail
pin=907b2a1f0ce7dc9938ba3a381f7bb99e74925815
mkdir -m 700 .hirsel-ci-inputs .hirsel-ci-inputs/iroh@"$pin"
git -C "$IROH" archive "$pin" -- iroh tests/network_lab libs/paths libs/nat_traversal libs/path_driver \
  libs/relay_wire libs/relay libs/blake3 libs/relay_transport vendor |
  tar -x -C ".hirsel-ci-inputs/iroh@$pin"
hirsel_ci stage --package tools/tests/fixtures/fleet-witness
"$HIRSEL" test .hirsel-ci-work/fleet-witness/fleet-witness --all --rerun --no-cache-write \
    --frozen --package-store ".hirsel-ci-inputs/iroh@$pin/vendor" --grant Random --grant Stdout -j 2 --test-timeout 300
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
