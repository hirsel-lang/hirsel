SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := ebb370ca83af193212df4dcbadcc5d87bc0de2f0
cache := $(HOME)/.cache/hirsel-bench-peers/lz4-block-codec
git := git --git-dir="$(cache)/upstream.git"
flags := -O3 -DNDEBUG -march=x86-64-v3
profiles := logs source columns noise

.PHONY: all binaries inputs verify
all: verify

binaries:
	mkdir -p "$(cache)"
	if ! test -d "$(cache)/upstream.git"; then git init --bare -q "$(cache)/upstream.git"; fi
	if ! $(git) cat-file -e $(rev)^{commit}; then $(git) fetch -q --depth=1 https://github.com/lz4/lz4.git $(rev); fi
	test "$$($(git) rev-parse --verify $(rev)^{commit})" = "$(rev)"
	$(git) archive $(rev) lib/{LICENSE,lz4.c,lz4.h,lz4hc.c,lz4hc.h} | tar -xf - -C "$(cache)"
	cd "$(cache)" && cc $(flags) -Ilib "$(root)peer.c" lib/lz4.c lib/lz4hc.c -o peer
	cc -O3 -Wall -Wextra -Werror "$(root)corpus.c" -o corpus
	if [[ "$$PWD" != "$(cache)" ]]; then cp "$(cache)/peer" .; fi

inputs: binaries
	./corpus
	for p in $(profiles); do \
	    for op in fast hc stream; do ./peer $$op $$p.raw 128 1 --dump $$p.$$op; done; \
	done
	./peer damage damage.bin
	sha256sum --quiet -c "$(root)corpus.sha256"

verify: inputs
	./hirsel damage damage.bin
	for p in $(profiles); do \
	    for op in fast hc stream; do \
	        ./hirsel $$op $$p.raw 128 1 --dump encoded; cmp encoded $$p.$$op; \
	        dec=decode; if [[ $$op == stream ]]; then dec=continue; fi; \
	        for input in $$p.$$op encoded; do \
	            for engine in hirsel peer; do \
	                ./$$engine $$dec $$input 128 1 --dump decoded; cmp decoded $$p.raw; \
	            done; \
	        done; \
	    done; \
	done
