#!/usr/bin/env bash
# Cross-build all desktop helpers with the same compiler identity as the kit.
set -euo pipefail
kit=$(realpath "${1:?pass the prepared x86-64 kit}")
work=$(realpath "${2:?pass the directory with rt-build and unified archives}")
sdk=$(realpath "${3:?pass the LLVM 21 libSystem.tbd}")
out=$(realpath -m "${4:?pass a fresh output directory}")
bootstrap=$(realpath "${HIRSEL_BOOTSTRAP:?set the standalone bootstrap compiler}")
libraries=$(realpath "${HIRSEL_BOOTSTRAP_LIBRARIES:?set its core and std directory}")
frameworks=$(realpath "${HIRSEL_DARWIN_FRAMEWORKS:?set the Darwin framework stub directory}")
cd "$(dirname "$0")/../.."
identity=$("$kit/hirsel" --version | awk '$1 == "compiler" {print $2}')
[[ $identity =~ ^[0-9a-f]{64}$ && $identity != "$(printf '%064d' 0)" ]]
mkdir "$out"
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
bash runtime/hirsel-exec-helper/build.sh "$work" "$out" "$sdk"
bash tools/hirsel-precompile/build.sh "$kit" "$work/rt-build" "$work" "$sdk" "$out"
bash tools/prof/build_3target.sh "$kit" "$work/rt-build" "$work" "$sdk" "$out"
receiver=runtime/hirsel-store-retain
"$receiver/stage.sh" "$scratch/project" "$identity" "$identity" tools/hirsel-precompile
for target in linux-x86_64 linux-arm64 darwin-arm64; do
    "$receiver/build.sh" "$work/rt-build" "$bootstrap" "$scratch/project" "$libraries" \
        "$target" "$scratch/$target" "$sdk" "$frameworks"
    install -m500 "$scratch/$target/hirsel-store-retain" "$out/$target/libexec/hirsel/store_retain"
done
printf '%s\n' "$identity" >"$out/compiler"
