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
    # The seed reads the CLI manifest before it knows the simulator source inventory.
    cp runtime/hirsel-rt-sim/search.hirsel "$scratch/compiler/hirsel-cli-args/search.hirsel"
    edit "$scratch/compiler/hirsel-cli-args/hirsel.hdata" 's/.*("test_controls.hirsel", "test_controls"),.*/&\
        ("search.hirsel", "search"),/'
    if [[ ${4:-} == --project ]]; then
        mkdir -p "$scratch/compiler/hirsel-git" "$scratch/project/seed-store"
        cp -R compiler/hirsel-source "$scratch/project/"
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
    # A seed pins the launcher contract it was built with. One from before the newest slot gets the
    # contract and launcher without it, and the reader, which runs no tests, a refusal in its place.
    # The stage that the reader makes needs the whole launcher, so link that too.
    contract=$scratch/tools/self-hosting/prepared_contract.hirsel
    pin=$({ sha256sum "$contract" 2>/dev/null || shasum -a 256 "$contract"; } | cut -d' ' -f1)
    if ! grep -qF "$pin" "$seed"; then
        [[ -z $linux ]] || link target/newest
        edit "$contract" '/^fn open_test_space(/d'
        edit "$contract" '$d'
        edit "$scratch/compiler/hirsel-runtime-build/darwin_shell.hirsel" '/^ *"open_test_space",$/d'
        [[ -z $linux ]] || tools
        edit "$scratch/compiler/hirsel-compiler/native_launcher.hirsel" \
            '/(0, "open_test_space", true),$/d; s/end != 39$/end != 38/; s/first + 37 \*/first + 36 */'
        echo 'fn open_test_space(path: Bytes) -> Result[(Dir, u64, u64), IoError] waits { Error(Denied) }' \
            >>"$scratch/tools/self-hosting/prepared_test_rooms.hirsel"
    fi
    shell=()
    if [[ -n $linux ]]; then
        # The reader runs this checkout's CLI, which can call host operations that
        # the seed's launcher lacks, so link the launcher from this checkout.
        link target/launcher
        shell=(--launcher-shell target/launcher/linux-x86_64 "$(sha256sum "$scratch/target/launcher/linux-x86_64" | cut -d' ' -f1)")
    fi
    # An older seed's inventory lacks these runtime modules. The CLI manifest gives them to any seed once.
    cli=$scratch/compiler/hirsel-cli-args
    while read -r package module name; do
        manifest=$scratch/runtime/$package/hirsel.hdata
        row="^ *(\"\([a-z_]*\)\.hirsel\", \"$module\"),\$"
        files=$(sed -n "s/$row/\1/p" "$manifest")
        [[ -n $files ]] || { echo "$package has no $module module" >&2; exit 1; }
        edit "$manifest" "/$row/d"
        for file in $files; do
            cp "$scratch/runtime/$package/$file.hirsel" "$cli/runtime_$file.hirsel"
            edit "$cli/hirsel.hdata" "s/.*(\"test_controls.hirsel\", \"test_controls\"),.*/        (\"runtime_$file.hirsel\", \"$name\"),\\
&/"
        done
    done <<<$'hirsel-core-rt format36 format36\nhirsel-rt-sim handover simulator.handover'
    # Nor does an older launcher list have these. Other programs read them where they are, so copy them.
    while read -r file name; do
        cp "$scratch/$file.hirsel" "$cli/seed_${file##*/}.hirsel"
        edit "$cli/hirsel.hdata" "s/.*(\"test_controls.hirsel\", \"test_controls\"),.*/        (\"seed_${file##*/}.hirsel\", \"$name\"),\\
&/"
    done <<<$'core/std/digest std.digest\ncompiler/hirsel-guest-eval/request_codec evaluator.request_codec\ncore/hosts/prof_image/disasm disasm\ntools/self-hosting/prepared_optimize optimize_cli'
    # An older seed's lists of runner, App and driver files lack these, so give it their code in one it knows.
    (cd "$scratch/tools/self-hosting" && cat prepared_{account,doc_examples,saved_build,test_rooms}.hirsel >>prepared_results.hirsel && tee prepared_{account,doc_examples,saved_build,test_rooms}.hirsel </dev/null)
    (cd "$scratch/tools/self-hosting" && cat prepared_assembly.hirsel >>prepared_call.hirsel && : >prepared_assembly.hirsel)
    (cd "$scratch/tools/self-hosting" && cat prepared_recheck_machine.hirsel >>prepared_recheck.hirsel && : >prepared_recheck_machine.hirsel)
    (cd "$scratch/tools/self-hosting" && cat prepared_app_values.hirsel >>prepared_app_plan.hirsel && : >prepared_app_values.hirsel)
    (cd "$scratch/tools/self-hosting" && cat prepared_foreign_link.hirsel >>prepared_foreign.hirsel && : >prepared_foreign_link.hirsel)
    (cd "$scratch/tools/self-hosting" && cat prepared_{app_authority,app_helpers,approval}.hirsel >>prepared_app_dist.hirsel && tee prepared_{app_authority,app_helpers,approval}.hirsel </dev/null)
    (cd "$cli" && cat driver_serve.hirsel >>driver.hirsel && tee driver_serve.hirsel </dev/null)
    # A seed that refuses with this message expects each empty declaration on one line.
    if grep -qF 'missing profiler bootstrap declaration' "$seed"; then
        edit "$scratch/tools/self-hosting/prepared_run.hirsel" '1,/^\/\//{/^$/d;/ -> Bytes {$/{N;N;s/{\n *\[\]\n}$/{ [] }/;};}'
    fi
    # Only the reader is used here. It stages the full inventory from the
    # checkout with its current pins, which the seed does not know.
    echo 'toolchain_v1.Packages(packages: ["source"])' >"$scratch/core/programs/toolchain-packages.hdata"
    (cd "$scratch" && "$seed" self-host stage --no-refresh-units --out target/reader ${shell[@]+"${shell[@]}"})
    mv "$scratch/target/reader" "$out"
    [[ ! -d $scratch/target/newest ]] || install -m400 "$scratch/target/newest/linux-x86_64" "$out/launcher-shell"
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
git ls-files -z -- compiler/{hirsel-source,hirsel-unicode-text,hirsel-compiler,hirsel-guest-eval,hirsel-registry-check,hirsel-code-admission,hirsel-read-source,hirsel-native-archive} |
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
