# Store crash model on Linux x86-64

Build the Store and Runner archive from the repository root after Buck
preparation. The build compiles the typed bare compiler from source and
bundles the Hirsel provider with the fault runtime and sealed decode
companion.

```sh
.buck2/bin/buck2 build //:core-store-crash-runtime
```

Build the [native test driver](../hirsel-native-tests/README.md) and put
`rt-build` in its tools directory. Pass an absolute path to a Hirsel CLI
with foreign header inspection, Foreign test grants and Cranelift support.
The `crash` mode requires an executed pass for each of the 15 laws. To keep
just the staged package, ABI header and provider objects, use `crash-build`
and read the output path on stderr.

```sh
"$d/launch" "$d/driver" "$d" crash "$H"
```

The test builds a native Hirsel package and the Store and Runner provider.
Both compile the same sources in
`native/`. Only the C host variant reads `HIRSEL_W2_DUMP_DIR`. The foreign
archive contains the bare object and the ABI section generated from the
package declarations. The archive digest goes in the staged manifest.

Use one serialized owner per simulation. `model.start` takes the number of
phase-one mutations allowed before the cut. Phase zero prepares fixtures.
Close handles before a phase change. The first blocked mutation returns
Other(125). Phase two reopens the durable image. A model can issue Store
operations through `model.issue` with the operation and mode numbers in
`hirsel_core_rt_host.h`. Input occupies the initialized prefix. Reads and
directory enumeration fill spare bytes and report the count in the reply.

A directory barrier publishes the namespace. File barriers publish the
open inode even after rename or unlink. Durable writes persist their range.
With damage enabled, pending changes replay against the original inode
identities in issue order. Buffered suffixes use SplitMix64. Direct writes
sample changed 512-byte sectors. Bit 62 selects an explicit mask over the
first 62 candidates. Otherwise the seed modulo five selects none, all,
first, last or alternating sectors. Fault injection counts the same mutation
boundaries. It consumes one refusal before mutating filesystem state.

The simulator owns a grow-only arena until teardown. Invalid host contracts
and exhausted mappings stop the test process with status 120. Use trusted
fixture paths and a fresh snapshot directory. Existing files are never
overwritten. Snapshot import refuses symlinks and commits the tree only
after reading the metadata and every file.

The host reports a receipt for the first intercepted mutation. Set
`HIRSEL_W2_TRACE_CUTS` for step labels and prefix hashes in an uncut run.
The hash includes each completed label and newline, excluding the intercepted
step. Damage reports distinguish the old, new and partial images.

The driver links both C callers with `ld -r` and runs a separate
native callback consumer. End-to-end Store and Runner campaigns require the
complete runtime archive.
