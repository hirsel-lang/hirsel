SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/std_http_date_codec
rev := 6b44e51cc14940487fca0a12b86efab6ff082f88
source_sha256 := 60dabcf256b51c43c817138ad277f4e7384a71127dad7d208c1041afa9ee753a
opt := -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3
export PATH := $(HOME)/.cargo/bin:$(PATH)
rows := parse-imf parse-mixed format-imf
hirsel_bin ?= ./hirsel

.PHONY: peer corpus check measure
peer: $(root)peer.rs $(root)Makefile $(root)sources.sha256
	@if [[ "$(CURDIR)" != "$(cache)" ]]; then
	    mkdir -p "$(cache)"
	    $(MAKE) -C "$(cache)" -f "$(root)Makefile" peer
	    cp "$(cache)/peer" .
	    exit 0
	fi
	{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)sources.sha256"; sha256sum < "$(root)peer.rs"; rustc -Vv; } > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	if ! sha256sum --status -c "$(root)sources.sha256" >/dev/null 2>&1; then
	    curl -fsSL --retry 3 --retry-all-errors "https://codeload.github.com/pyfisch/httpdate/tar.gz/$(rev)" -o "httpdate-$(rev).tar.gz"
	    sha256sum --quiet -c "$(root)sources.sha256"
	fi
	rm -rf "httpdate-$(rev)" build && mkdir -p build
	tar -xzf "httpdate-$(rev).tar.gz"
	rustc --edition 2021 $(opt) -C embed-bitcode=yes --crate-name httpdate --crate-type rlib --cap-lints allow \
	    "httpdate-$(rev)/src/lib.rs" -o build/libhttpdate.rlib
	rustc --edition 2021 $(opt) -C lto=fat -L dependency=build \
	    --extern httpdate=build/libhttpdate.rlib "$(root)peer.rs" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

corpus: peer
	./peer . generate
	sha256sum --quiet -c "$(root)corpus.sha256"

check: corpus hirsel
	./peer . check
	sha256sum --quiet -c "$(root)answers.sha256"
	$(hirsel_bin) check
	for f in parse-imf parse-mixed parse-rfc850 parse-asctime format-imf invalid.status; do cmp "peer.$$f" "hirsel.$$f"; done

measure: check
	@export LC_ALL=C
	test -n "$(CPU)"
	mkdir -p results
	printf 'row\tpair\torder\tengine\tunits\tinstructions\tcycles\tbranches\tbranch_misses\tkernel_ns\tcore_running_pct\tatom\n' > results/measurements.tsv
	for op in $(rows); do
	    for pair in 1 2 3 4 5 6; do
	        if (( pair % 2 == 1 )); then engines=(hirsel httpdate); else engines=(httpdate hirsel); fi
	        for i in 0 1; do
	            exe=$${engines[$$i]}; file=results/$$op-$$pair-$$exe
	            rm -f results/perf.ctl results/perf.ack; mkfifo results/perf.ctl results/perf.ack
	            cmd=($(hirsel_bin)); if [[ $$exe == httpdate ]]; then cmd=(./peer .); fi
	            taskset -c "$(CPU)" perf stat -D -1 --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e instructions:u,cycles:u,branches:u,branch-misses:u \
	                -- taskset -c "$(CPU)" "$${cmd[@]}" "$$op" results > "$$file.json"
	            rm -f results/perf.ctl results/perf.ack
	            cut -d, -f1-3 "$$file.json" > "results/$$exe.check"
	            if (( i == 1 )); then cmp results/hirsel.check results/httpdate.check; fi
	            units=$$(sed -E 's/.*"units":([0-9]+),.*/\1/' "$$file.json"); ns=$$(sed -E 's/.*"kernel_ns":([0-9]+)\}/\1/' "$$file.json")
	            counts=(); for event in instructions cycles branches branch-misses; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	                counts+=("$$(grep ",,cpu_core/$$event/u," "$$file.csv" | cut -d, -f1)")
	            done
	            printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' \
	                "$$op" "$$pair" "$$i" "$$exe" "$$units" "$${counts[0]}" "$${counts[1]}" "$${counts[2]}" "$${counts[3]}" "$$ns" >> results/measurements.tsv
	        done
	    done
	done
