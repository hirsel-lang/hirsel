SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 9a179612d1a534ccd33546b9b21b44cc4ab3dfa6
opt := -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
export PATH := $(HOME)/.cargo/bin:$(PATH)
rows := byte_fwd byte_rev find_prose find_pathological find_short hits_iter

.PHONY: peer corpus check measure
peer:
	@( cd "$(root)"; sha256sum Makefile sources.sha256 peer.rs; rustc -Vv ) > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	while read -r hash file; do
	    url=https://codeload.github.com/BurntSushi/memchr/tar.gz/$(rev)
	    if ! echo "$$hash  $$file" | sha256sum --status -c - >/dev/null 2>&1; then
	        curl -fsSL --retry 3 --retry-all-errors "$$url" -o "$$file"
	        echo "$$hash  $$file" | sha256sum --quiet -c -
	    fi
	    rm -rf "memchr-$(rev)"
	    tar xzf "$$file"
	done < "$(root)sources.sha256"
	rustc --edition 2021 -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3 \
	    -C embed-bitcode=yes --cap-lints allow --crate-type rlib --crate-name memchr \
	    --cfg 'feature="std"' --cfg 'feature="alloc"' "memchr-$(rev)/src/lib.rs" -o libmemchr.rlib
	rustc --edition 2021 $(opt) -L dependency=. --extern memchr=libmemchr.rlib \
	    "$(root)peer.rs" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

corpus: peer
	@./peer . generate
	sha256sum --quiet -c "$(root)corpus.sha256"

check: corpus hirsel
	@./peer . check
	sha256sum --quiet -c "$(root)answers.sha256"
	./hirsel check
	for set in prose pathological short edge; do
	    cmp "peer.$$set.offsets" "hirsel.$$set.offsets"
	done

# Paired P-core ABAB runs (alternating order per pair). Pair 0 warms up; pairs 1..6 recorded.
measure: check
	@export LC_ALL=C
	test -n "$(CPU)"
	mkdir -p results
	for f in results/perf.ctl results/perf.ack; do [[ -p $$f ]] || mkfifo "$$f"; done
	printf 'op\tpair\torder\tengine\tunits\tmatches\tns\tinstructions\tcycles\tbranches\tbranch_misses\tcore_running_pct\tatom\n' > results/measurements.tsv
	for op in $(rows); do
	    for pair in 0 1 2 3 4 5 6; do
	        if (( pair % 2 == 0 )); then
	            seq=(hirsel memchr)
	        else
	            seq=(memchr hirsel)
	        fi
	        for i in 0 1; do
	            exe=$${seq[$$i]}
	            cmd=( ./hirsel )
	            if [[ $$exe == memchr ]]; then cmd=( ./peer . ); fi
	            file=results/$$op-$$pair-$$exe
	            taskset -c "$$(< /sys/devices/cpu_core/cpus)" perf stat -D -1 \
	                --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e instructions:u,cycles:u,branches:u,branch-misses:u \
	                -- taskset -c "$(CPU)" "$${cmd[@]}" "$$op" results > "$$file.json"
	            cut -d, -f1-4 "$$file.json" > "results/$$exe.check"
	            if (( i == 1 )); then
	                cmp results/hirsel.check results/memchr.check
	            fi
	            counts=()
	            for event in instructions cycles branches branch-misses; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	                counts+=("$$(awk -F, -v e="cpu_core/$$event/u" '$$3 == e { print $$1 }' "$$file.csv")")
	            done
	            units=$$(sed -E 's/.*"units":([0-9]+),.*/\1/' "$$file.json")
	            matches=$$(sed -E 's/.*"matches":([0-9]+),.*/\1/' "$$file.json")
	            ns=$$(sed -E 's/.*"kernel_ns":([0-9]+)\}/\1/' "$$file.json")
	            if (( pair > 0 )); then
	                printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' \
	                    "$$op" "$$pair" "$$i" "$$exe" "$$units" "$$matches" "$$ns" "$${counts[@]}" >> results/measurements.tsv
	            fi
	        done
	    done
	done
