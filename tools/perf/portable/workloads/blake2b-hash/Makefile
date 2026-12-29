SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/blake2b-hash
export PATH := $(HOME)/.cargo/bin:$(PATH)

.PHONY: peer check measure
peer:
	@mkdir -p "$(cache)"
	RUSTFLAGS="-C target-cpu=x86-64-v3" \
	    cargo build --manifest-path "$(root)peer/Cargo.toml" --release --offline --locked --quiet \
	    --target-dir "$(cache)" --config 'source.crates-io.replace-with="local"' \
	    --config 'source.local.local-registry="$(root)peer/crates"'
	cp "$(cache)/release/peer" peer

parts := corpus short streams large keyed widths
check: peer
	@./peer portable . check "$(root)published.txt"
	for part in $(parts); do mv peer.$$part portable.$$part; done
	./peer avx2 . check "$(root)published.txt"
	./hirsel check
	for part in $(parts); do
	    cmp peer.$$part portable.$$part
	    cmp peer.$$part hirsel.$$part
	done
	sha256sum --quiet -c "$(root)answers.sha256"

CPU ?= 6
rows := short-256 short-512 keyed-256 sliced-512 long-512
events := instructions:u,cycles:u,branches:u,branch-misses:u
measure: check
	@export LC_ALL=C
	mkdir -p results
	for fifo in results/perf.ctl results/perf.ack; do test -p $$fifo || mkfifo $$fifo; done
	for pair in 0 1 2 3 4 5; do
	    engines=( hirsel avx2 portable )
	    if (( pair % 2 )); then engines=( portable avx2 hirsel ); fi
	    for op in $(rows); do
	        for engine in "$${engines[@]}"; do
	            cmd=( ./hirsel )
	            if [[ $$engine != hirsel ]]; then cmd=( ./peer $$engine . ); fi
	            file=results/$$op-$$pair-$$engine
	            perf stat -D -1 --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e $(events) -- taskset -c $(CPU) "$${cmd[@]}" "$$op" results > "$$file.json"
	            for event in instructions cycles branches branch-misses; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	            done
	            cut -d, -f1-3 "$$file.json" > "results/$$op-$$engine.check"
	            cmp "results/$$op-$${engines[0]}.check" "results/$$op-$$engine.check"
	        done
	    done
	done
