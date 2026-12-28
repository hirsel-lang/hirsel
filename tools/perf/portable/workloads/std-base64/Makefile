SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 02111c468e44823cbfbfaba9cc2a48050dca57fa
cache := $(HOME)/.cache/hirsel-bench-peers/std-base64

.PHONY: all peer check
all: peer check

peer: $(root)peer.cc
	@set -euo pipefail; \
	if [[ -d "$(cache)" && "$$PWD" != "$(cache)" ]] && \
	    (cd "$(cache)" && cmp -s "$(root)peer.cc" peer-source.cc && sha256sum --status -c binaries.sha256); then \
	    cp "$(cache)/peer" .; \
	else \
	    if [[ ! -d upstream/.git ]]; then git init -q upstream; fi; \
	    cd upstream; \
	    if ! git cat-file -e $(rev) 2>/dev/null; then \
	        git fetch -q --depth=1 https://github.com/simdutf/simdutf.git $(rev); \
	    fi; \
	    git checkout -q --detach $(rev); \
	    test "$$(git rev-parse HEAD)" = "$(rev)"; \
	    cd ..; \
	    if [[ ! -f simdutf.o ]]; then \
	        c++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++17 \
	            -DSIMDUTF_IMPLEMENTATION_ICELAKE=0 \
	            -Iupstream/include -Iupstream/src \
	            -c upstream/src/simdutf.cpp -o simdutf.o; \
	    fi; \
	    c++ -O3 -DNDEBUG -march=x86-64-v3 -std=c++17 -Wall -Wextra \
	        -DSIMDUTF_IMPLEMENTATION_ICELAKE=0 \
	        -Iupstream/include \
	        "$(root)peer.cc" simdutf.o -o peer; \
	    cp "$(root)peer.cc" peer-source.cc; \
	    sha256sum peer > binaries.sha256; \
	fi

check: peer hirsel
	@set -euo pipefail; \
	./hirsel corpus > hirsel.corpus.sha256; \
	./peer corpus > peer.corpus.sha256; \
	cmp hirsel.corpus.sha256 peer.corpus.sha256; \
	cmp hirsel.corpus.sha256 "$(root)corpus.sha256"; \
	./hirsel oracle > hirsel.oracle; \
	./peer oracle > peer.oracle; \
	cmp hirsel.oracle peer.oracle; \
	./hirsel whitespace > hirsel.whitespace; \
	./peer whitespace > peer.whitespace; \
	test "$$(wc -l < hirsel.whitespace)" = 6; \
	test "$$(wc -l < peer.whitespace)" = 6; \
	rm -f hirsel.corpus.sha256 peer.corpus.sha256 hirsel.oracle peer.oracle hirsel.whitespace peer.whitespace
