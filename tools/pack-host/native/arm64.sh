#!/usr/bin/env bash
# Build the Linux ARM64 application from the same staged sources as x86-64.
set -euo pipefail
tool=$(realpath "${1:?rt-build}")
cd "$(dirname "$0")/.."
H=${HIRSEL:-$HOME/.hirsel/bin/hirsel}
out=$PWD/.build/arm64
mkdir -p "$out"/{static,workspace}
cc=aarch64-linux-gnu-gcc
target=aarch64-unknown-linux-gnu
(
    cd .build/runtime
    source inputs.sh
    runtime_inputs linux-arm64 ordinary
    for part in hirsel-direct-adapters/bare/*.hirsel; do
        if [[ $part != */abi.hirsel ]]; then inputs+=("$part"); fi
    done
    inputs+=(hirsel-direct-adapters/platform/linux.hirsel)
    for part in hirsel-rt-tls/pq/*.hirsel; do
        if [[ " ${inputs[*]} " != *" $part "* ]]; then inputs+=("$part"); fi
    done
    "$tool" --runtime-build --emit=obj --target=linux-arm64 "${inputs[@]}" services.hirsel operator/*.hirsel >"$out/core.o"
)
llvm-objcopy --redefine-syms=.build/host.names "$out/core.o"
"$cc" -Wall -Wextra -Werror -O2 -fPIC -I.build/include -c native/system.c -o "$out/system.o"
(
    cd .build/runtime/hirsel-code-mod
    {
        awk '/^pub fn hirsel_core_host_(close|memfd|seal)\(/ { print "@private_kernel"; include=1 }
             include { print }
             /^}/ { include=0 }' ../hirsel-rt-host/native/linux_amd64.hirsel
        cat native/slots.hirsel platform/*.hirsel
    } |
        sed -e 's/^pub fn hirsel_core_host_/fn host_/' -e 's/hirsel_core_host_/host_/g' \
            -e 's/rt.syscall(135, 0xffffffff)/c.personality(0xffffffff)/g' \
            -e 's/rt.load32(stat + 24)/rt.load32(stat + 16)/g' |
        "$tool" --runtime-build --target=linux-arm64 --emit=obj >"$out/code.o"
)
llvm-objcopy --redefine-sym hirsel_core_open_pool=hirsel_pack_open_pool --redefine-syms=.build/provider.names "$out/code.o"
cat native/registry-arm64.S >"$out/registry.s"
sed -n '/^addresses:$/,$p' .build/loader/registry.s | tail -n +2 >>"$out/registry.s"
"$cc" -fPIC -c "$out/registry.s" -o "$out/registry.o"
aarch64-linux-gnu-ld -r "$out"/{core,system,code,registry}.o -o "$out/packed-core.o"
cat native/kernel.abi native/kernel.hirsel | "$tool" --runtime-build --target=linux-arm64 --emit=obj >"$out/kernel.o"
native/decode.sh "$target" "$out" aarch64-linux-gnu-
llvm-ar rcsD "$out/ordinary.a" "$out"/{packed-core,kernel,entry.c.pic}.o
cp -r host mod pack-ops pack-runtime evaluator source unicode hirsel.hcfg hirsel.lock "$out/workspace/"
awk -f native/imports.awk <(nm -g --defined-only "$out/ordinary.a") mod/rows.hirsel >"$out/imports.c"
for part in native/spawn .build/pack-runtime/{pack_cgroup,pack_exec} "$out/imports" native/{worker,resident,place}; do
    clang --target=aarch64-linux-gnu -mno-outline-atomics -std=c11 -U_FORTIFY_SOURCE -D_FORTIFY_SOURCE=0 -O2 -Wall -Wextra -Werror -fPIC -ftls-model=local-exec -fno-ident -I.build -I.build/pack-runtime \
        -c "$part.c" -o "$out/$(basename "$part").o"
done
for part in worker place; do llvm-objcopy --strip-unneeded "$out/$part.o"; done
archive=runtime-$target.a
llvm-ar rcsD "$out/$archive" "$out"/{spawn,pack_cgroup,pack_exec,worker,resident,imports,place}.o
cp "$out/$archive" "$out/workspace/pack-runtime/"
pin=$(sha256sum "$out/$archive" | cut -d' ' -f1)
sed -i "/file: \"$archive\"/{n;s/[a-f0-9]\\{64\\}/$pin/;}" "$out/workspace/pack-runtime/hirsel.hcfg"
ln -sfn "$("$cc" -print-file-name=libgcc_eh.a)" "$out/static/libgcc_s.a"
cat >"$out/static-cc" <<'DRIVER'
#!/usr/bin/env bash
exec aarch64-linux-gnu-gcc "$@" -L"$(dirname "$0")/static" -static -no-pie
DRIVER
chmod 700 "$out/static-cc"
"$H" build "$out/workspace/host" --frozen --target "$target" --backend cranelift --runtime "$out/ordinary.a" --cc "$out/static-cc" -o "$out/pack-host-static"
