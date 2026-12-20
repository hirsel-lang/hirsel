# Frozen Rust comparisons

The Rust twin sources left this tree with the rest of the Rust code; read them at tag `archive/rust-reference`.

The independent control includes the `core/twins` workspace and two JSON inputs from
[hirsel-lang/hirsel at 1163d25e](https://github.com/hirsel-lang/hirsel/tree/1163d25ed7fd1151459fc48aa21dac0392a6eb7f/core/twins).
[workspace.tsv](workspace.tsv) records paths relative to `core/`, Git blob IDs and
SHA-256 digests. This includes the original workspace manifest and lock, all
13 member manifests, toolchain selection and source modules. The JSON reservation
test reads its small and normal inputs at compile time. Staging preserves their
paths relative to the workspace. The standalone ordered-map program is outside
this Cargo workspace.

From the repository root, use a full offline clone of
`https://github.com/hirsel-lang/hirsel.git` containing that commit as `UPSTREAM`.
Use a fresh directory outside the checkout for the comparison.

```sh
set -eu
work=$(mktemp -d)
export TWIN_INPUT="$work/input"
mkdir "$TWIN_INPUT"
git -C "$UPSTREAM" archive --output="$work/input.tar" 1163d25ed7fd1151459fc48aa21dac0392a6eb7f:core twins corpus/m1/json/inputs/small.txt corpus/m1/json/inputs/normal.txt
tar -xf "$work/input.tar" -C "$TWIN_INPUT"
export TWINS="$work/control/twins"
python3 core/twins/control.py --rust-src "$TWIN_INPUT" --out "$work/control"
```

The staging command checks every required file before creating the destination.
It writes only the checked bytes. Missing or changed inputs stop the comparison.
Use [the M1 verification commands](../README.md) in both profiles. For the
exact JSON reservation check and formatting, run

```sh
cargo +1.99.0 test --manifest-path "$TWINS/Cargo.toml" --locked --offline -p m1-json --bin json-matched --target x86_64-unknown-linux-gnu --target-dir /tmp/core-twins matched_json::tests::sized_blob_does_not_grow_during_publication -- --exact --format=terse
cargo +1.99.0 fmt --manifest-path "$TWINS/Cargo.toml" --all --check
```

Pass `--rust-src "$TWIN_INPUT"` to `core/tools/measure.py` and
`core/tools/codec_encode.py`. Each driver checks and stages the control again
and records the revision and inventory digest with its results. For codec
comparisons, build the release twin in the staged external workspace and pass
`--twin PATH` to the driver. It records the executable digest alongside the
source inventory. The M2b,
tally and codec binary names, arguments and profiles are unchanged. The local
workspace retains the M4 member for the separate Store comparisons.
