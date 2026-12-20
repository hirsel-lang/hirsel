#!/usr/bin/env bash
# Build the Linux ARM64 application from the same staged sources as x86-64.
set -euo pipefail
tool=$(realpath "${1:?rt-build}")
cd "$(dirname "$0")/.."
H=${HIRSEL:-$HOME/.hirsel/bin/hirsel}
out=$PWD/.build/arm64
mkdir -p "$out"/{static,workspace}
cc=aarch64-linux-gnu-gcc
triple=aarch64-unknown-linux-gnu
native/runtime.sh "$tool" linux-arm64
llvm-objcopy --redefine-syms=.build/host.names "$out/core.o"
"$cc" -fPIC -c "$out/registry.s" -o "$out/registry.o"
"$cc" -c native/init.S -o "$out/init.o"
aarch64-linux-gnu-ld -r "$out"/{core,system,init,pools,registry}.o -o "$out/packed-core.o"
native/decode.sh "$triple" "$out" aarch64-linux-gnu-
llvm-ar rcsD "$out/ordinary.a" "$out"/{packed-core,kernel,entry.c.pic}.o
cp -r host mod pack-ops pack-runtime evaluator source unicode hirsel.hcfg hirsel.lock "$out/workspace/"
(cd "$out" && ./native-build "--hirsel-exec=native.hcfg rt-build,nm,objcopy,as,ld,ar" pack linux-arm64)
for part in pack_spawn pack_cgroup pack_exec; do
    clang --target=aarch64-linux-gnu -mno-outline-atomics -std=c11 -U_FORTIFY_SOURCE -D_FORTIFY_SOURCE=0 -O2 -Wall -Wextra -Werror -fPIC -fno-ident -Dhpr_spawn=hpr_spawn_on_parent -I.build -I.build/pack-runtime \
        -c ".build/pack-runtime/$part.c" -o "$out/$part.o"
done
archive=runtime-$triple.a
rm -f "$out/$archive"
llvm-ar rcsD "$out/$archive" "$out"/{pack_spawn,pack_cgroup,pack_exec,pack}.o
cp "$out/$archive" "$out/workspace/pack-runtime/"
pin=$(sha256sum "$out/$archive" | cut -d' ' -f1)
sed -i "/file: \"$archive\"/{n;s/[a-f0-9]\\{64\\}/$pin/;}" "$out/workspace/pack-runtime/hirsel.hcfg"
ln -sfn "$("$cc" -print-file-name=libgcc_eh.a)" "$out/static/libgcc_s.a"
cat >"$out/static-cc" <<'DRIVER'
#!/usr/bin/env bash
exec aarch64-linux-gnu-gcc "$@" -L"$(dirname "$0")/static" -static -no-pie
DRIVER
chmod 700 "$out/static-cc"
"$H" build "$out/workspace/host" --frozen --target "$triple" --backend cranelift --runtime "$out/ordinary.a" --cc "$out/static-cc" -o "$out/pack-host-static"
