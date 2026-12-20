#!/usr/bin/env bash
# Build this checkout's private Direct fault shells (runtime/private-faults)
# with the native compiler and export the fixture inputs they print. They
# live only in WORK, never in a release kit.
#
#   private_fault_runtimes COMPILER WORK TARGET
#   private_darwin_kit COMPILER WORK STAGE
#   bash tools/store-chaos/private_faults.sh TARGET OUTPUT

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
  set -e
  local compiler=$1 work=$2 stage=$3 repo kit lock tag sha asset pin url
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
  pin=$("$stage" darwin-pin)
  read -r sha url <<<"$pin"
  curl -fsSL --retry 3 -o "$work/libSystem.tbd" "$url"
  echo "$sha  $work/libSystem.tbd" | sha256sum -c --quiet >&2
  bash "$repo/runtime/hirsel-direct-shells/stage-darwin.sh" "$kit" "$(dirname "$HIRSEL_DISK_FAULT_RUNTIME")" \
    "$work/libSystem.tbd" "$work/ld.lld" >&2
  printf '%s\n' "$kit/hirsel"
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then
  set -euo pipefail
  cd "$(dirname "$0")/../.."
  case $1 in
    darwin-arm64) target=aarch64-apple-darwin; mode=apfs ;;
    linux-arm64) target=aarch64-unknown-linux-gnu; mode=disk ;;
    linux-x86_64) target=x86_64-unknown-linux-gnu; mode=disk ;;
    *) echo 'expected linux-x86_64, linux-arm64 or darwin-arm64' >&2; exit 2 ;;
  esac
  output=$2
  mkdir -p "$output" target
  work=$(mktemp -d target/disk.XXXXXXXX)
  trap 'rm -rf -- "$work"' EXIT
  compiler=$(realpath -- "${HIRSEL_BIN:-$(command -v hirsel)}")
  "$compiler" build tools/store-chaos/stage --frozen --backend direct --no-debug-bundle -o "$work/stage"
  if [[ -z ${HIRSEL_DISK_FAULT_RUNTIME:-} ]]; then
    private_fault_runtimes "$compiler" "$output/private" "$1"
    if [[ $mode == apfs ]]; then
      compiler=$(private_darwin_kit "$compiler" "$output/private" "$work/stage")
    fi
  fi
  if [[ $mode == apfs ]]; then
    archive=${HIRSEL_DISK_FAULT_ARCHIVE:?supply the Darwin runtime archive for the durability check}
    [[ -s $archive ]] || { echo "missing Darwin archive: $archive" >&2; exit 1; }
    "${LLVM_NM:-llvm-nm}" --undefined-only --print-file-name --no-sort "$archive" \
      >"$work/symbols" 2>"$work/symbols.err" || { cat "$work/symbols.err" >&2; exit 1; }
  fi
  "$work/stage" "$mode" "$work" >"$work/args"
  mapfile -t args <"$work/args"
  "$compiler" lock "$work/src" --offline --package-store core/vendor
  "$compiler" build "$work/src/store" --frozen --package-store core/vendor --backend direct \
    --no-debug-bundle --target "$target" --runtime "$(realpath "$HIRSEL_DISK_FAULT_RUNTIME")" \
    "${args[@]}" -o "$work/fixture"
  "$compiler" build tools/store-chaos --frozen --backend direct --no-debug-bundle \
    --target "$target" -o "$work/store-chaos"
  mv "$work/fixture" "$work/store-chaos" "$output/"
  if [[ $mode == disk ]]; then
    kit=$(dirname "$compiler")
    mkdir "$output/verifier"
    cp -L "$compiler" "$output/verifier/hirsel"
    cp -RL "$kit/toolchain" "$output/verifier/"
    for dir in lib libexec runtime; do
      if [[ -d $kit/$dir ]]; then cp -RL "$kit/$dir" "$output/verifier/"; fi
    done
    cp tools/store-chaos/{linux_guest,linux_devices,recover}.py "$output/"
  else
    file "$output/fixture"
  fi
fi
