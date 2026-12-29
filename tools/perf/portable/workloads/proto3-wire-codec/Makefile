SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/proto3-wire-codec
rev := 894f4a7f9c41f1afb8455fb6e521c067815f608d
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
	    sha256sum *.rlib *.so > libs.sha256
	    mv libs.key libs.done
	fi
	{ sha256sum < "$(root)peer.rs"; sha256sum libs.done; } > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	rustc $(flags) -L dependency=. --extern prost=libprost.rlib "$(root)peer.rs" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

libraries:
	@while read -r hash file; do
	    if [[ $$file == prost.tar.gz ]]; then
	        url=https://codeload.github.com/tokio-rs/prost/tar.gz/$(rev)
	    else
	        url=https://static.crates.io/crates/$${file%-*}/$$file
	    fi
	    if ! echo "$$hash  $$file" | sha256sum --status -c - 2>/dev/null; then
	        curl -fsSL --retry 3 --retry-all-errors "$$url" -o "$$file"
	        echo "$$hash  $$file" | sha256sum --quiet -c -
	    fi
	    tar xzf "$$file"
	done < "$(root)sources.sha256"
	lib() {
	    local name=$${1//-/_} feature dep src=( "$$1"-[0-9]*/src/lib.rs )
	    local opts=()
	    for feature in $$2; do opts+=( --cfg "feature=\"$$feature\"" ); done
	    for dep in $$3; do opts+=( --extern "$$dep=lib$$dep.rlib" ); done
	    shift 3
	    rustc --edition 2021 --cap-lints allow -L dependency=. --crate-name "$$name" --crate-type rlib "$${opts[@]}" "$$@" "$${src[0]}" -o "lib$$name.rlib"
	}
	lib unicode-ident '' ''
	lib proc-macro2 proc-macro unicode_ident --cfg wrap_proc_macro
	lib quote proc-macro proc_macro2
	lib syn 'derive parsing printing clone-impls proc-macro extra-traits' 'proc_macro2 quote unicode_ident'
	lib anyhow std ''
	lib either std ''
	lib itertools 'use_std use_alloc' either
	rustc --edition 2021 --crate-name prost_derive --crate-type proc-macro -L dependency=. --extern proc_macro --extern proc_macro2=libproc_macro2.rlib --extern syn=libsyn.rlib --extern quote=libquote.rlib --extern anyhow=libanyhow.rlib --extern itertools=libitertools.rlib prost-$(rev)/prost-derive/src/lib.rs -o libprost_derive.so
	rustc $(flags) --crate-name bytes --crate-type rlib bytes-*/src/lib.rs -o libbytes.rlib
	rustc $(flags) --crate-name prost --crate-type rlib --cfg 'feature="std"' --cfg 'feature="derive"' -L dependency=. --extern bytes=libbytes.rlib --extern prost_derive=libprost_derive.so prost-$(rev)/prost/src/lib.rs -o libprost.rlib

check: peer hirsel
	./peer . generate
	./hirsel verify
	./peer . verify
	cmp hirsel.bin canonical.bin
	cmp hirsel-rejected.bin rejected.bin
	sha256sum --quiet -c "$(root)answers.txt"

CPU ?= 6
events := instructions:u,cycles:u,branches:u,branch-misses:u
.PHONY: measure
measure: check
	@export LC_ALL=C
	mkdir -p results
	trap 'rm -f results/perf.ctl results/perf.ack' EXIT
	for op in decode encode reject; do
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
