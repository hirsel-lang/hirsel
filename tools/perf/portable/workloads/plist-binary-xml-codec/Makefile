SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
cache := $(HOME)/.cache/hirsel-bench-peers/plist-binary-xml-codec
rev := 4c6c22204cdf655e1c5bf5ea9d59118d8fb77330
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
	    rustc --edition 2024 $(flags) -L dependency=. --extern plist=libplist.rlib "$(root)peer.rs" -o peer; \
	    sha256sum peer > binaries.sha256; mv peer.inputs built.inputs; \
	fi

libraries:
	sha256sum --status -c "$(root)source.sha256" >/dev/null 2>&1 || curl -fsSL --retry 3 https://codeload.github.com/ebarnard/rust-plist/tar.gz/$(rev) -o plist.tar.gz
	sha256sum --quiet -c "$(root)source.sha256"
	mkdir -p plist && tar -xzf plist.tar.gz -C plist --strip-components=1
	while read -r hash file; do \
	    name=$${file%-*}; \
	    if ! echo "$$hash  $$file" | sha256sum --status -c - >/dev/null 2>&1; then \
	        cp "$$HOME"/.cargo/registry/cache/index.*/"$$file" . 2>/dev/null || \
	            curl -fsSL --retry 3 -o "$$file" "https://static.crates.io/crates/$$name/$$file"; \
	    fi; \
	    echo "$$hash  $$file" | sha256sum --quiet -c -; \
	    mkdir -p "$$name"; tar -xzf "$$file" --strip-components=1 -C "$$name"; \
	done < "$(root)crates.sha256"
	$(call lib,base64,2021,std alloc)
	$(call lib,equivalent,2015)
	$(call lib,hashbrown,2024)
	$(call lib,indexmap,2024,std,equivalent hashbrown)
	$(call lib,memchr,2021,std alloc)
	$(call lib,quick-xml,2024,,memchr)
	$(call lib,powerfmt,2021,std alloc)
	$(call lib,num-conv,2021)
	$(call lib,itoa,2018)
	$(call lib,deranged,2021,powerfmt,powerfmt)
	$(call lib,time-core,2024)
	$(call lib,time,2024,std alloc parsing formatting,deranged num_conv time_core itoa powerfmt)
	$(call lib,plist,2024,,indexmap time base64 quick_xml)

check: peer hirsel
	./peer generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	./hirsel verify
	./peer verify
	sha256sum --quiet -c "$(root)answers.sha256"
