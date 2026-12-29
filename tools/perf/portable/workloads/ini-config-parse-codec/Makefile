SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
cache := $(HOME)/.cache/hirsel-bench-peers/ini-config-parse-codec
rev := af83e00ed0aa2a62262b85ccffcb317787cbc2aa
flags := -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
lib = rustc $(flags) --edition $2 --cap-lints allow --crate-type rlib --crate-name $(subst -,_,$1) -L dependency=. $(foreach f,$3,--cfg 'feature="$(f)"') $(foreach d,$4,--extern $(d)=lib$(d).rlib) $1/src/lib.rs

.PHONY: peer check libraries
peer:
	@{ cd "$(root)" && sha256sum Makefile peer.rs crates.sha256 source.sha256 && rustc -Vv; } > peer.inputs
	@if cmp -s peer.inputs built.inputs && sha256sum --status -c binaries.sha256; then \
	    rm peer.inputs; \
	elif cmp -s peer.inputs "$(cache)/built.inputs" && (cd "$(cache)" && sha256sum --status -c binaries.sha256); then \
	    cp "$(cache)/peer" "$(cache)/binaries.sha256" .; mv peer.inputs built.inputs; \
	else \
	    $(MAKE) -f "$(root)Makefile" libraries; \
	    rustc --edition 2018 $(flags) -L dependency=. --extern ini=libini.rlib "$(root)peer.rs" -o peer; \
	    sha256sum peer > binaries.sha256; mv peer.inputs built.inputs; \
	fi

libraries:
	sha256sum --status -c "$(root)source.sha256" >/dev/null 2>&1 || curl -fsSL --retry 3 https://codeload.github.com/zonyitoo/rust-ini/tar.gz/$(rev) -o rust-ini.tar.gz
	sha256sum --quiet -c "$(root)source.sha256"
	mkdir -p rust-ini && tar -xzf rust-ini.tar.gz -C rust-ini --strip-components=1
	while read -r hash file; do \
	    name=$${file%-*}; \
	    if ! echo "$$hash  $$file" | sha256sum --status -c - >/dev/null 2>&1; then \
	        cp "$$HOME"/.cargo/registry/cache/index.*/"$$file" . 2>/dev/null || \
	            curl -fsSL --retry 3 -o "$$file" "https://static.crates.io/crates/$$name/$$file"; \
	    fi; \
	    echo "$$hash  $$file" | sha256sum --quiet -c -; \
	    mkdir -p "$$name"; tar -xzf "$$file" --strip-components=1 -C "$$name"; \
	done < "$(root)crates.sha256"
	$(call lib,cfg-if,2018)
	$(call lib,dlv-list,2021,std)
	$(call lib,hashbrown,2021)
	$(call lib,ordered-multimap,2021,std,dlv_list hashbrown)
	rustc $(flags) --edition 2018 --cap-lints allow --crate-type rlib --crate-name ini -L dependency=. --cfg 'feature="inline-comment"' --extern cfg_if=libcfg_if.rlib --extern ordered_multimap=libordered_multimap.rlib rust-ini/src/lib.rs

check: peer hirsel
	./peer generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	./hirsel verify
	./peer verify
	cmp -s answers.hirsel.txt answers.peer.txt
	sha256sum --quiet -c "$(root)answers.sha256"
