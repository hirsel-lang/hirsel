#!/bin/bash
# The nightly VOPR's steps, run by .github/workflows/vopr.yml:
#
#   nightly-vopr.sh build BUILT
#     Stage this checkout's native kit from the pinned seed (or HIRSEL_BIN's
#     kit), its config exporter and the private W2 crash runtime (built from
#     runtime/private-faults unless HIRSEL_STORE_CRASH_RUNTIME names one).
#   nightly-vopr.sh shard RUN SHARD SHARDS BLOCK BUILT [--law DEFINITION]...
#     Prepare the shard's laws, replay their earlier reds, run the night's
#     controls on shard 0, then sweep fresh seeds until HIRSEL_VOPR_MINUTES
#     (45) after the shard started.
#   nightly-vopr.sh verdict NIGHT SHARDS DOWNLOADS BUILD_RESULT [--publish]
#     Join the shards' directories into one night, write its receipt, and with
#     --publish keep the night's state on the rolling `nightly-vopr` release.
#
# RUN and NIGHT are night directories named <UTC start>-<suffix>. The night's
# date rotates the laws over the shards; BLOCK (the workflow's run number) puts
# each shard's seeds in its own 2^32 range, never reused by a later night.
# `--law` makes a focused night: those laws only and no controls.
set -euo pipefail

cd "$(dirname "$(readlink -f "$0")")/.."
checkout=$PWD
release=nightly-vopr

usage() {
  sed -n '3,19p' "$0" | sed 's/^# \{0,1\}//' >&2
  exit 2
}

# Download the named asset of the nightly release into a directory. A missing
# release or asset downloads nothing: the first night bootstraps.
fetch_asset() {
  local name=$1 directory=$2 listed
  if ! listed=$(gh release view "$release" --json assets --jq '.assets[].name' 2>&1); then
    [[ $listed == *"release not found"* ]] && return 0
    echo "$listed" >&2
    return 1
  fi
  grep -qxF -- "$name" <<<"$listed" || return 0
  gh release download "$release" --pattern "$name" --dir "$directory" --clobber
}

# Build the core/tools/vopr program with a compiler. It reads and writes the night through
# absolute paths from the root, so it runs from /.
vopr_bin=
vopr_tool() {
  vopr_bin="$checkout/target/vopr/vopr"
  mkdir -p "$(dirname "$vopr_bin")"
  "$1" build core/tools/vopr --grant Stdout --grant Stderr --grant Clock --dir . -o target/vopr/vopr >&2
}

vopr() {
  (cd / && exec "$vopr_bin" "$@")
}

# Run one shard command, passing its stderr through; on failure keep its phase, command, exit
# status and stderr excerpt in failures.jsonl.
step() {
  local phase=$1 status=0 errs
  shift
  [[ ${1:-} == -- ]] && shift
  errs=$(mktemp -p "$scratch")
  { "$@" 2>&1 1>&3 3>&- | tee -- "$errs" >&2 3>&-; } 3>&1 || status=$?
  if (( status )); then
    head -n 50 -- "$errs" > "$errs.head"
    tail -n +51 -- "$errs" | tail -n 200 > "$errs.tail"
    vopr failure "$run" "$phase" "$status" "$errs.head" "$errs.tail" -- "$@" || true
  fi
  rm -f -- "$errs" "$errs.head" "$errs.tail"
  return "$status"
}

