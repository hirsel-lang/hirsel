#!/usr/bin/env bash
set -euo pipefail
tool=$(realpath "${1:?rt-build v3}")
dest=$(realpath -m "${2:?output directory}")
H=${HIRSEL:-$HOME/.hirsel/bin/hirsel}
cd "$(dirname "$0")"
mkdir -p "$dest/model"
"$tool" --runtime-build --emit=obj native >"$dest/model.o"
"$tool" --runtime-build --emit=obj native host >"$dest/store.o"
cp *.hirsel tests/laws.hirsel "$dest/model"
archive="$dest/model/crash.a"
manifest() {
    sed "s/@HASH@/$(sha256sum "$archive" | cut -d' ' -f1)/" hirsel.hcfg.in >"$dest/model/hirsel.hcfg"
}
rm -f -- "$archive"
ar rcsD "$archive" "$dest/model.o"
manifest
"$H" inspect "$dest/model" --foreign-header local/hirsel_crash_model@0/abi >"$dest/abi.h"
echo HIRSEL_ABI_TEXT | gcc -include "$dest/abi.h" -x c -c -o "$dest/abi.o" -
ar rcsD "$archive" "$dest/abi.o"
manifest
