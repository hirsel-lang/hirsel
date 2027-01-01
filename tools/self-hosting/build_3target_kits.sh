#!/usr/bin/env bash
# Package the prepared CLI stages with the archives from bootstrap_zero_rust.sh.
set -euo pipefail
export LC_ALL=C TZ=UTC
umask 077
work=$(realpath "${1:?pass stage work directory}")
install=$(realpath "${2:?pass stage installation}")
inputs=$(realpath "${3:?pass the bootstrap_zero_rust.sh inputs}")
case ${4:-} in
    '') archives=1 ;;
    --release-prefixes) archives=0 ;;
    *) echo "unknown kit output mode: $4" >&2; exit 64 ;;
esac
cd "$(dirname "$0")/../.."
tests=$(mktemp -d native-tests-XXXXXXXX.tmp)
trap 'rm -rf -- "$tests"' EXIT
make -sf runtime/tests/Makefile OUT="$tests/rt" HIRSEL="$work/hirsel" RT_BUILD="$work/rt-build"
runtime=("$tests/rt/host" "$tests/rt/driver")
"$work/hirsel" config export tools/toolchain-dist/product.hdata --json >"$tests/product.json"
src=runtime/kit
out=$install/kits
mkdir "$out"
cp -R "$src/kit_manifest" "$work/"
(cd "$work" && ./hirsel build kit_manifest --frozen -o manifest)
mkdir -p target
"$work/hirsel" build tools/ci/check --frozen -o target/ci-check
check=$PWD/target/ci-check
slots=$PWD/compiler/hirsel-source/launcher_abi.hirsel
mapfile -t targets <"$inputs/targets"
extra=
[[ " ${targets[*]} " != *" linux-arm64 "* ]] || extra=linux-arm64
if [[ -d $inputs/downloads ]]; then
    tbd=$(jq -er '.link_kit["libSystem-tbd"].sha256' tools/native-toolchain/native.lock.json)
    sdk=$inputs/downloads/$tbd
    extra=$inputs/downloads
