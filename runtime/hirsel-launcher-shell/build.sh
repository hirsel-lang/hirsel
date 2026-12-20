#!/usr/bin/env bash
set -euo pipefail
builder=$(realpath "${1:?pass hirsel-runtime-build}")
target=${2:?pass linux-x86_64, linux-arm64 or darwin-arm64}
mkdir -p "${3:?pass output directory}"
out=$(realpath "$3")
cd "$(dirname "$0")"
case "$target" in
    linux-x86_64) cc=gcc; inputs=(native linux x86_64.hirsel) ;;
    linux-arm64) cc=aarch64-linux-gnu-gcc; inputs=(native linux arm64.hirsel) ;;
    darwin-arm64) inputs=(native darwin) ;;
    *) echo "unsupported launcher target $target" >&2; exit 64 ;;
esac
if [[ $# == 4 && $target == linux-x86_64 ]]; then
    inputs+=(archive.hirsel)
else
    test $# == 3
    inputs+=(local.hirsel)
fi
"$builder" --runtime-build --target="$target" --emit=obj "${inputs[@]}" >"$out/$target.o"
transport=../../tools/self-hosting
"$transport/prepared-hybrid.sh" "$target" "$builder" >"$out/$target.hybrid.o"
objects=("$out/$target.entry.o" "$out/$target.o" "$out/$target.host.o" "$out/$target.hybrid.o")
if [[ $target == darwin-arm64 ]]; then
    clang-21 -target arm64-apple-macos26 -c entry.S -o "$out/$target.entry.o"
    zig cc -target aarch64-macos -O2 -g0 -c "$transport/prepared_host.c" -o "$out/$target.host.o"
    "${LD64:-ld64.lld-21}" -arch arm64 -platform_version macos 26 26 -no_fixup_chains \
        -undefined dynamic_lookup -e __start -o "$out/$target" "${objects[@]}"
else
    "$cc" -O2 -Wall -Wextra -Werror -c "$transport/prepared_host.c" -o "$out/$target.host.o"
    flags=()
    if [[ $target == linux-x86_64 ]]; then
        flags=(-DHIRSEL_ARCHIVE -Wl,--build-id=none,-T,headers.ld,-Map,"$out/$target.map")
    else
        flags=(-DHIRSEL_ARM64_MAIN)
    fi
    "$cc" -static -no-pie "${flags[@]}" -c entry.S -o "$out/$target.entry.o"
    "$cc" -static -no-pie "${flags[@]}" "${objects[@]}" ${4:+"$4"} -o "$out/$target"
    llvm-nm -u "$out/$target" >"$out/$target.undefined"
    test ! -s "$out/$target.undefined"
fi
