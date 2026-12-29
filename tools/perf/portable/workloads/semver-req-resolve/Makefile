SHELL := /bin/bash
export PATH := $(HOME)/.cargo/bin:$(PATH)
export HIRSEL_RESIDENT_MAX := 0
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/semver-req-resolve
url := https://codeload.github.com/dtolnay/semver/tar.gz/7625c7aa3f0e8ba21e099d1765bcebcb72aa8816
flags := --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3

.PHONY: all peer check
all: peer

peer:
	@set -euo pipefail; \
	if [[ "$(CURDIR)" != "$(cache)" ]]; then \
	    mkdir -p "$(cache)"; \
	    $(MAKE) -C "$(cache)" -f "$(root)Makefile" peer; \
	    cp "$(cache)/peer" .; \
	    exit 0; \
	fi; \
	[[ -f semver.tar.gz ]] && sha256sum --status -c "$(root)semver.sha256" || { \
	    curl -fsSL --retry 3 --retry-all-errors -o semver.tar.gz "$(url)"; \
	    sha256sum --quiet -c "$(root)semver.sha256"; \
	}; \
	{ sha256sum < "$(root)peer.rs"; sha256sum < "$(root)Makefile"; sha256sum semver.tar.gz; rustc -Vv; } > inputs; \
	if cmp -s inputs peer.inputs && sha256sum --status -c peer.sha256; then exit 0; fi; \
	mkdir -p semver-src; tar xzf semver.tar.gz -C semver-src --strip-components=1; \
	rustc $(flags) --crate-name semver --crate-type rlib --cfg 'feature="std"' semver-src/src/lib.rs -o libsemver.rlib; \
	rustc $(flags) --extern semver=libsemver.rlib "$(root)peer.rs" -o peer; \
	sha256sum peer > peer.sha256; mv inputs peer.inputs

check: peer hirsel
	cp "$(root)invalid-reqs.txt" .
	./hirsel generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	./hirsel oracle
	./peer . oracle
	@set -e; for output in fields sorted matches choices; do cmp "$$output.hirsel" "$$output.peer"; done
	sha256sum --quiet -c "$(root)answers.txt"

CPU ?= 2
pin := taskset -c $(CPU) setarch x86_64 -R
events := instructions:u,cycles:u,branches:u,branch-misses:u

.PHONY: measure
measure: check
	@set -euo pipefail; export LC_ALL=C; mkdir -p results; \
	for spec in 'parse 8' 'sort 4' 'resolve 16'; do \
	    set -- $$spec; \
	    for sample in 0 1 2 3 4 5; do \
	        for exe in hirsel peer; do \
	            cmd=./$$exe; if [[ $$exe == peer ]]; then cmd="./peer ."; fi; \
	            file=results/$$1-$$sample-$$exe; \
	            rm -f results/perf.ctl results/perf.ack; mkfifo results/perf.ctl results/perf.ack; \
	            $(pin) perf stat -D -1 --control=fifo:results/perf.ctl,results/perf.ack \
	                --no-big-num -x, -o "$$file.csv" -e $(events) -- \
	                $$cmd $$spec results > "$$file.json"; \
	            rm results/perf.ctl results/perf.ack; \
	            for event in instructions cycles branches branch-misses; do \
	                grep -q "^<not counted>,,cpu_atom/$$event/u," "$$file.csv"; \
	                grep -Eq "^[1-9][0-9]*,,cpu_core/$$event/u,[0-9]+,100\.00," "$$file.csv"; \
	            done; \
	            cut -d, -f1-4 "$$file.json" > "results/$$exe.check"; \
	        done; \
	        cmp results/hirsel.check results/peer.check; \
	    done; \
	done
