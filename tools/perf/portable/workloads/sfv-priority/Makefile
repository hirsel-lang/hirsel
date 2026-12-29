SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := b9673f9c5d010955c9ce310856c22f8d1505383f
cache := $(HOME)/.cache/hirsel-bench-peers/sfv-priority
cc := clang
flags := -std=c11 -O3 -march=x86-64-v3 -flto

.PHONY: check peer
check: peer hirsel
	./hirsel generate
	./hirsel verify > hirsel.verify.txt
	./peer verify .
	cmp hirsel.out peer.out
	sha256sum --quiet -c "$(root)corpus.sha256"

peer:
	@if [[ "$(CURDIR)" != "$(cache)" ]]; then \
	    mkdir -p "$(cache)"; \
	    $(MAKE) -C "$(cache)" -f "$(root)Makefile" peer; \
	    cp "$(cache)/peer" .; \
	    exit 0; \
	fi; \
	if [[ ! -d upstream/.git ]]; then \
	    git init -q upstream; \
	fi; \
	if ! git -C upstream cat-file -e $(rev)^{commit} 2>/dev/null; then \
	    git -C upstream fetch -q --depth=1 https://github.com/ngtcp2/sfparse.git $(rev); \
	fi; \
	git -C upstream checkout -q --detach $(rev); \
	test "$$(git -C upstream rev-parse HEAD)" = "$(rev)"; \
	git -C upstream diff --quiet HEAD; \
	(cd upstream && sha256sum --quiet -c "$(root)sources.sha256"); \
	{ sha256sum < "$(root)Makefile"; sha256sum < "$(root)peer.c"; sha256sum upstream/sfparse.c upstream/sfparse.h; $(cc) --version | head -n 1; } > inputs; \
	if [[ -f peer && -f peer.inputs && -f binaries.sha256 ]] && cmp -s inputs peer.inputs && sha256sum --status -c binaries.sha256; then \
	    exit 0; \
	fi; \
	$(cc) $(flags) -Iupstream -c upstream/sfparse.c -o sfparse.o; \
	$(cc) $(flags) -Iupstream -c "$(root)peer.c" -o peer.o; \
	$(cc) $(flags) sfparse.o peer.o -o peer; \
	sha256sum peer > binaries.sha256; \
	mv inputs peer.inputs
