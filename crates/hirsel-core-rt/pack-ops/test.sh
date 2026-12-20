#!/bin/sh
set -eu
cd "$(dirname "$0")"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
compiler=${HIRSEL:-hirsel}
"$compiler" inspect . --foreign-header local/pack_ops@0/native > "$stage/native.h"
clang-21 -std=c11 -O1 -g -Wall -Wextra -Werror -Wno-unterminated-string-initialization \
    -fsanitize=address,undefined -fno-sanitize-recover=all -I "$stage" \
    sockets.c test.c -pthread -Wl,--wrap=fsync -o "$stage/test"
"$stage/test" 3<&-
