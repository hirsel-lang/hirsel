#!/bin/bash
set -eu
cd "$(dirname "$0")"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
compiler=${HIRSEL:-hirsel}
"$compiler" inspect . --foreign-header local/pack_runtime@0/native > "$stage/native.h"
flags=(-std=c11 -O1 -g -Wall -Wextra -Werror -Wno-unterminated-string-initialization -I "$stage")
clang-21 "${flags[@]}" pack_spawn.c probe.c -o "$stage/probe"
clang-21 "${flags[@]}" -fsanitize=address,undefined -fno-sanitize-recover=all \
    pack_spawn.c pack_cgroup.c test.c "../pack-ops/pack-$(uname -m)-unknown-linux-gnu.a" -o "$stage/test"
"$stage/test" "$stage/probe" "${DELEGATED_PARENT:-/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)/..}"
clang-21 "${flags[@]}" -fsanitize=address,undefined -fno-sanitize-recover=all \
    pack_exec.c fixture.c exec_test.c -pthread -o "$stage/exec_test"
"$stage/exec_test"
