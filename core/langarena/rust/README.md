# Upstream Rust twin

Use the original [LangArena archive](https://codeload.github.com/kostya/LangArena/tar.gz/3c9f84ddaeec834c0631747cb789e8cfd602f993)
at revision `3c9f84ddaeec834c0631747cb789e8cfd602f993`. The board already
declares this archive as `//bench/perf-canary:arena-peer`. To prepare a local
control offline, supply the archive and a Cargo cache with the locked crates.
Run these commands outside the checkout with Rust 1.99.0.

```sh
set -eu
echo "63c830c8a0e987bbbf3cc5e6b751a1c6403cbaa0fa339b7f027da78e03dd3987  $archive" | sha256sum -c -
peer=$(mktemp -d)
tar -xzf "$archive" -C "$peer" --strip-components=1
cd "$peer/rust"
cargo vendor --offline --locked vendor >/dev/null
for profile in dev release; do
    cargo build --offline --locked --target x86_64-unknown-linux-gnu --profile "$profile" \
        --config "profile.$profile.overflow-checks=true" --config "profile.$profile.codegen-units=1" \
        --config "profile.$profile.incremental=false" --config "profile.$profile.debug=false"
done
```

Pass `--rust-control "$peer/rust"` to `run.py` and supply the matching
`--idiomatic` binary under `target/x86_64-unknown-linux-gnu/{debug,release}`.
The runner verifies the original manifest, lock, and entire source tree as
one SHA-256 input, then checks the vendor files against that lock.
The board stages verified bytes and applies the fixed comparison profiles.
`crates.tsv` supplies the archive checksums for offline board builds and
the versions for the separate layout controls. Both configurations here
match the archive. Keep the upstream edition 2021 and matched edition 2024.

The task named Hash::SHA256 uses upstream SimpleSHA256, an eight-lane rolling
hash. It is not a cryptographic SHA-256 implementation. The Hirsel task must
preserve that algorithm to match the upstream checksum.

The numeric run configurations use the default 64 MiB logical root except:

- Binarytrees::Obj, root: 128 MiB (default 64).
- Binarytrees::Arena, root: 256 MiB (default 64).

Pass the documented driver limit through `run.py --limit 134217728` or
`--limit 268435456`, equivalently `--root-mib 128` or `--root-mib 256`. These are the smallest admitting powers of two for the
unchanged upstream inputs on both engines. Preserve the default-root refusal;
report peak charge and peak RSS beside each Rust twin. A larger root funds live
data and simultaneous old/new growth blocks, never unreclaimed dead storage.

After all task sources are available, `run.py --build-only --suite --module suite`
generates one dispatcher reaching all 50 tasks for the whole-suite idiomatic
comparison. Supply the compiler, runtime, backend, upstream binary and external
output directory as for a runtime sample. Dependency crates remain prebuilt.
Build reports list source sets and count only loaded source packages in each
per-line denominator, matching the driver's reported file and byte counts.
`--resume` reuses completed samples; changed root funding preserves Rust samples
and runs only the missing Hirsel side.

Result measurements require a release compiler and the shipping fat-LTO runtime.
Build them with:

    python3 core/tools/measurement_artifacts.py > /tmp/measurement-artifacts.json

Pass `--compiler-profile release` and the `compiler` and `runtime` it reports:
read-only, sha256-named pinned copies under `buck-out/measurement/pinned/`.
Samples execute the pinned copy, never the live Buck path (`compiler_source`,
`runtime_source`), which a later build replaces. Right before each batch run
`python3 core/tools/measurement_artifacts.py --check <path> --identity <json>`. The runner
refuses another archive before creating a report directory. `--diagnostic`
explicitly permits other toolchains; use `--compiler-profile checked
--runtime-profile checked` to label those observations. Every report records
both profiles and SHA-256 identities. Diagnostic ratios are excluded from results.
Changing either identity invalidates only the Hirsel side of `--resume`; correct
Rust samples remain reusable. `python3 core/tools/test_measurement_artifacts.py` exercises the
profile refusal, shipping view, explicit diagnostic and archive-change controls.
