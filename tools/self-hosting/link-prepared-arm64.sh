#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
t=$(cd "$(dirname "$0")" && pwd -P)
target=${1:?linux-arm64 or darwin-arm64}
out=$(realpath "${2:?staged directory containing hirsel.o}")
builder=$(realpath "${3:?hirsel-runtime-build}")
lib=$(realpath "${4:?runtime archive directory}")/libhirsel_rt_${target//-/_}.a
if [[ "$target" == darwin-arm64 ]]; then stub=$(realpath "${5:?libSystem.tbd}"); fi
root=$(cd "$t/../.." && pwd -P)
cd "$root"
kit=runtime/kit
shell=runtime/hirsel-launcher-shell
case "$target" in
    linux-arm64)
        inputs=("$shell/linux" "$shell/arm64.hirsel" "$kit/prepared_arm64/linux.hirsel")
        aarch64-linux-gnu-as -I "$kit" "$kit/prepared_entry_arm64_linux.s" -o "$out/entry.o"
        aarch64-linux-gnu-gcc -O2 -Werror -Wall -c "$t/prepared_host.c" -o "$out/host.o"
        link=(aarch64-linux-gnu-gcc -static -no-pie -Wl,-Ttext-segment=0x800000,-z,noexecstack,-Map,"$out/hirsel.map")
        extra=()
        ;;
    darwin-arm64)
        inputs=("$shell/darwin" "$kit/prepared_arm64/darwin.hirsel")
        clang-21 -target arm64-apple-macos26 -c -I "$kit" "$kit/prepared_entry_arm64_darwin.s" -o "$out/entry.o"
        zig cc -target aarch64-macos -O2 -g0 -c "$t/prepared_host.c" -o "$out/host.o"
        link=(ld64.lld-21 -arch arm64 -platform_version macos 26 26 -no_fixup_chains -e _main -map "$out/hirsel.map")
        extra=("$stub")
        ;;
    *) exit 64 ;;
esac
"$t/prepared-hybrid.sh" "$target" "$builder" >"$out/hybrid.o"
"$builder" --runtime-build --target="$target" --emit=obj "$shell/native" "${inputs[@]}" "$shell/archive.hirsel" "$kit/prepared_arm64/host.hirsel" >"$out/platform.o"
"${link[@]}" -o "$out/hirsel" "$out"/{entry,hirsel,platform,host,hybrid}.o "$lib" "${extra[@]}"
chmod 500 "$out/hirsel"
