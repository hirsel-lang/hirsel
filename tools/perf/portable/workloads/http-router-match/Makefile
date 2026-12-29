SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
export PATH := $(HOME)/.cargo/bin:$(PATH)
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/http-router-match
crate := matchit-0.9.2.crate
flags := --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3

.PHONY: peer check
peer:
	@if [[ "$(CURDIR)" != "$(cache)" ]]; then \
	    mkdir -p "$(cache)"; $(MAKE) -C "$(cache)" -f "$(root)Makefile" peer; \
	    cp "$(cache)/peer" .; exit; \
	fi; \
	if [[ ! -f $(crate) ]] || ! sha256sum --status -c "$(root)crate.sha256"; then \
	    cp "$$HOME"/.cargo/registry/cache/index.*/$(crate) . 2>/dev/null || \
	        curl -fsSL --retry 3 -o $(crate) https://static.crates.io/crates/matchit/$(crate); \
	    sha256sum --quiet -c "$(root)crate.sha256"; \
	fi; \
	tar xOf $(crate) matchit-0.9.2/.cargo_vcs_info.json | grep -q 4b5a2c356022f544187d6e67325d8e98dd7f11ca; \
	{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)peer.rs"; sha256sum < "$(root)corpus.rs"; sha256sum $(crate); rustc -Vv; } > inputs; \
	if cmp -s inputs peer.inputs && sha256sum --status -c peer.sha256; then exit 0; fi; \
	tar xf $(crate); \
	rustc $(flags) --crate-name matchit --crate-type rlib \
	    matchit-0.9.2/src/lib.rs -o libmatchit.rlib; \
	rustc $(flags) --extern matchit=libmatchit.rlib "$(root)peer.rs" -o peer; \
	sha256sum peer > peer.sha256; mv inputs peer.inputs

check: peer hirsel
	./peer generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	@for row in build publish match raw static one many tail miss method head escaped refused mix small; do \
	    ./peer . "$$row" 0 >peer.json; ./hirsel "$$row" 0 >hirsel.json || { cat hirsel.json; exit 1; }; \
	    cmp peer.out hirsel.out || { echo "router output mismatch in $$row"; exit 1; }; \
	    echo "$$row verified"; \
	done
