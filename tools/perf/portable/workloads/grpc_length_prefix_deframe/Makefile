SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/grpc_length_prefix_deframe
tonic_rev := 3f7caf3171393734ef19e12d010bd9c945c9e242
inputs := Cargo.toml Cargo.lock peer.rs Makefile
rows := small-16k small-frag decode-owned large frame-small frame-large timeouts status bin metadata negative

.PHONY: peer build check
peer:
	mkdir -p "$(cache)"
	$(MAKE) -C "$(cache)" -f "$(root)Makefile" build
	if [[ "$(CURDIR)" != "$(cache)" ]]; then cp "$(cache)/peer" .; fi

build:
	mkdir -p tonic
	if [[ ! -d tonic/.git ]]; then git clone --no-checkout https://github.com/hyperium/tonic.git tonic; fi
	git -C tonic fetch --quiet origin $(tonic_rev)
	git -C tonic checkout --quiet --detach $(tonic_rev)
	test "$$(git -C tonic rev-parse HEAD)" = "$(tonic_rev)"
	test -z "$$(git -C tonic status --porcelain --untracked-files=all --ignored)"
	cp -p $(addprefix $(root),$(inputs)) .
	cargo fetch --locked --target x86_64-unknown-linux-gnu
	cargo build --release --offline --locked --target-dir target
	cp target/release/grpc_length_prefix_deframe_peer peer

check: peer
	./peer generate .
	sha256sum --quiet -c "$(root)corpus.sha256"
	for row in $(rows); do
		h="$$(./hirsel "$$row" | sed -E 's/.*"units":([0-9]+),"digest":"([^"]+)".*/\1 \2/')"
		p="$$(./peer "$$row" . | sed -E 's/.*"units":([0-9]+),"digest":"([^"]+)".*/\1 \2/')"
		test -n "$$h" && test "$$h" = "$$p"
	done
