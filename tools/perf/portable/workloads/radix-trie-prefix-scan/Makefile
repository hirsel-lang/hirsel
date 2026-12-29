SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/radix-trie-prefix-scan
rev := 35e5db9a78cec9da4024488283949828f77a6d7c
native := -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3
library := $(native) --cap-lints allow --crate-type rlib -L .
fetch := curl -fsSL --retry 3 --retry-all-errors

.PHONY: all check build
all:
	mkdir -p "$(cache)"
	$(MAKE) -C "$(cache)" -f "$(root)Makefile" build

build:
	test -f radix.tar.gz || $(fetch) -o radix.tar.gz https://codeload.github.com/michaelsproul/rust_radix_trie/tar.gz/$(rev)
	for name in nibble_vec-0.1.0 endian-type-0.2.0 smallvec-1.15.1; do \
		test -f "$$name.crate" || $(fetch) -o "$$name.crate" "https://static.crates.io/crates/$${name%-*}/$$name.crate" || exit 1; done
	sha256sum --quiet -c "$(root)sources.sha256"
	test "$$(gzip -cd radix.tar.gz | git get-tar-commit-id)" = "$(rev)"
	tar -xzf radix.tar.gz
	for f in nibble_vec-0.1.0 endian-type-0.2.0 smallvec-1.15.1; do tar -xzf "$$f.crate" || exit 1; done
	rustc --edition 2018 $(library) --crate-name smallvec smallvec-1.15.1/src/lib.rs -o libsmallvec.rlib
	rustc --edition 2018 $(library) --crate-name nibble_vec --extern smallvec=libsmallvec.rlib nibble_vec-0.1.0/src/lib.rs -o libnibble_vec.rlib
	rustc --edition 2021 $(library) --crate-name endian_type endian-type-0.2.0/src/lib.rs -o libendian_type.rlib
	rustc --edition 2024 $(library) --crate-name radix_trie --extern nibble_vec=libnibble_vec.rlib --extern endian_type=libendian_type.rlib rust_radix_trie-$(rev)/src/lib.rs -o libradix_trie.rlib
	rustc --edition 2021 $(native) -C lto=fat -L . --extern radix_trie=libradix_trie.rlib "$(root)peer.rs" -o peer

check: all
	cp "$(cache)/peer" .
	./peer generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	for profile in paths binary short; do for kind in u64 string; do \
		for side in hirsel peer; do ./$$side audit $$profile $$kind || exit 1; done; \
	done; done
