SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
crates := https://static.crates.io/crates
lru_url := https://github.com/jeromefroe/lru-rs/archive/bb5faae7b9a1ec7df29bb797905331d54d2b1029.tar.gz
native := -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3
library := $(native) --cap-lints allow --crate-type rlib -L .

.PHONY: all check
all: peer

# Each line of answers.txt is the SHA-256 of a complete outcome log: DIGEST PAIR TRACE SLOTS CAPACITY.
check: peer hirsel
	./hirsel generate
	sha256sum --quiet -c $(root)corpus.sha256
	xargs -P 4 -L 1 bash -c 'set -o pipefail; for side in hirsel peer; do \
		got=$$("./$$side" log "$$2" "$$3" "$$4" "$$5" | sha256sum) && [ "$${got%% *}" = "$$1" ] || \
		{ echo "$$side $$2 $$3 capacity $$5: $${got%% *}, not $$1" >&2; exit 1; }; done' _ < $(root)answers.txt

peer: $(root)peer.rs liblru.rlib
	rustc --edition 2021 $(native) -C lto=fat -L . --extern lru=liblru.rlib --extern foldhash=libfoldhash.rlib $< -o $@

liblru.rlib: libhashbrown.rlib
	rustc --edition 2024 $(library) --crate-name lru --cfg 'feature="hashbrown"' --cfg 'feature="default"' --extern hashbrown=$< lru/src/lib.rs -o $@

libhashbrown.rlib: libfoldhash.rlib
	rustc --edition 2024 $(library) --crate-name hashbrown --cfg 'feature="default-hasher"' --cfg 'feature="inline-more"' --extern foldhash=$< hashbrown/src/lib.rs -o $@

libfoldhash.rlib: $(root)sources.sha256
	curl -fsSL --retry 3 --retry-all-errors -o lru.tar.gz $(lru_url)
	curl -fsSL --retry 3 --retry-all-errors -o hashbrown.tar.gz $(crates)/hashbrown/hashbrown-0.17.2.crate
	curl -fsSL --retry 3 --retry-all-errors -o foldhash.tar.gz $(crates)/foldhash/foldhash-0.2.0.crate
	sha256sum --quiet -c $<
	mkdir -p lru hashbrown foldhash
	tar -xzf lru.tar.gz -C lru --strip-components=1
	tar -xzf hashbrown.tar.gz -C hashbrown --strip-components=1
	tar -xzf foldhash.tar.gz -C foldhash --strip-components=1
	rustc --edition 2021 $(library) --crate-name foldhash --cfg 'feature="std"' foldhash/src/lib.rs -o $@
