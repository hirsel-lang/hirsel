SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := be05b13e98b048f0b5a0f5fa8ce514d56db5f822
cache := $(HOME)/.cache/hirsel-bench-peers/ogg_page_crc_demux
flags := -std=c11 -O3 -DNDEBUG -march=x86-64-v3 -flto

.PHONY: peer check measure
peer:
	@( cd "$(root)"; sha256sum Makefile sources.sha256 corpus.c peer.c; clang --version | head -n 1 ) > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	read -r hash file < "$(root)sources.sha256"
	if ! echo "$$hash  $$file" | sha256sum --status -c - 2> /dev/null; then
	    if [[ -f "$(cache)/$$file" ]] && echo "$$hash  $(cache)/$$file" | sha256sum --status -c - 2> /dev/null; then
	        cp "$(cache)/$$file" "$$file"
	    else
	        curl -fsSL --retry 3 "https://codeload.github.com/xiph/ogg/tar.gz/$(rev)" -o "$$file"
	    fi
	    echo "$$hash  $$file" | sha256sum --quiet -c -
	fi
	rm -rf "ogg-$(rev)"
	tar xzf "$$file"
	cat > "ogg-$(rev)/include/ogg/config_types.h" <<'EOF'
	#ifndef __CONFIG_TYPES_H__
	#define __CONFIG_TYPES_H__
	#include <stdint.h>
	typedef int16_t ogg_int16_t;
	typedef uint16_t ogg_uint16_t;
	typedef int32_t ogg_int32_t;
	typedef uint32_t ogg_uint32_t;
	typedef int64_t ogg_int64_t;
	typedef uint64_t ogg_uint64_t;
	#endif
	EOF
	clang -std=c11 -O3 -Wall -Wextra -Werror "$(root)corpus.c" -o corpus
	clang $(flags) -Wall -Wextra -Werror -I"ogg-$(rev)/include" -I"ogg-$(rev)/src" \
	    "$(root)peer.c" "ogg-$(rev)/src/framing.c" -o peer
	sha256sum corpus peer > peer.sha256
	mv peer.key peer.done

check: peer hirsel
	./corpus > corpus.txt
	./peer . verify
	./hirsel verify
	cmp peer.verdicts hirsel.verdicts
	sha256sum --quiet -c "$(root)corpus.sha256"

# Each pair runs Hirsel then libogg on even pairs and libogg then Hirsel on odd pairs (ABAB). Pair 0 warms up.
measure: check
	@test -n "$(CPU)"
	export LC_ALL=C
	mkdir -p results
	for fifo in results/perf.ctl results/perf.ack; do [[ -p $$fifo ]] || mkfifo "$$fifo"; done
	events='instructions cycles branches branch-misses'
	printf 'row\tpair\tengine\tpages\tbytes\tinstructions\tcycles\tbranches\tbranch_misses\tkernel_ns\tdigest\tcore_running_pct\tatom\n' > results/measurements.tsv
	for op in scan demux-small demux-large mux; do
	    for pair in {0..5}; do
	        if (( pair % 2 == 0 )); then order=( hirsel libogg ); else order=( libogg hirsel ); fi
	        for exe in "$${order[@]}"; do
	            cmd=( ./hirsel )
	            if [[ $$exe == libogg ]]; then cmd=( ./peer . ); fi
	            file=results/$$op-$$pair-$$exe
	            taskset -c "$$(cat /sys/devices/cpu_core/cpus)" perf stat -D -1 \
	                --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e instructions:u,cycles:u,branches:u,branch-misses:u \
	                -- taskset -c $(CPU) "$${cmd[@]}" "$$op" results > "$$file.json"
	            values=()
	            for event in $$events; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	                values+=( "$$(awk -F, -v e="cpu_core/$$event/u" '$$3 == e { print $$1 }' "$$file.csv")" )
	            done
	            IFS=':,}' read -r _ name _ pages _ bytes _ digest _ ns _ < "$$file.json"
	            [[ $$name == "\"$$op\"" && $$ns =~ ^[1-9][0-9]*$$ ]]
	            digest=$${digest//\"/}
	            grep -Eq "\"/pages\": $$pages,$$" "$(root)workload.json"
	            grep -Eq "\"/bytes\": $$bytes,$$" "$(root)workload.json"
	            grep -Eq "\"/digest\": \"$$digest\"$$" "$(root)workload.json"
	            printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' \
	                "$$op" "$$pair" "$$exe" "$$pages" "$$bytes" "$${values[@]}" "$$ns" "$$digest" >> results/measurements.tsv
	        done
	    done
	done
