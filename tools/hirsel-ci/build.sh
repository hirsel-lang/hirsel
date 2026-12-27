#!/usr/bin/env bash
# The one bootstrap shim for native-ci. Exec reads its policy when a program is built and names each
# tool by real path, so the first policy cannot come from an Exec-granted Hirsel program.
# The runtime driver provides the input list. Approval text lives in tools/ci/projection.
#
#   build.sh TARGET|all [KIT_DIR RT_BUILD [LIBSYSTEM_TBD]]   build target/hirsel-ci/TARGET/native-ci
#       HIRSEL_CI_GIT_DIR=COMMON_GIT_DIR approves that directory, read-only, for a linked worktree
#       HIRSEL_CI_KIT_DIR=KIT approves the installed kit that holds HIRSEL, read-only, as evidence for `dev`
#   build.sh workspace DIR                                    stage the laws workspace at DIR
#   build.sh inspect TARGET                                   check the linked image's linkage
#   build.sh runner                                           expose `hirsel-ci` on a GitHub runner
#   build.sh kit TARGET COMPILER                              pack and verify a kit under .seed/
#   build.sh fixtures INPUTS                                  build the Linux-built CI input fixtures
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")/../.."
native=tools/hirsel-ci/native

# Resolve HIRSEL and RT_BUILD when the caller did not supply them: the CLI comes from the pinned
# seed (Linux x86-64 only) and rt-build is built from this checkout.
toolchain() {
    if [[ -z ${HIRSEL:-} ]]; then
        [[ $(uname -s)-$(uname -m) == Linux-x86_64 ]] || { echo "set HIRSEL: no pinned seed for this host" >&2; exit 1; }
        HIRSEL=$(tools/compiler-cycle native)
    fi
    HIRSEL=$(realpath "$HIRSEL")
    if [[ -z ${RT_BUILD:-} ]]; then
        mkdir -p target/hirsel-ci/builder
        (cd compiler && "$HIRSEL" build hirsel-runtime-build --frozen --package-store ../core/vendor -o rt-build)
        mv -f compiler/rt-build target/hirsel-ci/builder/rt-build
        RT_BUILD=$PWD/target/hirsel-ci/builder/rt-build
    fi
    export HIRSEL RT_BUILD
}

runtime_tools() {
    mkdir -p target/hirsel-ci
    stage=$(mktemp -d target/hirsel-ci/build.XXXXXXXX)
    trap 'rm -rf -- "$stage"' EXIT
    make -sf runtime/tests/Makefile OUT="$stage/runtime-tools" HIRSEL="$HIRSEL" RT_BUILD="$RT_BUILD"
}

workspace() {
    local work=${1:?expected a new relative workspace directory}
    mkdir "$work"
    cp -R tools/hirsel-ci "$work/ci"
    cp -R compiler/hirsel-source "$work/source"
    sed -i 's|Toolchain(package: "source"|Path(package: "hirsel.ai/source", path: "../source"|' "$work/ci/hirsel.hdata"
    echo 'pkg_v1.Workspace(members: ["ci", "source"])' >"$work/hirsel.hdata"
    "${HIRSEL:?pass the native CLI}" lock "$work" --offline --package-store core/vendor
}

# The runtime archive inputs for TARGET, as repository paths, in `inputs`.
runtime_paths() {
    "$stage/runtime-tools/host" "$stage/runtime-tools/driver" inputs runtime "$1" ordinary >"$stage/runtime.inputs"
    mapfile -t inputs <"$stage/runtime.inputs"
    inputs=("${inputs[@]/#/runtime/}")
}

