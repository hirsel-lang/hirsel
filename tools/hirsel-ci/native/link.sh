#!/usr/bin/env bash
set -euo pipefail
target=$1
d=${2#"$PWD"/}
native=tools/hirsel-ci/native
(
    cd "$d"
    perl -e '
        read STDIN, my $header, 8 or die "missing assembly";
        my $n = unpack("Q<", $header);
        read(STDIN, my $asm, $n) == $n or die "short assembly";
        open my $file, ">", "program.s" or die $!;
        print $file $asm;
        local $/; print scalar <STDIN>;
    ' <program >body
    case "$target" in
        linux-x86_64) as program.s -o program.o;;
        linux-arm64) aarch64-linux-gnu-as program.s -o program.o;;
        darwin-arm64) clang-21 -target arm64-apple-macos26 -c program.s -o program.o;;
    esac
)
cd runtime
# shellcheck source=runtime/inputs.sh
source inputs.sh
inputs=()
runtime_inputs "$target" ordinary
cd ..
rt=("$RT_BUILD" --runtime-build --target="$target")
"${rt[@]}" --emit=archive "${inputs[@]/#/runtime/}" "$native"/{entry,exec}.hirsel \
    "$native/${target%-*}.hirsel" "$d/profiles.hirsel" >"$d/runtime.a"
objects=("$d/program.o")
if [[ $target == *-arm64 ]]; then
    shell=runtime/hirsel-launcher-shell
    host=("$shell/native" "$shell/${target%-*}" "$shell/archive.hirsel" runtime/kit/prepared_arm64/{host,${target%-*}}.hirsel)
    if [[ $target == linux-arm64 ]]; then
        host+=("$shell/arm64.hirsel")
        sed -n '/^.globl hirsel_sigreturn/,/^.macro slot/{/^.macro slot/!p;}' \
            runtime/kit/prepared_entry_arm64_linux.s | aarch64-linux-gnu-as -o "$d/sys.o"
        objects+=("$d/sys.o")
    fi
    "${rt[@]}" --emit=obj "${host[@]}" >"$d/host.o"
    objects+=("$d/host.o")
fi
if [[ $target == darwin-arm64 ]]; then
    # LLVM 21 does not recognize the Zig SDK's arm64e.x1 target.
    perl -0777 -pe 's/,\s*arm64e\.x1-(macos|maccatalyst)//g' "$LIBSYSTEM_TBD" >"$d/libSystem.tbd"
    ld64.lld-21 -arch arm64 -platform_version macos 26 26 -no_fixup_chains -e _hirsel_core_ci_run \
        -map "$d/link.map" -o "$d/native-ci" "${objects[@]}" "$d/runtime.a" "$d/libSystem.tbd"
else
    cc=(gcc)
    if [[ $target == linux-arm64 ]]; then cc=(aarch64-linux-gnu-gcc "-Wl,-Ttext-segment=0x800000"); fi
    "${cc[@]}" -static -no-pie "-Wl,-z,noexecstack,-Map,$d/link.map,--defsym,main=hirsel_core_ci_run" \
        "${objects[@]}" "$d/runtime.a" -o "$d/native-ci"
fi
chmod 500 "$d/native-ci"
