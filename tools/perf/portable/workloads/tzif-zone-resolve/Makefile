SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := eaac039b8afb99d2a774661e63bc4ffac53f27a4
native := -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
lib := rustc --edition 2024 $(native) --crate-type rlib --cfg 'feature="std"' --cfg 'feature="alloc"' --cfg 'feature="tz-fat"'

.PHONY: all check
all: peer zones.bin

zones.bin: $(root)zones.bin
	cp "$<" "$@"

%.crate:
	curl -fsSL --retry 3 "https://static.crates.io/crates/$(subst -1.1.1,,$*)/1.1.1/download" -o "$@.tmp"
	mv "$@.tmp" "$@"

libjiff.rlib: jiff-1.1.1.crate jiff-core-1.1.1.crate $(root)sources.sha256
	sha256sum --quiet -c "$(root)sources.sha256"
	for crate in jiff jiff-core; do \
		tar -xzf "$$crate-1.1.1.crate"; \
		grep -q '$(rev)' "$$crate-1.1.1/.cargo_vcs_info.json"; \
	done
	$(lib) --crate-name jcore jiff-core-1.1.1/src/lib.rs -o libjcore.rlib
	$(lib) --crate-name jiff jiff-1.1.1/src/lib.rs --cfg 'feature="tzdb-concatenated"' --cfg 'feature="perf-inline"' --extern jcore=libjcore.rlib -o $@

peer: $(root)peer.rs libjiff.rlib
	rustc --edition 2021 $(native) -D warnings "$<" -L dependency=. --extern jiff=libjiff.rlib -o "$@"

check: all hirsel
	./hirsel generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	for arm in hirsel peer; do \
		for mode in parse offset_at to_local from_local; do \
			if [[ $$arm == peer ]]; then ./peer "$$mode" 1 .; else ./hirsel "$$mode" 1; fi; \
		done | cut -d '"' -f 4,10 --output-delimiter=' ' > "$$arm.answers"; \
		cmp "$(root)answers.txt" "$$arm.answers"; \
	done
