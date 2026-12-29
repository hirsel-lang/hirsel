SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/std_list_closure_pipeline
rev := ec8cc6696eaf22977547f38942f46098715de6ff
opt := -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3
export PATH := $(HOME)/.cargo/bin:$(PATH)
rows := projection compact skew queries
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
	    curl -fsSL --retry 3 --retry-all-errors \
	        "https://codeload.github.com/rust-itertools/itertools/tar.gz/$(rev)" -o itertools.tar.gz
	    curl -fsSL --retry 3 --retry-all-errors \
	        https://crates.io/api/v1/crates/either/1.15.0/download -o either.crate
	    sha256sum --quiet -c "$(root)sources.sha256"
	fi
	rm -rf build && mkdir -p build/either build/itertools
	tar -xzf either.crate -C build/either --strip-components=1
	tar -xzf itertools.tar.gz -C build/itertools --strip-components=1
	rustc --edition 2018 $(opt) -C embed-bitcode=yes --cap-lints allow --crate-type rlib \
	    --crate-name either \
	    build/either/src/lib.rs -o build/libeither.rlib
	rustc --edition 2018 $(opt) -C embed-bitcode=yes --cap-lints allow --crate-type rlib \
	    --crate-name itertools \
	    -L dependency=build --extern either=build/libeither.rlib \
	    --cfg 'feature="use_alloc"' --cfg 'feature="use_std"' \
	    build/itertools/src/lib.rs -o build/libitertools.rlib
	rustc --edition 2018 $(opt) -C lto=fat -L dependency=build \
	    --extern itertools=build/libitertools.rlib --extern either=build/libeither.rlib \
	    "$(root)peer.rs" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

corpus: peer
	@if ! sha256sum --status -c "$(root)corpus.sha256" >/dev/null 2>&1; then
	    ./peer . generate
	    if [[ ! -s "$(root)corpus.sha256" ]]; then
	        sha256sum records.bin queries.bin skew.bin boundary.bin > "$(root)corpus.sha256"
	    fi
	fi
	sha256sum --quiet -c "$(root)corpus.sha256"

check: corpus
	./peer . check
	$(hirsel_bin) check
	for f in pipeline queries skew boundary; do cmp "peer.$$f" "hirsel.$$f"; done
	sha256sum --quiet -c "$(root)answers.sha256"

measure: check
	@export LC_ALL=C
	test -n "$(CPU)"
	mkdir -p results
	trap 'rm -f results/perf.ctl results/perf.ack' EXIT
	printf 'row\tpair\torder\tengine\tunits\tinstructions\tcycles\tbranch_misses\tkernel_ns\tcore_running_pct\tatom\n' > results/measurements.tsv
	for op in $(rows); do
	    for pair in 1 2 3 4 5 6; do
	        if (( pair % 2 == 1 )); then engines=(hirsel itertools); else engines=(itertools hirsel); fi
	        for i in 0 1; do
	            exe=$${engines[$$i]}; file=results/$$op-$$pair-$$exe
	            rm -f results/perf.ctl results/perf.ack; mkfifo results/perf.ctl results/perf.ack
	            cmd=($(hirsel_bin)); if [[ $$exe == itertools ]]; then cmd=(./peer .); fi
	            taskset -c "$(CPU)" perf stat -D -1 --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e instructions:u,cycles:u,branch-misses:u -- taskset -c "$(CPU)" \
	                "$${cmd[@]}" "$$op" results > "$$file.json"
	            rm -f results/perf.ctl results/perf.ack
	            cut -d, -f1-3 "$$file.json" > "results/$$exe.check"
	            if (( i == 1 )); then cmp results/hirsel.check results/itertools.check; fi
	            units=$$(sed -E 's/.*"units":([0-9]+),.*/\1/' "$$file.json"); ns=$$(sed -E 's/.*"kernel_ns":([0-9]+)\}/\1/' "$$file.json")
	            counts=(); for event in instructions cycles branch-misses; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	                counts+=("$$(grep ",,cpu_core/$$event/u," "$$file.csv" | cut -d, -f1)")
	            done
	            printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t100.00\t<not counted>\n' \
	                "$$op" "$$pair" "$$i" "$$exe" "$$units" "$${counts[0]}" "$${counts[1]}" "$${counts[2]}" "$$ns" >> results/measurements.tsv
	        done
	    done
	done
