SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
client_rust := 5801bff0efa0b517f90c69e27b7aa1f118844894
client_python := f417f6ea8f058165a1934e368fed245e91aafc14
OpenMetrics := e03cda261a73522b0201e1a06ff9dcf7d2c44bff

.PHONY: check peer client_rust client_python OpenMetrics
check: peer hirsel
	python3 -IB "$(root)parser" . check

client_rust client_python OpenMetrics:
	@set -eu; if [[ ! -d $@/.git ]]; then \
	    mkdir $@; git -C $@ init -q; \
	    git -C $@ fetch -q --no-tags --depth=1 https://github.com/prometheus/$@.git $($@); \
	    git -C $@ checkout -q --detach $($@); \
	fi; \
	test "$$(git -C $@ rev-parse HEAD)" = "$($@)"; \
	test -z "$$(git -C $@ status --porcelain --untracked-files=all --ignored)"

peer: client_rust client_python OpenMetrics
	cp $(addprefix $(root),Cargo.lock Cargo.toml peer.rs parser answers.txt) .
	RUSTFLAGS='-C target-cpu=x86-64-v3' cargo build -j4 --release --locked --bin peer
	cp target/release/peer peer
	./peer generate
	sha256sum --check "$(root)corpus.sha256"
