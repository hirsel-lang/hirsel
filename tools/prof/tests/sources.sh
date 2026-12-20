#!/usr/bin/env bash
# Use the app fixture from the toolchain consumer with a freshly staged compiler.
set -euo pipefail
prof=$(realpath "${1:?installed Linux x86-64 profiler}")
cli=$(realpath "${2:?staged CLI}")
app=$(realpath "${3:?toolchain spin package}")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
mkdir app edited
cp "$app"/{hirsel.hdata,main.hirsel} app/
"$cli" lock app
"$cli" build app --frozen -o spin
readelf -SW spin | grep -F .debug_hirsel_source_digests
sed 's/spin(n:/other(n:/' app/main.hirsel >edited/main.hirsel
for tree in app edited; do
    "$prof" exec ./spin --source-root "$tree" --out "$tree.hprof"
    "$prof" annotate "$tree.hprof" local/app@1/main/spin >"$tree.json"
done
grep -Fq '"source":"pub fn spin(' app.json
grep -Fq '"source_stale":1' edited.json
grep -Fq '"source":null' edited.json
echo 'The matching workspace resolved and the stale source was excluded'
