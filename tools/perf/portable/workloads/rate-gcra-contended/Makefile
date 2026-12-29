SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
flags := -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3 -C embed-bitcode=yes
lib := rustc $(flags) --crate-type rlib -L . --crate-name
traces := $(foreach keys,1 1000 100000,$(keys)-uniform $(keys)-zipf)
.PHONY: check fixtures

libgovernor.rlib: $(wildcard $(root)peer/*) $(root)inputs.sha256
	cd "$(root)" && sha256sum --check inputs.sha256
	for src in "$(root)"peer/*; do tar -xzf "$$src"; done
	$(lib) scopeguard scopeguard-*/src/lib.rs
	$(lib) lock_api lock_api-*/src/lib.rs --edition 2021 --extern scopeguard=libscopeguard.rlib --cfg 'feature="atomic_usize"'
	$(lib) spinning_top spinning_top-*/src/lib.rs --edition 2018 --extern lock_api=liblock_api.rlib
	$(lib) nonzero_ext nonzero_ext-*/src/lib.rs
	$(lib) portable_atomic portable-atomic-*/src/lib.rs --edition 2018 --cfg 'feature="require-cas"'
	$(lib) foldhash foldhash-*/src/lib.rs --edition 2021
	$(lib) hashbrown hashbrown-*/src/lib.rs --edition 2021 --extern foldhash=libfoldhash.rlib --cfg 'feature="default-hasher"'
	$(lib) governor governor/src/lib.rs --edition 2018 --cfg 'feature="no_std"' \
	    --extern nonzero_ext=libnonzero_ext.rlib --extern portable_atomic=libportable_atomic.rlib \
	    --extern hashbrown=libhashbrown.rlib --extern spinning_top=libspinning_top.rlib

peer: libgovernor.rlib $(root)peer.rs
	rustc --edition 2018 $(flags) -L . --extern governor=libgovernor.rlib "$(root)peer.rs" -o peer
	./peer generate

fixtures: peer
	sha256sum --check "$(root)corpus.sha256"

check: fixtures hirsel
	@for trace in $(traces); do \
	    for mode in direct keyed; do \
	        ./peer $$mode $$trace 1 check > $$mode-$$trace.ref; \
	        ./hirsel $$mode $$trace 1 check > answer; \
	        cmp $$mode-$$trace.ref answer; \
	    done; \
	    for n in 4 8; do \
	        ./peer keyed $$trace $$n check > answer; cmp keyed-$$trace.ref answer; \
	        ./hirsel keyed $$trace $$n check > answer; cmp keyed-$$trace.ref answer; \
	    done; \
	done
	@for mode in take reserve; do \
	    ./peer $$mode 1-uniform 1 check > $$mode.ref; \
	    ./hirsel $$mode 1-uniform 1 check > answer; cmp $$mode.ref answer; \
	done
	sha256sum --check "$(root)answers.sha256"
