SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 644e39907c7722a992a51e54f892f4d416a910bd
tarball := hiredis-$(rev).tar.gz
srcdir := hiredis-$(rev)
cache := $(HOME)/.cache/hirsel-bench-peers/redis_resp_wire_parse

.PHONY: peer corpus check measure
peer:
	@( cd "$(root)"; { sha256sum Makefile sources.sha256 peer.c; clang --version | head -n 1; } ) > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256 2>/dev/null; then exit 0; fi
	while read -r hash file; do
	    if ! echo "$$hash  $$file" | sha256sum --status -c - >/dev/null 2>&1; then
	        curl -fsSL --retry 3 --retry-all-errors "https://codeload.github.com/redis/hiredis/tar.gz/$(rev)" -o "$$file"
	        echo "$$hash  $$file" | sha256sum --quiet -c -
	    fi
	    rm -rf "$(srcdir)"
	    tar xzf "$$file"
	done < "$(root)sources.sha256"
	clang -std=c11 -O3 -march=x86-64-v3 -flto -I"$(srcdir)" \
	    "$(root)peer.c" "$(srcdir)/alloc.c" "$(srcdir)/hiredis.c" "$(srcdir)/read.c" \
	    "$(srcdir)/sds.c" "$(srcdir)/net.c" "$(srcdir)/dict.c" "$(srcdir)/async.c" "$(srcdir)/sockcompat.c" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

corpus: peer
	./peer . generate
	sha256sum --quiet -c "$(root)corpus.sha256"

check: corpus hirsel
	./peer . check
	./hirsel check
	cmp peer.wire hirsel.wire
	cmp peer.parsed hirsel.parsed
	cmp peer.fragmented hirsel.fragmented
	cmp peer.negative hirsel.negative
	cmp peer.replies hirsel.replies
	sha256sum peer.wire peer.parsed peer.fragmented peer.replies | awk '{print $$1}' > peer.answers.sha256
	sha256sum hirsel.wire hirsel.parsed hirsel.fragmented hirsel.replies | awk '{print $$1}' > hirsel.answers.sha256
	cmp peer.answers.sha256 hirsel.answers.sha256
	sha256sum --quiet -c "$(root)answers.sha256"

hirsel:
	@true

measure: check
	test -n "$(CPU)"
	mkdir -p results
	for fifo in results/perf.ctl results/perf.ack; do [[ -p $$fifo ]] || mkfifo "$$fifo"; done
	printf 'row\tpair\tengine\tunits\tbytes\tinstructions\tcycles\tbranches\tbranch_misses\tkernel_ns\tcore_running_pct\tatom\n' > results/measurements.tsv
	for row in parse-full parse-fragmented encode-command encode-reply; do
	    for pair in 0 1 2 3 4 5; do
	        for exe in hirsel peer; do
	            file=results/$$row-$$pair-$$exe
	            cmd=(./hirsel "$$row" results); [[ $$exe == peer ]] && cmd=(./peer . "$$row" results)
	            taskset -c "$(CPU)" perf stat -D -1 --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num -o "$$file.csv" -e instructions:u,cycles:u,branches:u,branch-misses:u -- \
	                taskset -c "$(CPU)" "$${cmd[@]}" > "$$file.json"
	            [[ $$pair == 0 ]] && continue
	            units=$$(sed -E 's/.*"units":([0-9]+).*/\1/' "$$file.json")
	            bytes=$$(sed -E 's/.*"bytes":([0-9]+).*/\1/' "$$file.json")
	            ns=$$(sed -E 's/.*"kernel_ns":([0-9]+).*/\1/' "$$file.json")
	            values=(); for event in instructions cycles branches branch-misses; do values+=("$$(awk -F, -v e="cpu_core/$$event/u" '$$3 == e { print $$1 }' "$$file.csv")"); done
	            grep -q '^<not counted>,,cpu_atom/instructions/u,' "$$file.csv"
	            grep -q '^<not counted>,,cpu_atom/cycles/u,' "$$file.csv"
	            grep -q '^<not counted>,,cpu_atom/branches/u,' "$$file.csv"
	            grep -q '^<not counted>,,cpu_atom/branch-misses/u,' "$$file.csv"
	            printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' \
	                "$$row" "$$pair" "$$exe" "$$units" "$$bytes" "$${values[@]}" "$$ns" >> results/measurements.tsv
	        done
	    done
	done
