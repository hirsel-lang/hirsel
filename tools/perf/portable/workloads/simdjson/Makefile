root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
source := https://raw.githubusercontent.com/simdjson/simdjson/980f2ad3afb12729157b44ed33d2bac41b67b54b/singleheader

.PHONY: check
check: peer hirsel
	./hirsel generate
	./hirsel check | cmp - $(root)answers.txt
	./peer check | cmp - $(root)answers.txt
	sha256sum --quiet -c $(root)corpus.sha256

peer: $(root)peer.cpp simdjson.cpp
	g++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++17 -I. $^ -o $@

simdjson.cpp: $(root)simdjson.sha256
	curl -fsSL --retry 3 --remote-name-all $(source)/simdjson.h $(source)/simdjson.cpp
	sha256sum --quiet -c $<
