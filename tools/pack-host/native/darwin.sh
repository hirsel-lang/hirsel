#!/usr/bin/env bash

set -euo pipefail
tool=$(realpath "${1:?rt-build}")
cd "$(dirname "$0")/.."
H=${HIRSEL:-$HOME/.hirsel/bin/hirsel}
out=$PWD/.build/darwin
mkdir -p "$out/workspace"
target=aarch64-apple-darwin
(
    cd .build/runtime
    source inputs.sh
    runtime_inputs darwin-arm64 sdk
    for part in hirsel-direct-adapters/bare/*.hirsel; do
        if [[ $part != */abi.hirsel ]]; then inputs+=("$part"); fi
    done
    inputs+=(hirsel-direct-adapters/platform/darwin.hirsel)
    for part in hirsel-rt-tls/pq/*.hirsel; do
        if [[ " ${inputs[*]} " != *" $part "* ]]; then inputs+=("$part"); fi
    done
    "$tool" --runtime-build --emit=obj --target=darwin-arm64 "${inputs[@]}" services.hirsel operator/*.hirsel >"$out/core.o"
)
headers=${DARWIN_HEADERS:-$HOME/.local/share/zig-0.15.2/lib/libc/include/any-macos-any}
lib=$(realpath "${LIBSYSTEM_TBD:?supply arm64 libSystem.tbd}")
cc=(clang-21 --target=arm64-apple-macos11 -isystem "$headers" -fno-autolink -fno-ident -U_FORTIFY_SOURCE -D_FORTIFY_SOURCE=0 -O2 -Wall -Wextra -Werror -Wno-unterminated-string-initialization -I.build -I.build/include -I.build/pack-runtime)
sed -E 's/^/_/;s/ / _/' .build/host.names >"$out/host.names"
llvm-objcopy-21 --redefine-syms="$out/host.names" "$out/core.o"
(
    cd .build/runtime/hirsel-code-mod
    {
        sed '/^\/\/ The immutable/,/^\/\/ Serialize/d; /pub fn hirsel_core_slot_execute/,$d' native/slots.hirsel | sed '$d'
        cat platform/pools.hirsel platform/provider.hirsel
        echo '@private_kernel'
        sed -n '/^fn check_descriptor(/,/^}/p' platform/install.hirsel
    } | sed -E 's/rt.syscall\(24\)/c.sched_yield()/g; s/rt.syscall\(9, 0, n, 3, 34, 0 - 1, 0\)/c.hpr_pages(n)/g;
        s/rt.syscall\(11, /c.munmap(/g; s/rt.syscall\(3, /c.hpr_close_mapping(/g;
        s/hirsel_core_host_close/c.hpr_close_mapping/g;
        s/rt.sys_errno\(p\) == 0/p != 0/' >"$out/pools.hirsel"
    "$tool" --runtime-build --target=darwin-arm64 --emit=obj <"$out/pools.hirsel" >"$out/pools.o"
)
sed -E 's/^/_/;s/ / _/' .build/provider.names >"$out/provider.names"
llvm-objcopy-21 --redefine-sym _hirsel_core_open_pool=_hirsel_pack_open_pool --redefine-syms="$out/provider.names" "$out/pools.o"
cat native/kernel.abi native/kernel.hirsel | "$tool" --runtime-build --target=darwin-arm64 --emit=obj >"$out/kernel.o"
native/decode.sh "$target" "$out"
native/objects.sh "$tool" darwin-arm64 system "$out/system.o"
# Keep the platform calls outside the compiler's portable FFI inventory in the runtime.
: >"$out/system.names"
for op in fchmodat fsync getegid getpagesize mkstemp ntp_gettime recvfrom setitimer sigprocmask; do
    echo "_$op _hirsel_core_darwin_$op" >>"$out/system.names"
    printf '.globl _hirsel_core_darwin_%s\n_hirsel_core_darwin_%s: b _%s\n' "$op" "$op" "$op"
done >"$out/libSystem.s"
printf '.section __DATA,__mod_init_func,mod_init_funcs\n.p2align 3\n.quad _hirsel_core_pack_loader\n' >>"$out/libSystem.s"
"${cc[@]}" -c "$out/libSystem.s" -o "$out/libSystem.o"
llvm-ar-21 rcsD "$out/ordinary.a" "$out"/{core,system,libSystem,pools,kernel,entry.c.pic}.o
awk -f native/imports.awk native/pack.abi <(llvm-nm-21 -g --defined-only "$out/ordinary.a" | sed 's/ _/ /') mod/rows.hirsel >"$out/imports.hirsel"
native/objects.sh "$tool" darwin-arm64 pack "$out/pack.o" "$out/imports.hirsel"
for part in pack_spawn pack_cgroup pack_exec; do
    "${cc[@]}" -c ".build/pack-runtime/$part.c" -o "$out/$part.o"
done
archive=runtime-$target.a
rm -f "$out/$archive"
llvm-ar-21 rcsD "$out/$archive" "$out"/{pack_spawn,pack_cgroup,pack_exec,pack}.o
cp -r host mod pack-ops pack-runtime evaluator source unicode hirsel.hcfg hirsel.lock "$out/workspace/"
for item in "pack-ops/pack-$target.a" "pack-runtime/$archive"; do
    file="$out/workspace/$item"
    if [[ $item == pack-runtime/* ]]; then cp "$out/$archive" "$file"; fi
    llvm-objcopy-21 --redefine-syms="$out/system.names" "$file"
    pin=$(sha256sum "$file" | cut -d' ' -f1)
    sed -i "/file: \"${item#*/}\"/{n;s/[a-f0-9]\\{64\\}/$pin/;}" "$(dirname "$file")/hirsel.hcfg"
done
ln -sf "$lib" "$out/libSystem.tbd"
cp -r "${DARWIN_FRAMEWORKS:?Apple framework search directory}"/{CoreFoundation,Security}.framework "$out/"
cat >"$out/link" <<'DRIVER'
#!/usr/bin/env bash
exec clang-21 --target=arm64-apple-macos11 -fuse-ld=/usr/bin/ld64.lld-21 -nostdlib -Wl,-dead_strip_dylibs -F"$(dirname "$0")" -L"$(dirname "$0")" "$@" -lSystem
DRIVER
chmod 700 "$out/link"
"$H" build "$out/workspace/host" --frozen --target "$target" --backend cranelift --runtime "$out/ordinary.a" --cc "$out/link" -o "$out/pack-host"
