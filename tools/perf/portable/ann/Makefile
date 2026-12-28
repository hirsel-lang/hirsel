SHELL := /bin/bash
.ONESHELL:
.SHELLFLAGS := -eu -o pipefail -c
common := $(abspath $(dir $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/$(notdir $(CURDIR))
flags := -std=c++17 -O3 -march=x86-64-v3 -DNDEBUG -pthread
include_dir := $(common)/third_party/usearch/include
files := peer/main.cpp $(common)/bench.hpp $(wildcard $(include_dir)/usearch/*.hpp) $(common)/Makefile
ifneq ($(wildcard peer/Cargo.toml),)
files += peer/Cargo.toml peer/Cargo.lock peer/src/lib.rs
rust := $(cache)/target/release/libhybrid_search_peer.a
endif
key := $(shell (sha256sum $(files) | cut -d' ' -f1; $(CXX) --version; $(if $(rust),rustc --version, true)) | sha256sum | cut -d' ' -f1)
ifeq ($(key),)
$(error Could not identify peer inputs)
endif

.PHONY: peer
peer: $(cache)/$(key)/peer
	ln -sfn "$(key)/peer" "$(cache)/peer"
	$(if $(out),cp "$<" "$(out)",:)

$(cache)/$(key)/peer:
	mkdir -p "$(@D)"
	build=$$(mktemp -d "$(@D)/build.XXXXXXXX")
	trap 'rm -rf -- "$$build"' EXIT
ifneq ($(rust),)
	RUSTFLAGS='-C target-cpu=x86-64-v3 -C opt-level=3' cargo build -j 8 --release --locked --offline --manifest-path peer/Cargo.toml --target-dir "$(cache)/target"
endif
	$(CXX) $(flags) -I"$(include_dir)" -I"$(common)" peer/main.cpp $(rust) -ldl -o "$$build/peer"
	mv "$$build/peer" "$@"
