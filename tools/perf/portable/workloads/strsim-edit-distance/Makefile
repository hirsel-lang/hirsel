root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/strsim-edit-distance
rev := f2c8cb2e6a961ec997d2f9e2c61f0fc347bc569d
url := https://codeload.github.com/rapidfuzz/rapidfuzz-cpp/tar.gz/$(rev)

.PHONY: all check
.DELETE_ON_ERROR:
all: peer

rapidfuzz.tar.gz: $(root)rapidfuzz.sha256
	@if [ -f "$(cache)/$@" ] && [ "$(CURDIR)" != "$(cache)" ]; then \
		cp "$(cache)/$@" $@; \
	else \
		curl -fsSL --retry 3 --retry-all-errors -o $@ $(url); \
	fi
	sha256sum --quiet -c $<

peer: $(root)peer.cpp $(root)Makefile rapidfuzz.tar.gz
	sha256sum --quiet -c $(root)rapidfuzz.sha256
	tar -xzf rapidfuzz.tar.gz rapidfuzz-cpp-$(rev)/rapidfuzz
	c++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++17 -Irapidfuzz-cpp-$(rev) $< -lcrypto -o $@

check: peer hirsel
	./hirsel generate
	sha256sum --quiet -c $(root)corpus.sha256
	./hirsel check
	./peer check > checked.txt
	cmp suggestions.tsv peer.tsv
	sha256sum peer.tsv >> checked.txt
	cmp $(root)answers.txt checked.txt
	rm -f checked.txt suggestions.tsv peer.tsv levenshtein.bits osa.bits damerau.bits jaro-winkler.bits