link() {
    local target=$1 d=$2
    if [[ $target == darwin-arm64 ]]; then
        mv "$d/program" "$d/program.o"
    else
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
            esac
        )
    fi
    runtime_paths "$target"
    local rt=("$RT_BUILD" --runtime-build --target="$target")
    "${rt[@]}" --emit=archive "${inputs[@]}" "$native"/{entry,exec}.hirsel \
        "$native/${target%-*}.hirsel" "$d/profiles.hirsel" >"$d/runtime.a"
    local objects=("$d/program.o")
    if [[ $target == *-arm64 ]]; then
        local shell=runtime/hirsel-launcher-shell
        local host=("$shell/native" "$shell/${target%-*}" "$shell/archive.hirsel" runtime/kit/prepared_arm64/{host,${target%-*}}.hirsel)
        if [[ $target == linux-arm64 ]]; then
            host+=("$shell/arm64.hirsel" tools/self-hosting/prepared_host{,_linux,_arm64,_linux_arm64}.hirsel)
            sed -n '/^.globl hirsel_sigreturn/,/^.macro slot/{/^.macro slot/!p;}' \
                runtime/kit/prepared_entry_arm64_linux.s | aarch64-linux-gnu-as -o "$d/sys.o"
            "${rt[@]}" --emit=obj \
                runtime/hirsel-serving-linux/{abi,activation,child,delegation,compiler_{layout,cache,calls,worker,stream,service,launch}}.hirsel \
                runtime/hirsel-linux-custody/*.hirsel \
                >"$d/compiler.o"
            objects+=("$d/sys.o" "$d/compiler.o")
        fi
        "${rt[@]}" --emit=obj "${host[@]}" >"$d/host.o"
        objects+=("$d/host.o")
    fi
    if [[ $target == darwin-arm64 ]]; then
        # The builder reads only paths beneath the checkout.
        cp "$LIBSYSTEM_TBD" "$d/libSystem.tbd"
        "$RT_BUILD" --runtime-link --target=darwin-arm64 --emit=program _hirsel_core_ci_run \
            "$d/libSystem.tbd" "${objects[@]}" "$d/runtime.a" >"$d/native-ci"
    else
        local cc=(gcc)
        if [[ $target == linux-arm64 ]]; then cc=(aarch64-linux-gnu-gcc "-Wl,-Ttext-segment=0x800000"); fi
        "${cc[@]}" -static -pthread -no-pie "-Wl,-z,noexecstack,-Map,$d/link.map,--defsym,main=hirsel_core_ci_run" \
            "${objects[@]}" "$d/runtime.a" -o "$d/native-ci"
    fi
    chmod 500 "$d/native-ci"
}

build() {
    local targets
    case $1 in
        all) targets=(linux-x86_64 linux-arm64 darwin-arm64);;
        linux-x86_64|linux-arm64|darwin-arm64) targets=("$1");;
        *) exit 2;;
    esac
    if [[ $# -gt 1 ]]; then
        HIRSEL=$(realpath "$2/hirsel")
        RT_BUILD=$(realpath "${3:?pass the matching rt-build}")
        LIBSYSTEM_TBD=${4:-}
    fi
    export HIRSEL_CACHE_DIR=${HIRSEL_CACHE_DIR:-$HOME/.cache/hirsel}
    if [[ " ${targets[*]} " == *' darwin-arm64 '* ]]; then
        LIBSYSTEM_TBD=$(realpath "${LIBSYSTEM_TBD:?pass libSystem.tbd}")
    fi
    toolchain
    local work=target/hirsel-ci
    runtime_tools
    install -m500 "$RT_BUILD" "$stage/rt-build"
    RT_BUILD=$PWD/$work/rt-build
    mv -f "$stage/rt-build" "$RT_BUILD"
    workspace "$stage/work"
    local grants='Dir(".")' kit
    local -a drop=()
    if [[ -n ${HIRSEL_CI_GIT_DIR:-} ]]; then
        HIRSEL_CI_GIT_DIR=$(realpath "$HIRSEL_CI_GIT_DIR")
        grants+=", ReadOnlyDir(\"$HIRSEL_CI_GIT_DIR\")"
    else
        drop+=(-e '/@LINKED@/d')
    fi
    kit=$(realpath --relative-to="$(pwd -P)" "$(dirname "$HIRSEL")")
    if [[ $kit != . && $kit != ..* ]]; then
        drop+=(-e '/@INSTALLED@/d')
    elif [[ -n ${HIRSEL_CI_KIT_DIR:-} ]]; then
        kit=$(realpath "$HIRSEL_CI_KIT_DIR")
        [[ $kit == "$(dirname "$HIRSEL")" ]] || { echo "HIRSEL_CI_KIT_DIR is not the directory of $HIRSEL" >&2; exit 1; }
        grants+=", ReadOnlyDir(\"$kit\")"
    else
        kit=
        drop+=(-e '/@INSTALLED@/d')
    fi
    sed "${drop[@]}" -e "s|@KIT@|$kit|g; s|@GIT_DIR@|${HIRSEL_CI_GIT_DIR:-}|g; s|@CHECKOUT@|$(pwd -P)|" \
        "$native/process.hirsel" >"$stage/work/ci/process.hirsel"
    sed -i "s|Program(module: Some(\"main\"))|Program(module: Some(\"main\"), grants: Some([Stdin, Stdout, Stderr, $grants]))|" "$stage/work/ci/hirsel.hdata"
    mkdir "$stage/compiler"
    cp -R compiler/{hirsel-source,hirsel-unicode-text,hirsel-guest-eval,hirsel-registry-check,hirsel-body-edits,hirsel-code-admission,hirsel-read-source,hirsel-native-archive,hirsel-compiler} "$stage/compiler/"
    cat "$native/emit.hirsel" tools/ci/projection/{exec,native}_policy.hirsel >"$stage/compiler/hirsel-compiler/main.hirsel"
    cat "$native/image.hirsel" >>"$stage/compiler/hirsel-compiler/native_object.hirsel"
    cat "$native/member.hirsel" >>"$stage/compiler/hirsel-compiler/check_package.hirsel"
    (
        cd "$stage/compiler"
        echo 'pkg_v1.Workspace(members: ["hirsel-source", "hirsel-unicode-text", "hirsel-guest-eval", "hirsel-registry-check", "hirsel-body-edits", "hirsel-code-admission", "hirsel-read-source", "hirsel-native-archive", "hirsel-compiler"])' >hirsel.hdata
        "$HIRSEL" lock . --offline
        "$HIRSEL" build hirsel-compiler --frozen -o emit
    )
    (
        store=$PWD/core/vendor
        cd "$stage/work"
        perl -e '
            use strict;
            my $std = shift;
            my $store = shift;
            sub contents { open my $f, "<", $_[0] or die "$_[0]: $!"; local $/; return scalar <$f> }
            print pack("Q<", -s $std), contents($std);
            my $lock = contents("hirsel.lock");
            while ($lock =~ /root: "sha256:([a-f0-9]{2})([a-f0-9]{62})"/g) {
                my ($shard, $key) = ($1, $2);
                print pack("V/a*V/a*", "\@store/$shard$key", contents("$store/$shard/$key"));
            }
            for my $p (sort @ARGV) { next if $p =~ m{(?:^ci/laws|_laws?)\.hirsel$}; print pack("V/a*V/a*", $p, contents($p)) }
        ' "$(dirname "$HIRSEL")/toolchain/std@1.capture" "$store" hirsel.hdata hirsel.lock {ci,source}/{hirsel.hdata,*.hirsel} >../package
    )
    # Exec opens each profile image without following links, so name real paths.
    local images=() image
    for image in "$(command -v git)" "$HIRSEL" "$RT_BUILD"; do
        image=$(realpath "$image")
        images+=("$image")
    done
    local target d
    for target in "${targets[@]}"; do
        d=$PWD/$work/$target
        mkdir -p "$d"
        "$stage/compiler/emit" "$target" <"$stage/package" >"$d/program"
        "$stage/compiler/emit" policy "$d" "$PWD" "$HOME" "$HIRSEL_CACHE_DIR" "${images[@]}" >"$d/exec.hdata"
        "$stage/compiler/emit" profiles "$d" "$PWD" "$HOME" "$HIRSEL_CACHE_DIR" "${images[@]}" >"$d/profiles.hirsel"
        link "$target" "$work/$target"
    done
}

inspect() {
    local target=${1:?expected target} d image arch symbol libs undefined records
    d=target/hirsel-ci/$target
    image=$d/native-ci
    records=("$d/symbols")
    case $target in
        linux-x86_64) arch='Advanced Micro Devices X86-64';;
        linux-arm64) arch=AArch64;;
        darwin-arm64) ;;
        *) exit 2;;
    esac
    if [[ $target == darwin-* ]]; then
        target/hirsel-ci/rt-build --runtime-inspect --target=darwin-arm64 "$image" >"$d/symbols"
        grep -x 'object 16777228 2 native-ci' "$d/symbols"
        # Kind 14 names dyld.
        libs=$(sed -n '/^library 14 /d; s/^library [0-9]* //p' "$d/symbols")
        [[ $libs == /usr/lib/libSystem.B.dylib ]]
        echo "$libs"
    else
        readelf -h "$image" | grep -F 'Machine:' | grep -F "$arch"
        readelf -l "$image" >"$d/headers"
        if grep -E 'INTERP|DYNAMIC' "$d/headers"; then exit 1; fi
        undefined=$(nm -u "$image")
        [[ -z $undefined ]]
        nm "$image" >"$d/symbols"
        test -s "$d/link.map"
        records+=("$d/link.map")
    fi
    for symbol in ci_run ci_program ci_output exec_launch exec_release; do
        grep -Eq "[[:space:]]_?hirsel_core_$symbol$" "$d/symbols"
    done
    if grep -Ei 'rust_eh_personality|__rust_|\.rcgu\.o|\.rlib\b|lib(crypto|ssl|curl|sqlite3?|rustc[^ /]*)\.(a|so|dylib)\b|[[:space:]]_?(OPENSSL_|EVP_|SSL_|sqlite3_|curl_)' "${records[@]}"; then
        exit 1
    fi
    echo "$target native Exec linkage passed"
}

runner() {
    if [[ $(uname -s)-$(uname -m) == Linux-x86_64 ]]; then
        toolchain
        build linux-x86_64
        HIRSEL_CI_DIR="$GITHUB_WORKSPACE/target/hirsel-ci/linux-x86_64"
    fi
    test -x "${HIRSEL_CI_DIR:?provide the native runner directory}/native-ci"
    test -f "$HIRSEL_CI_DIR/exec.hdata"
    echo "HIRSEL_CI_DIR=$HIRSEL_CI_DIR" >>"$GITHUB_ENV"
    printf '%s\n' '#!/usr/bin/env bash' 'set -eu' 'd="$HIRSEL_CI_DIR"' \
        'exec "$d/native-ci" "--hirsel-exec=$d/exec.hdata git,hirsel,rt-build" "$@"' >"$RUNNER_TEMP/hirsel-ci"
    chmod +x "$RUNNER_TEMP/hirsel-ci"
    echo "$RUNNER_TEMP" >>"$GITHUB_PATH"
    echo "HIRSEL=${HIRSEL:?set HIRSEL to the host CLI}" >>"$GITHUB_ENV"
}

kit() {
    local target=${1:?expected a runtime target} compiler=${2:?expected the matching host compiler}
    toolchain
    runtime_tools
    runtime_paths "$target"
    local dir=.seed/$target
    mkdir -p .seed
    mkdir "$dir"
    cp "$compiler" "$dir/hirsel"
    local dest=$dir/kit.tar pin
    hirsel-ci kit "--target=$target" "$dir/hirsel" "$dest" "${inputs[@]}" >"$dest.log"
    cat "$dest.log"
    pin=$(sed -n 's/^.*manifest-sha256=//p' "$dest.log")
    hirsel-ci verify-kit "$dest" "$pin" "--target=$target"
    tar -xf "$dest" -C "$dir"
    cmp "$dir/hirsel" "$dir/bin/hirsel"
    hirsel-ci notices "$dir/bin/hirsel" "$dir"/lib/*/*.a >"$dir/NOTICES.md"
    cat "$dir/NOTICES.md"
}

fixtures() {
    local builder inputs
    toolchain
    runtime_tools
    builder=$(realpath "${RT_BUILD:?pass the runtime builder}")
    inputs=$(realpath "${1:?pass the CI input directory}")
    mkdir "$inputs/macho" "$inputs/launcher"
    "$builder" --runtime-build --target=darwin-arm64 --emit=archive runtime/hirsel-rt-host-darwin \
        >"$inputs/macho/libhirsel_rt_darwin_arm64.a"
    "$stage/runtime-tools/host" "$stage/runtime-tools/driver" launcher runtime "$builder" --fixtures "$inputs/launcher"
}

case ${1:?expected a target, all, workspace, inspect, runner, kit or fixtures} in
    workspace|inspect|kit|fixtures) mode=$1; shift; "$mode" "$@";;
    runner) runner;;
    *) build "$@";;
esac
