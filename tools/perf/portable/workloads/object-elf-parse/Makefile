SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
RUSTC ?= rustc
flags := -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
lib := $(RUSTC) $(flags) --cap-lints allow --crate-type rlib

.PHONY: peer check
peer:
	@{ cd "$(root)" && sha256sum Makefile peer.rs corpus.rs crates.sha256 && $(RUSTC) -V; } > peer.inputs
	@if cmp -s peer.inputs built.inputs && sha256sum --status -c binary.sha256; then \
	    rm peer.inputs; \
	else \
	    $(MAKE) -f "$(root)Makefile" build-peer; \
	    mv peer.inputs built.inputs; \
	fi

.PHONY: build-peer
build-peer:
	temp=$$(mktemp -d ./crates.XXXXXXXX); \
	trap 'rm -rf -- "$${temp:?}"' EXIT; \
	while read -r hash file; do \
	    name=$${file%-*}; \
	    if ! echo "$$hash  $$file" | sha256sum --status -c -; then \
	        cp "$$HOME"/.cargo/registry/cache/index.*/"$$file" "$$temp/$$file" 2>/dev/null || \
	            curl -fsSL --retry 3 -o "$$temp/$$file" "https://static.crates.io/crates/$$name/$$file"; \
	        echo "$$hash  $$temp/$$file" | sha256sum --quiet -c -; \
	        mv "$$temp/$$file" .; \
	    fi; \
	    mkdir "$$temp/$$name"; \
	    tar -xzf "$$file" --strip-components=1 -C "$$temp/$$name"; \
	done < "$(root)crates.sha256"; \
	grep -q '7b4437848e7a6fb622a1437a756ad56eeffb17b9' "$$temp/object/.cargo_vcs_info.json"; \
	$(lib) --edition 2021 --crate-name memchr --cfg 'feature="std"' --cfg 'feature="alloc"' \
	    "$$temp/memchr/src/lib.rs" -o "$$temp/libmemchr.rlib"; \
	$(lib) --edition 2024 --crate-name object --cfg 'feature="read_core"' --cfg 'feature="std"' \
	    --cfg 'feature="elf"' --extern memchr="$$temp/libmemchr.rlib" "$$temp/object/src/lib.rs" -o "$$temp/libobject.rlib"; \
	$(RUSTC) --edition 2021 $(flags) -L dependency="$$temp" --extern object="$$temp/libobject.rlib" "$(root)peer.rs" -o peer
	sha256sum peer > binary.sha256

check: hirsel peer
	./peer generate .
	sha256sum --quiet -c "$(root)corpus.sha256"
	./peer check . > peer.answers
	cmp "$(root)answers.txt" peer.answers
	./hirsel check > hirsel.answers
	cmp peer.answers hirsel.answers
