SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
export PATH := $(HOME)/.cargo/bin:$(PATH)
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/yamux-stream-mux
inputs := Cargo.toml Cargo.lock peer.rs corpus.rs third_party/rust-yamux/header.rs

.PHONY: peer build check
peer:
	mkdir -p "$(cache)"
	$(MAKE) -C "$(cache)" -f "$(root)Makefile" build
	if [[ "$(CURDIR)" != "$(cache)" ]]; then cp "$(cache)/peer" "$(cache)/corpus" .; fi

build:
	mkdir -p third_party/rust-yamux
	cp -p $(addprefix $(root),$(inputs)) .
	mkdir -p third_party/rust-yamux
	cp -p $(root)third_party/rust-yamux/header.rs third_party/rust-yamux/header.rs
	cargo fetch --locked --target x86_64-unknown-linux-gnu
	RUSTFLAGS='-C target-cpu=x86-64-v3' cargo build -j4 --release --locked --bins
	cp target/release/peer peer
	cp target/release/corpus corpus

check: peer
	./corpus generate .
	sha256sum --quiet -c "$(root)corpus.sha256"
	./peer check .
