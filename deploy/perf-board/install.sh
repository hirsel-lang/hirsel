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
mkdir -p -m 0700 "$2" "$2/bin"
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
echo 'pkg_v1.Workspace(members: ["bench_stats", "elf64", "elf_census"])' > "$stage/hirsel.hcfg"
# HIRSEL_BUILD_FLAGS carries host-local cache flags such as --core-product, never grants.
# shellcheck disable=SC2086
# Its grants (stdout, stderr, the launch directory read-only) are declared by the package;
# hirsel-perf launches it in DATA.
"$hirsel" build "$stage/elf_census" --release ${HIRSEL_BUILD_FLAGS:-} -o "$data/bin/elf-census"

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
        '[[Lit("fetch"), Lit("--quiet"), Lit("origin"), Lit("main")], [Lit("rev-list"), Lit("--first-parent"), Lit("--max-count=2000"), Lit("origin/main")]]' "$home"
    profile systemctl "$(command -v systemctl)" \
        '[[Lit("--user"), Lit("is-active"), Any], [Lit("--user"), Lit("is-failed"), Any], [Lit("--user"), Lit("start"), Lit("--no-block"), Any]]' "$bus"
    profile ssh "$(command -v ssh)" '[[Lit("-T"), Rest]]' "$home"
    profile boat "$(command -v boat)" '[[Rest]]' "$home"
    profile tar "$(command -v tar)" '[[Lit("-czf"), Any, Lit("-C"), Any, Lit(".")]]' '[("LC_ALL", Fixed("C"))]'
    profile hirsel "$hirsel" '[[Lit("build"), Any, Lit("--release"), Lit("-o"), Any]]' "$home"
    profile elf-census "$data/bin/elf-census" \
        '[[Lit("census"), Any], [Lit("diff"), Any, Any], [Lit("diff"), Any, Any, Lit("--text-budget-pct"), Lit("2")]]' '[]'
    echo '])'
} > "$policy"
mv "$policy" "$data/exec.policy"

cd "$data"
# shellcheck disable=SC2086
"$hirsel" build "$repo/tools/perf/cli" --release ${HIRSEL_BUILD_FLAGS:-} \
    --dir "$data" --dir "$site" --dir "$briefs" --dir "$sentinel" \
    --grant Stdin --grant Stdout --grant Stderr --grant Clock --grant Tasks \
    --grant "Exec=exec.policy git,systemctl,ssh,boat,tar,hirsel,elf-census" \
    -o "$data/bin/hirsel-perf"
echo "installed $data/bin/hirsel-perf; it starts with --hirsel-exec=exec.policy PROFILES from $data, as the units in deploy/perf-board do"
