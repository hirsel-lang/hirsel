# Offline compiler release check

Run from the intended Linux x86-64 source revision with full local predecessor
history and no prepared `.buck2` directory. Supply a new work directory
outside the installation and checkout.

```sh
tools/compiler-bootstrap --record record.json --archive host.tar.gz \
    --seed-kit unpacked-host --inputs offline-inputs --work fresh-directory
```

The check writes `bootstrap.json` in the new directory. Only exit zero and
`qualified: true` together qualify the run. The command never installs, signs
or activates a compiler. It accepts no prior bootstrap receipt, replacement
trust root, seed digest override or development producer.

The checkout must contain an approved `tools/self-hosting/bootstrap.lock.json`
at HEAD. Absence refuses the build. The check verifies the signed record,
docs manifest, executable and driver ancestry first, so an obsolete installation
can be diagnosed without a new lock. The lock is a JSON object with these fields.

| Field | Binding |
| --- | --- |
| `record_digest`, `archive_sha256`, `seed_binary_sha256` | Signed record payload, compressed host archive and compiler bytes |
| `direct_kit_sha256`, `kit_sha256` | Offline inputs `direct-kit` executable and `kit/` tree |
| `kit_edge` | Producer origin, inventory, target origin and inventory as four colon-separated digests |
| `shell_descriptor`, `shell_sha256` | Registered target descriptor and exact extracted shell (determines target ABI profile: `empty` or `full`) |
| `producer_abi` | Explicit ABI profile (`static`, `full`, or `empty`) of the signed predecessor and initial C1 stage |
| `runtime` | Map of loader and shared library names to SHA-256 for `runtime/<name>` under the offline inputs |
| `native_lock_sha256` | Repository native lock, which pins the runtime packages `producer.deb` and `target.deb` |
| `projection_sha256` | Exact offline `host-projection.json` bytes emitted by the pinned Hirsel config exporter for `crates/hirsel-distribution/src/tree/host-inventory-v1.hcfg` |
| `package_projection_sha256` | Exact offline `package-projection/binding.json` bytes, including producer identity, reader and four runtime hashes |
| `bwrap_sha256`, `strace_sha256` | Isolation and observation tools |
| `seed_tools` | Map of allowed helper paths relative to the signed kit to their executable SHA-256 |
| `source_sha256`, `stdin_sha256` | Source, library, schema and worker shell inventory, then shell plus ordered compiler source bytes |
| `payload` | Exact relative file names of the complete deterministic distribution, including all Direct workers and their linked unit inventory |

Digests are lowercase SHA-256. Tree hashes cover sorted relative file names,
four-digit octal modes, decimal lengths and content hashes separated by NUL,
one LF-terminated row per file. The source hash covers the ordered roots in
`bootstrap_release.SOURCE`, each followed by NUL, its tree hash and LF.

Run the command in a single resource scope with a 2 GiB memory limit, no
swap, at most 128 tasks and a 300 second runtime limit. The harness uses
that enclosing scope for all observed stages. It checks the package reader
against the independent lock digest and requires the same binding when
freezing the compiler input. A missing reader or binding refuses the run.

The signed CLI builds C1 offline from read-only source and its lock file.
Each subsequent stage runs only its predecessor and declared runtime in
a fresh sandbox. Each compiler builds all worker images. The check compares
C2, C3 and C3-again byte for byte, including the compiler, every worker and
`core-packages/images/units.json`. The stage stores retain the payloads and
execution traces. C3 must independently build and run the 42 and closed-pipe
programs, distinguish another write error and refuse the invalid literal.
A compiler that cannot distinguish Closed fails immediately.
