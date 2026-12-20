# Fleet witness histories

Run from the repository root with absolute paths for the native CLI
(`HIRSEL`), a checkout of hirsel-lang/iroh (`IROH`) and a new workspace
outside both source trees (`DEST`). Staging reads the network lab and path
driver at `ab7914950b8872321db61673ec9646013595ea3f` and copies Fleet's
disruption reducer unchanged. Offline resolution verifies the pinned QUIC
package and its dependencies in `core/vendor`.

```bash
packages="$PWD/core/vendor"
python3 tools/tests/fixtures/fleet-witness/stage.py "$IROH" "$DEST"
(
    cd "$DEST" || exit 1
    "$HIRSEL" lock --offline --package-store "$packages" &&
    "$HIRSEL" test witness --all --no-cache --frozen --package-store "$packages" \
        --grant Random --grant Stdout -j 2 --test-timeout 300
)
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
