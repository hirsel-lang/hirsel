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
build() {
    cc -std=c11 -O2 -fPIC -fno-ident -I "$stage" "$@"
}
build -c laws.c -o "$stage/laws.o"
ar rcsD "$stage/libffi_laws.a" "$stage/laws.o"
cp "$stage/libffi_laws.a" libffi_laws.a
"$compiler" inspect base --foreign-header hirsel.ai/ffi_base@1/native "$@" > "$stage/native.h"
"$llvm/bin/clang" --target=x86_64-unknown-linux-gnu -std=c11 -O2 -fPIC -fno-ident \
    -I "$stage" -c base/base_libraries.c -o "$stage/base_libraries.o"
"$llvm/bin/llvm-ar" rcs "$stage/libffi_base.a" "$stage/base_libraries.o"
cp "$stage/libffi_base.a" base/libffi_base.a
for lane in gate own initial; do
    case $lane in
    gate) source=gate header=gate prefix=hfg_ initial=0 ;;
    own) source=lane header=lane prefix=hfo_ initial=0 ;;
    initial) source=lane header=lane prefix=hfi_ initial=1 ;;
    esac
    "$compiler" inspect lanes --foreign-header "hirsel.ai/ffi_lanes@1/$lane" "$@" > "$stage/$header.h"
    build -DPREFIX="$prefix" -DINITIAL="$initial" -c "lanes/$source.c" -o "$stage/$lane.o"
    ar rcsD "$stage/lib$lane.a" "$stage/$lane.o"
    cp "$stage/lib$lane.a" "lanes/lib$lane.a"
done
