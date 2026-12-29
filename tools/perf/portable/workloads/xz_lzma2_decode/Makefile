SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 4ff438ec456af147cd881dc2e168c7d555ef5b51
cache := $(HOME)/.cache/hirsel-bench-peers/xz_lzma2_decode
flags := -O3 -DNDEBUG -march=x86-64-v3
bad := bad-0-header_magic.xz bad-1-check-crc32.xz bad-1-check-crc64.xz \
       bad-1-lzma2-7.xz bad-1-lzma2-11.xz bad-0-empty-truncated.xz

.PHONY: all peer library check
all: check

library:
	@set -eu; \
	if [[ ! -d upstream/.git ]]; then \
	    mkdir upstream; git -C upstream init -q; \
	    git -C upstream fetch -q --no-tags --depth=1 https://github.com/tukaani-project/xz.git $(rev); \
	    git -C upstream checkout -q --detach $(rev); \
	fi; \
	test "$$(git -C upstream rev-parse HEAD)" = "$(rev)"; \
	test -z "$$(git -C upstream status --porcelain --untracked-files=all)"
	cmake -S upstream -B build -DBUILD_SHARED_LIBS=OFF -DXZ_NLS=OFF -DBUILD_TESTING=OFF \
	    -DCMAKE_BUILD_TYPE=Release -DCMAKE_C_FLAGS_RELEASE='$(flags)'
	cmake --build build --target liblzma -j4

peer:
	@set -eu; \
	if [[ "$$PWD" != "$(cache)" && -d "$(cache)" ]] && \
	    (cd "$(cache)" && cmp -s "$(root)peer.c" peer-source.c && \
	     cmp -s "$(root)Makefile" peer.make && sha256sum --status -c binaries.sha256); then \
	    cp $(addprefix $(cache)/,peer $(bad)) .; \
	else \
	    $(MAKE) -f "$(root)Makefile" library; \
	    cc $(flags) -Wall -Wextra -Werror -Iupstream/src/liblzma/api \
	        "$(root)peer.c" build/liblzma.a -pthread -o peer; \
	    cp $(addprefix upstream/tests/files/,$(bad)) .; \
	    cp "$(root)peer.c" peer-source.c; cp "$(root)Makefile" peer.make; \
	    sha256sum peer $(bad) > binaries.sha256; \
	fi
	./peer generate
	sha256sum --check "$(root)corpus.sha256"
	./peer check > peer.answers
	cmp peer.answers "$(root)answers.txt"

check: peer hirsel
	./hirsel check > hirsel.answers
	cmp peer.answers hirsel.answers
