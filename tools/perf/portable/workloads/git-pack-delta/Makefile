SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 541b4db0a59644b617a8b706b83af23e0b17f7f3
cache := $(HOME)/.cache/hirsel-bench-peers/git-pack-delta
flags := -C opt-level=3 -C codegen-units=1 -C target-cpu=x86-64-v3

.PHONY: all peer corpus
all: peer corpus

peer:
	mkdir -p $(cache)
	archive=$(cache)/$(rev).tar.gz; set -eu; \
	if ! test -s "$$archive"; then \
	  tmp=$$(mktemp "$(cache)/archive.XXXXXXXX"); \
	  curl -fsSL --retry 3 --retry-all-errors -o "$$tmp" https://codeload.github.com/GitoxideLabs/gitoxide/tar.gz/$(rev); \
	  mv "$$tmp" "$$archive"; \
	fi; \
	test "$$(gzip -cd "$$archive" | git get-tar-commit-id)" = $(rev); \
	mkdir -p upstream; \
	tar -xzf "$$archive" --strip-components=1 -C upstream --wildcards '*/gix-pack/src/data/delta.rs' '*/gix-error/src'
	cd upstream && sha256sum --quiet -c $(root)sources.sha256
	rustc --edition 2024 $(flags) --crate-name gix_error --crate-type rlib upstream/gix-error/src/lib.rs -o libgix_error.rlib
	GIX_DELTA=$(CURDIR)/upstream/gix-pack/src/data/delta.rs rustc --edition 2021 $(flags) -C lto=fat --extern gix_error=libgix_error.rlib $(root)peer.rs -o peer
	if test "$(CURDIR)" != "$(cache)"; then install -m 755 peer $(cache)/peer; fi

corpus:
	gcc -O2 -Wall -Wextra -Werror $(root)corpus.c -o corpus
	./corpus
	sha256sum --quiet -c $(root)corpus.sha256
