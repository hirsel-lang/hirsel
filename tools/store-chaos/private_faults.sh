#!/usr/bin/env bash
# Build this checkout's private Direct fault shells (runtime/private-faults)
# with the native compiler and export the fixture inputs they print. They
# live only in WORK, never in a release kit.
#
#   private_fault_runtimes COMPILER WORK TARGET
#   private_darwin_kit COMPILER WORK  (after a darwin-arm64 build; prints the kit's hirsel)

private_fault_runtimes() {
  local compiler=$1 work=$2 target=$3 repo tools staged
  repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
  mkdir -p "$work"
  work=$(realpath -- "$work")
  tools=$(mktemp -d "$work/rt-build.XXXXXXXX")
  mkdir "$tools/compiler"
  cp -R "$repo"/compiler/hirsel-{runtime-build,source,macho-input} "$tools/compiler/"
  echo 'pkg_v1.Workspace(members: ["hirsel-runtime-build", "hirsel-source", "hirsel-macho-input"])' \
    >"$tools/compiler/hirsel.hcfg"
  (
    cd "$tools/compiler" || exit
    "$compiler" lock hirsel-runtime-build --offline
    "$compiler" build hirsel-runtime-build --frozen -o rt-build
  ) >&2
  local extra=()
  if [[ $target == darwin-arm64 ]]; then
    # The Sim veneer comes from the checkout's compiler; the build writes only below its directory.
    (cd "$repo/compiler" && "$compiler" build hirsel-compiler --frozen -o "${tools##*/}.shell-compiler") >&2
    mv "$repo/compiler/${tools##*/}.shell-compiler" "$tools/shell-compiler"
    extra=("$tools/shell-compiler")
  fi
  staged=$(bash "$repo/runtime/build.sh" --private-faults "$tools/compiler/rt-build" "$work" "$target" "${extra[@]}")
  while IFS='=' read -r name value; do
    case $name in
      HIRSEL_STORE_CRASH_RUNTIME|HIRSEL_DISK_FAULT_RUNTIME|HIRSEL_DISK_FAULT_ARCHIVE)
        printf -v "$name" '%s' "$(eval "printf '%s' $value")"
        export "${name?}"
        ;;
      *) printf '%s\n' "$name${value:+=$value}" >&2 ;;
    esac
  done <<<"$staged"
  rm -rf -- "$tools"
  [[ -s ${HIRSEL_DISK_FAULT_RUNTIME:-} && -s ${HIRSEL_DISK_FAULT_ARCHIVE:-} ]]
}

# Copy COMPILER's kit and stage the private Darwin Sim archive in it with the
# pinned Zig libSystem stub and static ld.lld.
private_darwin_kit() {
  local compiler=$1 work=$2 repo kit lock tag sha asset
  repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
  work=$(realpath -- "$work")
  kit=$work/kit
  rm -rf -- "$kit"
  cp -RL "$(dirname "$compiler")" "$kit"
  [[ $(basename "$compiler") == hirsel ]] || cp -L "$compiler" "$kit/hirsel"
  rm -rf -- "$kit/toolchain/targets/aarch64-apple-darwin"
  lock=$repo/tools/native-toolchain/llvm-23.lock
  tag=$(awk '$1 == "release_tag" {print $2}' "$lock")
  read -r sha _ asset < <(awk '$1 == "static_lld" {print $2, $3, $4}' "$lock")
  curl -fsSL --retry 3 -o "$work/ld.lld" "https://github.com/hirsel-lang/hirsel/releases/download/$tag/$asset"
  echo "$sha  $work/ld.lld" | sha256sum -c --quiet >&2
  chmod 755 "$work/ld.lld"
  python3 - "$repo/tools/native-toolchain/native.lock.json" "$work/libSystem.tbd" <<'PY'
import hashlib, json, sys, urllib.request
pin = json.load(open(sys.argv[1]))['link_kit']['libSystem-tbd']
data = urllib.request.urlopen(pin['url']).read()
if hashlib.sha256(data).hexdigest() != pin['sha256']:
    sys.exit('libSystem.tbd does not match its pin')
open(sys.argv[2], 'wb').write(data)
PY
  bash "$repo/runtime/hirsel-direct-shells/stage-darwin.sh" "$kit" "$(dirname "$HIRSEL_DISK_FAULT_RUNTIME")" \
    "$work/libSystem.tbd" "$work/ld.lld" >&2
  printf '%s\n' "$kit/hirsel"
}
