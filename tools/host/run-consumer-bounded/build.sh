#!/usr/bin/env bash
# Build run-consumer-bounded for one host's /usr/bin/env and print the build's directory.
#
#   build.sh ensure IMAGE SHA256
#
# IMAGE is the host's resolved /usr/bin/env and SHA256 its digest; the worker's exec policy
# pins both. The build lands in HOME/.cache/hirsel-tools/run-consumer-bounded/<key>, keyed by
# these sources and that policy, so `hx` can build here for a build box and copy the
# directory to the same path on the box. HOME is the account's home from passwd, not $HOME
# or $XDG_CACHE_HOME, which callers often point at scratch trees. Building needs a hirsel
# toolchain ($HIRSEL, else HOME/.hirsel/bin/hirsel).
set -euo pipefail

src=$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd -P)
workspace=$(dirname "$src")
home=$(getent passwd "$(id -u)" | cut -d: -f6)
cache=$home/.cache/hirsel-tools/run-consumer-bounded

die() { printf 'run-consumer-bounded: %s\n' "$*" >&2; exit 125; }

[[ $# == 3 && $1 == ensure ]] || die "usage: build.sh ensure IMAGE SHA256"
image=$2 digest=$3
[[ $image == /* && $image != *[\"\\]* ]] || die "bad env image path: $image"
[[ $digest =~ ^[0-9a-f]{64}$ ]] || die "bad sha256: $digest"

policy="exec_v1.Policy(profiles: [
    (\"env\", Profile(image: \"$image\", sha256: \"$digest\", argv0: \"env\", args: [[Lit(\"-i\"), Rest]], env: [], dirs: [(\"root\", \"/\")])),
])
"
key=$(
    {
        cat "$src/run-consumer-bounded" "$src/build.sh" "$src/hirsel.hdata" "$src"/*.hirsel \
            "$workspace/hirsel.hdata" "$workspace/hirsel.lock" "$workspace/cgroup/hirsel.hdata" "$workspace"/cgroup/*.hirsel
        printf '%s' "$policy"
    } | sha256sum | cut -c1-24
)
dir=$cache/$key

if [[ ! -x $dir/worker ]]; then
    hirsel=${HIRSEL:-$home/.hirsel/bin/hirsel}
    [[ -x $hirsel ]] || die "no build in $dir and no hirsel toolchain to make one (set HIRSEL)"
    mkdir -p "$cache"
    exec 9>"$cache/.build.lock"
    flock 9
    if [[ ! -x $dir/worker ]]; then
        tmp=$(mktemp -d "$cache/.build.XXXXXX")
        trap 'rm -rf "$tmp"' EXIT
        printf '%s' "$policy" >"$tmp/exec.hdata"
        common=(--grant Stdout --grant Stderr --grant 'Env=*' --grant ReadOnlyDir=/ --dir /run/user)
        (
            cd "$tmp"
            "$hirsel" build "$src" -o "$tmp/control" "${common[@]}" --grant Random
            "$hirsel" build "$src" -o "$tmp/worker" --entry local/run_consumer_bounded@1/worker/main \
                "${common[@]}" --grant Tasks --grant Clock --grant 'InstalledExec=exec.hdata env'
        ) >&2 || die "building $src failed"
        rm -rf "$tmp/.hirsel-debug" "$tmp"/*.hirsel-debug
        mv -T "$tmp" "$dir"
        trap - EXIT
        # Builds for older sources or env versions; a unit uses its build for at most 300 s.
        find "$cache" -mindepth 1 -maxdepth 1 -type d -name '[0-9a-f]*' -mtime +14 -exec rm -rf {} +
    fi
    exec 9>&-
fi
touch "$dir"
printf '%s\n' "$dir"
