root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
fast_float_url := https://github.com/fastfloat/fast_float/archive/59cafef0c72a1d341484d89675eb97ef39efb370.tar.gz

.PHONY: all check
all: peer

check: peer hirsel
	./hirsel generate
	sha256sum --quiet -c $(root)corpus.sha256
	./hirsel check | cmp - $(root)answers.txt
	./peer check . | cmp - $(root)answers.txt
	@set -e; for stem in parse64-short parse64-full64 parse64-extreme parse32-short parse32-mixed32; do \
		cmp "$$stem.hirsel.bits" "$$stem.peer.bits"; \
	done
	cmp negative.hirsel.out negative.peer.out
	rm -f *.hirsel.bits *.peer.bits negative.hirsel.out negative.peer.out

peer: $(root)peer.cpp fast_float-src/include/fast_float/fast_float.h
	c++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++17 -Wall -Wextra -Ifast_float-src/include $< -o $@

fast_float-src/include/fast_float/fast_float.h: fast_float.tar.gz
	rm -rf fast_float-src && mkdir -p fast_float-src
	tar -xzf fast_float.tar.gz -C fast_float-src --strip-components=1
	touch $@

fast_float.tar.gz: $(root)fast_float.sha256
	curl -fsSL --retry 3 --retry-all-errors -o $@ $(fast_float_url)
	sha256sum --quiet -c $<
