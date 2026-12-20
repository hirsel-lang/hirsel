#!/usr/bin/env bash
# Build the runtime and kit inputs from the checkout using a prepared native CLI.
set -euo pipefail
export LC_ALL=C
umask 077
root=$(cd "$(dirname "$0")/../.." && pwd -P)
if [[ ${1:-} == --reader ]]; then
    seed=$(realpath "${2:?pass the pinned seed executable}")
    rev=${3:?pass its source revision}
    out=$(realpath -m "${4:?pass a fresh reader directory}")
    scratch=$(mktemp -d)
    trap 'rm -rf -- "$scratch"' EXIT
    # The seed binds its own launcher ABI. Compile the current staging logic
    # against that ABI once, then use the reader on the unmodified checkout.
    cd "$root"
    git archive "$(git rev-parse --verify --end-of-options "$rev^{commit}")" | tar -xf - -C "$scratch"
    cp tools/self-hosting/prepared_{self_host_stage,self_host_gen,self_host_helpers,launcher_bind,build_cache}.hirsel \
        "$scratch/tools/self-hosting/"
    cp compiler/hirsel-cli-args/startup_version_core.hirsel "$scratch/compiler/hirsel-cli-args/"
    (cd "$scratch" && "$seed" self-host stage --no-refresh-units --out target/reader)
    mv -T "$scratch/target/reader" "$out"
    exit
fi
if [[ ${1:-} == --cross ]]; then
    stage=$(realpath "${2:?pass the prepared x86 stage}")
    target=${3:?pass linux-arm64 or darwin-arm64}
    asset=$(realpath "${4:?pass the pinned downloads directory or Zig libSystem.tbd}")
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
    if [[ $target == linux-arm64 ]]; then
        program=$out/hirsel-target-shell
        descriptor=$("$cli" self-host empty-shell --target "$triple" --downloads "$asset" \
            --out "$out" --repo "$root" --json | jq -er .descriptor_digest)
    else
        program=$out/program.tbd
        "$cli" self-host darwin-tbd --zig-tbd "$asset" >"$program"
        descriptor=$(sha256sum "$program" | cut -d' ' -f1)
    fi
    [[ $descriptor =~ ^[0-9a-f]{64}$ ]]
    "$cli" self-host stage --no-refresh-units --out "$out" --emit-launcher-object "$triple" \
        --program-shell "$program" "$(sha256sum "$program" | cut -d' ' -f1)"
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
inputs=$(realpath -m "${2:?pass a new source list directory}")
source "$root/runtime/inputs.sh"
desktop_targets "$3"
cd "$root"
mkdir "$inputs"
if [[ -n $sdk ]]; then cp "$sdk" "$inputs/libSystem.tbd"; fi
git ls-files -z -- core/core core/std ':!core/core/tests' ':!core/std/tests' >"$inputs/core.list"
git ls-files -z -- compiler/{hirsel-source,hirsel-unicode-text,hirsel-compiler,hirsel-guest-eval,hirsel-registry-check} |
    grep -zE '(\.hirsel|\.hcfg|/LICENSE|/NOTICES.md)$' >"$inputs/compiler.list"
mkdir "$stage/builder"
cp -R compiler/{hirsel-runtime-build,hirsel-macho-input,hirsel-source,hirsel-unicode-text} "$stage/builder/"
(
    cd "$stage/builder"
    echo 'pkg_v1.Workspace(members: ["hirsel-runtime-build", "hirsel-macho-input", "hirsel-source", "hirsel-unicode-text"])' >hirsel.hcfg
    "$stage/hirsel" lock .
    "$stage/hirsel" build hirsel-runtime-build --frozen -o rt-build
)
mv "$stage/builder/rt-build" "$stage/rt-build"
bash runtime/build.sh "$stage/rt-build" "$stage" "${targets[@]}"
