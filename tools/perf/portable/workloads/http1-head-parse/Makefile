SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
export PATH := $(HOME)/.cargo/bin:$(PATH)
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/http1-head-parse
crate := httparse-1.10.1.crate
flags := --edition 2018 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3

.PHONY: peer check
peer:
	@if [[ "$(CURDIR)" != "$(cache)" ]]; then \
	    mkdir -p "$(cache)"; $(MAKE) -C "$(cache)" -f "$(root)Makefile" peer; \
	    cp "$(cache)/peer" .; exit; \
	fi; \
	if [[ ! -f $(crate) ]] || ! sha256sum --status -c "$(root)crate.sha256"; then \
	    cp "$$HOME"/.cargo/registry/cache/index.*/$(crate) . 2>/dev/null || \
	        curl -fsSL --retry 3 -o $(crate) https://static.crates.io/crates/httparse/$(crate); \
	    sha256sum --quiet -c "$(root)crate.sha256"; \
	fi; \
	tar xOf $(crate) httparse-1.10.1/.cargo_vcs_info.json | grep -q 9f29e79f9832dbd0ae5220acb17c1866745bdecd; \
	{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)peer.rs"; sha256sum < "$(root)corpus.rs"; sha256sum $(crate); rustc -Vv; } > inputs; \
	if cmp -s inputs peer.inputs && sha256sum --status -c peer.sha256; then exit 0; fi; \
	tar xf $(crate); \
	rustc $(flags) --crate-name httparse --crate-type rlib --cfg 'feature="std"' --cfg httparse_simd \
	    --cfg httparse_simd_target_feature_avx2 --cfg httparse_simd_target_feature_sse42 \
	    httparse-1.10.1/src/lib.rs -o libhttparse.rlib; \
	rustc $(flags) --extern httparse=libhttparse.rlib "$(root)peer.rs" -o peer; \
	sha256sum peer > peer.sha256; mv inputs peer.inputs

check: peer hirsel
	./peer generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	@for spec in request4:0 request-browser:0 response4:0 response-browser:0 pipeline:0 malformed:0 feed:16 feed:64 feed:256; do \
	    row=$${spec%:*}; width=$${spec#*:}; \
	    ./peer . "$$row" 0 "$$width" > peer.json; \
	    ./hirsel "$$row" 0 "$$width" > hirsel.json || { cat hirsel.json; exit 1; }; \
	    cmp peer.spans hirsel.spans || { echo "head projection mismatch in $$spec"; exit 1; }; \
	    echo "$$spec verified"; \
	done
