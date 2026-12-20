#!/usr/bin/env bash
set -euo pipefail
umask 077
sdk=${1:-}
if [[ -n $sdk ]]; then sdk=$(realpath "$sdk"); fi
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
tools=tools/buck2/toolchains
# Only the Store receiver needs an external compiler; an explicit HIRSEL_BOOTSTRAP must exist.
if [[ -n ${HIRSEL_BOOTSTRAP:-} || -e $HOME/.hirsel/bin/hirsel ]]; then
    bootstrap=$(realpath -e "${HIRSEL_BOOTSTRAP:-$HOME/.hirsel/bin/hirsel}")
    home=$(dirname "$bootstrap")
    # Run standalone, outside the installed toolchain's package registration.
    mkdir "$work/bootstrap"
    cp --reflink=auto "$bootstrap" "$work/bootstrap/hirsel"
    ln -s "$home/lib" "$work/bootstrap/lib"
    export HIRSEL_BOOTSTRAP="$work/bootstrap/hirsel"
    if [[ -z ${HIRSEL_BOOTSTRAP_LIBRARIES:-} ]]; then
        mkdir "$work/libraries"
        package=$(jq -er .products.core "$home/hirsel-core-toolchain.json")
        cp -R "$home/$package/sources/core" "$work/libraries/"
        cp core/core/protected.* "$work/libraries/core/"
        cp -R core/std "$work/libraries/"
        export HIRSEL_BOOTSTRAP_LIBRARIES="$work/libraries"
    fi
fi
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
if [[ -n $sdk ]]; then
    sed -zE 's/,[[:space:]]+arm64e\.x1-mac(os|catalyst)//g' "$sdk" >"$work/sdk.tbd"
    sdk=$work/sdk.tbd
    test "$(sha256sum "$sdk" | cut -d' ' -f1)" = 910a756d049a6a6b5750c7301e1d5a5925aa051ed6718dd44af1e8592500ca91
fi
bash tools/self-hosting/build_helpers.sh "$stage" "$stage" "$sdk" "${2:-$work/helpers}"
if [[ -z ${2:-} ]]; then
    rm -rf -- "$tools/hirsel-helpers"
    mv "$work/helpers" "$tools/hirsel-helpers"
fi