build() {
  (( $# == 1 )) || usage
  local built
  built=$(realpath -m -- "$1")
  mkdir -p "$built"
  (
    local compiler kit exporter faults grant
    compiler=$(realpath -- "${HIRSEL_BIN:-$(tools/compiler-cycle native)}")
    kit=$(dirname "$compiler")
    [[ -x $compiler && -s $kit/toolchain/shell ]] || {
      echo "not a native Hirsel kit: $compiler" >&2
      exit 1
    }
    "$compiler" version --json
    cp -RL "$kit" "$built/kit"
    [[ $(basename "$compiler") == hirsel ]] || cp -L "$compiler" "$built/kit/hirsel"
    chmod 500 "$built/kit/hirsel"
    exporter=$(realpath -- "${HIRSEL_CONFIG_EXPORTER:-$(tools/compiler-cycle config-exporter)}")
    mkdir "$built/config-export"
    cp -L "$exporter" "$built/config-export/hirsel-config-export"
    if [[ -z ${HIRSEL_STORE_CRASH_RUNTIME:-} ]]; then
      faults=$(mktemp -d)
      trap 'rm -rf -- "$faults"' EXIT
      mkdir -p target
      make -sf runtime/tests/Makefile HIRSEL="$compiler"
      "$compiler" build tools/ci/store_host --frozen --entry local/store_host@1/main/policy --grant ReadOnlyDir=/usr/bin --grant "ReadOnlyDir=$(dirname "$compiler")" --dir . --grant Stderr -o target/store-policy
      target/store-policy "$PWD" "$HOME" "$compiler"
      grant=$(<target/store-host.grant)
      "$compiler" build tools/ci/store_host --frozen --grant Tasks --grant Stderr --grant "Exec=$grant" --dir . -o target/store-host
      target/store-host "--hirsel-exec=$grant" "$PWD" "$compiler" w2 "$faults"
      HIRSEL_STORE_CRASH_RUNTIME="$faults/private-faults/linux-x86_64/w2.shell"
    fi
    install -m400 "$HIRSEL_STORE_CRASH_RUNTIME" "$built/w2-shell"
  ) 2>&1 | tee "$built/build.log"
}

prepare_w2() {
  local compiler=$1 runtime=$2 work=target/store-checks
  local pkg=tools/ci/store_checks entry=local/store_checks@1/main
  mkdir -p "$work" &&
    "$compiler" build "$pkg" --frozen --entry "$entry/policy" --dir . \
      --grant "ReadOnlyDir=$(dirname "$compiler")" --grant ReadOnlyDir=/usr/bin --grant Stderr -o "$work/policy" &&
    "$work/policy" "$PWD" "$HOME" "$compiler" &&
    "$compiler" run "$pkg" --frozen --dir . --grant Tasks --grant Stdout --grant Stderr \
      --grant "Exec=$work/build.hdata hirsel,chmod" -- prepare "$PWD" "$runtime" &&
    "$compiler" build "$pkg" --frozen --entry "$entry/w2" --grant ReadOnlyDir=core/programs/store \
      --dir "$run" --grant "ReadOnlyDir=$scratch/last-green-w2" --grant Tasks --grant Clock \
      --grant Random --grant Stdout --grant Stderr --grant "Exec=$work/w2.hdata disk,journal" -o "$work/w2"
}

shard() {
  (( $# >= 5 )) || usage
  run=$(realpath -m -- "$1")
  shard=$2
  local shards=$3 block=$4 built
  built=$(realpath -- "$5")
  shift 5
  local law_filter=()
  while (( $# )); do
    [[ $1 == --law && $# -ge 2 ]] || usage
    law_filter+=(--law "$2")
    shift 2
  done
  local nights night
  nights=$(dirname "$run")
  night=$(basename "$run")
  mkdir -p "$run"
  phase=inventory
  manifest=
  scratch=$(mktemp -d)
  trap shard_end EXIT
  trap 'exit 130' INT
  trap 'exit 143' TERM
  if (( ${#law_filter[@]} )); then
    touch "$run/focused"
  fi
  TMPDIR=$scratch/tmp
  HIRSEL_NETWORK_SETTINGS="$scratch/network.hdata"
  mkdir "$TMPDIR"
  printf '%s\n' 'host_v1.Network(udp: Some(UdpSettings(backend: Some(Epoll))))' > "$HIRSEL_NETWORK_SETTINGS"
  export TMPDIR HIRSEL_NETWORK_SETTINGS
  local compiler="$built/kit/hirsel" runtime="$built/kit/toolchain/shell"
  vopr_tool "$compiler"
  export HIRSEL_CONFIG_EXPORTER="$built/config-export/hirsel-config-export"
  local crash_runtime="$built/w2-shell"
  if (( shard == 0 && ${#law_filter[@]} == 0 )) && [[ ! -s $crash_runtime ]]; then
    echo "full VOPR needs HIRSEL_STORE_CRASH_RUNTIME at build time (private Direct W2 shell)" >&2
    exit 1
  fi

  # The realtime members come from the one revision their pinset binds, so both the
  # inventory and the preparation read the pinset of this commit. Their fetched
  # manifests have no RE projection, so the built compiler reads them.
  local external=(--external-workspace core/programs/realtime_cohort)
  step inventory -- python3 core/tools/sim_campaign.py --list --compiler "$compiler" \
    --nightly-results "$run" "${external[@]}" "${law_filter[@]}" > "$scratch/listed"
  local laws law_args=()
  step inventory -- vopr slice "$scratch/listed" "${night:0:10}" \
    "$shard" "$shards" --inventory "$run/inventory" > "$scratch/laws"
  readarray -t laws < "$scratch/laws"
  if (( ${#laws[@]} == 0 )); then
    echo "shard $shard has no law tonight" >&2
    phase=finished
    exit 0
  fi
  for law in "${laws[@]}"; do
    law_args+=(--law "$law")
  done
  local seed_budget=()
  if [[ -n ${HIRSEL_VOPR_SEEDS:-} ]]; then
    seed_budget=(--seeds "$HIRSEL_VOPR_SEEDS")
  fi
  phase=prepare
  step prepare -- python3 core/tools/sim_campaign.py --compiler "$compiler" \
    --work "$scratch/prepared" \
    --nightly-results "$run" "${external[@]}" "${seed_budget[@]}" "${law_args[@]}"
  manifest="$scratch/prepared/manifest.json"
  if [[ ! -s $manifest ]]; then
    echo "VOPR preparation produced no manifest: $manifest" >&2
    exit 2
  fi
  # From here on the night has evidence to keep: a stop before the sweep's end is a failed sweep.
  phase=sweep-failed
  local status=0
  # Earlier nights' reds of this shard's laws first; this uses no fresh seed.
  mkdir -p "$nights/previous"
  fetch_asset failure-history.jsonl "$scratch"
  if [[ -f $scratch/failure-history.jsonl ]]; then
    mv -- "$scratch/failure-history.jsonl" "$nights/previous/failure-groups.jsonl"
  fi
  step "$phase" -- python3 tools/sim-campaign reds-first "$manifest" "$run" --inventory "$run/inventory" || status=$?

  if (( shard == 0 && ${#law_filter[@]} == 0 )); then
    fetch_asset last-green-w2.tar.zst "$scratch"
    mkdir "$scratch/last-green-w2"
    if [[ -f $scratch/last-green-w2.tar.zst ]]; then
      tar -C "$scratch/last-green-w2" --zstd -xf "$scratch/last-green-w2.tar.zst"
    fi
    local w2=(target/store-checks/w2 "--hirsel-exec=target/store-checks/w2.hdata disk,journal")
    if step "$phase" -- prepare_w2 "$compiler" "$crash_runtime"; then
      step "$phase" -- "${w2[@]}" smoke || status=$?
      step "$phase" -- "${w2[@]}" reopen "$scratch/last-green-w2" || status=$?
      step "$phase" -- python3 core/tools/vopr_nightly_negative.py "$compiler" "$runtime" \
        "$manifest" "$scratch/negative" "$run/negative.jsonl" \
        --disk-bin "$checkout/target/store-checks/disk" || status=$?
      step "$phase" -- "${w2[@]}" capture "$run" "$(git rev-parse HEAD)" || status=$?
    else
      status=$?
    fi
    step "$phase" -- "$compiler" test core/programs/store --all --package-store core/vendor \
      --backend direct --filter /test_ace_exhaustive_ --rerun --json \
      >"$run/ace.json" || status=$?
    step "$phase" -- python3 core/tools/vopr_second_witness.py "$compiler" "$runtime" \
      "$scratch/second-witness" "$run/second-witness.jsonl" || status=$?
    step "$phase" -- python3 core/tools/vopr_second_witness.py "$compiler" "$runtime" \
      "$scratch/runner-events-witness" "$run/runner-events-witness.jsonl" --runner-events || status=$?
  fi

  # The shard's budget, HIRSEL_VOPR_MINUTES, runs from its start; the sweep gets what is left,
  # and always one batch.
  local first=$(( ((block * shards + shard) << 32) + 1 )) sweep_status=0
  local minutes=$(( ${HIRSEL_VOPR_MINUTES:-45} - SECONDS / 60 ))
  (( minutes >= 1 )) || minutes=1
  # The sweep writes each batch's coverage in its working directory; only it runs there.
  (cd "$scratch" && step "$phase" -- python3 "$checkout/tools/sim-campaign" sweep "$manifest" --nightly "$run" \
    --prefix "nightly-s$shard" --minutes "$minutes" \
    --first-seed "$first" --stop-seed "$(( first + (1 << 32) - 1 ))") || sweep_status=$?
  # Each batch merged one coverage profile per law group; fold them into the shard's.
  # Coverage never changes the night's status.
  shopt -s nullglob
  local -A groups=()
  local profile name
  for profile in "$scratch"/*.coverage/*.json; do
    groups[$(basename "$profile")]+=" $profile"
  done
  mkdir -p "$run/coverage"
  for name in "${!groups[@]}"; do
    # shellcheck disable=SC2086 # one word per batch profile
    "$compiler" coverage merge ${groups[$name]} -o "$run/coverage/$name" >/dev/null \
      || echo "coverage ${name%.json}: merge failed" >&2
  done
  local batches=("$run"/*.jsonl.gz)
  shopt -u nullglob
  if (( ${#batches[@]} == 0 )); then
    phase=sweep-not-run
    status=2
  elif (( sweep_status > 1 )); then
    status=$sweep_status
  else
    phase=finished
    (( status )) || status=$sweep_status
  fi
  exit "$status"
}

shard_end() {
  local status=$?
  if [[ -n $manifest && -s $manifest ]]; then
    vopr pack "$run" "$manifest" || (( status )) || status=2
  fi
  if (( status )) && [[ ! -s $run/failures.jsonl ]]; then
    # A failure outside a step (a fetch, an unpack, a missing manifest) still names its phase.
    printf '{"phase": "%s", "command": null, "exit_status": %d, "stderr_tail": ""}\n' \
      "$phase" "$status" >> "$run/failures.jsonl"
  fi
  printf '{"shard": %d, "phase": "%s", "status": %d}\n' "$shard" "$phase" "$status" > "$run/shard.json"
  rm -rf -- "$scratch"
  exit "$status"
}

verdict() {
  (( $# == 4 || $# == 5 )) || usage
  local night nights shards=$2 downloads build_result=$4 publish=0
  night=$(realpath -m -- "$1")
  nights=$(dirname "$night")
  downloads=$(realpath -- "$3")
  if (( $# == 5 )); then
    [[ $5 == --publish ]] || usage
    publish=1
  fi
  local scratch
  scratch=$(mktemp -d)
  local compiler
  compiler=$(realpath -- "${HIRSEL_BIN:-$(tools/compiler-cycle native)}")
  vopr_tool "$compiler"
  mkdir -p "$nights/previous"
  fetch_asset receipts.ndjson "$nights"
  fetch_asset failure-history.jsonl "$scratch"
  if [[ -f $scratch/failure-history.jsonl ]]; then
    # Earlier groups decide each group's `new` flag.
    cp -- "$scratch/failure-history.jsonl" "$nights/previous/failure-groups.jsonl"
  fi
  local joined=(--build-log "$downloads/vopr-build-log/build.log")
  [[ $build_result == success ]] || joined+=(--build-failed)
  [[ -z ${GITHUB_STEP_SUMMARY:-} ]] || joined+=(--summary "$(realpath -m -- "$GITHUB_STEP_SUMMARY")")
  shopt -s nullglob
  local status=0
  vopr verdict "$night" "$shards" "$(git rev-parse HEAD)" \
    "$downloads"/vopr-shard-* "${joined[@]}" || status=$?
  shopt -u nullglob
  # Recordings and replay images run as programs; a program may not create executables.
  find "$night/recordings" "$night/tapes/images" -type f -exec chmod 755 {} + 2>/dev/null || true
  echo "night $(basename "$night"): status $status"
  tail -n 1 "$nights/receipts.ndjson" || true
  if (( publish )); then
    gh release view "$release" > /dev/null 2>&1 ||
      gh release create "$release" --prerelease --latest=false --target "$(git rev-parse HEAD)" \
        --title "Nightly VOPR state" \
        --notes "Rolling state of .github/workflows/vopr.yml: night receipts, failure history and the last green W2 set."
    local assets=("$nights/receipts.ndjson")
    if [[ ! -e $night/focused ]]; then
      vopr history "$nights/previous/failure-groups.jsonl" \
        "$night/failure-groups.jsonl" "$(basename "$night")" > "$scratch/failure-history.jsonl"
      assets+=("$scratch/failure-history.jsonl")
      if (( status == 0 )) && [[ -f $night/cross-build-stage/manifest.json ]]; then
        "$compiler" build tools/ci/store_checks --frozen --entry local/store_checks@1/main/promote \
          --grant "ReadOnlyDir=$night/cross-build-stage" --dir "$scratch" --grant Stdout --grant Stderr \
          -o target/vopr/promote
        target/vopr/promote last-green-w2
        tar -C "$scratch/last-green-w2" --zstd -cf "$scratch/last-green-w2.tar.zst" .
        assets+=("$scratch/last-green-w2.tar.zst")
      fi
    fi
    gh release upload "$release" --clobber "${assets[@]}"
  fi
  rm -rf -- "$scratch"
  exit "$status"
}

case ${1:-} in
  build|shard|verdict) command=$1; shift; "$command" "$@" ;;
  *) usage ;;
esac
