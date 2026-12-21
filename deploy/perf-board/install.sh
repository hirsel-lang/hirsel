#!/bin/sh
# The host handoff to hirsel-perf-install (tools/perf/cli/install.hirsel), which builds hirsel-perf,
# its SSH entry and DATA/exec.policy:
#
#   deploy/perf-board/install.sh HIRSEL DATA SITE BRIEFS SENTINEL
#
# Exec reads its policy when a program is built, so the first policy cannot come from an
# Exec-granted Hirsel program: this pins git, hirsel and chmod into a policy beside a staged
# tools/perf, builds the installer there and passes the real path and SHA-256 of each tool
# hirsel-perf starts.
set -eu
[ $# -eq 5 ] || { echo "usage: $0 HIRSEL DATA SITE BRIEFS SENTINEL" >&2; exit 64; }
for d in "$4" "$5"; do [ -d "$d" ] || { echo "$0: $d is not a directory" >&2; exit 66; }; done
repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
(umask 077; mkdir -p "$2/bin" "$2/build") && mkdir -p "$3"
hirsel=$(realpath "$1") data=$(realpath "$2") site=$(realpath "$3") briefs=$(realpath "$4") sentinel=$(realpath "$5")
stage=$data/build/install
rm -rf "$stage" && cp -R "$repo/tools/perf" "$stage"
pin() { p=$(realpath "$2"); echo "$1 $p $(sha256sum "$p" | cut -d' ' -f1)"; }
pins=$(pin hirsel "$hirsel"; for t in git systemctl ssh boat tar chmod; do pin $t "$(command -v $t)"; done)
echo "$pins" | while read -r t p s; do case $t in git|hirsel|chmod)
    printf '("%s", Profile(image: "%s", sha256: "%s", argv0: "%s", args: [[Rest]], env: [("HOME", Fixed("%s")), ("PATH", Fixed("/usr/local/bin:/usr/bin:/bin")), ("LC_ALL", Fixed("C")), ("HIRSEL_CACHE_DIR", Caller), ("HIRSEL_MAX_JOBS", Caller)], dirs: [("data", "%s"), ("repo", "%s")])),\n' "$t" "$p" "$s" "$t" "$HOME" "$data" "$repo"
esac; done | { echo 'exec_v1.Policy(profiles: ['; cat; echo '])'; } >"$stage/install.policy"
cd "$stage" && "$hirsel" build cli --release --entry local/perf_cli@1/install/main --dir "$data" \
    --grant "ReadOnlyDir=$repo" --grant Args --grant Stdout --grant Stderr --grant Clock --grant Tasks \
    --grant Env=HOME,HIRSEL_CACHE_DIR,HIRSEL_MAX_JOBS,HIRSEL_BUILD_FLAGS --grant "Exec=install.policy git,hirsel,chmod" -o hirsel-perf-install
# shellcheck disable=SC2046
exec ./hirsel-perf-install "--hirsel-exec=install.policy git,hirsel,chmod" "$data" "$site" "$briefs" "$sentinel" "$(id -u)" $(echo "$pins" | grep -v '^chmod ')
