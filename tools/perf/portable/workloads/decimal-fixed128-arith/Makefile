SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 8592462ca2d928ea46e6358e530a5c7d4b38f7d6
flags := -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
lib := rustc $(flags) --crate-type rlib -L dependency=. --cfg 'feature="std"'
traits := --extern num_traits=libnum_traits.rlib
.DELETE_ON_ERROR:
.PHONY: all check fixtures
all: check

upstream-$(rev)/src/lib.rs:
	git init -q upstream-$(rev)
	git -C upstream-$(rev) fetch -q --depth=1 https://github.com/paupino/rust-decimal.git $(rev)
	git -C upstream-$(rev) checkout -q --detach $(rev)

libarrayvec.rlib: sha = 7c02d123df017efcdfbd739ef81735b36c5ba83ec3c59c80a9d7ecc718f92e50
libnum_traits.rlib: sha = 071dfc062690e90b734c0b2273ce72ad0ffa95f0c74596bc250dcfd960262841
libnum_integer.rlib: sha = 7969661fd2958a5cb096e56c8e1ad0444ac2bbcd0061bd28660485a44879858f
libnum_bigint.rlib: sha = a5e44f723f1133c9deac646763579fdb3ac745e418f2a7af9cd0c431da1f20b9

unpack = echo "$(sha)  $<" | sha256sum -c - && tar -xzf $<
%.crate:
	curl -fsSL --retry 3 https://static.crates.io/crates/$(shell echo $* | sed -E "s/-[0-9].*//")/$@ -o $@

libarrayvec.rlib: arrayvec-0.7.6.crate $(root)Makefile
	$(unpack)
	$(lib) --edition 2018 --crate-name arrayvec arrayvec-0.7.6/src/lib.rs
libnum_traits.rlib: num-traits-0.2.19.crate $(root)Makefile
	$(unpack)
	$(lib) --edition 2021 --crate-name num_traits num-traits-0.2.19/src/lib.rs
libnum_integer.rlib: num-integer-0.1.46.crate libnum_traits.rlib
	$(unpack)
	$(lib) --edition 2018 --crate-name num_integer $(traits) num-integer-0.1.46/src/lib.rs
libnum_bigint.rlib: num-bigint-0.4.6.crate libnum_integer.rlib
	$(unpack)
	$(lib) --edition 2021 --crate-name num_bigint $(traits) --extern num_integer=libnum_integer.rlib num-bigint-0.4.6/src/lib.rs

librust_decimal.rlib: upstream-$(rev)/src/lib.rs libarrayvec.rlib libnum_traits.rlib
	test "$$(git -C upstream-$(rev) rev-parse HEAD)" = "$(rev)"
	cp upstream-$(rev)/README.md README-lib.md
	OUT_DIR="$(CURDIR)" $(lib) --edition 2021 --crate-name rust_decimal $(traits) --extern arrayvec=libarrayvec.rlib $<
generator: $(root)generator.rs libnum_bigint.rlib
	rustc --edition 2021 -O -L dependency=. $(traits) --extern num_bigint=libnum_bigint.rlib $< -o $@
peer: $(root)peer.rs librust_decimal.rlib
	rustc --edition 2021 $(flags) -L dependency=. --extern rust_decimal=librust_decimal.rlib $< -o $@
fixtures: generator
	cp "$(root)dectest.tsv" "$(root)reject.tsv" .
	./generator
	sha256sum --quiet -c "$(root)corpus.sha256"
	sha256sum --quiet -c "$(root)answers.txt"
check: fixtures peer hirsel
	./peer oracle
	./hirsel oracle
	cmp shared.expected shared.peer
	cmp shared.expected shared.actual
	cmp wide.expected wide.actual
