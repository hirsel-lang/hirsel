# Offline compiler release check

Run from the intended Linux x86-64 source revision with the prepared host
projection and full local predecessor history. Supply a new work directory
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
| `shell_descriptor`, `shell_sha256` | Registered target descriptor and exact extracted shell |
| `runtime` | Map of loader and shared library names to SHA-256 for `runtime/<name>` under the offline inputs |
| `native_lock_sha256` | Repository native lock, which pins the runtime packages `producer.deb` and `target.deb` |
| `projection_sha256`, `bwrap_sha256` | Prepared config projection and isolation tool |
| `source_sha256`, `stdin_sha256` | Source, library and schema inventory, then shell plus ordered compiler source bytes |
| `payload` | Exact relative file names of the complete deterministic distribution, including workers and library images |

Digests are lowercase SHA-256. Tree hashes cover sorted relative file names,
four-digit octal modes, decimal lengths and content hashes separated by NUL,
one LF-terminated row per file. The source hash covers the ordered roots in
`bootstrap_release.SOURCE`, each followed by NUL, its tree hash and LF.

The compiler harness must support `bootstrap(..., release=True)`. The release
entry must start with the signed CLI, disable the legacy probe, isolate each
invocation with a new store and return the observations checked by
`bootstrap_evidence.py`. Each stage retains its deterministic `payload/` for
independent comparison outside the sandbox. The ordinary standalone-only
driver cannot qualify. The final compiler must build and run the 42 and
closed-pipe programs, distinguish another write error and refuse the invalid
literal. A successful compiler-only fixed point is insufficient.
