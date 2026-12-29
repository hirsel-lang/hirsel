SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:

root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/ws-frame-codec
crate := tungstenite-0.30.0.crate
rev := 7f4aeaf0944992c5664c8fb8e0d54577c7e18020
export PATH := $(HOME)/.cargo/bin:$(PATH)
hirsel_bin ?= ./hirsel

.PHONY: peer corpus check

peer: $(root)Cargo.toml $(root)Cargo.lock $(root)peer.rs $(root)crates.sha256 $(root)Makefile
	@if [[ "$(CURDIR)" != "$(cache)" ]]; then
	    mkdir -p "$(cache)"
	    $(MAKE) -C "$(cache)" -f "$(root)Makefile" peer
	    cp "$(cache)/peer" .
	    exit 0
	fi
	cp "$(root)Cargo.toml" "$(root)Cargo.lock" "$(root)peer.rs" .
	if [[ ! -f $(crate) ]] || ! sha256sum --status -c "$(root)crates.sha256"; then
	    cp "$$HOME"/.cargo/registry/cache/index.*/$(crate) . 2>/dev/null || \
	        curl -fsSL --retry 3 --retry-all-errors -o $(crate) \
	            "https://static.crates.io/crates/tungstenite/$(crate)"
	    sha256sum --quiet -c "$(root)crates.sha256"
	fi
	tar xOf $(crate) tungstenite-0.30.0/.cargo_vcs_info.json | grep -q "$(rev)"
	{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)Cargo.toml"; sha256sum < "$(root)Cargo.lock"; sha256sum < "$(root)peer.rs"; sha256sum $(crate); rustc -Vv; } > peer.key
	if cmp -s peer.key peer.done && sha256sum --status -c peer.sha256; then exit 0; fi
	RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release --locked
	cp target/release/peer peer
	sha256sum peer > peer.sha256
	mv peer.key peer.done

corpus: peer
	@if ! sha256sum --status -c "$(root)corpus.sha256" >/dev/null 2>&1; then
	    ./peer . generate
	fi
	sha256sum --quiet -c "$(root)corpus.sha256"

check: corpus
	./peer . check
	$(hirsel_bin) check
	cmp peer.decode.sha256 hirsel.decode.sha256
	cmp peer.encode_srv.sha256 hirsel.encode_srv.sha256
	cmp peer.encode_cli.sha256 hirsel.encode_cli.sha256
	./peer . cross-decode hirsel.cli_large.ws
	$(hirsel_bin) cross-decode peer.cli_large.ws
	sha256sum --quiet -c "$(root)answers.sha256"
