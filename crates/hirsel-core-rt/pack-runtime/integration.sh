#!/bin/bash
set -eu
cd "$(dirname "$0")"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
compiler=${HIRSEL:-hirsel}
mkdir "$stage/pack-ops" "$stage/pack-runtime"
cp ../pack-ops/{hirsel.hcfg,*.hirsel,*.a} "$stage/pack-ops"
cp hirsel.hcfg *.hirsel *.a "$stage/pack-runtime"
cp -r integration "$stage"
echo 'pkg_v1.Workspace(members: ["pack-ops", "pack-runtime", "integration"])' > "$stage/hirsel.hcfg"
"$compiler" test "$stage/integration" --grant Foreign=local/pack_ops@0/pack/Host \
    --grant Foreign=local/pack_runtime@0/runtime/Host --rerun --filter /probe/ -j2 --test-timeout 300
echo 'pub fn fixture(f: Foreign[runtime.Host], command: u32) -> i32' >> "$stage/pack-runtime/native.hirsel"
"$compiler" inspect "$stage/pack-runtime" --foreign-header local/pack_runtime@0/native > "$stage/native.h"
for part in pack_spawn pack_cgroup pack_exec fixture; do
    clang-21 -std=c11 -O2 -Wall -Wextra -Werror -Wno-unterminated-string-initialization \
        -fPIC -fno-ident -I "$stage" -c "$part.c" -o "$stage/$part.o"
done
archive="$stage/pack-runtime/runtime-$(uname -m)-unknown-linux-gnu.a"
llvm-ar-21 rcsD "$archive" "$stage"/*.o
pin=$(sha256sum "$archive" | cut -d' ' -f1)
sed -i "/file: \"$(basename "$archive")\"/{n;s/[a-f0-9]\{64\}/$pin/;}" "$stage/pack-runtime/hirsel.hcfg"
cp integration/exec_laws.hirsel "$stage/pack-runtime/laws.hirsel"
"$compiler" test "$stage/pack-runtime" --grant Foreign=local/pack_runtime@0/runtime/Host \
    --rerun --filter /runtime/serving_and_prepare -j2 --test-timeout 300
