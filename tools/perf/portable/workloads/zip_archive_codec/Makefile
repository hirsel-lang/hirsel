SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 2751e6df15df32d56d545951ce9a8333bbe2510c
cache := $(HOME)/.cache/hirsel-bench-peers/zip_archive_codec
inputs := Cargo.toml Cargo.lock peer.rs Makefile

.PHONY: check peer build
check: peer hirsel
	./hirsel check > hirsel.answers
	cmp hirsel.answers <(grep -v '^strict-' peer.answers; cut -d' ' -f1,3- "$(root)stricter.txt")
	./peer check-written

peer:
	@set -eu; \
	if [[ "$$PWD" != "$(cache)" && -f "$(cache)/peer.sha256" ]] && \
	    (cd "$(cache)" && sha256sum --status -c peer.sha256 && \
	     for f in $(inputs); do cmp -s "$(root)$$f" "input/$$f" || exit 1; done); then \
	    cp "$(cache)/peer" peer; \
	else \
	    $(MAKE) -f "$(root)Makefile" build; \
	fi
	./peer generate
	sha256sum --quiet --check "$(root)corpus.sha256"
	./peer check > peer.answers
	cmp <(grep '^bad-' peer.answers) "$(root)refusals.txt"
	cmp <(grep '^strict-' peer.answers) <(cut -d' ' -f1,2 "$(root)stricter.txt")

build:
	@set -eu; \
	if [[ ! -d upstream/.git ]]; then \
	    mkdir upstream; git -C upstream init -q; \
	    git -C upstream fetch -q --no-tags --depth=1 https://github.com/zip-rs/zip2.git $(rev); \
	    git -C upstream checkout -q --detach $(rev); \
	fi; \
	test "$$(git -C upstream rev-parse HEAD)" = "$(rev)"; \
	test -z "$$(git -C upstream status --porcelain --untracked-files=all --ignored)"; \
	mkdir -p input; \
	cp $(addprefix $(root),$(inputs)) input/; \
	cp input/Cargo.toml input/Cargo.lock input/peer.rs .
	RUSTFLAGS='-C target-cpu=x86-64-v3' CFLAGS='-O3 -march=x86-64-v3' \
	    cargo build -j4 --release --locked --bin peer
	cp target/release/peer peer
	sha256sum peer > peer.sha256
