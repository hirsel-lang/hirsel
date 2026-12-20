#!/usr/bin/env bash
set -euo pipefail
tool=$(realpath "${1:?rt-build}")
cd "$(dirname "$0")/.."
mkdir -p .build/runtime
cp -r ../../runtime/. .build/runtime/
git -C ../.. archive 7c1e1333b0694b86d773d52c23fb82614ceb044d runtime/hirsel-direct-adapters | tar -x -C .build
native/operator.sh
cp native/services.hirsel .build/runtime/
(
    cd .build/runtime
    patch --quiet -p1 <../../native/resource.patch
    sed -i "s/if !seal_policy(policy, size) {/if !seal_policy(policy, size) \&\& !pack_tls_destination(policy, size) {/" hirsel-direct-adapters/bare/secret.hirsel
    sed -i 's/hirsel_core_host_io(/pack_stream(/g' hirsel-direct-adapters/bare/run.hirsel
    source inputs.sh
    runtime_inputs linux-x86_64 ordinary
    # The serving launcher has no recording grant or replay entry.
    sed -i '/^pub fn hirsel_core_os_run_recording(/,$d' hirsel-core-rt/bare/record.hirsel
    sed -i '$d' hirsel-core-rt/bare/record.hirsel
    sed -i -E 's/hirsel_core_sys_clock/hirsel_core_host_clock_gettime/g; s/hirsel_core_sys_/hirsel_core_host_sys_/g' hirsel-direct-adapters/{bare,platform}/*.hirsel
    # Keep the native replay providers internal where the packed launcher
    # installs its own grant table and lifetime rules.
    sed -i -E 's/\bhirsel_core_(host_connect|host_connect_unix|host_listen|host_op|host_udp_bind|host_udp_send|os_run|secret_drop|secret_hmac_sha256|secret_share|secret_verify_hmac_sha256|secret_wrap|socket_drop)\b/hpr_tape_\1/g; s/pub fn hpr_tape_/fn hpr_tape_/' hirsel-core-rt/bare/*.hirsel
    sed -i -E 's/\b(denied|sha512_iv)\b/pack_\1/g' hirsel-direct-adapters/bare/*.hirsel operator/*.hirsel
    for part in hirsel-direct-adapters/bare/*.hirsel; do
        if [[ $part != */abi.hirsel ]]; then inputs+=("$part"); fi
    done
    inputs+=(hirsel-direct-adapters/platform/linux.hirsel)
    for part in hirsel-rt-tls/pq/*.hirsel; do
        if [[ " ${inputs[*]} " != *" $part "* ]]; then inputs+=("$part"); fi
    done
    "$tool" --runtime-build --emit=obj --target=linux-x86_64 "${inputs[@]}" services.hirsel operator/*.hirsel >../core.o
)
for op in os_run_with_sources os_run_without_digest os_run_with_units host_op host_io hostfile_drop host_stat env_get; do
    echo "hirsel_core_$op hpr_core_$op"
done >.build/host.names
objcopy --redefine-syms=.build/host.names .build/core.o
gcc -Wall -Wextra -Werror -O2 -fPIC -I.build/include -c native/system.c -o .build/system.o
mkdir -p .build/runtime/hirsel-code-mod
cp -r mod/. .build/runtime/hirsel-code-mod/
platform=.build/runtime/hirsel-code-mod/platform
sed -i 's/total = total + rt.load32(spans + p + 8)/let name_end = rt.load32(spans + p + 8)\n        valid = valid \&\& name_end >= total \&\& name_end <= names\n        total = name_end/' "$platform/install.hirsel"
sed -i "s/== 257 || rt.load32(raw + 12) == 258/== 256 || rt.load32(raw + 12) == 257/" "$platform/module.hirsel"
cp native/provider.hirsel "$platform/"
cp native/slab.hirsel "$platform/sort.hirsel"
sed -i 's/fix_sections(out.text/slab_fix_sections(out.text/' "$platform/slab.hirsel"
git -C ../.. archive fec4a93cd582a7ac1086a36bd07dae2d81049320 runtime/hirsel-rt-host/native/linux_amd64.hirsel | tar -x -C .build
bash .build/runtime/hirsel-code-mod/platform/build.sh "$tool" .build/loader
cp ../../runtime/hirsel-rt-host/native/linux_amd64.hirsel .build/runtime/hirsel-rt-host/native/
nm -g --defined-only .build/loader/loader.o |
    awk '$3 ~ /^hirsel_core_code_/ {print $3, "hpr_pool_" substr($3,18)}' >.build/provider.names
# Loaded guests must use the kernel slot layout, including nested dispatch.
objcopy --redefine-syms=.build/provider.names .build/loader/code.o .build/pools.o
ld -r .build/{core,system,pools,loader/registry}.o -o .build/packed-core.o
cat native/kernel.abi native/kernel.hirsel | "$tool" --runtime-build --emit=obj >.build/kernel.o
native/decode.sh
ar rcsD .build/ordinary.a.new .build/{packed-core,kernel,entry.c.pic}.o
mv .build/ordinary.a{.new,}
