#!/bin/sh
set -eu
cd "$(dirname "$0")"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
"${HIRSEL:-hirsel}" inspect . --foreign-header local/pack_runtime@0/native > "$stage/native.h"

compile() {
    target=$1
    shift
    for part in pack_spawn pack_cgroup pack_exec; do
        clang-21 -std=c11 -O2 -Wall -Wextra -Werror -Wno-unterminated-string-initialization -fPIC -D_FORTIFY_SOURCE=0 -fno-ident -fno-autolink \
            -I "$stage" "$@" -c "$part.c" -o "$stage/$part.o"
    done
    archive="runtime-$target.a"
    llvm-ar-21 rcsD "$stage/$archive" "$stage/pack_spawn.o" "$stage/pack_cgroup.o" "$stage/pack_exec.o"
    cp "$stage/$archive" .
    sha256sum "$archive"
}

compile x86_64-unknown-linux-gnu --target=x86_64-unknown-linux-gnu
compile aarch64-unknown-linux-gnu --target=aarch64-unknown-linux-gnu --sysroot=/usr/aarch64-linux-gnu
compile aarch64-apple-darwin --target=arm64-apple-macos11 \
    -isystem "${DARWIN_HEADERS:?Zig 0.15.2 lib/libc/include/any-macos-any}"
