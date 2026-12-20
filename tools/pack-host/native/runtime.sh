#!/usr/bin/env bash
set -euo pipefail
tool=$(realpath "${1:?rt-build}")
cd "$(dirname "$0")/.."
mkdir -p .build/runtime
cp -r ../../runtime/. .build/runtime/
cp -R native/adapters/. .build/runtime/hirsel-direct-adapters/
cp .build/runtime/hirsel-direct-shells/adapters/poly1305.hirsel .build/runtime/hirsel-direct-adapters/bare/
native/operator.sh
cp native/services.hirsel .build/runtime/
(
    cd .build/runtime
    patch --quiet -p1 <../../native/resource.patch
    source inputs.sh
    # The serving launcher has no recording grant.
    runtime_inputs linux-x86_64 sdk
    # Keep the native replay providers internal where the packed launcher
    # installs its own grant table and lifetime rules.
    sed -i -E 's/\bhirsel_core_(host_connect|host_connect_unix|host_listen|host_op|host_udp_bind|host_udp_send|os_run|secret_drop|secret_hmac_sha256|secret_share|secret_verify_hmac_sha256|secret_wrap|socket_drop)\b/hpr_tape_\1/g; s/pub fn hpr_tape_/fn hpr_tape_/' hirsel-core-rt/bare/*.hirsel
    for part in hirsel-direct-adapters/bare/*.hirsel; do
        if [[ $part != */abi.hirsel ]]; then inputs+=("$part"); fi
    done
    inputs+=(hirsel-direct-adapters/platform/linux.hirsel)
    for part in hirsel-rt-tls/pq/*.hirsel; do
        if [[ " ${inputs[*]} " != *" $part "* ]]; then inputs+=("$part"); fi
    done
    "$tool" --runtime-build --emit=obj --target=linux-x86_64 "${inputs[@]}" services.hirsel operator/*.hirsel >../core.o
)
for op in os_run_with_sources os_run_without_digest os_run_with_units os_run_foreign_with_sources os_directory_ops host_op host_io hostfile_drop host_stat host_rename host_rename_dir env_get; do
    echo "hirsel_core_$op hpr_core_$op"
done >.build/host.names
objcopy --redefine-syms=.build/host.names .build/core.o
native/objects.sh "$tool" linux-x86_64 system "$PWD/.build/system.o"
mkdir -p .build/runtime/hirsel-code-mod
cp -R native/loader/. .build/runtime/hirsel-code-mod/
cp mod/rows.hirsel .build/runtime/hirsel-code-mod/
platform=.build/runtime/hirsel-code-mod/platform
cp native/provider.hirsel "$platform/"
cp native/slab.hirsel "$platform/sort.hirsel"
bash .build/runtime/hirsel-code-mod/platform/build.sh "$tool" .build/loader
nm -g --defined-only .build/loader/loader.o |
    awk '$3 ~ /^hirsel_core_code_/ {print $3, "hpr_pool_" substr($3,18)}' >.build/provider.names
# Loaded guests must use the kernel slot layout, including nested dispatch.
objcopy --redefine-syms=.build/provider.names .build/loader/code.o .build/pools.o
cc -c native/init.S -o .build/init.o
ld -r .build/{core,system,init,pools,loader/registry}.o -o .build/packed-core.o
cat native/kernel.abi native/kernel.hirsel | "$tool" --runtime-build --emit=obj >.build/kernel.o
native/decode.sh
ar rcsD .build/ordinary.a.new .build/{packed-core,kernel,entry.c.pic}.o
mv .build/ordinary.a{.new,}
