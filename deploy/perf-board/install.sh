#!/bin/sh
# Builds hirsel-perf and its exec policy onto a native state root. There is no import and
# no SQLite: a new root starts empty and `hirsel-perf plan --configure` seeds its deployment.
#
#   deploy/perf-board/install.sh HIRSEL DATA SITE BRIEFS SENTINEL
#
# HIRSEL is an exact-revision Hirsel kit binary. DATA holds the ledger, the controller
# checkout, kits and previews; SITE receives the published board; BRIEFS is the checkout that
# receives PERF.md; SENTINEL is the main sentinel's state directory, only read. Every path
# is baked into DATA/bin/hirsel-perf as a directory grant, and DATA/exec.policy pins the
# image of every tool it may start, so a changed git, ssh or Boat refuses the launch. Each
# launch approves that policy with `--hirsel-exec=exec.policy PROFILES` from DATA.
set -eu

[ $# -eq 5 ] || { echo "usage: $0 HIRSEL DATA SITE BRIEFS SENTINEL" >&2; exit 64; }
hirsel=$(realpath "$1")
repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
(umask 077; mkdir -p "$2" "$2/bin")
mkdir -p "$3"
data=$(realpath "$2") site=$(realpath "$3") briefs=$(realpath "$4") sentinel=$(realpath "$5")
for d in "$briefs" "$sentinel"; do
    [ -d "$d" ] || { echo "$0: $d is not a directory" >&2; exit 66; }
done

if [ ! -d "$data/checkout/.git" ]; then
    git clone --quiet "$(git -C "$repo" remote get-url origin)" "$data/checkout"
fi

# core/programs resolves published packages; the size gate needs only these three, so it is
# built from a staged workspace of exactly them.
stage="$data/build/elf-census"
rm -rf "$stage" && mkdir -p "$stage"
for p in bench_stats elf64 elf_census; do cp -R "$repo/core/programs/$p" "$stage/$p"; done
echo 'pkg_v1.Workspace(members: ["bench_stats", "elf64", "elf_census"])' > "$stage/hirsel.hdata"
# A package builds from inside its workspace, against that workspace's lock, into a path inside
# it; the binary is then installed out. HIRSEL_BUILD_FLAGS carries host-local cache flags such
# as --core-product, never grants. elf-census declares its own grants (stdout, stderr, the
# launch directory read-only); hirsel-perf launches it in DATA.
build() { # WORKSPACE PACKAGE OUT [FLAG...]
    ws=$1 pkg=$2 out=$3
    shift 3
    # shellcheck disable=SC2086
    (cd "$ws" && "$hirsel" lock && "$hirsel" build "$pkg" --release ${HIRSEL_BUILD_FLAGS:-} "$@" -o "$pkg.out")
    install -m 0755 "$ws/$pkg.out" "$out"
    rm -f "$ws/$pkg.out"
}
build "$stage" elf_census "$data/bin/elf-census"
stage="$data/build/store-bench"
rm -rf "$stage" && cp -R "$repo/core/tools/store_bench" "$stage"
build "$stage" . "$data/bin/store-stage" --entry local/store_bench@1/main/stage_workspace --dir . --grant Stderr
chmod 0555 "$data/bin/store-stage"

pin() { sha256sum "$(realpath "$1")" | cut -d' ' -f1; }
profile() { # NAME IMAGE FORMS ENV
    printf '    ("%s", Profile(\n        image: "%s",\n        sha256: "%s",\n        argv0: "%s",\n' \
        "$1" "$(realpath "$2")" "$(pin "$2")" "$1"
    printf '        args: %s,\n        env: %s,\n        dirs: [("data", "%s")],\n    )),\n' "$3" "$4" "$data"
}
home="[(\"HOME\", Fixed(\"$HOME\")), (\"PATH\", Fixed(\"/usr/local/bin:/usr/bin:/bin\")), (\"LC_ALL\", Fixed(\"C\"))]"
bus="[(\"XDG_RUNTIME_DIR\", Fixed(\"/run/user/$(id -u)\")), (\"LC_ALL\", Fixed(\"C\"))]"
policy="$data/exec.policy.new"
{
    echo 'exec_v1.Policy(profiles: ['
    profile git "$(command -v git)" \
        '[[Lit("fetch"), Lit("--quiet"), Lit("origin"), Lit("main")], [Lit("rev-list"), Lit("--first-parent"), Lit("--max-count=2000"), Lit("origin/main")], [Lit("rev-parse"), Lit("--verify"), Lit("HEAD")], [Lit("status"), Lit("--porcelain"), Lit("--untracked-files=all"), Lit("--ignored"), Lit("--"), Lit("core/programs/store"), Lit("core/programs/claim_rule"), Lit("core/vendor")]]' "$home"
    profile systemctl "$(command -v systemctl)" \
        '[[Lit("--user"), Lit("is-active"), Any], [Lit("--user"), Lit("is-failed"), Any], [Lit("--user"), Lit("start"), Lit("--no-block"), Any]]' "$bus"
    profile ssh "$(command -v ssh)" '[[Lit("-T"), Rest]]' "$home"
    profile boat "$(command -v boat)" '[[Rest]]' "$home"
    profile tar "$(command -v tar)" '[[Lit("-czf"), Any, Lit("-C"), Any, Lit(".")]]' '[("LC_ALL", Fixed("C"))]'
    profile store-stage "$data/bin/store-stage" '[[Lit("memory"), Any, Any], [Lit("read"), Any, Any]]' '[]'
    profile hirsel "$hirsel" \
        '[[Lit("build"), Any, Lit("--release"), Lit("--libraries"), Any, Lit("-o"), Any], [Lit("build"), Any, Lit("--release"), Lit("--libraries"), Any, Lit("--entry"), Lit("local/app@1/harness/main"), Lit("--set"), Lit("build.root_limit=67108864"), Lit("--grant"), Lit("Stdout"), Lit("-o"), Any],
          [Lit("lock"), Lit("."), Lit("--offline"), Lit("--package-store"), Lit("vendor")],
          [Lit("build"), Lit("store"), Lit("--release"), Lit("--entry"), Lit("store@1/bench/main"), Lit("--backend"), Lit("direct"), Lit("--dir"), Lit("."), Lit("--grant"), Lit("Stdout"), Lit("--grant"), Lit("Clock"), Lit("--grant"), Lit("Random"), Lit("--grant"), Lit("Tasks"), Lit("--set"), Lit("build.root_limit=134217728"), Lit("--frozen"), Lit("--package-store"), Lit("vendor"), Lit("-o"), Lit("hirsel-release")],
          [Lit("build"), Lit("store"), Lit("--release"), Lit("--entry"), Lit("store@1/store/read_bench_main"), Lit("--backend"), Lit("direct"), Lit("--dir"), Lit("."), Lit("--grant"), Lit("Clock"), Lit("--grant"), Lit("Random"), Lit("--grant"), Lit("Tasks"), Lit("--grant"), Lit("Stdout"), Lit("--set"), Lit("build.root_limit=1073741824"), Lit("--set"), Lit("build.workers=1"), Lit("--frozen"), Lit("--package-store"), Lit("vendor"), Lit("-o"), Lit("hirsel-read-release")]]' "$home"
    profile elf-census "$data/bin/elf-census" \
        '[[Lit("census"), Any], [Lit("diff"), Any, Any], [Lit("diff"), Any, Any, Lit("--text-budget-pct"), Lit("2")]]' '[]'
    echo '])'
} > "$policy"
mv "$policy" "$data/exec.policy"

# The tools/perf workspace is staged too, so the operator's checkout is never written. The
# build reads the Exec grant's policy beside it; each launch reads the same bytes from DATA.
stage="$data/build/perf"
rm -rf "$stage" && cp -R "$repo/tools/perf" "$stage" && cp "$data/exec.policy" "$stage/exec.policy"
build "$stage" cli "$data/bin/hirsel-perf" \
    --dir "$data" --dir "$site" --dir "$briefs" --dir "$sentinel" \
    --grant Stdout --grant Stderr --grant Clock --grant Tasks \
    --grant "Exec=exec.policy git,systemctl,ssh,boat,tar,hirsel,elf-census,store-stage"
# The measurement host's SSH entry holds only stdio, so it runs from any user-owned path: copy it
# there (for example /home/alice/.local/bin/hirsel-perf-entry) and name that path as the host's
# remote.entry in deployment.json.
build "$stage" cli "$data/bin/hirsel-perf-entry" --entry local/perf_cli@1/entry/main \
    --grant Stdin --grant Stdout --grant Stderr
echo "installed $data/bin/hirsel-perf and $data/bin/hirsel-perf-entry; hirsel-perf starts with --hirsel-exec=exec.policy PROFILES from $data, as the units in deploy/perf-board do"
