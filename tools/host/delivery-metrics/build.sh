#!/usr/bin/env bash
# Build delivery-metrics for this host's git and sqlite3 and print the build's directory.
#
#   build.sh ensure GIT GIT_SHA256 SQLITE3 SQLITE3_SHA256
#
# The exec policy pins both images by path and digest. The build lands in
# HOME/.cache/hirsel-tools/delivery-metrics/<key>, keyed by these sources, that policy and
# HOME, the account's home from passwd: the program writes receipts beneath
# HOME/.cache/hirsel-scratch, and the build binds that directory. Building needs a hirsel
# toolchain ($HIRSEL, else HOME/.hirsel/bin/hirsel).
set -euo pipefail

src=$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")" && pwd -P)
workspace=$(dirname "$src")
home=$(getent passwd "$(id -u)" | cut -d: -f6)
cache=$home/.cache/hirsel-tools/delivery-metrics
scratch=$home/.cache/hirsel-scratch

die() { printf 'delivery-metrics: %s\n' "$*" >&2; exit 1; }

[[ $# == 5 && $1 == ensure ]] || die "usage: build.sh ensure GIT GIT_SHA256 SQLITE3 SQLITE3_SHA256"
profiles=""
for pair in "git $2 $3" "sqlite3 $4 $5"; do
    read -r name image digest <<<"$pair"
    [[ $image == /* && $image != *[\"\\]* ]] || die "bad $name image path: $image"
    [[ $digest =~ ^[0-9a-f]{64}$ ]] || die "bad $name sha256: $digest"
    profiles+="    (\"$name\", Profile(image: \"$image\", sha256: \"$digest\", argv0: \"$name\", args: [[Rest]], env: [], dirs: [(\"root\", \"/\")])),
"
done
policy="exec_v1.Policy(profiles: [
$profiles])
"
key=$(
    {
        cat "$src/delivery-metrics" "$src/build.sh" "$src/hirsel.hcfg" "$src"/*.hirsel \
            "$workspace/hirsel.hcfg" "$workspace/hirsel.lock" "$workspace/protowire/hirsel.hcfg" "$workspace"/protowire/*.hirsel
        printf '%s\n%s' "$home" "$policy"
    } | sha256sum | cut -c1-24
)
dir=$cache/$key

if [[ ! -x $dir/delivery-metrics ]]; then
    hirsel=${HIRSEL:-$home/.hirsel/bin/hirsel}
    [[ -x $hirsel ]] || die "no build in $dir and no hirsel toolchain to make one (set HIRSEL)"
    mkdir -p "$cache" "$scratch"
    exec 9>"$cache/.build.lock"
    flock 9
    if [[ ! -x $dir/delivery-metrics ]]; then
        tmp=$(mktemp -d "$cache/.build.XXXXXX")
        trap 'rm -rf "$tmp"' EXIT
        printf '%s' "$policy" >"$tmp/exec.hcfg"
        (
            cd "$tmp"
            "$hirsel" build "$src" -o "$tmp/delivery-metrics" --grant Stdout --grant Stderr --grant Clock \
                --grant ReadOnlyDir=/ --dir "$scratch" --grant 'InstalledExec=exec.hcfg git,sqlite3'
        ) >&2 || die "building $src failed"
        rm -rf "$tmp/.hirsel-debug" "$tmp"/*.hirsel-debug
        mv -T "$tmp" "$dir"
        trap - EXIT
        find "$cache" -mindepth 1 -maxdepth 1 -type d -name '[0-9a-f]*' -mtime +14 -exec rm -rf {} +
    fi
    exec 9>&-
fi
touch "$dir"
printf '%s\n' "$dir"
