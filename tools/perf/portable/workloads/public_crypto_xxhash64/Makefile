SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := c87183a77d67f7d37e3d2d1b7eaac5e7c695e4f0
tarball := xxHash-$(rev).tar.gz
srcdir := xxHash-$(rev)

.PHONY: peer corpus check measure
peer:
	@( cd "$(root)"; sha256sum Makefile sources.sha256 peer.c; clang --version | head -n 1 ) > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256 2>/dev/null; then exit 0; fi
	while read -r hash file; do
	    if ! echo "$$hash  $$file" | sha256sum --status -c - >/dev/null 2>&1; then
	        curl -fsSL --retry 3 "https://codeload.github.com/Cyan4973/xxHash/tar.gz/$(rev)" -o "$$file"
	        echo "$$hash  $$file" | sha256sum --quiet -c -
	    fi
	    rm -rf "$(srcdir)"
	    tar xzf "$$file"
	done < "$(root)sources.sha256"
	clang -std=c11 -O3 -march=x86-64-v3 -flto -I"$(srcdir)" "$(root)peer.c" "$(srcdir)/xxhash.c" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

corpus: peer
	if [[ -f "$(root)corpus.sha256" ]] && sha256sum --status -c "$(root)corpus.sha256" 2>/dev/null; then exit 0; fi
	./peer . generate
	if [[ -f "$(root)corpus.sha256" ]]; then sha256sum --quiet -c "$(root)corpus.sha256"; fi

check: corpus hirsel
	./peer . check
	./hirsel check
	for tier in short medium page bulk; do
	    cmp "peer.$$tier.answers" "hirsel.$$tier.answers"
	done
	cmp peer.summary hirsel.summary
	if [[ -f "$(root)answers.sha256" ]]; then sha256sum --quiet -c "$(root)answers.sha256"; fi

rows := xxh64-short xxh64-medium xxh64-page xxh64-bulk twox128 twox256
measure: check
	@test -n "$(CPU)"
	export LC_ALL=C
	mkdir -p results
	for fifo in results/perf.ctl results/perf.ack; do [[ -p $$fifo ]] || mkfifo "$$fifo"; done
	events='instructions cycles branches branch-misses'
	printf 'row\tpair\tengine\tunits\tinstructions\tcycles\tbranches\tbranch_misses\tkernel_ns\tdigest\tcore_running_pct\tatom\n' > results/measurements.tsv
	for op in $(rows); do
	    for pair in 0 1 2 3 4 5; do
	        for exe in hirsel xxhash-c; do
	            cmd=( ./hirsel )
	            if [[ $$exe == xxhash-c ]]; then cmd=( ./peer . ); fi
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
	            IFS=':,}' read -r _ name _ units _ digest _ ns _ < "$$file.json"
	            digest=$${digest//\"/}
	            [[ $$name == "\"$$op\"" && $$ns =~ ^[1-9][0-9]*$$ ]]
	            if [[ $$exe == xxhash-c ]]; then
	                cmp <(cut -d, -f1-3 "results/$$op-$$pair-hirsel.json") <(cut -d, -f1-3 "$$file.json")
	            fi
	            printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' \
	                "$$op" "$$pair" "$$exe" "$$units" "$${values[@]}" "$$ns" "$$digest" >> results/measurements.tsv
	        done
	    done
	done
