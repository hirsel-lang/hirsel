#!/usr/bin/env bash
# Build the runtime and kit inputs from the checkout using a prepared native CLI.
set -euo pipefail
export LC_ALL=C
umask 077
root=$(cd "$(dirname "$0")/../.." && pwd -P)
if [[ ${1:-} == --reader ]]; then
    seed=$(realpath "${2:?pass the pinned seed executable}")
    rev=${3:?pass its source revision}
    out=${4:?pass a fresh reader directory}
    [[ $out == /* ]] || out=$PWD/$out
    [[ ! -e $out ]] || { echo "reader destination already exists" >&2; exit 1; }
    scratch=$(mktemp -d)
    trap 'rm -rf -- "$scratch"' EXIT
    # The seed binds its own launcher ABI. Compile the current staging logic
    # against that ABI once, then use the reader on the unmodified checkout.
    cd "$root"
    git archive "$(git rev-parse --verify --end-of-options "$rev^{commit}")" | tar -xf - -C "$scratch"
    # Keep the new launcher's module inventory and its installed package
    # readers together. The seed itself still stages its original inventory.
    cp tools/self-hosting/prepared_{self_host_stage,self_host_gen,self_host_helpers,launcher_bind,build_cache,pkg_pack,dep_edit_hdata}.hirsel \
        "$scratch/tools/self-hosting/"
    cp compiler/hirsel-compiler/check_package.hirsel "$scratch/compiler/hirsel-compiler/"
    cp compiler/hirsel-read-source/content.hirsel "$scratch/compiler/hirsel-read-source/"
    cp compiler/hirsel-cli-args/startup_version_core.hirsel "$scratch/compiler/hirsel-cli-args/"
    if [[ -d $scratch/compiler/hirsel-git && ! -f ${seed%/*}/core-packages/git_core-1.hpkg ]]; then
        # A depth-one checkout can only supply HEAD. Project the Git sources
        # into the private launcher's module list, which older seeds do read.
        cli=$scratch/compiler/hirsel-cli-args
        cp -R "$scratch/compiler/hirsel-git" "$cli/git"
        (cd "$scratch" && "$seed" config export compiler/hirsel-git/hirsel.hdata --json) |
            jq -er '.result.value.sources[] | "        (\(("git/" + .[0]) | @json), \(("git." + .[1]) | @json)),"' >"$scratch/git.sources"
        (cd "$scratch" && sed '/^    sources: \[$/r git.sources' compiler/hirsel-cli-args/hirsel.hdata) >"$cli/hirsel.hdata.new"
        mv "$cli/hirsel.hdata.new" "$cli/hirsel.hdata"
        inventory=$scratch/core/programs/toolchain-packages.hdata
        sed '/^        "git_core",$/d' "$inventory" >"$inventory.new"
        mv "$inventory.new" "$inventory"
    fi
    (cd "$scratch" && "$seed" self-host stage --no-refresh-units --out target/reader)
    mv "$scratch/target/reader" "$out"
    exit
fi
if [[ ${1:-} == --cross ]]; then
    stage=$(realpath "${2:?pass the prepared x86 stage}")
    target=${3:?pass linux-arm64 or darwin-arm64}
    cd "$root"
    case $target in
        linux-arm64) triple=aarch64-unknown-linux-gnu ;;
        darwin-arm64) triple=aarch64-apple-darwin ;;
        *) exit 64 ;;
    esac
    [[ $stage == "$root"/* ]] || { echo "cross stage must be inside $root" >&2; exit 64; }
    out=${stage#"$root"/}/$target
    mkdir "$out"
    cli=$stage/hirsel
    tasks=()
    if [[ $target == linux-arm64 ]]; then
        program=$out/hirsel-target-shell
        "$cli" build compiler/hirsel-runtime-build --frozen -o "$out/rt-build"
        "$out/rt-build" --runtime-link --target="$target" --emit=shell >"$program"
        descriptor=$("$cli" self-host empty-shell --target "$triple" --shell "$program" --json |
            jq -er .descriptor_digest)
    else
        asset=$(realpath "${4:?pass the Zig libSystem.tbd}")
        program=$out/program.tbd
        "$cli" self-host darwin-tbd --zig-tbd "$asset" >"$program"
        descriptor=$(sha256sum "$program" | cut -d' ' -f1)
        # The Darwin CLI pins the Sim shell its native Tasks programs link.
        make -sf runtime/tests/Makefile OUT="$out/rt" HIRSEL="$cli"
        runtime=("$out/rt/host" "$out/rt/driver")
        "${runtime[@]}" llvm21-sdk "$asset" "$out/sdk.tbd"
        "${runtime[@]}" direct runtime "$out/rt/rt-build" "$out/sim" "$cli" darwin-arm64 "$out/sdk.tbd"
        tasks=(--tasks-shell "$out/sim/sim.shell")
    fi
    [[ $descriptor =~ ^[0-9a-f]{64}$ ]]
    "$cli" self-host stage --no-refresh-units --out "$out" --emit-launcher-object "$triple" \
        --program-shell "$program" "$(sha256sum "$program" | cut -d' ' -f1)" "${tasks[@]}"
    # stage-toolchain writes the build host's shells even for an ARM object.
    for name in shell empty-shell; do
        install -m400 "$program" "$out/toolchain/$name"
    done
    printf %s "$descriptor" >"$out/descriptor"
    for name in descriptor empty-shell.descriptor; do
        install -m400 "$out/descriptor" "$out/toolchain/$name"
    done
    exit
fi
stage=$(realpath "${1:?pass a prepared stage with hirsel and toolchain}")
lists=$(realpath -m "${2:?pass a new source list directory}")
# Without the pinned downloads directory only Linux x86-64 is built.
downloads=${3:-}
if [[ -n $downloads ]]; then downloads=$(realpath "$downloads"); fi
cd "$root"
mkdir "$lists"
sdk=
if [[ -n $downloads ]]; then
    # Carry the Zig libSystem.tbd and the static ld.lld for the kit and helper builds.
    tbd=$(jq -er '.link_kit["libSystem-tbd"].sha256' tools/native-toolchain/native.lock.json)
    lld=$(awk '$1 == "static_lld" {print $2}' tools/native-toolchain/llvm-23.lock)
    read -r clang url < <(awk '$1 == "darwin_clang" {print $2, $4}' tools/native-toolchain/llvm-23.lock)
    mkdir "$lists/downloads"
    cp --reflink=auto "$downloads/$tbd" "$downloads/$lld" "$lists/downloads/"
    # A Mac links Darwin output with upstream's lld, a member of the darwin_clang archive.
    [[ -f $downloads/$clang ]] || { echo "missing darwin_clang archive $downloads/$clang from $url" >&2; exit 66; }
    test "$(sha256sum "$downloads/$clang" | cut -d' ' -f1)" = "$clang"
    member=$(basename "$url" .tar.xz)/bin/lld
    tar -xJOf "$downloads/$clang" "$member" >"$lists/downloads/darwin-lld"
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
"${runtime[@]}" inventory targets "$sdk" >"$tests/targets"
mapfile -t targets <"$tests/targets"
"${runtime[@]}" build runtime "$stage/rt-build" "$stage" "${targets[@]}"
