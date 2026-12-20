# Fleet witness histories

Run this offline fixture with a checkout of hirsel-lang/iroh containing
`789df6decfc069626b97f374675d1944bd55654d`, the QUIC 1.6.0 archive from
`04920fceed397a760b9300f96c0cff878e0a1287` and its populated package store.
The staging command needs a new output directory. It copies Fleet's
disruption reducer unchanged, reads Network's sources at the pinned commit
and checks the archive digest. Offline resolution reads verified content
from the store. Both the driver and lab resolve the same QUIC root as the
fixture.

From the language repository root, set `IROH`, `ARCHIVE`, `PACKAGES`, `DEST`,
`HIRSEL`, `RUNTIME` and `CC` to absolute paths. Use the source compiler and
its matching PIC runtime.

```bash
python3 tools/tests/fixtures/fleet-witness/stage.py "$IROH" "$ARCHIVE" "$PACKAGES" "$DEST"
"$HIRSEL" lock "$DEST" --offline --package-store "$DEST/packages"
"$HIRSEL" test --all "$DEST/witness" --libraries "$PWD/core" --source-core --source-std \
    --offline --package-store "$DEST/packages" --rerun --no-cache-write \
    --backend cranelift --runtime "$RUNTIME" --cc "$CC" -j2 --test-timeout 300 \
    --test-outputs "$DEST/results" \
    --exact local/fleet_witness@1/laws/independent \
    --exact local/fleet_witness@1/laws/shared_relay \
    --exact local/fleet_witness@1/laws/earlier_relay_on_opposite_hop \
    --exact local/fleet_witness@1/laws/missing_hop \
    --exact local/fleet_witness@1/laws/observation_error \
    --exact local/fleet_witness@1/laws/coverage_gap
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
