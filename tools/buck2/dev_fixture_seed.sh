#!/bin/sh
set -eu

umask 077
mkdir -p "$BUCK_SCRATCH_PATH" "$5"
work=$(cd "$BUCK_SCRATCH_PATH" && pwd)
compiler=$(cd "$1" && pwd)/hirsel
libraries=$(cd "$2" && pwd)
testdata=$(cd "$3" && pwd)
runtime=$(cd "$(dirname "$4")" && pwd)/$(basename "$4")
cache=$(cd "$5" && pwd)
LLVM_SYS_231_PREFIX=$(cd "$6" && pwd)
export LLVM_SYS_231_PREFIX TMPDIR="$work/tmp"
export XDG_CACHE_HOME="$cache" XDG_STATE_HOME="$cache/state"
source=$7
shift 7

mkdir -p "$TMPDIR"
/bin/sh "$testdata/dev_fixture.sh" "$libraries" "$testdata" "$work/workspace"
dev="$work/workspace/runner/.hirsel-dev"
mkdir -p "$dev/stores/1/app"
if [ "$1" = -- ]; then
    mkdir "$dev/code"
else
    test -s "$1/state/hirsel/store.key"
    test -s "$1/compiler/FORMAT"
    cp -RP "$1/." "$cache/"
    chmod -R u+rwX,go-rwx "$cache"
    mv "$cache/compiler" "$cache/code" "$dev/"
    shift
fi
test "$1" = --
shift
test "$#" -gt 0
cd "$work/workspace"
place=runner/dev_place.hirsel
case "$source" in
    diff|watch)
        /bin/sh "$testdata/dev_diff_fixture.sh" "$testdata" "$place"
        if [ "$source" = watch ]; then
            awk '!d && $0 == "    Ok(input.v)" { $0 = "    Ok(input.v + 1u64)"; d = 1 }
                 { print } END { if (!d) exit 1 }' "$place" > "$place.new"
            mv "$place.new" "$place"
        fi
        ;;
    [0-4])
        grep -qF 'DEV_FIXTURE_RELEASE: u64 = 0u64' "$place"
        sed "s/DEV_FIXTURE_RELEASE: u64 = 0u64/DEV_FIXTURE_RELEASE: u64 = ${source}u64/" "$testdata/dev_place.hirsel" > "$place"
        ;;
    *) exit 2 ;;
esac

net="Net=Listen 127.0.0.1/32 0-65535"
udp="$net;UdpBind 127.0.0.1/32 32000-32000"
build() {
    backend=$1
    grant=$2
    shift 2
    "$compiler" build "$work/workspace/runner" --store "$dev/compiler" --dir "$dev/stores/1/app" \
        --backend "$backend" --source-core --source-std --runtime "$runtime" --libraries "$work/workspace/libraries" \
        --set build.root_limit=1610612736 --set place.n_place=8388608 \
        --grant Clock --grant Random --grant Telemetry --grant Tasks --grant Process --grant Stderr --grant "$grant" \
        "$@" --output "$work/place" > /dev/null
}
for mode do
    case "$mode" in
        executable) build cranelift "$net" ;;
        module) build cranelift "$net" --emit module --code-store "$dev/code" ;;
        llvm) build llvm "$net" ;;
        fault) build cranelift "$udp" ;;
        dedicated) build cranelift "$udp;Resolve localhost" ;;
        *) exit 2 ;;
    esac
done
mv "$dev/compiler" "$dev/code" "$cache/"
