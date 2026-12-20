#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
here=$(cd "$(dirname "$0")" && pwd -P)
helper=$(realpath "$1")
consumer=$(realpath "$2")
compiler=$3
checker=$4
work=$(realpath -m "$5")
shift 5
retain=("$@" "$helper")
client=("$@" "$consumer")
mkdir "$work"
cd "$work"
mkdir db other empty small cwd

expect() {
    local expected=$1 case_name=$2 status=0
    shift 2
    (cd cwd && "$@") >answer 2>diagnostic || status=$?
    printf '%s exit=%d bytes=%d ' "$case_name" "$status" "$(stat -c%s answer)"
    cat diagnostic
    echo
    [[ $status == "$expected" && ( $expected == 0 || ! -s answer ) ]]
    if [[ $expected == 65 && $case_name != bad-hold ]]; then grep -q '^CAC-2: ' diagnostic; fi
}
hold() {
    expect 0 "$@"
    [[ $(stat -c%s answer) == 24 && ! -s diagnostic ]]
    cp answer "$1"
}
version() {
    od -An -tu8 -j16 -N8 "$1" | tr -d ' '
}
"${client[@]}" recipe 8<empty >fixture
mv fixture recipe
frame=$(sed -n '/^fn publication_library_retains_only_expanded_content(/,/^}/s/^ *b"\(.*\)"$/\1/p' \
    "$here/../../../compiler/hirsel-code-admission/tests/publication.hirsel" | head -1)
printf '%b' "$frame" >library
[[ $(stat -c%s library) == 206 ]]
root=$(xxd -p -s10 -l32 -c32 recipe)
library_root=$(xxd -p -s10 -l32 -c32 library)
limits=(16777216 65536 67108864 67108864 65536 262144 256)
args=("$compiler" "$checker" 3 "$root" 268435456 1 "${limits[@]}")
lib=("$compiler" "$checker" 6 "$library_root" 268435456 1 "${limits[@]}")
head -c -1 recipe >truncated
cp recipe extra
printf x >>extra
cp recipe corrupt
printf '\xff' | dd of=corrupt bs=1 seek=90 conv=notrunc status=none
expect 103 absent-dir-before-usage "${retain[@]}" --help 8<&- </dev/null
expect 103 absent-dir-before-frame "${retain[@]}" "${args[@]}" 8<&- <truncated
expect 103 regular-file-before-frame "${retain[@]}" "${args[@]}" 8<recipe <truncated
expect 64 usage "${retain[@]}" --help 8<empty </dev/null
grep -qx 'invalid Store retain launch arguments' diagnostic
expect 64 invalid-utf8 "${retain[@]}" $'\xff' 8<empty </dev/null
for i in 0 1 2 3 4 5 6 7 8 9 10 11 12; do
    bad=("${args[@]}")
    bad[i]=18446744073709551616
    expect 64 "operand-$i" "${retain[@]}" "${bad[@]}" 8<empty <recipe
done
for i in 0 1 3; do
    bad=("${args[@]}")
    bad[i]=$library_root
    expect 65 "identity-$i" "${retain[@]}" "${bad[@]}" 8<empty <recipe
done
for source in truncated extra corrupt library /dev/null; do
    expect 65 "frame-$source" "${retain[@]}" "${args[@]}" 8<empty <"$source"
done
for i in 2 6 7 8 9 10 12; do
    bad=("${args[@]}")
    bad[i]=0
    expect 65 "kind-or-limit-$i" "${retain[@]}" "${bad[@]}" 8<empty <recipe
done
"${client[@]}" chain 8<empty >linked
chain=("${args[@]}")
chain[3]=$(xxd -p -s10 -l32 -c32 linked)
chain[11]=0
expect 65 edge-limit "${retain[@]}" "${chain[@]}" 8<empty <linked
grep -q "Limit(Edges," diagnostic
"${client[@]}" prepared "$library_root" 8<empty >unregistered
bad=("${args[@]}")
bad[3]=$(xxd -p -s10 -l32 -c32 unregistered)
expect 65 unregistered-digest "${retain[@]}" "${bad[@]}" 8<empty <unregistered
grep -q "Binding(prepared library digest)" diagnostic
[[ -z $(ls -A empty) ]]
mkdir sealed
printf 'external file' >outside
ln -s ../outside sealed/LOCK
expect 1 confined-lock "${retain[@]}" "${args[@]}" 8<sealed <recipe
[[ $(cat outside) == 'external file' && -L sealed/LOCK ]]
expect 103 absent-dir "${retain[@]}" "${args[@]}" 8<&- <recipe
expect 103 regular-file "${retain[@]}" "${args[@]}" 8<recipe <recipe
[[ -z $(ls -A empty) && -z $(ls -A cwd) ]]
bad=("${args[@]}")
bad[4]=1
expect 1 room "${retain[@]}" "${bad[@]}" 8<small <recipe
bad=("${args[@]}")
bad[5]=0
expect 1 absent-store "${retain[@]}" "${bad[@]}" 8<empty <recipe
hold first "${retain[@]}" "${args[@]}" 8<db <recipe
[[ $(version first) == 1 ]]
cp -R db damaged
printf broken >damaged/MANIFEST.a
printf broken >damaged/MANIFEST.b
expect 1 corrupt-manifest "${retain[@]}" "${args[@]}" 8<damaged <recipe
(
    flock -n 9
    expect 75 writer-lease "${retain[@]}" "${args[@]}" 8<db 9<&- <recipe
) 9<db/LOCK
bad[2]=+3
bad[11]=0
hold second "${retain[@]}" "${bad[@]}" 8<db <recipe
cmp -n16 first second
[[ $(version second) == 2 ]]
hold foreign "${retain[@]}" "${args[@]}" 8<other <recipe
expect 66 foreign-store "${client[@]}" release 8<db <foreign
expect 65 bad-hold "${client[@]}" export 8<db <truncated
expect 0 release-first "${client[@]}" release 8<db <first
expect 66 released "${client[@]}" export 8<db <first
expect 66 double-release "${client[@]}" release 8<db <first
expect 0 shared-member "${client[@]}" export 8<db <second
cmp recipe answer
expect 0 release-second "${client[@]}" release 8<db <second
expect 0 collected "${client[@]}" collected 8<db <second
expect 66 last-released "${client[@]}" export 8<db <second
hold expanded "${retain[@]}" "${lib[@]}" 8<db <library
expect 0 canonical "${client[@]}" export 8<db <expanded
cmp -n42 library answer
[[ $(od -An -tu1 -j42 -N1 answer) -eq 1 ]]
cp answer canonical
hold repinned "${retain[@]}" "${lib[@]}" 8<db <canonical
expect 0 reexport "${client[@]}" export 8<db <repinned
cmp canonical answer
for pin in expanded repinned; do
    expect 0 "release-$pin" "${client[@]}" release 8<db <"$pin"
done
expect 0 library-collected "${client[@]}" collected 8<db <repinned
status=0
"${retain[@]}" "${args[@]}" 8<other <recipe >/dev/full || status=$?
echo "lost-ack exit=$status"
[[ $status == 74 ]]
hold retry "${retain[@]}" "${args[@]}" 8<other <recipe
[[ $(version retry) == 3 ]]
cp retry lost
printf '\002' | dd of=lost bs=1 seek=16 conv=notrunc status=none
expect 0 durable-after-lost-ack "${client[@]}" export 8<other <lost
cmp recipe answer
for pin in foreign lost retry; do
    expect 0 "release-$pin" "${client[@]}" release 8<other <"$pin"
done
expect 0 retry-collected "${client[@]}" collected 8<other <retry
echo PASS
