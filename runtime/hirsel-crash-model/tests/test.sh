#!/usr/bin/env bash
set -euo pipefail
tool=$(realpath "${1:?rt-build v3}")
H=${HIRSEL:-$HOME/.hirsel/bin/hirsel}
cd "$(dirname "$0")/../../.."
dest=$(mktemp -d)
trap 'rm -rf -- "$dest"' EXIT
pkg=runtime/hirsel-crash-model
bash "$pkg/build.sh" "$tool" "$dest"
gcc -static -Wall -Wextra -Werror -Icrates/hirsel-core-rt/include -Icore/tools "$pkg/tests/store.c" "$dest/store.o" -o "$dest/store"
test -z "$(nm -u "$dest/store")"
for caller in store runner; do
    gcc -Icrates/hirsel-core-rt/include -c "core/tools/${caller}_crash.c" -o "$dest/$caller-caller.o"
    ld -r "$dest/$caller-caller.o" "$dest/store.o" -o "$dest/$caller-linked.o"
    nm -u "$dest/$caller-linked.o" | awk '/ U hirsel_core_(store_crash_|snapshot_phase)/ {bad=1} END {exit bad}'
done
cd "$dest"
mkdir -p good/fs/nested bad/fs
printf 'acked=1\nfloor=17\nevents=91\n' >good/meta.txt
cp good/meta.txt bad/meta.txt
printf saved >good/fs/nested/file
ln -s ../../good/fs/nested/file bad/fs/link
HIRSEL_W2_DUMP_DIR=capture ./store
test "$(cat capture/fs/data)" = old
grep -qx events=1 capture/meta.txt
"$H" test model --rerun --test-timeout 300 -j2 --backend cranelift --grant Foreign=local/hirsel_crash_model@0/model/Host 2>&1 | tee laws.log
for law in \
    /cut_receipts_exclude_the_intercepted_mutation /rollback /directory_and_file_barriers_are_independent /every_publication_cut \
    /atomic_rename_survives_damage_as_one_event /skipped_create_cannot_be_revived_by_rename \
    /truncate_and_regrow_before_barrier /exclusive_lock_tracks_open_inode_after_replacement \
    /directory_cursor_is_a_sorted_snapshot /enospc_and_eio_are_one_shot_before_mutation \
    /every_sector_subset_and_replay /buffered_seed_vectors /lock_spool_orders_runs_and_refuses_gaps \
    /seeded_fault_replay /durable_range_zero_fills_holes; do
    grep -Fq "pass executed local/hirsel_crash_model@0/model$law " laws.log
done
