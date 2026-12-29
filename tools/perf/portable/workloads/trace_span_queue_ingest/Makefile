SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 372ebbc74d4dba71bb9820732f57f7316b4e7a1e
rows := vectors headers spans queue-1 queue-4 queue-8

.PHONY: check peer opentelemetry-rust
check: peer hirsel
	@set -eu; for row in $(rows); do \
	    ./peer "$$row" check > "$$row.ref"; \
	    ./hirsel "$$row" check > answer; \
	    cmp "$$row.ref" answer; \
	done
	sha256sum --check "$(root)answers.sha256"
	rm answer $(addsuffix .ref,$(rows))

opentelemetry-rust:
	@set -eu; if [[ ! -d $@/.git ]]; then \
	    mkdir $@; git -C $@ init -q; \
	    git -C $@ fetch -q --no-tags --depth=1 https://github.com/open-telemetry/opentelemetry-rust.git $(rev); \
	    git -C $@ checkout -q --detach $(rev); \
	fi; \
	test "$$(git -C $@ rev-parse HEAD)" = "$(rev)"; \
	test -z "$$(git -C $@ status --porcelain --untracked-files=all --ignored)"

peer: opentelemetry-rust
	cp $(addprefix $(root),Cargo.lock Cargo.toml peer.rs corpus.rs) .
	RUSTFLAGS='-C target-cpu=x86-64-v3' cargo build -j4 --release --locked --bin peer
	cp target/release/peer peer
	./peer generate
	sha256sum --check "$(root)corpus.sha256"
