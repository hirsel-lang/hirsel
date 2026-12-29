SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/hsort-keyed-batches
RUSTC ?= rustc
RUSTFLAGS := --edition 2021 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3

.PHONY: all peer check
all: peer check

peer: $(root)peer.rs
	@set -euo pipefail; \
	export PATH="$$HOME/.cargo/bin:$$PATH"; \
	if [[ -d "$(cache)" && "$$PWD" != "$(cache)" ]] && \
	    (cd "$(cache)" && cmp -s "$(root)peer.rs" peer-source.rs && sha256sum --status -c binaries.sha256); then \
	    cp "$(cache)/peer" .; \
	else \
	    $(RUSTC) $(RUSTFLAGS) "$(root)peer.rs" -o peer; \
	    cp "$(root)peer.rs" peer-source.rs; \
	    $(RUSTC) --version > rustc.version; \
	    sha256sum peer > binaries.sha256; \
	fi

check: peer hirsel
	@set -euo pipefail; \
	./hirsel corpus > hirsel.corpus.sha256; \
	./peer corpus > peer.corpus.sha256; \
	cmp hirsel.corpus.sha256 peer.corpus.sha256; \
	cmp hirsel.corpus.sha256 "$(root)corpus.sha256"; \
	./hirsel oracle > hirsel.answers.txt; \
	./peer oracle > peer.answers.txt; \
	cmp hirsel.answers.txt peer.answers.txt; \
	cmp hirsel.answers.txt "$(root)answers.txt"; \
	tab=$$'\t'; \
	for rows in 8 32 96 127; do \
	    for dir in asc rev; do \
	        rev_flag=""; \
	        if [[ "$$dir" == "rev" ]]; then rev_flag="-r"; fi; \
	        want=$$(./hirsel dump-tagged "$$rows" "$$dir" | LC_ALL=C sort -t "$$tab" -k1,1 -k3,3 $$rev_flag | cut -b 6- | sha256sum | awk '{print $$1}'); \
	        got_h=$$(./hirsel dump-sorted "$$rows" "$$dir" | sha256sum | awk '{print $$1}'); \
	        got_r=$$(./peer dump-sorted "$$rows" "$$dir" | sha256sum | awk '{print $$1}'); \
	        test "$$got_h" = "$$want"; \
	        test "$$got_r" = "$$want"; \
	        for b in 0 1 2 3 4 5 6 7; do \
	            ./hirsel dump-batch "$$rows" "$$b" | LC_ALL=C sort -t "$$tab" -k2,2 $$rev_flag > want.batch; \
	            ./hirsel sort-batch "$$rows" "$$dir" "$$b" > got_h.batch; \
	            ./peer sort-batch "$$rows" "$$dir" "$$b" > got_r.batch; \
	            cmp want.batch got_h.batch; \
	            cmp want.batch got_r.batch; \
	        done; \
	    done; \
	done; \
	rm -f hirsel.corpus.sha256 peer.corpus.sha256 hirsel.answers.txt peer.answers.txt want.batch got_h.batch got_r.batch
