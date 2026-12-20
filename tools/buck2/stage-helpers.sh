#!/usr/bin/env bash
# Stage the same native inputs for Buck as for build_3target_kits.sh.
set -euo pipefail
umask 077
sdk=$(realpath "${1:?pass the pinned Zig libSystem.tbd}")
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
tools=tools/buck2/toolchains
stage=$work/stage
mkdir "$stage"
cp -R "$tools/hirsel-native/"{hirsel,toolchain} "$stage/"
bash tools/self-hosting/bootstrap_zero_rust.sh "$stage" "$work/inputs" "$sdk"
tar --null -T "$work/inputs/compiler.list" -cf - | tar -xf - -C "$stage/toolchain"
(
    cd "$stage/toolchain/compiler"
    echo 'pkg_v1.Workspace(members: ["hirsel-source", "hirsel-unicode-text", "hirsel-guest-eval", "hirsel-registry-check", "hirsel-compiler"])' >hirsel.hcfg
    "$stage/hirsel" lock .
)
# Match the SDK normalization used by the three-target kit builder.
sed -zE 's/,[[:space:]]+arm64e\.x1-mac(os|catalyst)//g' "$sdk" >"$work/sdk.tbd"
test "$(sha256sum "$work/sdk.tbd" | cut -d' ' -f1)" = 910a756d049a6a6b5750c7301e1d5a5925aa051ed6718dd44af1e8592500ca91
bash tools/self-hosting/build_helpers.sh "$stage" "$stage" "$work/sdk.tbd" "$work/helpers"
rm -rf -- "$tools/hirsel-helpers"
mv "$work/helpers" "$tools/hirsel-helpers"
