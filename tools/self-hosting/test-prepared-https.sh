#!/usr/bin/env bash
set -euo pipefail
cli=$(realpath "${1:?prepared hirsel executable}")
t=$(cd "$(dirname "$0")" && pwd -P)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cd "$tmp"
mkdir protocol
cat >protocol/hirsel.hcfg <<'MANIFEST'
pkg_v1.Package(
    name: "local/protocol",
    version: "0.1.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("protocol.hirsel", "main")],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
    tests: Some(Tests(sources:[("laws.hirsel","main")],grants:[],runs:[])),
)
MANIFEST
sed -n '/^type Destination {/,/^fn response(/ { /^fn response(/!p; }' \
    "$t/prepared_https.hirsel" >protocol/protocol.hirsel
cp "$t/prepared_https_laws.hirsel" protocol/laws.hirsel
"$cli" lock protocol
for law in main/redirect_resolution_and_origin_policy main/redirect_method_policy \
    main/bytewise_chunk_extensions_and_trailers main/chunk_refusals_latch; do
    "$cli" test protocol --all --exact "local/protocol@0/$law" --frozen --rerun --test-timeout 300 -j 2
done
