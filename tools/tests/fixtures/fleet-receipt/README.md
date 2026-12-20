# Two-Hub receipt observer

Use the same sealed kit and build directory as the [native client](../fleet-client/README.md).
Build the reader after the client and keep both executables and their JSON build
records together. The second command exercises the reader against a disposable
local operator socket without running a launcher.

```sh
target/fleet-build "--hirsel-exec=target/fleet-exec.hcfg hirsel" receipt "$PWD/core/vendor"
python3 tools/tests/fixtures/fleet-receipt/test_receipt.py "$BUILD/fleet-receipt"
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
