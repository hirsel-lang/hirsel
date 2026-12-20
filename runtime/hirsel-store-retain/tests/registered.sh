#!/usr/bin/env bash
set -euo pipefail
helper=$(realpath "$1")
consumer=$(realpath "$2")
compiler=$3
checker=$4
record=$5
mkdir "$6"
cd "$6"
mkdir db
"$consumer" prepared "$record" 8<db >frame
root=$(xxd -p -s10 -l32 -c32 frame)
for budget in 1048576 536870912; do
    status=0
    "$helper" "$compiler" "$checker" 3 "$root" 268435456 1 \
        16777216 65536 67108864 "$budget" 65536 262144 256 8<db <frame >answer 2>diagnostic || status=$?
    cat diagnostic
    [[ $status == 65 && ! -s answer && -z $(ls -A db) ]]
    if [[ $budget == 1048576 ]]; then
        grep -q '^CAC-2: Limit(DecodeBytes,' diagnostic
    else
        grep -qx 'CAC-2: Binding(unused prepared library)' diagnostic
    fi
done
echo PASS
