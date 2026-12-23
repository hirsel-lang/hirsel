#!/usr/bin/env bash
# Package the prepared CLI stages with the archives from bootstrap_zero_rust.sh.
set -euo pipefail
export LC_ALL=C TZ=UTC
umask 077
work=$(realpath "${1:?pass stage work directory}")
install=$(realpath "${2:?pass stage installation}")
inputs=$(realpath "${3:?pass the bootstrap_zero_rust.sh inputs}")
cd "$(dirname "$0")/../.."
tests=$(mktemp -d native-tests-XXXXXXXX.tmp)
trap 'rm -rf -- "$tests"' EXIT
make -sf runtime/tests/Makefile OUT="$tests/rt" HIRSEL="$work/hirsel" RT_BUILD="$work/rt-build"
runtime=("$tests/rt/host" "$tests/rt/driver")
"${runtime[@]}" inventory helpers >"$tests/linux_helpers"
mapfile -t linux_helpers <"$tests/linux_helpers"
src=runtime/kit
out=$install/kits
mkdir "$out"
cp -R "$src/kit_manifest" "$work/"
(cd "$work" && ./hirsel build kit_manifest --frozen -o manifest)
mkdir -p target
"$work/hirsel" build tools/ci/check --frozen -o target/ci-check
check=$PWD/target/ci-check
slots=$PWD/compiler/hirsel-compiler/native_launcher.hirsel
mapfile -t targets <"$inputs/targets"
extra=
[[ " ${targets[*]} " != *" linux-arm64 "* ]] || extra=linux-arm64
if [[ -d $inputs/downloads ]]; then
    tbd=$(jq -er '.link_kit["libSystem-tbd"].sha256' tools/native-toolchain/native.lock.json)
    sdk=$inputs/downloads/$tbd
    extra=$inputs/downloads
