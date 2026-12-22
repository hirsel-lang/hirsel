#!/bin/sh
set -eu
cd "$(dirname "$0")"
compiler=${HIRSEL:-hirsel}
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
"$compiler" inspect . --foreign-header hirsel.ai/ffi_laws@1/native "$@" > "$stage/native.h"
if [ "$(uname -s)" = Darwin ]; then
    archive=libffi_laws-aarch64-apple-darwin.a
    cc -mmacosx-version-min=26.0 -std=c11 -O2 -fPIC -I "$stage" -c laws.c -o "$stage/laws.o"
    ar rcs "$stage/$archive" "$stage/laws.o"
    cp "$stage/$archive" "$archive"
    exit
fi
# Each archive is built for x86-64 with the host tools and for AArch64 with the GNU cross tools.
archive() {
    path=$1 name=$2
    shift 2
    cc -std=c11 -O2 -fPIC -fno-ident -I "$stage" "$@" -o "$stage/$name.o"
    ar rcsD "$stage/x86.a" "$stage/$name.o"
    cp "$stage/x86.a" "$path.a"
    aarch64-linux-gnu-gcc -std=c11 -O2 -fPIC -fno-ident -mno-outline-atomics -I "$stage" "$@" -o "$stage/$name.o"
    aarch64-linux-gnu-ar rcsD "$stage/arm.a" "$stage/$name.o"
    cp "$stage/arm.a" "$path-aarch64-unknown-linux-gnu.a"
    rm "$stage/x86.a" "$stage/arm.a"
}
archive libffi_laws laws -c laws.c
"$compiler" inspect base --foreign-header hirsel.ai/ffi_base@1/native "$@" > "$stage/native.h"
archive base/libffi_base base_libraries -c base/base_libraries.c
for lane in gate own initial; do
    case $lane in
    gate) source=gate header=gate prefix=hfg_ initial=0 ;;
    own) source=lane header=lane prefix=hfo_ initial=0 ;;
    initial) source=lane header=lane prefix=hfi_ initial=1 ;;
    esac
    "$compiler" inspect lanes --foreign-header "hirsel.ai/ffi_lanes@1/$lane" "$@" > "$stage/$header.h"
    archive "lanes/lib$lane" "$lane" -DPREFIX="$prefix" -DINITIAL="$initial" -c "lanes/$source.c"
done
