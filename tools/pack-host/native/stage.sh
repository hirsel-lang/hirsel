#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../../.."
H=${HIRSEL:-$HOME/.hirsel/bin/hirsel}
tool=$(realpath "${1:?rt-build v3}")
root=tools/pack-host
R=fa1f739c1ad11d763bca223d52ff5ebd40451844
platform=${2:-linux-x86_64}
case $platform in
    linux-x86_64) out=.build ;;
    linux-arm64) out=.build/arm64 ;;
    darwin-arm64) out=.build/darwin ;;
    *) echo 'expected linux-x86_64, linux-arm64 or darwin-arm64' >&2; exit 2 ;;
esac
"$root/native/runtime.sh" "$tool" "$platform" stage
driver() {
    (cd "$out" && ./native-build "--hirsel-exec=$(<profiles)" "$1" "$platform" "$OLDPWD" "$HOME" "${2:-}")
}
if [[ $platform == linux-x86_64 ]]; then
    mkdir -p "$root"/{pack-ops,pack-runtime}
    git archive "$R:crates/hirsel-core-rt" include pack-runtime pack-ops | tar -x -C "$root/.build"
    for p in pack-ops pack-runtime; do
        cp "$root/.build/$p"/{*.hirsel,*.a,hirsel.hcfg} "$root/$p"
    done
    native=$HOME/.cache/hirsel/self-host/hirsel
    "$native" build tools/pack-host-sources --frozen -o "$root/.build/sources"
    "$root/.build/sources" "$("$H" --version)" "$(sha256sum "$native" | cut -d' ' -f1)"
    # Stage the CLI dialect consumed by the installed compiler.
    for f in "$root"/host/args/*.hirsel; do
        part=$(basename "$f" .hirsel)
        if [[ $part != reference ]]; then git show "9e5339038af66a79f2042501b6f6584db60546de:compiler/hirsel-cli-args/$part.hirsel" >"$f"; fi
    done
    for part in startup_version_core startup_version_laws serve_settings_cli; do
        git show "5d6f88bc4061b54815c9f4dc2924140f12dd3166:compiler/hirsel-cli-args/$part.hirsel" >"$root/host/args/$part.hirsel"
    done
    cd "$root"
    patch --quiet -d host/args -p3 <native/settings.patch
    if [[ ! -x .build/packed-place ]]; then
        (
            src=$(mktemp -d .build/worker.XXXXXXXX)
            trap 'rm -rf -- "$src"' EXIT
            git -C ../.. archive 23b6f28e compiler | tar -x -C "$src"
            driver worker "$src/compiler"
        )
    fi
    printf 'pub fn packed_digest() -> String { "%s" }\n' "$(sha256sum .build/packed-place | cut -d" " -f1)" >>host/args/reference.hirsel
    cat native/api.hirsel >>pack-runtime/native.hirsel
    cat native/worker.hirsel >>pack-runtime/exec.hirsel
    "$H" inspect pack-runtime --foreign-header local/pack_runtime@0/native >.build/native.h
else
    cd "$root"
    if [[ $platform == darwin-arm64 ]]; then
        ln -sfn "$(realpath -e "${LIBSYSTEM_TBD:?supply arm64 libSystem.tbd}")" "$out/libSystem.tbd"
        cp -r "${DARWIN_FRAMEWORKS:?Apple framework search directory}"/{CoreFoundation,Security}.framework "$out/"
    fi
fi
editor=ld.lld
if [[ $platform == darwin-arm64 ]]; then editor=ld64.lld; fi
ln -sfn "$(command -v "$editor-21")" "$out/$editor"
install -m 500 "$(command -v clang-21)" "$out/clang"
driver pack "${DARWIN_HEADERS:-$HOME/.local/share/zig-0.15.2/lib/libc/include/any-macos-any}"