fi
# Build programs "${@:2}" for $target into $1 with the staged x86-64 kit, never from the remote cache.
programs() {
    python3 -B tools/compiler-cycle programs "$work" "$target" "$@" >/dev/null
}
for target in "${targets[@]}"; do
    dest=$out/$target
    t=$dest/toolchain
    pinned=$work/programs/$target
    # `manifest helper-path` reads the exec helper here.
    support=$work/helpers/$target
    jq -er --arg os "${target%%-*}" '.result.value.programs.fields[0][$os][]' "$tests/product.json" >"$tests/names"
    mapfile -t names <"$tests/names"
    lib=$work/libhirsel_rt_${target//-/_}.a
    mkdir -p "$t" "$dest/lib"
    install -m400 "$lib" "$dest/lib/libhirsel_core_rt.a"
    install -m400 "$work/libhirsel_pq_${target//-/_}.a" "$dest/lib/"
    if [[ $target == linux-* ]]; then
        stage=$work
        if [[ $target == linux-arm64 ]]; then
            stage=$work/$target
            "${runtime[@]}" launcher runtime "$work/rt-build" "$target" "$work/shells"
            python3 -B tools/compiler-cycle stage-arm64 "$work" "$work/arm" "$work/shells/$target" "$stage"
        fi
        install -m500 "$stage/hirsel" "$dest/hirsel"
        cp -R "$stage/toolchain/." "$t/"
        # The release builds and stamps its own compiler workers beside the toolchain.
        rm -f "$t/libexec/hirsel/"hirsel-{read-source,check-library,check-library.toolchain}
        tar --null -T "$inputs/compiler.list" -cf - | tar -xf - -C "$t"
        (
            cd "$t/compiler"
            echo 'pkg_v1.Workspace(members: ["hirsel-source", "hirsel-unicode-text", "hirsel-guest-eval", "hirsel-registry-check", "hirsel-body-edits", "hirsel-code-admission", "hirsel-read-source", "hirsel-native-archive", "hirsel-compiler"])' >hirsel.hdata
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
            # The ARM64 programs link these.
            mkdir -p "$work/toolchain/targets"
            cp -R "$arm" "$work/toolchain/targets/"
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
        "${runtime[@]}" link-prepared-arm64 "$target" "$work/$target" \
            "$work/rt-build" "$work" "$sdk"
        install -m500 "$work/$target/hirsel" "$dest/hirsel"
        LIBSYSTEM_TBD=$sdk "${runtime[@]}" launcher runtime "$work/rt-build" "$target" "$work/shells"
        install -m400 "$work/shells/$target" "$t/launcher-shell"
    fi
    # A build for Windows on any host places the same object and checks the same lists.
    cp -Rf "$work/toolchain/targets/x86_64-pc-windows-msvc" "$t/targets/"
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
        install -m400 "$work/$target/program.tbd" "$mac/program.tbd"
        # The Mac programs link these.
        mac=$work/toolchain/targets/aarch64-apple-darwin
        mkdir -p "$mac"
        # The stage left its own read-only `system` here.
        cp -Rf "$t/targets/aarch64-apple-darwin/." "$mac/"
        install -m400 "$sim/libhirsel_direct_sim_v1.a" "$mac/"
        install -m400 "$sdk" "$mac/libSystem.tbd"
    fi
    programs "$pinned" "${names[@]}"
    if [[ $target == linux-* ]]; then
        programs "$support" hirsel-exec-helper
    else
        programs "$support" hirsel-exec-helper store_retain
        install -m400 "$support/hirsel-exec-helper" "$t/targets/aarch64-apple-darwin/"
    fi
    tar --null -T "$inputs/core.list" -cf - | tar --strip-components=1 -xf - -C "$t"
    find "$t" -type d -exec chmod 700 {} +
    find "$t" -type f -exec chmod 400 {} +
    chmod 500 "$t"/libexec/hirsel/* "$t/lsp/hirsel-lsp"
    if [[ $target == linux-* ]]; then
        chmod 500 "$t"/runtime/*/*/hirsel-exec-helper
    fi
    chmod 500 "$dest/hirsel"
    HIRSEL_BIN=$work/hirsel python3 -B tools/compiler-cycle add-programs "$dest" "$pinned" >/dev/null
    helper=$(cd "$work" && ./manifest helper-path "$target")
    install -D -m500 "$support/hirsel-exec-helper" "$out/$helper"
    # Release inventory uses prefix/libexec. The CLI starts the copies in its toolchain, which
    # refuses hardlinks.
    mkdir -p "$dest/libexec/hirsel"
    for name in "${names[@]}"; do install -m500 "$pinned/$name" "$dest/libexec/hirsel/"; done
    if [[ $target == darwin-arm64 ]]; then
        install -m500 "$support/store_retain" "$dest/libexec/hirsel/"
    fi
    (cd "$dest" && "$check" kit-inspect kit "$target" "${names[@]}" <"$slots")
    # The inspector reads the kit without a mode right; the modes are this script's.
    for x in {"$dest","$t"}/libexec/hirsel/* "$t/lsp/hirsel-lsp" "$dest"/runtime/*/*/hirsel-exec-helper; do test -x "$x"; done
    if [[ $target == linux-* ]]; then
        for x in "$t"/runtime/*/*/hirsel-exec-helper; do test -x "$x"; done
    fi
    if ((archives)); then
        HIRSEL_BIN=$work/hirsel python3 -B tools/toolchain-dist/pack-release kit "$target" "$(git rev-parse HEAD)" "$dest" "$out/hirsel-$target.tar.gz"
    else
        # A release consumes the checked prefix directly. Its final archive
        # receives the notices and the executable and byte-limit checks.
        HIRSEL_BIN=$work/hirsel python3 -B tools/toolchain-dist/pack-release check-kit "$target" "$dest"
    fi
done
# The kit manifest covers the three published kits.
if [[ $archives == 1 && ${#targets[@]} == 3 ]]; then
    (cd "$out" && "$work/manifest" write >manifest.json && "$work/manifest" verify)
fi
