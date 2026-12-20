#!/usr/bin/env bash
set -euo pipefail
here=$(dirname "$(realpath "$0")")
cd "${1:?build directory}"
cc=cc
runner=()
if [[ ${2:-} == aarch64 ]]; then
    cc=aarch64-linux-gnu-gcc
    runner=(qemu-aarch64-static -L /usr/aarch64-linux-gnu)
fi
awk -f "$here/../signatures.awk" - capabilities.hirsel <<'ABI'
host_resolve Outcome(ctx,u64,ptr,ptr,u8,u64,u64,u64)
net_narrow_begin Outcome(ctx,u64,u64)
net_narrow_resolve Outcome(ctx,u64,ptr,u64)
net_narrow_end Outcome(ctx,u64,u64)
ABI
"$cc" -std=c11 -O2 -Wall -Wextra -Werror "$here/resolver.c" runtime.a -pthread -Wl,-z,noexecstack -o resolver
nm -u runtime.o > resolver.undefined
if grep -E 'get(addrinfo|hostbyname)|res_(query|search)' resolver.undefined; then exit 1; fi
"${runner[@]}" ./resolver
