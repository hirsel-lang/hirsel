SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 8e8556af3cf976392b993a9dbe07456a5ef58469
opt := -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
flags := --edition 2024 $(opt)
crates := $(shell awk '{print $$2}' $(root)crates.sha256)
.DELETE_ON_ERROR:
.PHONY: all check
all: check

upstream-$(rev)/src/lib.rs:
	git init -q upstream-$(rev)
	git -C upstream-$(rev) fetch -q --depth=1 https://github.com/hsivonen/encoding_rs.git $(rev)
	git -C upstream-$(rev) checkout -q --detach $(rev)

%.crate:
	curl -fsSL --retry 3 https://static.crates.io/crates/$(shell echo $* | sed 's/-[0-9.]*$$//')/$@ -o $@

libencoding_rs.rlib: upstream-$(rev)/src/lib.rs $(crates) $(root)crates.sha256 $(root)Makefile
	sha256sum -c "$(root)crates.sha256"
	for crate in $(crates); do tar -xzf "$$crate"; done
	rustc --edition 2018 $(opt) --crate-type rlib --crate-name cfg_if cfg-if-1.0.4/src/lib.rs
	rustc --edition 2018 $(opt) --crate-type rlib --crate-name core_detect core_detect-1.0.0/src/lib.rs
	rustc --edition 2021 --crate-type proc-macro --crate-name multiversion_no_op --extern proc_macro multiversion_no_op-1.0.0/src/lib.rs
	rustc --edition 2015 $(opt) --crate-type rlib --crate-name scopeguard scopeguard-1.2.0/src/lib.rs
	rustc --edition 2018 $(opt) --crate-type rlib --crate-name simdutf8 --cfg 'feature="public_imp"' --cfg 'feature="aarch64_neon"' simdutf8-0.1.5/src/lib.rs
	rustc $(flags) --crate-type rlib --crate-name encoding_rs --cfg 'feature="alloc"' \
		--extern cfg_if=libcfg_if.rlib --extern core_detect=libcore_detect.rlib \
		--extern multiversion_no_op=libmultiversion_no_op.so --extern scopeguard=libscopeguard.rlib \
		--extern simdutf8=libsimdutf8.rlib $<

peer: $(root)peer.rs libencoding_rs.rlib
	rustc $(flags) -L dependency=. --extern encoding_rs=libencoding_rs.rlib $< -o $@

check: peer hirsel
	./peer oracle
	sha256sum --quiet -c "$(root)corpus.sha256"
	./hirsel oracle
