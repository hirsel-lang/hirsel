SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/cron-schedule-next-iter
rev := e8e56d02b1572f36ba3495947b35fbafa6fa9b13
flags := --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
export PATH := $(HOME)/.cargo/bin:$(PATH)

.PHONY: peer libraries check
peer:
	@if [[ "$(CURDIR)" != "$(cache)" ]]; then
	    mkdir -p "$(cache)"
	    $(MAKE) -C "$(cache)" -f "$(root)Makefile" peer
	    cp "$(cache)/peer" .
	    exit 0
	fi
	{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)sources.sha256"; rustc -Vv; } > libs.key
	if ! cmp -s libs.key libs.done || ! sha256sum --status -c libs.sha256; then
	    $(MAKE) -f "$(root)Makefile" libraries
	    sha256sum *.rlib > libs.sha256
	    mv libs.key libs.done
	fi
	{ sha256sum < "$(root)peer.rs"; sha256sum libs.done; } > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	rustc $(flags) -L dependency=. --extern croner=libcroner.rlib --extern chrono=libchrono.rlib "$(root)peer.rs" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

libraries:
	@while read -r hash file; do
	    if [[ $$file == croner.tar.gz ]]; then
	        url=https://codeload.github.com/Hexagon/croner-rust/tar.gz/$(rev)
	    else
	        url=https://static.crates.io/crates/$${file%-*}/$$file
	    fi
	    if ! echo "$$hash  $$file" | sha256sum --status -c - 2>/dev/null; then
	        curl -fsSL --retry 3 --retry-all-errors "$$url" -o "$$file"
	        echo "$$hash  $$file" | sha256sum --quiet -c -
	    fi
	    tar xzf "$$file"
	done < "$(root)sources.sha256"
	common=( $(flags) --cap-lints allow --crate-type rlib -L dependency=. --cfg 'feature="std"' )
	rustc "$${common[@]}" --crate-name num_traits --cfg has_total_cmp num-traits-0.2.19/src/lib.rs -o libnum_traits.rlib
	rustc "$${common[@]}" --crate-name chrono --cfg 'feature="alloc"' --extern num_traits=libnum_traits.rlib chrono-0.4.42/src/lib.rs -o libchrono.rlib
	rustc "$${common[@]}" --crate-name croner --cfg 'feature="chrono"' --extern chrono=libchrono.rlib croner-rust-$(rev)/src/lib.rs -o libcroner.rlib

check: peer hirsel
	(cd "$(root)" && sha256sum --quiet -c package.sha256)
	./peer . generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	./hirsel verify
	./peer . verify
	for op in parse next iter64 reject; do cmp "hirsel-$$op.bin" "peer-$$op.bin"; done
	sha256sum --quiet -c "$(root)answers.txt"

CPU ?= 6
events := instructions:u,cycles:u,branches:u,branch-misses:u
.PHONY: measure
measure: check
	@export LC_ALL=C
	mkdir -p results
	trap 'rm -f results/perf.ctl results/perf.ack' EXIT
	for op in parse next iter64 reject; do
	    for pair in 0 1 2 3 4 5; do
	        for exe in hirsel peer; do
	            cmd=( ./hirsel )
	            if [[ $$exe == peer ]]; then cmd=( ./peer . ); fi
	            file=results/$$op-$$pair-$$exe
	            mkfifo results/perf.ctl results/perf.ack
	            taskset -c "$$(head -1 /sys/devices/cpu_core/cpus)" perf stat -D -1 \
	                --control=fifo:results/perf.ctl,results/perf.ack -x, --no-big-num \
	                -o "$$file.csv" -e $(events) -- taskset -c $(CPU) "$${cmd[@]}" "$$op" results > "$$file.json"
	            rm results/perf.ctl results/perf.ack
	            for event in instructions cycles branches branch-misses; do
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"
	            done
	            cut -d, -f1-3 "$$file.json" > "results/$$exe.check"
	        done
	        cmp results/hirsel.check results/peer.check
	    done
	done
