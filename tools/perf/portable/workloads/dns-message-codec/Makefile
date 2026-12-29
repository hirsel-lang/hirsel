SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
export PATH := $(HOME)/.cargo/bin:$(PATH)
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/dns-message-codec
inputs := Cargo.toml Cargo.lock peer.rs corpus.rs reference.rs
crate := hickory-proto-0.26.4
rev := 12fd043e6b3a7d56c5a53170ed0e7c6517cb96aa

.PHONY: peer build check
peer:
	mkdir -p "$(cache)"
	$(MAKE) -C "$(cache)" -f "$(root)Makefile" build
	if [[ "$(CURDIR)" != "$(cache)" ]]; then cp "$(cache)/peer" .; fi

build:
	cp -p $(addprefix $(root),$(inputs)) .
	cargo fetch --locked --target x86_64-unknown-linux-gnu
	cd "$$(dirname "$$(ls "$$HOME"/.cargo/registry/cache/index.*/$(crate).crate | head -n 1)")" && \
	    sha256sum --quiet -c "$(root)crates.sha256" --ignore-missing && \
	    tar xOf $(crate).crate $(crate)/.cargo_vcs_info.json | grep -q $(rev)
	RUSTFLAGS='-C target-cpu=x86-64-v3' cargo build -j4 --release --locked --bin peer
	cp target/release/peer peer

check: peer
	./peer generate
	./peer check
	sha256sum --quiet -c "$(root)corpus.sha256"
	./hirsel check
	./peer cross
