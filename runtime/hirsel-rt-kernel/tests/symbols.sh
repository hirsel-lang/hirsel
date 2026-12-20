#!/usr/bin/env bash
# TSV inventory of the native ABI at this checkout. Run at repository root.
set -euo pipefail
export LC_ALL=C
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
registry=$scratch/registry
defs=$scratch/definitions
imports=$scratch/imports
direct=$scratch/direct
exports=$scratch/exports
rg --no-filename -N -o '\bhirsel_core_\w+' crates/hirsel-core-ids/src/native_import.rs | sort -u > "$registry"
rg --no-filename -N -o 'fn hirsel_core_\w+|static (mut )?hirsel_core_\w+|export_name = "hirsel_core_\w+"' \
    crates/{hirsel-rt-kernel,hirsel-core-rt}/src | grep -o 'hirsel_core_\w*' |
    grep -Ev '^hirsel_core_(capability_handle|capability_provider|data_decode|host_clock|media_drop|socket_drop)$' |
    sort -u > "$defs"
sed -n '/^fn task_adapters(/,/^}/p; /^fn task_alloc_imports(/,/^}/p; /list.push(mut names, "/p' \
    compiler/hirsel-compiler/native_tasks.hirsel | grep -o '"[a-z_]*"' | tr -d '"' | sed 's/^/hirsel_core_/' | sort -u > "$direct"
{
    cat "$registry" "$direct"
    rg -No --no-filename '"hirsel_core_\w+"' crates/{hirsel-llvm,hirsel-cranelift,hirsel-core-driver}/src \
        compiler/{hirsel-compiler,hirsel-packed-place} -g '!**/tests/**'
    rg -No --no-filename '"hirsel_core_\w+"' crates/hirsel-core-layout/src/{abi_layout,source_positions}.rs
} | tr -d '"' | grep -Ev '^hirsel_core_(site_|contained_call_v|slab_symbols)$' | sort -u > "$imports"
k=runtime/hirsel-rt-kernel
nm -g --defined-only "${1:?unified Linux x86-64 archive}" |
    awk '$3 ~ /^hirsel_core_/ {print $3}' | sort > "$exports"
decls() {
    sed -nE 's/^pub (fn|const) (hirsel_core_[a-z0-9_]+)[(:].*/\2/p' "$@" | sort
}
decls "$k"/{bare,scheduled,host}/*.hirsel "$k"/platform/x86_64.hirsel > "$scratch/1"
decls runtime/hirsel-core-rt/bare/*.hirsel > "$scratch/2"
sort "$scratch/1" "$scratch/2" > "$scratch/internal"
comm -23 "$exports" "$scratch/internal" > "$scratch/3"
uniq -d "$exports" > "$scratch/duplicates"
if test -s "$scratch/duplicates"; then cat "$scratch/duplicates" >&2; exit 1; fi
sort -u "$imports" "$defs" "$exports" > "$scratch/union"
awk '
FILENAME == ARGV[1] { reg[$1]=1; nr++; next }
FILENAME == ARGV[2] { ref[$1]=1; next }
FILENAME == ARGV[3] { def[$1]=1; next }
FILENAME == ARGV[4] { has[$1]=1; nh++; next }
FILENAME == ARGV[5] { task[$1]=1; nt++; next }
FILENAME == ARGV[6] { owner[$1]="kernel"; next }
FILENAME == ARGV[7] { owner[$1]="core-rt"; next }
FILENAME == ARGV[8] { owner[$1]="unified"; next }
BEGIN { OFS="\t"; print "symbol","category","source","reference","direct_task","archive","owner" }
{
    name=$1
    sub(/^hirsel_core_/, "", name)
    group="boundary"
    if (def[$1]) group="kernel"
    if (name ~ /^(admit_lent|alloc|arc_|block_payer|build_stream|clone_locator|compare_|context_|copy_work|count_|counted_|ct_|drop_|fill_work|finish_builder|frame_admit|frame_refund|free|freeze_|grow_|locator_|map_|null_walk|promote_|region_|release$|release_static|release_buffer|seal_builder|seq_|sequence_|share$|share_static_|static_|text_|try_unwrap|writer_|zero_)/) group="support"
    if (name ~ /^(call_|entry_sim_|front_|ingress_|launch_|lifecycle_|os_|port_|process_|provide_(dir|exec|net|process|stdout|stderr)|seat_|startup_|udp_)/) group="boundary"
    print $1,group,(def[$1]?"kernel+core-rt":"external"),(reg[$1]?"registry":ref[$1]?"codegen":"other"),(task[$1]?"yes":"-"),(has[$1]?"defined":"missing"),(has[$1]?owner[$1]:"-")
    if (ref[$1]) { count[group]++; covered[group]+=has[$1]; n++; hit+=has[$1] }
    if (def[$1] && ref[$1]) { owned++; complete+=has[$1] }
    missing+=def[$1] && !has[$1]
    matchreg+=reg[$1] && has[$1]
    matchdef+=def[$1] && has[$1]
    matchtask+=task[$1] && has[$1]
}
END {
    for(g in count) print g,covered[g],count[g] > "/dev/stderr"
    print "archive",nh,"registry",matchreg,nr,"direct task",matchtask,nt,"codegen including registry",hit,n,"owned references",complete,owned,"owned definitions",matchdef,matchdef+missing > "/dev/stderr"
    if (missing) exit 1
}' "$registry" "$imports" "$defs" "$exports" "$direct" "$scratch/1" "$scratch/2" "$scratch/3" "$scratch/union"
