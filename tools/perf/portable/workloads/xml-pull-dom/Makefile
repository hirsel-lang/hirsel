SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := c8033ce9d039e7f9d134877c363397b3cfe20816
url := https://codeload.github.com/zeux/pugixml/tar.gz/$(rev)
cache := $(HOME)/.cache/hirsel-bench-peers/xml-pull-dom
CXX := c++
flags := -O3 -DNDEBUG -march=x86-64-v3 -std=c++17

.PHONY: all peer check
all: peer check

peer: $(root)peer.cpp $(root)sources.sha256
	@set -euo pipefail; \
	if [[ -d "$(cache)" && "$$PWD" != "$(cache)" ]] && \
	    (cd "$(cache)" && cmp -s "$(root)peer.cpp" peer.cpp && \
	     cmp -s "$(root)sources.sha256" sources.sha256 && \
	     sha256sum --status -c binaries.sha256); then \
	    cp "$(cache)/peer" .; \
	else \
	    curl -fsSL "$(url)" -o pugixml.tar.gz; \
	    sha256sum --quiet -c "$(root)sources.sha256"; \
	    rm -rf src && mkdir src; \
	    tar -xzf pugixml.tar.gz -C src --strip-components=1; \
	    $(CXX) $(flags) -Isrc/src "$(root)peer.cpp" src/src/pugixml.cpp -o peer; \
	    [[ "$(root)" == "$$PWD/" ]] || cp "$(root)peer.cpp" "$(root)sources.sha256" .; \
	    sha256sum peer > binaries.sha256; \
	fi

corpus: $(root)corpus.c
	$(CC) -O2 -Wall -Wextra -Werror $< -o $@

check: peer corpus hirsel
	@set -euo pipefail; \
	./corpus .; \
	sha256sum --quiet -c "$(root)corpus.sha256"; \
	for name in s3 svg feed; do \
	    for kind in events text canonical; do \
	        ./hirsel $$kind $$name.arc $$name.hirsel.$$kind; \
	        ./peer $$kind $$name.arc $$name.peer.$$kind; \
	        cmp $$name.hirsel.$$kind $$name.peer.$$kind; \
	    done; \
	    for chunk in 257 65536 16777216; do \
	        ./hirsel pulled $$name.arc $$name.hirsel.events $$chunk; \
	        cmp $$name.hirsel.events $$name.peer.events; \
	    done; \
	    rm -f $$name.{hirsel,peer}.{events,text,canonical}; \
	done; \
	./hirsel refuse negative.arc; \
	./peer refuse negative.arc
