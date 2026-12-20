#!/usr/bin/env bash
set -euo pipefail
tool=$(realpath "${1:?rt-build v3}")
dest=$(realpath -m "${2:?output directory}")
cd "$(dirname "$0")/.."
mkdir -p "$dest"
awk '/^pub fn hirsel_core_host_(close|memfd|seal)\(/ { print "@private_kernel"; include=1 }
     include { print }
     /^}/ { include=0 }' ../hirsel-rt-host/native/linux_amd64.hirsel >native/host.hirsel
cat native/host.hirsel native/slots.hirsel platform/*.hirsel |
    sed -e "s/^pub fn hirsel_core_host_/fn host_/" -e "s/hirsel_core_host_/host_/g" |
    "$tool" --runtime-build --emit=obj >"$dest/code.o"
objcopy --redefine-sym hirsel_core_open_pool=hirsel_pack_open_pool "$dest/code.o"
# Missing definitions resolve to zero. Provider and privileged classes never bind.
{
    cat platform/registry.S
    awk -F'"' '/Row\(symbol: "/ {
        if ($3 ~ /class: (Pure|Metered|Task)\)/) {
            print ".weak " $2
            print ".quad " $2
        } else print ".quad 0"
        n++
    } END { if (n != 535) exit 1 }' rows.hirsel
} >"$dest/registry.s"
gcc -fPIC -c "$dest/registry.s" -o "$dest/registry.o"
ld -r "$dest/code.o" "$dest/registry.o" -o "$dest/loader.o"
ar rcsD "$dest/loader.a" "$dest/loader.o"
ld -shared -Bsymbolic -z text -z noexecstack "$dest/loader.o" -o "$dest/loader.so"
