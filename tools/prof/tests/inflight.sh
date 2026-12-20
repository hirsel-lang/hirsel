#!/usr/bin/env bash
# Pass the kit root and a directory with alloc.hirsel built as linux-{x86_64,arm64}.
set -euo pipefail
kits=$(realpath "${1:?extracted kits}")
apps=$(realpath "${2:?instrumented Direct workloads}")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
export QEMU_LD_PREFIX=${QEMU_LD_PREFIX:-/usr/aarch64-linux-gnu}
for target in linux-x86_64 linux-arm64; do
    prof=("$kits/$target/libexec/hirsel/prof")
    options=()
    if [[ $target == linux-arm64 ]]; then
        runner=$(command -v qemu-aarch64-static)
        prof=("$runner" "${prof[@]}")
        options=(--no-cpu --runner "$runner")
    fi
    for ending in exit kill; do
        out=$target-$ending.hprof
        coproc CAPTURE {
            exec "${prof[@]}" exec "$apps/$target" --out "$out" --mem --set host.prof.mem_rate=1 \
                --source-root "$apps" --snapshot-ms 300 "${options[@]}"
        }
        supervisor=$CAPTURE_PID
        exec {progress}<&"${CAPTURE[0]}"
        next=1
        before=0
        while read -r line <&"$progress"; do
            if [[ ! -e $out.$next ]]; then continue; fi
            "${prof[@]}" snapshot "$out.$next" >live.json
            pid=$(jq -er .quality.producer_pid live.json)
            name=$(ps -o comm= -p "$pid")
            test "$(ps -o ppid= -p "$pid" | tr -d ' ')" = "$supervisor"
            test "$(ps -o stat= -p "$pid" | cut -c1)" != Z
            kill -0 "$pid"
            test ! -e "$out"
            jq -e --argjson id "$next" --argjson before "$before" '
                .id == $id and .trigger == "periodic" and .at_ns > $before and
                .quality.mem_records > 0 and .quality.mem_records_lost == 0' live.json >/dev/null
            before=$(jq .at_ns live.json)
            echo "$target $ending live pid=$pid id=$next at=$before records=$(jq .quality.mem_records live.json)"
            next=$((next+1))
            if [[ $next == 3 ]]; then
                if [[ $ending == kill ]]; then
                    case "$name" in linux-x86_64|qemu-aarch64-st|linux-arm64) ;; *) exit 1 ;; esac
                    kill -KILL "$pid"
                fi
                break
            fi
        done
        test "$next" = 3
        cat <&"$progress" >/dev/null
        exec {progress}<&-
        status=0
        wait "$supervisor" || status=$?
        if [[ $ending == kill ]]; then test "$status" = 137; else test "$status" = 0; fi
        seq=0
        at=0
        for path in $(printf '%s\n' "$out".* | sort -V) "$out"; do
            seq=$((seq+1))
            "${prof[@]}" snapshot "$path" >snap.json
            jq -e --argjson id "$seq" --argjson prev "$at" '.id == $id and .at_ns > $prev' snap.json >/dev/null
            at=$(jq .at_ns snap.json)
        done
        jq -e '.trigger == "exit" and .quality.mem_unmatched == 0 and .quality.mem_records_lost == 0' snap.json >/dev/null
        echo "$target $ending status=$status final=$seq records=$(jq .quality.mem_records snap.json)"
        if [[ $ending == exit ]]; then
            "${prof[@]}" peak-mem "$out" >peak.json
            jq -e '.quality.live_bytes == 0 and .quality.peak_live_bytes == 525920 and
                .quality.mem_records == 800 and .quality.mem_stacks == 400' peak.json >/dev/null
            grep -Fq '"heap",200,105017600' peak.json
            grep -Fq '"arena",200,6400' peak.json
            grep -Fq '"local/app@1/main/main","main.hirsel",1' peak.json
            for format in folded collapsed; do
                "${prof[@]}" export "$out" --format "$format" --mem --out "$target.$format"
            done
            cmp "$target.folded" "$target.collapsed"
            grep -Fx 'local/app@1/main/main 105024000' "$target.folded"
        fi
        if compgen -G '.prof-*' || compgen -G '.hirsel-*'; then exit 1; fi
    done
done
cmp linux-{x86_64,arm64}.folded
