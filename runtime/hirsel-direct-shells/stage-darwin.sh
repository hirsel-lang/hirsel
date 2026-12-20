#!/usr/bin/env bash
# Install the darwin.sh Sim output and pinned link inputs in a Linux build kit.
set -euo pipefail
umask 077
kit=$(realpath "${1:?prepared Linux x86_64 CLI directory}")
sim=$(realpath "${2:?darwin.sh output directory}")
sdk=$(realpath "${3:?pinned Zig libSystem.tbd}")
lld=$(realpath "${4:?pinned Linux x86_64 static ld.lld}")
cd "$(dirname "$0")/../.."
lock=tools/native-toolchain/llvm-23.lock
test "$(sha256sum "$lld" | cut -d' ' -f1)" = "$(awk '$1 == "static_lld" {print $2}' "$lock")"
test "$(sha256sum "$sim/sim.shell" | cut -d' ' -f1)" = "$(cat "$sim/sim.descriptor")"
archive=libhirsel_direct_sim_v1.a
# Darwin ar includes newline padding up to the next eight-byte boundary.
llvm-ar p "$sim/$archive" sim.shell | cmp -n "$(wc -c < "$sim/sim.shell")" - "$sim/sim.shell"
tools=$kit/toolchain
mkdir -p "$tools/targets" "$tools/tools/native-toolchain"
target=$tools/targets/aarch64-apple-darwin
test ! -e "$target"
stage=$(mktemp -d "$tools/targets/.darwin-XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
# Direct checks plain program imports against the curated stub. The runtime
# also imports thread and socket functions from the same pinned SDK.
install -m400 "$sdk" "$stage/libSystem.tbd"
"$kit/hirsel" self-host darwin-tbd --zig-tbd "$stage/libSystem.tbd" > "$stage/program.tbd"
chmod 400 "$stage/program.tbd"
install -m400 "$sim/sim.shell" "$stage/tasks-shell"
install -m400 "$sim/sim.descriptor" "$stage/descriptor"
install -m400 "$sim/$archive" "$stage/$archive"
install -m400 "$lld" "$stage/ld.lld"
install -m400 "$lock" "$tools/$lock"
mv -T "$stage" "$target"
