SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/ip-cidr-lpm-trie
native := -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3
lib := $(native) --cap-lints allow --crate-type rlib -L .
std := --cfg 'feature="std"' --cfg 'feature="default"'

.PHONY: check peer verify native-peer generate libprefix_trie.rlib
peer:
	mkdir -p "$(cache)"
	$(MAKE) -C "$(cache)" -f "$(root)Makefile" verify native-peer generate
	if [[ "$$PWD" != "$(cache)" ]]; then cp "$(cache)"/native-peer peer; cp "$(cache)"/generate .; else cp native-peer peer; fi
	./generate
	sha256sum --quiet -c "$(root)corpus.sha256"

native-peer: $(root)peer.rs libprefix_trie.rlib
	rustc --edition 2021 $(native) -C lto=fat -L . --extern prefix_trie=libprefix_trie.rlib --extern ipnet=libipnet.rlib $< -o $@

verify: $(root)sources.sha256
	set -eu; while read -r hash file; do \
	  name=$${file%-*}; [ -s "$$file" ] || curl -fsSL --retry 3 -o "$$file" "https://static.crates.io/crates/$$name/$$file"; \
	  echo "$$hash  $$file" | sha256sum --quiet -c -; tar -xzf "$$file"; done < $<
	grep -Fq '"sha1": "1f70b4d9467e45e0fb34287a7d87bc0b15b56b9d"' prefix-trie-0.10.2/.cargo_vcs_info.json

libprefix_trie.rlib: $(root)sources.sha256 $(root)Makefile | verify
	rustc --edition 2018 $(lib) --crate-name ipnet $(std) --cfg 'feature="alloc"' ipnet-2.12.3/src/lib.rs -o libipnet.rlib
	rustc --edition 2021 $(lib) --crate-name either $(std) either-1.19.0/src/lib.rs -o libeither.rlib
	rustc --edition 2018 $(lib) --crate-name smallvec smallvec-1.15.2/src/lib.rs -o libsmallvec.rlib
	rustc --edition 2021 $(lib) --crate-name num_traits $(std) --cfg has_total_cmp num-traits-0.2.19/src/lib.rs -o libnum_traits.rlib
	rustc --edition 2018 --crate-type proc-macro --crate-name array_const_fn_init array-const-fn-init-0.1.1/src/lib.rs -o libarray_const_fn_init.so
	rustc --edition 2021 $(lib) --crate-name prefix_trie --cfg 'feature="default"' --cfg 'feature="ipnet"' \
	  --extern ipnet --extern either --extern smallvec --extern num_traits --extern array_const_fn_init prefix-trie-0.10.2/src/lib.rs -o $@

generate: $(root)generate.rs
	rustc --edition 2021 -O $< -o $@

check: peer hirsel
	@set -euo pipefail; while read -r hash row; do \
	  ./peer log "$$row" 1 > reference; ./hirsel log "$$row" 1 > actual; \
	  cmp actual reference || { echo "$$row: different results" >&2; exit 1; }; \
	  echo "$$hash  reference" | sha256sum --quiet -c -; \
	done < "$(root)answers.txt"
