SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 159421e6d116eec67e0eb7150940c27767298f37
cache := $(HOME)/.cache/hirsel-bench-peers/cbor-canonical-codec
flags := -O3 -DNDEBUG -march=x86-64-v3

.PHONY: all peer check
all: check

peer: $(root)peer.c
	@set -euo pipefail; \
	if [[ "$$PWD" != "$(cache)" && -d "$(cache)" ]] && \
	   (cd "$(cache)" && cmp -s "$(root)peer.c" peer-source.c && \
	    cmp -s "$(root)Makefile" peer.make && sha256sum --status -c binaries.sha256); then \
	    cp "$(cache)/peer" .; \
	else \
	    if [[ ! -d upstream/.git ]]; then git init -q upstream; fi; \
	    if ! git -C upstream cat-file -e $(rev)^{commit} 2>/dev/null; then \
	        git -C upstream fetch -q --depth=1 https://github.com/PJK/libcbor.git $(rev); \
	    fi; \
	    git -C upstream checkout -q --detach $(rev); \
	    git -C upstream diff --quiet HEAD; \
	    cmake -S upstream -B libcbor-build -DBUILD_SHARED_LIBS=OFF -DWITH_TESTS=OFF \
	        -DWITH_EXAMPLES=OFF -DCBOR_PRETTY_PRINTER=OFF -DCMAKE_BUILD_TYPE=Release \
	        -DCMAKE_INTERPROCEDURAL_OPTIMIZATION_RELEASE=OFF -DCMAKE_C_FLAGS_RELEASE='$(flags)'; \
	    cmake --build libcbor-build -j2; \
	    cc $(flags) -Wall -Wextra -Werror -Iupstream/src -Ilibcbor-build/src -Ilibcbor-build \
	        "$(root)peer.c" libcbor-build/src/libcbor.a -lm -o peer; \
	    cp "$(root)peer.c" peer-source.c; cp "$(root)Makefile" peer.make; \
	    sha256sum peer > binaries.sha256; \
	fi

check: peer hirsel
	./hirsel generate > inputs.actual
	cmp inputs.actual "$(root)corpus.sha256"
	./hirsel check > answers.actual
	cmp answers.actual "$(root)answers.txt"
	./peer check > peer.bin
	cmp hirsel.bin peer.bin
