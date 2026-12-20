#!/usr/bin/env bash

set -euo pipefail
tool=$(realpath "${1:?rt-build}")
cd "$(dirname "$0")/.."
H=${HIRSEL:-$HOME/.hirsel/bin/hirsel}
out=$PWD/.build/darwin
mkdir -p "$out/workspace"
target=aarch64-apple-darwin
native/runtime.sh "$tool" darwin-arm64
headers=${DARWIN_HEADERS:-$HOME/.local/share/zig-0.15.2/lib/libc/include/any-macos-any}
lib=$(realpath "${LIBSYSTEM_TBD:?supply arm64 libSystem.tbd}")
cc=(clang-21 --target=arm64-apple-macos11 -isystem "$headers" -fno-autolink -fno-ident -U_FORTIFY_SOURCE -D_FORTIFY_SOURCE=0 -O2 -Wall -Wextra -Werror -Wno-unterminated-string-initialization -I.build -I.build/include -I.build/pack-runtime)
sed -E 's/^/_/;s/ / _/' .build/host.names >"$out/host.names"
llvm-objcopy-21 --redefine-syms="$out/host.names" "$out/core.o"
native/decode.sh "$target" "$out"
# Keep the platform calls outside the compiler's portable FFI inventory in the runtime.
: >"$out/system.names"
for op in fchmodat fsync getegid getpagesize mkstemp ntp_gettime recvfrom setitimer sigprocmask; do
    echo "_$op _hirsel_core_darwin_$op" >>"$out/system.names"
    printf '.globl _hirsel_core_darwin_%s\n_hirsel_core_darwin_%s: b _%s\n' "$op" "$op" "$op"
done >"$out/libSystem.s"
printf '.section __DATA,__mod_init_func,mod_init_funcs\n.p2align 3\n.quad _hirsel_core_pack_loader\n' >>"$out/libSystem.s"
"${cc[@]}" -c "$out/libSystem.s" -o "$out/libSystem.o"
llvm-ar-21 rcsD "$out/ordinary.a" "$out"/{core,system,libSystem,pools,kernel,entry.c.pic}.o
(cd "$out" && ./native-build "--hirsel-exec=native.hcfg rt-build,nm,objcopy,as,ld,ar" pack darwin-arm64)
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
