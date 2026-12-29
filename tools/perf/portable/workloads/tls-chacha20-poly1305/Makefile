SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := b31e16007ab367999aa20228e6e47bb069dd0693
flags := -O3 -DNDEBUG -march=x86-64-v3
lib := sodium/src/libsodium/.libs/libsodium.a
include := sodium/src/libsodium/include
seed := 1128808754

.PHONY: all check
.DELETE_ON_ERROR:
all: peer

libsodium.tar.gz: $(root)libsodium.sha256
	curl -fsSL --retry 3 --retry-all-errors -o $@ https://codeload.github.com/jedisct1/libsodium/tar.gz/$(rev)
	sha256sum --quiet -c $<

$(lib): libsodium.tar.gz
	rm -rf sodium && mkdir sodium
	tar -xzf $< -C sodium --strip-components=1
	cd sodium && ./configure --disable-shared --enable-static --disable-dependency-tracking \
		CFLAGS="$(flags)" > configure.log 2>&1
	$(MAKE) -C sodium/src/libsodium -j8 > sodium/make.log 2>&1

peer: $(root)peer.c $(root)Makefile $(lib)
	cc $(flags) -I$(include) $(root)peer.c $(lib) -lpthread -o $@

check: peer hirsel
	./hirsel generate
	sha256sum --quiet -c $(root)corpus.sha256
	./peer check . $(seed) 20000 > peer.log
	./hirsel check $(seed) 20000 | cmp - peer.log
	cmp $(root)answers.txt peer.log