fi
for target in "${targets[@]}"; do
    dest=$out/$target
    t=$dest/toolchain
    lib=$work/libhirsel_rt_${target//-/_}.a
    mkdir -p "$t" "$dest/lib"
    install -m400 "$lib" "$dest/lib/libhirsel_core_rt.a"
    install -m400 "$work/libhirsel_pq_${target//-/_}.a" "$dest/lib/"
    if [[ $target == linux-* ]]; then
        stage=$work
        if [[ $target == linux-arm64 ]]; then
            # Its CLI pins the helpers that the x86-64 iteration built for it.
            stage=$work/$target
            "${runtime[@]}" launcher runtime "$work/rt-build" "$target" "$work/shells"
            python3 -B tools/compiler-cycle stage-arm64 "$work" "$work/helpers" "$work/arm" "$work/shells/$target" "$stage"
            bash tools/self-hosting/link-prepared-arm64.sh "$target" "$stage" "$work/rt-build" "$work"
        fi
        install -m500 "$stage/hirsel" "$dest/hirsel"
        cp -R "$stage/toolchain/." "$t/"
        # The release builds and stamps its own compiler workers beside the toolchain.
        rm -f "$t/libexec/hirsel/"hirsel-{read-source,check-library,check-library.toolchain}
        tar --null -T "$inputs/compiler.list" -cf - | tar -xf - -C "$t"
        (
            cd "$t/compiler"
            echo 'pkg_v1.Workspace(members: ["hirsel-source", "hirsel-unicode-text", "hirsel-guest-eval", "hirsel-registry-check", "hirsel-code-admission", "hirsel-read-source", "hirsel-native-archive", "hirsel-compiler"])' >hirsel.hdata
            "$work/hirsel" lock .
        )
        if [[ $target == linux-x86_64 && -n $extra ]]; then
            "${runtime[@]}" direct runtime "$work/rt-build" "$work/arm" "$work/hirsel" aarch64
            arm=$t/targets/aarch64-unknown-linux-gnu
            mkdir -p "$arm"
            install -m400 "$work/arm/sim.shell" "$arm/tasks-shell"
            install -m400 "$work/arm/sim.shell.descriptor" "$arm/descriptor"
            install -m400 "$work/arm/small.shell" "$arm/shell"
            install -m400 "$work/arm/small.shell.descriptor" "$arm/shell.descriptor"
            test "$(cat "$arm"/{,shell.}descriptor | wc -c)" = 130
        elif [[ $target == linux-arm64 ]]; then
            # A cross build must link the shells this kit links.
            arm=$out/linux-x86_64/toolchain/targets/aarch64-unknown-linux-gnu
            cmp "$arm/shell" "$t/shell"
            cmp "$arm/tasks-shell" "$t/tasks-shell"
            test "$(<"$arm/shell.descriptor")" = "$(<"$t/descriptor")"
        fi
    else
        bash tools/self-hosting/bootstrap_zero_rust.sh --cross "$work" "$sdk"
        cp -R "$work/$target/toolchain/." "$t/"
        bash tools/self-hosting/link-prepared-arm64.sh "$target" "$work/$target" \
            "$work/rt-build" "$work" "$sdk"
        install -m500 "$work/$target/hirsel" "$dest/hirsel"
        LIBSYSTEM_TBD=$sdk "${runtime[@]}" launcher runtime "$work/rt-build" "$target" "$work/shells"
        install -m400 "$work/shells/$target" "$t/launcher-shell"
    fi
    if [[ $target == darwin-arm64 ]]; then
        # Tasks programs link the Sim shell and Exec programs the Exec shell with
        # its loader archive.
        sim=$work/$target/sim
        mac=$t/targets/aarch64-apple-darwin
        mkdir -p "$mac"
        cmp "$sim/sim.shell" "$t/tasks-shell"
        install -m400 "$sim/sim.shell" "$mac/tasks-shell"
        install -m400 "$sim/sim.descriptor" "$mac/descriptor"
        install -m400 "$sim/exec.shell" "$mac/exec-shell"
        install -m400 "$sim/exec.descriptor" "$mac/exec-descriptor"
        install -m400 "$sim/libhirsel_direct_exec_v1.a" "$mac/"
        install -m400 "$work/helpers/$target/hirsel-exec-helper" "$mac/"
        install -m400 "$work/$target/program.tbd" "$mac/program.tbd"
        # Security serves only the runtime, so no archive may declare it.
        mkdir -p "$mac/system"
        install -m400 tools/native-toolchain/darwin/*.symbols "$mac/system/"
        rm -f "$mac/system/Security.symbols"
        (cd "$mac/system" && sha256sum -- *.symbols >lists.sha256)
    fi
    tar --null -T "$inputs/core.list" -cf - | tar --strip-components=1 -xf - -C "$t"
    find "$t" -type d -exec chmod 700 {} +
    find "$t" -type f -exec chmod 400 {} +
    chmod 500 "$t"/libexec/hirsel/* "$t/lsp/hirsel-lsp"
    if [[ $target == linux-* ]]; then
        chmod 500 "$t"/runtime/*/*/hirsel-exec-helper
    fi
    chmod 500 "$dest/hirsel"
    if [[ $target == linux-x86_64 ]]; then
        # The assembly worker resolves frozen toolchain dependencies beside
        # the builder. The release packs its own copies after installation.
        cp -R "$work/core-packages" "$dest/"
        bash tools/self-hosting/build_helpers.sh "$dest" "$work" "$extra" "$work/helpers"
        mv "$dest/core-packages" "$tests/"
        # `dev`, `host` and `store` start only the serving helpers their CLI pins, and the helpers are
        # built with that CLI's compiler. Stage it again with their digests.
        python3 -B tools/compiler-cycle pin-serving-helpers "$work" \
            "$work/helpers/$target/libexec/hirsel" "$work/pinned"
        install -m500 "$work/pinned/hirsel" "$dest/hirsel"
    fi
    helper=$(cd "$work" && ./manifest helper-path "$target")
    install -D -m500 "$work/helpers/$target/hirsel-exec-helper" "$out/$helper"
    mkdir -p "$dest/libexec/hirsel"
    install -m500 "$work/helpers/$target/libexec/hirsel/"{hirsel-precompile,store_retain,prof} "$dest/libexec/hirsel/"
    if [[ $target == linux-* ]]; then
        # The prepared CLI opens helpers relative to its private toolchain.
        # Release inventory uses prefix/libexec. Never overwrite staged pins
        # with different bytes, or use hardlinks (the launcher checks nlink).
        mkdir -p "$t/libexec/hirsel"
        for name in "${linux_helpers[@]}"; do
            image=$work/helpers/$target/libexec/hirsel/$name
            if [[ -e $t/libexec/hirsel/$name ]]; then
                cmp "$image" "$t/libexec/hirsel/$name"
            else
                install -m500 "$image" "$t/libexec/hirsel/$name"
            fi
            install -m500 "$image" "$dest/libexec/hirsel/$name"
        done
        for dir in "$t" "$dest"; do
            install -m500 "$work/helpers/$target/hirsel-confine" "$dir/libexec/hirsel/"
        done
    fi
    (cd "$dest" && "$check" kit-inspect kit "$target" <"$slots")
    # The inspector reads the kit without a mode right; the modes are this script's.
    for x in {"$dest","$t"}/libexec/hirsel/* "$t/lsp/hirsel-lsp" "$dest"/runtime/*/*/hirsel-exec-helper; do test -x "$x"; done
    if [[ $target == linux-* ]]; then
        for x in "$t"/runtime/*/*/hirsel-exec-helper; do test -x "$x"; done
    fi
    python3 -B tools/toolchain-dist/pack-release kit "$target" "$(git rev-parse HEAD)" "$dest" "$out/hirsel-$target.tar.gz"
done
# The kit manifest covers the three published kits.
if [[ ${#targets[@]} == 3 ]]; then
    (cd "$out" && "$work/manifest" write >manifest.json && "$work/manifest" verify)
fi
