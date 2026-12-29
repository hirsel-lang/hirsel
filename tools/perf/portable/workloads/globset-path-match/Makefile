SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
cache := $(HOME)/.cache/hirsel-bench-peers/globset-path-match
RUSTC ?= rustc
flags := -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
features = $(foreach f,$1,--cfg 'feature="$(f)"')
lib = $(RUSTC) $(flags) --edition $(or $4,2021) --cap-lints allow --crate-type rlib --crate-name $(subst -,_,$1) -L dependency=. $(call features,$2) $(foreach d,$3,--extern $(d)=lib$(d).rlib) $1/src/lib.rs

.PHONY: all peer build-peer check
all: peer

peer:
	@{ cd "$(root)" && sha256sum Makefile peer.rs crates.sha256 && $(RUSTC) -V; } > peer.inputs
	@if cmp -s peer.inputs built.inputs && sha256sum --status -c binaries.sha256; then \
	    rm peer.inputs; \
	elif cmp -s peer.inputs "$(cache)/built.inputs" && (cd "$(cache)" && sha256sum --status -c binaries.sha256); then \
	    cp "$(cache)/peer" "$(cache)/binaries.sha256" .; mv peer.inputs built.inputs; \
	else \
	    $(MAKE) -f "$(root)Makefile" build-peer; \
	    mv peer.inputs built.inputs; \
	fi

build-peer:
	while read -r hash file; do \
	    name=$${file%-*}; \
	    if ! echo "$$hash  $$file" | sha256sum --status -c -; then \
	        cp "$$HOME"/.cargo/registry/cache/index.*/"$$file" . 2>/dev/null || \
	            curl -fsSL --retry 3 -o "$$file" "https://static.crates.io/crates/$$name/$$file"; \
	    fi; \
	    echo "$$hash  $$file" | sha256sum --quiet -c -; \
	    mkdir -p "$$name"; tar -xzf "$$file" --strip-components=1 -C "$$name"; \
	done < "$(root)crates.sha256"
	grep -q '55f2f69ab9f07eeca80b483668e9d7d4beca8e10' globset/.cargo_vcs_info.json
	$(call lib,memchr,default std alloc)
	$(call lib,log)
	$(call lib,bstr,std alloc,memchr)
	$(call lib,aho-corasick,default std perf-literal,memchr)
	$(call lib,regex-syntax,std)
	$(call lib,regex-automata,std alloc syntax meta nfa nfa-pikevm nfa-backtrack nfa-thompson hybrid perf perf-inline perf-literal perf-literal-substring perf-literal-multisubstring,aho_corasick memchr regex_syntax)
	$(call lib,globset,default log,aho_corasick bstr log regex_automata regex_syntax,2024)
	$(RUSTC) --edition 2021 $(flags) -L dependency=. --extern globset=libglobset.rlib "$(root)peer.rs" -o peer
	sha256sum peer > binaries.sha256

check: hirsel peer
	for file in patterns paths invalid; do ./hirsel "$$file" > "$$file"; done
	sha256sum --quiet -c "$(root)corpus.sha256"
	./hirsel oracle > matches
	./peer oracle . > peer.matches
	cmp matches peer.matches
	sha256sum --quiet -c "$(root)answers.txt"
