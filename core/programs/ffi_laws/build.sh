#!/bin/sh
set -eu
darwin_kit=
if [ "${1:-}" = --darwin ]; then
    if [ "$#" -lt 3 ]; then
        echo 'usage: build.sh --darwin KIT SCRATCH [hirsel inspect options]' >&2
        exit 2
    fi
    darwin_kit=$(cd "$2" && pwd)
    mkdir -p -- "$3"
    darwin_scratch=$(cd "$3" && pwd)
    shift 3
fi
cd "$(dirname "$0")"
compiler=${HIRSEL:-hirsel}
if [ -n "$darwin_kit" ]; then
    . "$darwin_kit/foreign-env.sh"
    darwin_setup "$darwin_scratch"
else
    llvm=${LLVM_SYS_231_PREFIX:?set LLVM_SYS_231_PREFIX to the pinned LLVM tree}
    stage=$(mktemp -d)
fi
trap 'rm -rf "$stage"' EXIT
"$compiler" inspect . --foreign-header hirsel.ai/ffi_laws@1/native "$@" > "$stage/native.h"
if [ -n "$darwin_kit" ]; then
    "$darwin_kit/darwin-cc" -std=c11 -O2 -fPIC \
        -I "$stage" -c laws.c -o "$stage/laws.o"
    archive=libffi_laws-aarch64-apple-darwin.a
    "$darwin_kit/foreign-archive.sh" --native "$stage/$archive" "$stage/laws.o"
    cp "$stage/$archive" "$archive"
    exit
fi
"$llvm/bin/clang" --target=x86_64-unknown-linux-gnu -std=c11 -O2 -fPIC -fno-ident \
    -I "$stage" -c laws.c -o "$stage/laws.o"
"$llvm/bin/llvm-ar" rcs "$stage/libffi_laws.a" "$stage/laws.o"
cp "$stage/libffi_laws.a" libffi_laws.a
for lane in gate own initial; do
    case $lane in
    gate) source=gate header=gate prefix=hfg_ initial=0 ;;
    own) source=lane header=lane prefix=hfo_ initial=0 ;;
    initial) source=lane header=lane prefix=hfi_ initial=1 ;;
    esac
    "$compiler" inspect lanes --foreign-header "hirsel.ai/ffi_lanes@1/$lane" "$@" > "$stage/$header.h"
    "$llvm/bin/clang" --target=x86_64-unknown-linux-gnu -std=c11 -O2 -fPIC -fno-ident \
        -DPREFIX="$prefix" -DINITIAL="$initial" -I "$stage" -c "lanes/$source.c" -o "$stage/$lane.o"
    rm -f "$stage/lib$lane.a"
    "$llvm/bin/llvm-ar" rcs "$stage/lib$lane.a" "$stage/$lane.o"
    cp "$stage/lib$lane.a" "lanes/lib$lane.a"
done
