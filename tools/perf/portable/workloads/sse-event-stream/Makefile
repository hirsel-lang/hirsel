SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/sse-event-stream

.PHONY: all peer build check
all: peer

peer:
	mkdir -p "$(cache)"
	$(MAKE) -C "$(cache)" -f "$(root)Makefile" build
	if [[ "$(CURDIR)" != "$(cache)" ]]; then cp "$(cache)/peer" .; fi

build:
	cp -p "$(root)Cargo.toml" "$(root)Cargo.lock" "$(root)peer.rs" .
	cargo fetch --locked --target x86_64-unknown-linux-gnu
	RUSTFLAGS='-C target-cpu=x86-64-v3' cargo build -j4 --release --locked --bin peer
	cp target/release/peer peer

check: peer hirsel
	./hirsel check > hirsel.check
	./peer check sse-core > core.check
	cmp hirsel.check core.check
	./peer check eventsource > eventsource.check
	cmp hirsel.check eventsource.check
	./hirsel check-encode > hirsel.encode
	./hirsel check-edge > hirsel.edge
	./peer check-edge sse-core > core.edge
	cmp hirsel.edge core.edge
	./peer check-edge eventsource > eventsource.edge
	rm -f hirsel.check core.check eventsource.check hirsel.encode hirsel.edge core.edge eventsource.edge
