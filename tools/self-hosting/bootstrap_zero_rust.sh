#!/usr/bin/env bash
# Build the runtime and kit inputs from the checkout using a prepared native CLI.
set -euo pipefail
export LC_ALL=C
umask 077
root=$(cd "$(dirname "$0")/../.." && pwd -P)
if [[ ${1:-} == --reader ]]; then
    seed=$(realpath "${2:?pass the pinned seed executable}")
    out=${3:?pass a fresh reader directory}
    [[ $out == /* ]] || out=$PWD/$out
    [[ ! -e $out ]] || { echo "reader destination already exists" >&2; exit 1; }
    scratch=$(mktemp -d)
    trap 'rm -rf -- "$scratch"' EXIT
    # GNU and BSD sed disagree on -i and on the text of `a` and `i`, so edit with `s` alone.
    edit() {
        sed "$2" "$1" >"$scratch/edited"
        mv "$scratch/edited" "$1"
    }
    cd "$root"
    "$seed" lock compiler --frozen --package-store core/vendor
    cp -R compiler core runtime tools docs config proofs "$scratch/"
    # Only the temporary reader compiles both the seed's captured helpers and
    # the checkout's. Pin the former by length and digest in its scratch copy.
    verifiers=${seed%/*}/toolchain/lsp/std@1/src/core@1
    if [[ -d $verifiers ]]; then
        for module in verify_hash verify_field verify_ecdsa p256 p384 verify_ed ed25519 verify_rsa rsa; do
            src=$verifiers/$module.hirsel
            dst=$scratch/core/core/$module.hirsel
            cmp -s "$src" "$dst" && continue
            cp "$src" "$dst"
            words=$(shasum -a 256 "$dst" | cut -d' ' -f1 | sed -E 's/([0-9a-f]{8})/0x\1,/g')
            pin="pinned_digest(raw, start, len, $(wc -c <"$dst"), [$words])"
            edit "$scratch/compiler/hirsel-compiler/check_core.hirsel" "s/\"$module\" => pinned_digest(/\"$module\" => $pin || pinned_digest(/"
        done
    fi
    # The seed builds these helpers against its own std.app.Fact. They do
    # not use the App archive codec, whose record layout belongs to the
    # checkout's std. Restore the complete source package for the reader.
    source_manifest=compiler/hirsel-source/hirsel.hdata
    edit "$scratch/$source_manifest" '/("app_archive\.hirsel", "app_archive"),/d'
    if [[ ${4:-} == --project ]]; then
        mkdir -p "$scratch/compiler/hirsel-git" "$scratch/project/seed-store"
        cp -R "$scratch/compiler/hirsel-source" "$scratch/project/"
        cp tools/self-hosting/seed_store.hirsel "$scratch/project/seed-store/"
        echo 'pkg_v1.Workspace(members: ["hirsel-source", "seed-store"])' >"$scratch/project/hirsel.hdata"
        cat >"$scratch/project/seed-store/hirsel.hdata" <<'HDATA'
pkg_v1.Package(
    name: "local/seed_store", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [("seed_store.hirsel", "main")],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: [])), ("source", Path(package: "hirsel.ai/source", major: 1, path: "../hirsel-source", authority: []))],
    program: Some(Program(module: Some("main"))),
)
HDATA
        (cd "$scratch" && "$seed" lock project --offline &&
            "$seed" run project/seed-store --frozen --dir . --dir compiler/hirsel-git --grant Stderr)
    fi
    linux=
    tools() { (cd "$scratch" && make -sf runtime/tests/Makefile OUT=target/rt HIRSEL="$seed"); }
    link() { (cd "$scratch" && HIRSEL=$seed target/rt/host target/rt/driver launcher runtime target/rt/rt-build linux-x86_64 "$1"); }
    if [[ $(uname -sm) == "Linux x86_64" ]]; then
        linux=1
        tools
    fi
    cp "$source_manifest" "$scratch/$source_manifest"
    shell=()
    if [[ -n $linux ]]; then
        # The reader runs this checkout's CLI, which can call host operations that
        # the seed's launcher lacks, so link the launcher from this checkout.
        link target/launcher
        shell=(--launcher-shell target/launcher/linux-x86_64 "$(sha256sum "$scratch/target/launcher/linux-x86_64" | cut -d' ' -f1)")
    fi
    # A seed without the launcher's manifest knows only the sources that it was built from, and it
    # names those files. Hand it each other row through the CLI manifest, which it reads. It names
    # the three files excepted here in two parts. This step can go once the pinned seed has the manifest.
    cli=compiler/hirsel-cli-args
    rows=tools/self-hosting/launcher.hdata
    grep -qF "$rows" "$seed" || while IFS=: read -r file module; do
        case $file in core/std/zstd-tables.hirsel | core/std/zstd-encoder.hirsel | */prepared_pkg_codec.hirsel) continue ;; esac
        if grep -qF "${file##*/}" "$seed"; then continue; fi
        copy=seed_${file//\//_}
        cp "$file" "$scratch/$cli/$copy"
        edit "$scratch/$cli/hirsel.hdata" "s/.*(\"test_controls.hirsel\", \"test_controls\"),.*/        (\"$copy\", \"$module\"),\\
&/"
    done < <(sed -n 's/^ *("\([^"]*\.hirsel\)", "\([^"]*\)"),$/tools\/self-hosting\/\1:\2/p' "$rows" |
        sed -e 's/^tools\/self-hosting\/\.\.\/\.\.\///' -e 's/^tools\/self-hosting\/\.\.\//tools\//')
    # Only the reader is used here. It stages the full inventory from the
    # checkout with its current pins, which the seed does not know.
    echo 'toolchain_v1.Packages(packages: ["source"])' >"$scratch/core/programs/toolchain-packages.hdata"
    (cd "$scratch" && "$seed" self-host stage --no-refresh-units --out target/reader ${shell[@]+"${shell[@]}"})
    mv "$scratch/target/reader" "$out"
    exit
fi
if [[ ${1:-} == --cross ]]; then
    stage=$(realpath "${2:?pass the prepared x86 stage}")
    target=darwin-arm64
    triple=aarch64-apple-darwin
    cd "$root"
    [[ $stage == "$root"/* ]] || { echo "cross stage must be inside $root" >&2; exit 64; }
    out=${stage#"$root"/}/$target
    mkdir "$out"
    cli=$stage/hirsel
    asset=$(realpath "${3:?pass the Zig libSystem.tbd}")
    program=$out/program.tbd
    "$cli" self-host darwin-tbd --zig-tbd "$asset" >"$program"
    # The Darwin CLI pins the Sim shell its native Tasks programs link.
    make -sf runtime/tests/Makefile OUT="$out/rt" HIRSEL="$cli"
    runtime=("$out/rt/host" "$out/rt/driver")
    "${runtime[@]}" direct runtime "$out/rt/rt-build" "$out/sim" "$cli" darwin-arm64 "$asset"
    # The stage links the Mac helpers from these.
    install -d -m700 "$out/toolchain/targets/$triple"
    install -m400 "$out/sim/libhirsel_direct_sim_v1.a" "$out/toolchain/targets/$triple/"
    install -m400 "$asset" "$out/toolchain/targets/$triple/libSystem.tbd"
    "$cli" self-host stage --no-refresh-units --out "$out" --emit-launcher-object "$triple" \
        --program-shell "$program" "$(sha256sum "$program" | cut -d' ' -f1)" --tasks-shell "$out/sim/sim.shell"
    [[ -n ${4:-} ]] || exit 0
    # CI runs the compiler on Darwin and needs the live Tasks and Exec runtimes.
    dest=$(realpath -m "$4")
    rt=$stage/$target/rt/rt-build
    "${runtime[@]}" build runtime "$rt" "$out" darwin-arm64
    lib=$stage/$target/libhirsel_rt_darwin_arm64.a
    bash tools/self-hosting/link-prepared-arm64.sh darwin-arm64 "$out" "$rt" "$out" "$asset"
    (cd / && "$rt" --runtime-link --target=darwin-arm64 --emit=program _hirsel_core_exec_main \
        "${asset#/}" "${lib#/}") >"$out/hirsel-exec-helper"
    "${runtime[@]}" stage-darwin runtime "$rt" "$stage" "$out/sim" "$asset" "$out/hirsel-exec-helper"
    LIBSYSTEM_TBD=$asset "${runtime[@]}" launcher runtime "$rt" darwin-arm64 "$out/shells" "$lib"
    mkdir "$dest"
    install -m500 "$out/hirsel" "$dest/"
    cp -R "$stage/core-packages" "$dest/"
    tools=$dest/toolchain
    mkdir -p "$tools/targets"
    mv "$stage/toolchain/targets/$triple" "$tools/targets/"
    cp -R "$stage/toolchain/targets/x86_64-pc-windows-msvc" "$tools/targets/"
    install -m400 "$out/toolchain/"{shell,descriptor,empty-shell,empty-shell.descriptor,tasks-shell,*.capture,*.sha256} "$tools/"
    install -m400 "$out/shells/darwin-arm64" "$tools/launcher-shell"
    cp -R "$out/toolchain/"{core,libexec,linux,lsp} "$tools/"
    exit
fi
stage=$(realpath "${1:?pass a prepared stage with hirsel and toolchain}")
lists=$(realpath -m "${2:?pass a new source list directory}")
# Linux x86-64 is always built. `linux-arm64` adds that target and the pinned
# downloads directory adds it and Darwin.
downloads=${3:-}
[[ -z $downloads || $downloads == linux-arm64 ]] || downloads=$(realpath "$downloads")
cd "$root"
mkdir "$lists"
sdk=$downloads
if [[ $downloads == /* ]]; then
    # Carry the Zig libSystem.tbd for the kit and helper builds.
    tbd=$(jq -er '.link_kit["libSystem-tbd"].sha256' tools/native-toolchain/native.lock.json)
    mkdir "$lists/downloads"
    cp --reflink=auto "$downloads/$tbd" "$lists/downloads/"
    sdk=$lists/downloads/$tbd
fi
git ls-files -z -- core/core core/std ':!core/core/tests' ':!core/std/tests' >"$lists/core.list"
git ls-files -z -- compiler/{hirsel-source,hirsel-unicode-text,hirsel-compiler,hirsel-guest-eval,hirsel-registry-check,hirsel-body-edits,hirsel-code-admission,hirsel-read-source,hirsel-native-archive} |
    grep -zE '(\.hirsel|\.hdata|/LICENSE|/NOTICES.md)$' >"$lists/compiler.list"
mkdir "$stage/builder"
cp -R compiler/{hirsel-runtime-build,hirsel-macho-input,hirsel-source,hirsel-unicode-text} "$stage/builder/"
(
    cd "$stage/builder"
    echo 'pkg_v1.Workspace(members: ["hirsel-runtime-build", "hirsel-macho-input", "hirsel-source", "hirsel-unicode-text"])' >hirsel.hdata
    "$stage/hirsel" lock .
    "$stage/hirsel" build hirsel-runtime-build --frozen -o rt-build
)
mv "$stage/builder/rt-build" "$stage/rt-build"
tests=$(mktemp -d native-tests-XXXXXXXX.tmp)
trap 'rm -rf -- "$tests"' EXIT
make -sf runtime/tests/Makefile OUT="$tests/rt" HIRSEL="$stage/hirsel" RT_BUILD="$stage/rt-build"
runtime=("$tests/rt/host" "$tests/rt/driver")
"${runtime[@]}" inventory targets "$sdk" >"$lists/targets"
mapfile -t targets <"$lists/targets"
"${runtime[@]}" build runtime "$stage/rt-build" "$stage" "${targets[@]}"
