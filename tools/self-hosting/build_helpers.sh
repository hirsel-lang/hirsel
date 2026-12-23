#!/usr/bin/env bash
# Cross-build all desktop helpers with the same compiler identity as the kit.
# Linux x86-64 is always built. The optional third argument is `linux-arm64` to
# add that target, or the pinned downloads directory holding the Zig libSystem.tbd
# by SHA-256 to add it and Darwin. Independent builds run at most HIRSEL_JOBS (default 4) at once.
# Arguments after the output directory name the only serving helpers to build, for Linux x86-64.
set -euo pipefail
export LC_ALL=C
kit=$(realpath "${1:?pass the prepared x86-64 kit with toolchain/tasks-shell}")
work=$(realpath "${2:?pass the directory with rt-build and unified archives}")
downloads=${3:-}
out=$(realpath -m "${4:?pass a fresh output directory}")
only=("${@:5}")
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
    (
        job_status=$logs/$name.status
        trap 'echo $? >"$job_status"' EXIT
        "$@"
    ) >"$logs/$name" 2>&1 &
    running[$!]=$name
}
# Collect the next job to finish and print its log. After a failure, let the
# others finish, then show the failed log and exit with its status.
reap() {
    local pid status name
    # Bash before 5.1 cannot name the job that `wait -n` collected.
    while true; do
        for pid in "${!running[@]}"; do
            kill -0 "$pid" 2>/dev/null || break 2
        done
        wait -n || true
    done
    name=${running[$pid]}
    # A killed job leaves no status.
    status=$(cat "$logs/$name.status") || status=1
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
sdk=$downloads
if [[ -n $downloads && $downloads != linux-arm64 ]]; then
    downloads=$(realpath "$downloads")
    zig=$downloads/$(jq -er '.link_kit["libSystem-tbd"].sha256' tools/native-toolchain/native.lock.json)
    test -f "$zig"
    sdk=$zig
fi
tests=$(mktemp -d native-tests-XXXXXXXX.tmp)
trap 'wait; rm -rf -- "$scratch" "$tests"' EXIT
make -sf runtime/tests/Makefile OUT="$tests/rt" HIRSEL="$kit/hirsel" RT_BUILD="$work/rt-build"
runtime=("$tests/rt/host" "$tests/rt/driver")
"${runtime[@]}" inventory targets "$sdk" >"$tests/targets"
mapfile -t targets <"$tests/targets"
"${runtime[@]}" inventory programs >"$tests/serving_programs"
mapfile -t serving_programs <"$tests/serving_programs"
"${runtime[@]}" inventory helpers >"$tests/linux_helpers"
mapfile -t linux_helpers <"$tests/linux_helpers"
if ((!${#only[@]})); then
    spawn exec-helper env HIRSEL="$kit/hirsel" "${runtime[@]}" exec-helper runtime "$work/rt-build" "$work" "$out" "$sdk"
    spawn confine-launcher "${runtime[@]}" confine-launcher runtime "$work/rt-build" "$out" "$sdk"
    spawn precompile bash tools/hirsel-precompile/build.sh "$kit" "$work/rt-build" "$work" "$sdk" "$out" "${targets[@]}"
    spawn prof env HIRSEL="$kit/hirsel" "${runtime[@]}" --prof runtime "$work/rt-build" kits "$kit" "$work" "$sdk" "$out"
fi

# The Store receiver is a native Tasks program. Build every target with a
# private kit copy that stages the matching Sim shell under toolchain/targets.
receiver=runtime/hirsel-store-retain
xkit=$scratch/kit
mkdir "$xkit"
cp -R "$kit/hirsel" "$kit/toolchain" "$xkit/"
declare -A shells=([linux-x86_64]=$xkit/toolchain/tasks-shell)
if [[ -n $sdk ]]; then
    shells[linux-arm64]=$xkit/toolchain/targets/aarch64-unknown-linux-gnu/tasks-shell
fi
if [[ $sdk == /* ]]; then
    "${runtime[@]}" direct runtime "$work/rt-build" "$tests/mac" "$kit/hirsel" darwin-arm64 "$sdk"
    "${runtime[@]}" stage-darwin runtime "$work/rt-build" "$xkit" "$tests/mac" "$zig"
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
common=(runtime/hirsel-serving-linux/*.hirsel runtime/hirsel-rt-host/native/linux_amd64.hirsel
    runtime/hirsel-rt-tls/bare/sha256.hirsel
    runtime/hirsel-launcher-shell/linux/resolver{,_abi,_image}.hirsel
    runtime/hirsel-launcher-shell/native/resolve_names.hirsel)
# Link host image $4 from object $3 of the common runtime sources and the rest.
serving_host() {
    local dir=$serving/$1 target=$1 main=$2 object=$3 image=$4
    shift 4
    "$work/rt-build" --runtime-build --emit=obj --target="$target" "${common[@]}" "$@" >"$dir/$object"
    "$work/rt-build" --runtime-link --target="$target" --emit=program "$main" "$dir/$object" >"$dir/$image"
    chmod 500 "$dir/$image"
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
    "$xkit/hirsel" build "${words[@]}" --locked --target "${triples[$target]}" \
        --runtime "${shells[$target]}" --package-store core/vendor -o "$serving/$target/$name"
}
build_pack() {
    local target=$1 dir=$serving/$1
    local arch=x86_64
    if [[ $target == linux-arm64 ]]; then arch=aarch64; fi
    "${runtime[@]}" direct runtime "$work/rt-build" "$dir/direct" "$kit/hirsel" "$arch"
    make -sf tools/pack-host/Makefile OUT="$dir" TARGET="$target" RT_BUILD="$work/rt-build" \
        HIRSEL="$xkit/hirsel" KIT_HIRSEL="$kit/hirsel" TRIPLE="${triples[$target]}" SHELL_IMAGE="${shells[$target]}"
}
build_host_run() {
    spawn "$1-pack" build_pack "$1"
    spawn "$1-host-run" serving_host "$1" hirsel_core_serving_main host.o host-run
}
build_serving() {
    local target=$1 name
    local dir=$serving/$target
    mkdir "$dir"
    build_host_run "$target"
    spawn "$target-job-launcher" serving_host "$target" hirsel_core_job_launcher job-launcher.o job-launcher \
        runtime/hirsel-job-launcher/*.hirsel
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
    shift
    for name; do
        image=$dir/$name
        test -x "$image"
        readelf -Whl "$image" | awk '/Type:/ {pie=$2=="DYN"} /INTERP/ {interp=1} END {exit !pie || !interp}'
        # Threads and dynamic loading have libraries of their own in glibc 2.28.
        readelf -Wd "$image" | awk '/NEEDED/ {
            if ($NF == "[libc.so.6]") libc=1
            else if ($NF != "[libpthread.so.0]" && $NF != "[libdl.so.2]") bad=1
        } END {exit bad || !libc}'
    done
    for name; do
        install -D -m500 "$dir/$name" "$out/$target/libexec/hirsel/$name"
    done
}
if ((${#only[@]})); then
    await flags
    mkdir "$serving/linux-x86_64"
    if [[ " ${only[*]} " == *" host-run "* ]]; then
        for name in pack-worker pack-check assembly-worker packed-place; do
            if [[ " ${only[*]} " != *" $name "* ]]; then only+=("$name"); fi
        done
    fi
    for name in "${only[@]}"; do
        case $name in
            host-run) build_host_run linux-x86_64 ;;
            pack-worker|pack-check|assembly-worker|packed-place) ;; # built together with host-run
            *) spawn "linux-x86_64-$name" serving_program linux-x86_64 "$name" ;;
        esac
    done
    while ((${#running[@]})); do reap; done
    publish_serving linux-x86_64 "${only[@]}"
    exit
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
await flags
for target in "${targets[@]}"; do
    (cd "$check" && ./launch ./check-retain build "$xkit" "$root" project "$target" "$target" "${shells[$target]}")
    (cd "$check" && ./launch ./check-retain linkage "$target" "$work/rt-build")
    if [[ $target == linux-* ]]; then
        build_serving "$target"
    fi
done
while ((${#running[@]})); do reap; done
for target in "${targets[@]}"; do
    if [[ $target == linux-* ]]; then
        (cd "$serving/$target" && ../flags --inspect "$target")
        publish_serving "$target" "${linux_helpers[@]}"
    else
        install -m500 "$check/$target/hirsel-store-retain" "$out/$target/libexec/hirsel/store_retain"
    fi
done
printf '%s\n' "$identity" >"$out/compiler"
