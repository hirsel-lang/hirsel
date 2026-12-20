#!/usr/bin/env bash
# Cross-build all desktop helpers with the same compiler identity as the kit.
# The optional third argument is the pinned downloads directory holding the Zig
# libSystem.tbd and the static ld.lld by SHA-256. Without it only Linux x86-64
# is built.
set -euo pipefail
export LC_ALL=C
kit=$(realpath "${1:?pass the prepared x86-64 kit with toolchain/tasks-shell}")
work=$(realpath "${2:?pass the directory with rt-build and unified archives}")
downloads=${3:-}
out=$(realpath -m "${4:?pass a fresh output directory}")
cd "$(dirname "$0")/../.."
identity=$("$kit/hirsel" --version | awk '$1 == "compiler" {print $2}')
[[ $identity =~ ^[0-9a-f]{64}$ && $identity != "$(printf '%064d' 0)" ]]
mkdir "$out"
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
if [[ -n $downloads ]]; then
    downloads=$(realpath "$downloads")
    zig=$downloads/$(jq -er '.link_kit["libSystem-tbd"].sha256' tools/native-toolchain/native.lock.json)
    lld=$downloads/$(awk '$1 == "static_lld" {print $2}' tools/native-toolchain/llvm-23.lock)
    test -f "$zig" -a -f "$lld"
    # LLVM 21 predates the arm64e.x1 platform spelling in the pinned Zig SDK.
    sed -zE 's/,[[:space:]]+arm64e\.x1-mac(os|catalyst)//g' "$zig" >"$scratch/sdk.tbd"
    test "$(sha256sum "$scratch/sdk.tbd" | cut -d' ' -f1)" = 910a756d049a6a6b5750c7301e1d5a5925aa051ed6718dd44af1e8592500ca91
fi
source runtime/inputs.sh
desktop_targets "${downloads:+$scratch/sdk.tbd}"
bash runtime/hirsel-exec-helper/build.sh "$work" "$out" "$sdk"
bash tools/hirsel-precompile/build.sh "$kit" "$work/rt-build" "$work" "$sdk" "$out"
if [[ -n $sdk ]]; then
    bash tools/prof/build_3target.sh "$kit" "$work/rt-build" "$work" "$sdk" "$out"
fi

# The Store receiver is a Direct Tasks program. Build every target with a
# private kit copy that stages the matching Sim shell under toolchain/targets.
receiver=runtime/hirsel-store-retain
xkit=$scratch/kit
mkdir "$xkit"
cp -R "$kit/hirsel" "$kit/toolchain" "$xkit/"
declare -A shells=([linux-x86_64]=$xkit/toolchain/tasks-shell)
if [[ -n $sdk ]]; then
    shell_dir=runtime/hirsel-direct-shells
    # The guest driver prints a shell's descriptor and otherwise runs the compiler.
    python3 -B tools/self-hosting/guest_install.py driver "$scratch/guest"
    (cd "$scratch/guest" && "$kit/hirsel" lock . --offline && "$kit/hirsel" build hirsel-compiler --frozen -o builder)
    guest=$scratch/guest/builder
    bash "$shell_dir/build.sh" "$scratch/arm" "$kit/hirsel" aarch64
    arm=$xkit/toolchain/targets/aarch64-unknown-linux-gnu
    mkdir -p "$arm"
    install -m400 "$scratch/arm/sim.shell" "$arm/tasks-shell"
    "$guest" <"$arm/tasks-shell" | xxd -p -c32 >"$arm/descriptor"
    test "$(wc -c <"$arm/descriptor")" = 65
    # hirsel build writes its output inside the checkout.
    tests=$(mktemp -d native-tests-XXXXXXXX.tmp)
    trap 'rm -rf -- "$scratch" "$tests"' EXIT
    mkdir "$tests/mac"
    "$work/rt-build" --runtime-build --emit=obj runtime/hirsel-native-tests/launcher.hirsel >"$tests/launcher.o"
    cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_native_tests "$tests/launcher.o" -o "$tests/launch"
    "$kit/hirsel" build runtime/hirsel-native-tests --frozen -o "$tests/driver"
    "$tests/launch" "$tests/driver" "$tests/mac" darwin "$sdk" "$work/rt-build" "$guest"
    bash "$shell_dir/stage-darwin.sh" "$xkit" "$tests/mac" "$zig" "$lld"
    shells[linux-arm64]=$arm/tasks-shell
    shells[darwin-arm64]=$xkit/toolchain/targets/aarch64-apple-darwin/tasks-shell
fi
root=$PWD
check=$scratch/check
mkdir "$check"
cp -R "$receiver/driver" "$check/"
(cd "$check" && "$kit/hirsel" build driver --frozen --dir . --grant "ReadOnlyDir=$root" \
    --grant Stdin --grant Stdout --grant Stderr --grant Args -o check-retain)
"$work/rt-build" --runtime-build --emit=obj --target=linux-x86_64 <"$receiver/driver/launch.hirsel" >"$check/launch.o"
cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_retain_driver "$check/launch.o" -o "$check/launch"
(cd "$check" && ./launch ./check-retain stage project "$identity" "$identity" tools/hirsel-precompile)
for target in "${targets[@]}"; do
    (cd "$check" && ./launch ./check-retain build "$xkit" "$root" project "$target" "$target" "${shells[$target]}")
    (cd "$check" && ./launch ./check-retain linkage "$target")
    install -m500 "$check/$target/hirsel-store-retain" "$out/$target/libexec/hirsel/store_retain"
done
printf '%s\n' "$identity" >"$out/compiler"
