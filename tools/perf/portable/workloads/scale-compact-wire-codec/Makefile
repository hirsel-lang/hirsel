SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/scale-compact-wire-codec
rev := 0972cd7582288e38f6070ff4564f2d050f0dd1ad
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
	rustc $(flags) -L dependency=. --extern parity_scale_codec=libparity_scale_codec.rlib --extern bitvec=libbitvec.rlib "$(root)peer.rs" -o peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

libraries:
	@while read -r hash file; do
	    if [[ $$file == parity.tar.gz ]]; then
	        url=https://codeload.github.com/paritytech/parity-scale-codec/tar.gz/$(rev)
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
	    rustc --cap-lints allow -L dependency=. --crate-name "$$name" "$${opts[@]}" "$$@" "$${src[0]}" -o "lib$$name.$${suffix:-rlib}"
	}
	tools=(--edition 2021 --crate-type rlib)
	lib unicode-ident '' '' "$${tools[@]}"
	lib proc-macro2 proc-macro unicode_ident "$${tools[@]}" --cfg wrap_proc_macro
	lib quote proc-macro proc_macro2 "$${tools[@]}"
	lib syn 'full fold visit visit-mut derive parsing printing clone-impls proc-macro extra-traits' 'proc_macro2 quote unicode_ident' "$${tools[@]}"
	lib unicode-xid '' '' --edition 2015 --crate-type rlib
	suffix=so lib impl-trait-for-tuples '' 'proc_macro2 quote syn' --edition 2021 --extern proc_macro --crate-type proc-macro
	suffix=so lib const_format_proc_macros '' 'proc_macro2 quote unicode_xid' --edition 2021 --extern proc_macro --crate-type proc-macro
	common=(--crate-type rlib $(flags))
	legacy=(--crate-type rlib --edition 2018 $(filter-out --edition 2021,$(flags)))
	lib konst_macro_rules 'rust_1_51 rust_1_55 rust_1_56 rust_1_57 rust_1_61' '' "$${legacy[@]}"
	lib konst 'rust_1_51 rust_1_55 rust_1_56 rust_1_57 rust_1_61 rust_1_64' konst_macro_rules "$${legacy[@]}"
	lib const_format '' konst "$${common[@]}" --extern const_format_proc_macros=libconst_format_proc_macros.so
	lib arrayvec '' '' "$${legacy[@]}"
	lib byte-slice-cast std '' "$${legacy[@]}"
	lib funty '' '' "$${legacy[@]}"
	lib tap '' '' "$${legacy[@]}"
	lib wyz '' tap "$${legacy[@]}"
	lib radium '' '' "$${legacy[@]}" --cfg radium_atomic_8 --cfg radium_atomic_16 --cfg radium_atomic_32 --cfg radium_atomic_64 --cfg radium_atomic_ptr
	lib bitvec 'std alloc atomic' 'funty radium tap wyz' "$${common[@]}"
	lib parity-scale-codec 'std chain-error bit-vec bitvec' 'arrayvec byte_slice_cast const_format bitvec' "$${common[@]}" --extern impl_trait_for_tuples=libimpl_trait_for_tuples.so

check: peer hirsel
	(cd "$(root)" && sha256sum --quiet -c package.sha256)
	./peer . generate
	./hirsel verify
	./peer . verify
	cmp hirsel.bin canonical.bin
	cmp hirsel-compact.bin compact.bin
	cmp hirsel-rejected.bin rejected.bin
	sha256sum --quiet -c "$(root)answers.txt"

CPU ?= 6
events := instructions:u,cycles:u,branches:u,branch-misses:u
.PHONY: measure
measure: check
	@export LC_ALL=C
	mkdir -p results
	trap 'rm -f results/perf.ctl results/perf.ack' EXIT
	for op in decode encode compact reject; do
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
