#!/usr/bin/env bash
# Package the prepared CLI stages with the archives from bootstrap_zero_rust.sh.
set -euo pipefail
export LC_ALL=C TZ=UTC
umask 077
work=$(realpath "${1:?pass stage work directory}")
install=$(realpath "${2:?pass stage installation}")
inputs=$(realpath "${3:?pass source lists and SDK directory}")
cd "$(dirname "$0")/../.."
src=runtime/kit
launcher=runtime/hirsel-launcher-shell
out=$install/kits
mkdir "$out"
cp -R "$src/kit_manifest" "$work/"
(cd "$work" && ./hirsel build kit_manifest --frozen -o manifest)
# LLVM 21 predates the arm64e.x1 platform spelling in the pinned Zig SDK.
sed -zE 's/,[[:space:]]+arm64e\.x1-mac(os|catalyst)//g' "$inputs/libSystem.tbd" >"$work/sdk.tbd"
test "$(sha256sum "$work/sdk.tbd" | cut -d' ' -f1)" = 910a756d049a6a6b5750c7301e1d5a5925aa051ed6718dd44af1e8592500ca91
aarch64-linux-gnu-as -I "$src" "$src/prepared_entry_arm64_linux.s" -o "$work/entry-linux.o"
clang-21 -target arm64-apple-macos26 -c -I "$src" "$src/prepared_entry_arm64_darwin.s" -o "$work/entry-darwin.o"
for target in linux-x86_64 linux-arm64 darwin-arm64; do
    dest=$out/$target
    t=$dest/toolchain
    lib=$work/libhirsel_rt_${target//-/_}.a
    mkdir -p "$t" "$dest/lib"
    install -m400 "$lib" "$dest/lib/libhirsel_core_rt.a"
    install -m400 "$work/libhirsel_pq_${target//-/_}.a" "$dest/lib/"
    if [[ $target == linux-x86_64 ]]; then
        install -m500 "$work/hirsel" "$dest/hirsel"
        cp -R "$work/toolchain/." "$t/"
        tar --null -T "$inputs/compiler.list" -cf - | tar -xf - -C "$t"
        (
            cd "$t/compiler"
            echo 'pkg_v1.Workspace(members: ["hirsel-source", "hirsel-unicode-text", "hirsel-guest-eval", "hirsel-registry-check", "hirsel-compiler"])' >hirsel.hcfg
            "$work/hirsel" lock .
        )
    else
        os=${target%-*}
        cp -R "$work/$target/toolchain/." "$t/"
        units=("$launcher/native" "$launcher/$os" "$launcher/archive.hirsel")
        if [[ $os == linux ]]; then units+=("$launcher/arm64.hirsel"); fi
        "$work/rt-build" --runtime-build --target="$target" --emit=obj "${units[@]}" \
            "$src/prepared_arm64/host.hirsel" "$src/prepared_arm64/$os.hirsel" >"$work/$os.o"
        objects=("$work/entry-$os.o" "$work/$target/hirsel.o" "$work/$os.o" "$lib")
        if [[ $os == linux ]]; then
            aarch64-linux-gnu-gcc -static -no-pie -Wl,-Ttext-segment=0x800000,-z,noexecstack,-Map,"$work/$os.map" \
                -o "$dest/hirsel" "${objects[@]}"
        else
            ld64.lld-21 -arch arm64 -platform_version macos 26 26 -no_fixup_chains -e _main \
                -map "$work/$os.map" -o "$dest/hirsel" "${objects[@]}" "$work/sdk.tbd"
        fi
    fi
    tar --null -T "$inputs/core.list" -cf - | tar --strip-components=1 -xf - -C "$t"
    find "$t" -type d -exec chmod 700 {} +
    find "$t" -type f -exec chmod 400 {} +
    chmod 500 "$dest/hirsel"
    if [[ $target == linux-x86_64 ]]; then
        bash tools/self-hosting/build_helpers.sh "$dest" "$work" "$work/sdk.tbd" "$work/helpers"
    fi
    helper=$(cd "$work" && ./manifest helper-path "$target")
    install -D -m500 "$work/helpers/$target/hirsel-exec-helper" "$out/$helper"
    mkdir -p "$dest/libexec/hirsel"
    install -m500 "$work/helpers/$target/libexec/hirsel/"{hirsel-precompile,store_retain,prof} "$dest/libexec/hirsel/"
    bash tools/self-hosting/inspect_kit.sh "$dest"
    tar -C "$dest" --format=gnu --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner -cf - . |
        gzip -n >"$out/hirsel-$target.tar.gz"
done
(cd "$out" && "$work/manifest" write >manifest.json && "$work/manifest" verify)
