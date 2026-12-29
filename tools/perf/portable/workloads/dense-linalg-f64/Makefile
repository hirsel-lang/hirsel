SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
export PATH := $(HOME)/.cargo/bin:$(PATH)
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/dense-linalg-f64
.PHONY: peer check build
peer:
	mkdir -p "$(cache)"
	$(MAKE) -C "$(cache)" -f "$(root)Makefile" build
	if [[ "$(CURDIR)" != "$(cache)" ]]; then cp "$(cache)/peer" .; fi

build:
	cp "$(root)"{Cargo.toml,Cargo.lock,peer.rs,corpus.rs,oracle.rs} .
	cargo fetch --locked
	@archives=$$(find "$${CARGO_HOME:-$$HOME/.cargo}/registry/cache" -name faer-0.24.4.crate -print -quit); \
	cd "$$(dirname "$$archives")"; sha256sum --quiet -c "$(root)crates.sha256"; \
	tar xOf faer-0.24.4.crate faer-0.24.4/.cargo_vcs_info.json | grep -q 0539947ffb757a739d7e703a7d2fa0c792a909c1
	RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release --locked --offline --target-dir target -j4
	cp target/release/peer peer

check: peer
	./peer generate > cases
	sha256sum --quiet -c "$(root)corpus.sha256"
	@while read -r row; do \
	  ./hirsel "$$row" 0; ./peer . "$$row" 0; \
	done <cases
