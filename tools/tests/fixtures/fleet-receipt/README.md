# Two-Hub receipt observer

Use the same sealed kit and build directory as the [native client](../fleet-client/README.md).
Build the reader after the client and keep both executables and their JSON build
records together. The [operator peer](../../receipt-peer/main.hirsel) checks the
reader over a private Unix socket. It and the two-hub observer share the
[reference frames](../../receipt-peer/operator.json). Run from the checkout root.

```bash
set -eu
target/fleet-build "--hirsel-exec=target/fleet-exec.hdata hirsel" receipt "$PWD/core/vendor"
h="$KIT/hirsel"
scratch=$(mktemp -d target/receipt-XXXXXX)
trap 'rm -rf "$scratch"' EXIT
hub="$PWD/$scratch"
mkdir "$hub/state"
reader="$BUILD/fleet-receipt"
peer="$hub/peer"
policy="$scratch/exec.hdata"
"$h" build tools/tests/receipt-peer --frozen --entry local/receipt_peer@1/main/peer \
    --grant "ReadOnlyDir=$PWD/tools/tests/receipt-peer" \
    --grant "Net=UnixRoot hub .;UnixListen hub state/operator.sock" \
    --grant Clock --grant Stdout -o "$scratch/peer"
cat > "$policy" <<POLICY
exec_v1.Policy(profiles: [
  ("reader", Profile(image: "$reader", sha256: "$(sha256sum "$reader" | cut -d' ' -f1)", argv0: "$reader",
    args: [[Lit("0000000000000004"), Lit("0000000000000005"), Rest]], env: [], dirs: [("hub", "$hub")])),
  ("peer", Profile(image: "$peer", sha256: "$(sha256sum "$peer" | cut -d' ' -f1)", argv0: "$peer",
    args: [[]], env: [], dirs: [("hub", "$hub")]))])
POLICY
"$h" build tools/tests/receipt-peer --frozen --grant "ReadOnlyDir=$PWD/tools/tests/receipt-peer" \
    --grant Clock --grant "Exec=$policy reader,peer" -o "$scratch/check"
"$scratch/check" "--hirsel-exec=$policy reader,peer"
```

The peer checks the exact request on all 17 connections. The driver requires
two distinct installed row hashes, one absent result and 14 silent refusals.
For the fixture laws alone, run the following from the checkout root.

```bash
(cd tools/tests/receipt-peer && "$KIT/hirsel" test . --all --filter receipt_peer_ --grant Fs --frozen)
```

Add an `origin_receipt` object to the staged `launch.json` for the primary Wire
route's **birth** at `group:holder@1` on hub-a. Copy the following fields from
the reviewed operation, all in lowercase hex.

| Field | Value |
| --- | --- |
| `catalog` | Birth Catalog StoreId, 16 digits for hi followed by 16 for lo |
| `request` | Original 16-byte child request ID |
| `digest` | 32-byte `platform.operator.origin_digest` for the primary Wire origin |

At launch the harness pins these inputs, the kit inventory and the reader.
During collection the reader queries the pinned local Catalog through
`state/operator.sock` under hub-a. It checks the returned primary Wire birth
against the woken holder release and group. The receipt identity is lowercase
hex SHA-256 over the exact encoded `OriginReceipt` in the reply, excluding
the frame length and the Answer and Some tags. The kit identity is lowercase
hex SHA-256 over the sealed `kit.sha256` inventory.

Missing staging or an absent row leaves the observation OPEN. A refusal,
a malformed answer, an answer exceeding one operator frame or an identity
mismatch is an error. Historical installation evidence cannot establish a
current grant, session or publication.
