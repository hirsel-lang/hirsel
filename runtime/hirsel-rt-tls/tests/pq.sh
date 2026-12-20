#!/usr/bin/env bash
# Exercise the runtime kernels through checked Hirsel loans. Foreign
# tests run live (--rerun), since recording builds refuse native calls.
set -euo pipefail
lib=$(realpath "${1:?pass libhirsel_pq_linux_x86_64.a}")
hirsel=$(realpath "${2:?pass hirsel}")
shift 2
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp tests/pq/*.hirsel "$work"
fixtures=$(realpath ../../core/core/tests/vectors)
manifest=tests/pq/hirsel.hcfg.in
sed "s/ARCHIVE_DIGEST/$(printf '%064d' 0)/" "$manifest" >"$work/hirsel.hcfg"
"$hirsel" inspect "$work" --foreign-header local/pq_laws@0/native "$@" >"$work/native.h"
cc -std=c11 -O2 -Wall -Wextra -Werror -fPIC -I"$work" -Inative -c tests/pq/adapter.c -o "$work/adapter.o"
ar p "$lib" runtime.o >"$work/pq.o"
test -z "$(nm -u "$work/pq.o")"
ld -r "$work/adapter.o" "$work/pq.o" -o "$work/combined.o"
objcopy -w -L 'hirsel_core_*' "$work/combined.o" "$work/laws.o"
ar rcs "$work/libpq_laws.a" "$work/laws.o"
read -r digest _ < <(sha256sum "$work/libpq_laws.a")
sed "s/ARCHIVE_DIGEST/$digest/" "$manifest" >"$work/hirsel.hcfg"
cd "$work"
"$hirsel" test . --rerun --fixture "d=$fixtures" --grant Foreign=local/pq_laws@0/access/Kernels --test-cache "$work/cache" -j 2 --test-timeout 300 "$@"
