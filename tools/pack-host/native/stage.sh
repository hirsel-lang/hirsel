#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../../.."
H=${HIRSEL:-$HOME/.hirsel/bin/hirsel}
tool=$(realpath "${1:?rt-build v3}")
root=tools/pack-host
R=fa1f739c1ad11d763bca223d52ff5ebd40451844
M=fec4a93cd582a7ac1086a36bd07dae2d81049320
mkdir -p "$root"/{pack-ops,pack-runtime,mod,.build}
git archive "$R:crates/hirsel-core-rt" include pack-runtime pack-ops | tar -x -C "$root/.build"
git archive "$M:runtime/hirsel-code-mod" | tar -x -C "$root/mod"
for p in pack-ops pack-runtime; do
    cp "$root/.build/$p"/{*.hirsel,*.a,hirsel.hcfg} "$root/$p"
done
"$root/native/runtime.sh" "$tool"
"$H" build tools/pack-host-sources --frozen --runtime "$PWD/$root/.build/ordinary.a" --cc /usr/bin/cc -o "$root/.build/sources"
"$root/.build/sources" "$("$H" --version)" \
    "$(sha256sum "$HOME/.cache/hirsel/self-host/hirsel" | cut -d' ' -f1)"
# Stage the CLI dialect consumed by the installed compiler.
for f in "$root"/host/args/*.hirsel; do
    part=$(basename "$f" .hirsel)
    if [[ $part != reference ]]; then git show "9e5339038af66a79f2042501b6f6584db60546de:compiler/hirsel-cli-args/$part.hirsel" >"$f"; fi
done
for part in startup_version_core startup_version_laws serve_settings_cli; do
    git show "83f2be0dcbdd48f7e8ba2a68876e55ec4c026ce5:compiler/hirsel-cli-args/$part.hirsel" >"$root/host/args/$part.hirsel"
done
cd "$root"
if [[ ! -x .build/packed-place ]]; then native/compiler.sh; fi
printf 'pub fn packed_digest() -> String { "%s" }\n' "$(sha256sum .build/packed-place | cut -d" " -f1)" >>host/args/reference.hirsel
cat native/api.hirsel >>pack-runtime/native.hirsel
cat native/worker.hirsel >>pack-runtime/exec.hirsel
"$H" inspect pack-runtime --foreign-header local/pack_runtime@0/native >.build/native.h
ar="$(dirname "$(realpath "$H")")/bin/llvm-ar"
awk -f native/imports.awk <(nm -g --defined-only .build/ordinary.a) mod/rows.hirsel >.build/imports.c
for part in native/spawn .build/pack-runtime/{pack_cgroup,pack_exec} .build/imports native/{worker,resident,place}; do
    cc -std=c11 -U_FORTIFY_SOURCE -D_FORTIFY_SOURCE=0 -O2 -Wall -Wextra -Werror -fPIC -ftls-model=local-exec -fno-ident -I.build -I.build/pack-runtime \
        -c "$part.c" -o ".build/$(basename "$part").o"
done
for part in worker place; do "$(dirname "$ar")/llvm-objcopy" --strip-unneeded ".build/$part.o"; done
archive=runtime-x86_64-unknown-linux-gnu.a
"$ar" rcsD ".build/$archive.new" .build/{spawn,pack_cgroup,pack_exec,worker,resident,imports,place}.o
mv ".build/$archive.new" ".build/$archive"
cp ".build/$archive" pack-runtime/
pin=$(sha256sum "pack-runtime/$archive" | cut -d' ' -f1)
sed -i "/file: \"$archive\"/{n;s/[a-f0-9]\\{64\\}/$pin/;}" pack-runtime/hirsel.hcfg
