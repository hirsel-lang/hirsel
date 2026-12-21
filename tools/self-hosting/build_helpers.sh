#!/usr/bin/env bash
# Cross-build all desktop helpers with the same compiler identity as the kit.
# The optional third argument is the pinned downloads directory holding the Zig
# libSystem.tbd and the static ld.lld by SHA-256. Without it only Linux x86-64
# is built. Independent builds run at most HIRSEL_JOBS (default 4) at once.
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
trap 'wait; rm -rf -- "$scratch"' EXIT
max_jobs=${HIRSEL_JOBS:-4}
[[ $max_jobs =~ ^[1-9][0-9]*$ ]]
logs=$scratch/logs
mkdir "$logs"
declare -A running=()
# Run "$@" in the background as job $1, logging to its own file. Every job
# writes only its own outputs.
spawn() {
    local name=$1
    shift
    while ((${#running[@]} >= max_jobs)); do reap; done
    "$@" >"$logs/$name" 2>&1 &
    running[$!]=$name
}
# Collect the next job to finish and print its log. After a failure, let the
# others finish, then show the failed log and exit with its status.
reap() {
    local pid status=0 name
    wait -n -p pid "${!running[@]}" || status=$?
    name=${running[$pid]}
    unset "running[$pid]"
    if ((status)); then
        wait || true
        printf 'build_helpers: %s failed with status %d\n' "$name" "$status" >&2
        cat "$logs/$name" >&2
        exit "$status"
    fi
    cat "$logs/$name"
}
# Wait until no job named in "$@" runs.
await() {
    local name
    for name; do
        while [[ " ${running[*]} " == *" $name "* ]]; do reap; done
    done
}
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
spawn exec-helper bash runtime/hirsel-exec-helper/build.sh "$work" "$out" "$sdk"
spawn precompile bash tools/hirsel-precompile/build.sh "$kit" "$work/rt-build" "$work" "$sdk" "$out"
spawn prof env HIRSEL="$kit/hirsel" bash runtime/build.sh --prof "$work/rt-build" kits "$kit" "$work" "$sdk" "$out"

# The Store receiver is a Direct Tasks program. Build every target with a
# private kit copy that stages the matching Sim shell under toolchain/targets.
receiver=runtime/hirsel-store-retain
xkit=$scratch/kit
mkdir "$xkit"
cp -R "$kit/hirsel" "$kit/toolchain" "$xkit/"
# Direct outputs must reside below the checkout, including cross-kit staging.
tests=$(mktemp -d native-tests-XXXXXXXX.tmp)
trap 'wait; rm -rf -- "$scratch" "$tests"' EXIT
declare -A shells=([linux-x86_64]=$xkit/toolchain/tasks-shell)
if [[ -n $sdk ]]; then
    shell_dir=runtime/hirsel-direct-shells
    bash "$shell_dir/build.sh" "$scratch/arm" "$kit/hirsel" aarch64
    arm=$xkit/toolchain/targets/aarch64-unknown-linux-gnu
    mkdir -p "$arm"
    install -m400 "$scratch/arm/sim.shell" "$arm/tasks-shell"
    install -m400 "$scratch/arm/sim.shell.descriptor" "$arm/descriptor"
    test "$(wc -c <"$arm/descriptor")" = 65
    mkdir "$tests/mac"
    "$work/rt-build" --runtime-build --emit=obj runtime/hirsel-native-tests/launcher.hirsel >"$tests/launcher.o"
    cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_native_tests "$tests/launcher.o" -o "$tests/launch"
    "$kit/hirsel" build runtime/hirsel-native-tests --frozen -o "$tests/driver"
    "$tests/launch" "$tests/driver" "$tests/mac" darwin "$sdk" "$work/rt-build" "$kit/hirsel"
    bash "$shell_dir/stage-darwin.sh" "$xkit" "$tests/mac" "$zig" "$lld"
    shells[linux-arm64]=$arm/tasks-shell
    shells[darwin-arm64]=$xkit/toolchain/targets/aarch64-apple-darwin/tasks-shell
fi
# Build in a private directory. Only publish the set after every image for
# the target was compiled and inspected. Product grants come from Hirsel.
serving=$tests/serving
mkdir "$serving"
"$kit/hirsel" config export tools/toolchain-dist/product.hdata --json >"$serving/product.json"
for package in fleet platform local_bucket; do
    "$kit/hirsel" config export "core/programs/$package/hirsel.hdata" --json >"$serving/$package.json"
done
spawn flags "$kit/hirsel" build tools/toolchain-dist/programs --entry local/dist_programs@1/main/serving \
    --frozen --dir . --grant Stdout --grant Stderr -o "$serving/flags"
declare -A triples=([linux-x86_64]=x86_64-unknown-linux-gnu [linux-arm64]=aarch64-unknown-linux-gnu)
declare -A ccs=([linux-x86_64]=cc [linux-arm64]=aarch64-linux-gnu-gcc)
common=(runtime/hirsel-serving-linux/*.hirsel runtime/hirsel-rt-host/native/linux_amd64.hirsel
    runtime/hirsel-rt-tls/bare/sha256.hirsel)
# Link host image $4 from object $3 of the common runtime sources and the rest.
serving_host() {
    local dir=$serving/$1 target=$1 main=$2 object=$3 image=$4
    shift 4
    "$work/rt-build" --runtime-build --emit=obj --target="$target" "${common[@]}" "$@" >"$dir/$object"
    "${ccs[$target]}" -pie -Wl,-z,noexecstack,--defsym,main="$main" "$dir/$object" -o "$dir/$image"
}
serving_program() {
    local target=$1 name=$2 argv=$scratch/$1-$2.argv
    local -a words peers=()
    case $name in
        fleet_link) read -ra peers <<<"${HIRSEL_FLEET_UDP_PEERS:-}" ;;
        platform_main) read -ra peers <<<"${HIRSEL_EDGE_UDP_PEERS:-}" ;;
    esac
    (cd "$serving" && ./flags "$name" "${peers[@]}" >"$argv")
    mapfile -d '' -t words <"$argv"
    "$xkit/hirsel" build "${words[@]}" --frozen --target "${triples[$target]}" \
        --runtime "${shells[$target]}" --package-store core/vendor -o "$serving/$target/$name"
}
build_serving() {
    local target=$1 name
    local dir=$serving/$target
    mkdir "$dir"
    spawn "$target-host-run" serving_host "$target" hirsel_core_serving_main host.o host-run
    spawn "$target-executor" serving_host "$target" hirsel_core_executor_supervisor executor.o executor-supervisor \
        runtime/hirsel-executor-supervisor/*.hirsel
    spawn "$target-host-units" "$xkit/hirsel" build tools/serving-units --frozen --target "${triples[$target]}" \
        --runtime "${shells[$target]}" --dir . --grant Stderr -o "$dir/host-units"
    for name in "${serving_programs[@]}"; do
        # The pinned Store receiver is built by the retain driver below.
        if [[ $name == store_retain ]]; then
            install -m500 "$check/$target/hirsel-store-retain" "$dir/$name"
        else
            spawn "$target-$name" serving_program "$target" "$name"
        fi
    done
}
publish_serving() {
    local target=$1 name image
    local dir=$serving/$target
    local inspector=$PWD/$serving/flags
    (cd "$dir" && "$inspector" --inspect "$target")
    for name in "${linux_helpers[@]}"; do
        image=$dir/$name
        test -x "$image"
        readelf -Whl "$image" | awk '/Type:/ {pie=$2=="DYN"} /INTERP/ {interp=1} END {exit !pie || !interp}'
        test "$(readelf -Wd "$image" | awk '/NEEDED/ {print $NF}')" = '[libc.so.6]'
    done
    for name in "${linux_helpers[@]}"; do
        install -m500 "$dir/$name" "$out/$target/libexec/hirsel/$name"
    done
}
root=$PWD
check=$scratch/check
mkdir "$check"
cp -R "$receiver/driver" "$check/"
(cd "$check" && "$kit/hirsel" build driver --frozen --dir . --grant "ReadOnlyDir=$root" \
    --grant Stdin --grant Stdout --grant Stderr --grant Args -o check-retain)
"$work/rt-build" --runtime-build --emit=obj --target=linux-x86_64 <"$receiver/driver/launch.hirsel" >"$check/launch.o"
cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_retain_driver "$check/launch.o" -o "$check/launch"
(cd "$check" && ./launch ./check-retain stage project "$identity" "$identity" tools/hirsel-precompile)
await flags
for target in "${targets[@]}"; do
    (cd "$check" && ./launch ./check-retain build "$xkit" "$root" project "$target" "$target" "${shells[$target]}")
    (cd "$check" && ./launch ./check-retain linkage "$target")
    if [[ $target == linux-* ]]; then
        build_serving "$target"
    fi
done
while ((${#running[@]})); do reap; done
for target in "${targets[@]}"; do
    if [[ $target == linux-* ]]; then
        publish_serving "$target"
    else
        install -m500 "$check/$target/hirsel-store-retain" "$out/$target/libexec/hirsel/store_retain"
    fi
done
printf '%s\n' "$identity" >"$out/compiler"
