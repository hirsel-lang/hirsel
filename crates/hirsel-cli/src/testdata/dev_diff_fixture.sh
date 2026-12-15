#!/bin/sh
# The diff laws' fixture: the Place source at release 0 with two Transact
# entries registered. The dev fixture cache seeds this same source.
set -eu
testdata="$1"; place="$2"
anchor='    granted(mut target_registry, code.describe(dev_fixture_run), 131072u64, DEFAULT_STEPS)'
grep -qxF "$anchor" "$place"
awk -v anchor="$anchor" '$0 == anchor {
    print "    transact_unrecovered(mut target_registry, code.describe(dev_fixture_put_row), 65536u64, DEFAULT_STEPS)?"
    print "    transact_unrecovered(mut target_registry, code.describe(dev_fixture_swap_rows), 65536u64, DEFAULT_STEPS)?"
} { print }' "$place" > "$place.new"
cat "$testdata/dev_diff_entries.hirsel" >> "$place.new"
mv "$place.new" "$place"
