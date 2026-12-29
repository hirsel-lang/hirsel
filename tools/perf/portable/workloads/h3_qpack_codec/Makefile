SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := e06a4e9d4e40880e396484c29db30413ac0ffaba
cache := $(HOME)/.cache/hirsel-bench-peers/h3_qpack_codec
flags := -O3 -DNDEBUG -march=x86-64-v3
modules := rcbuf mem str conv buf ringbuf pq map ksl qpack qpack_huffman qpack_huffman_data \
           err debug gaptr idtr range balloc opl objalloc unreachable
includes := -I. -Iupstream/lib -Iupstream/lib/includes -DHAVE_ARPA_INET_H=1 -DHAVE_ENDIAN_H=1 -DHAVE_DECL_BE64TOH=1

.PHONY: check peer
check: peer hirsel
	./hirsel generate
	./peer generate
	./hirsel verify
	./peer verify
	cmp hirsel.wire peer.wire
	sha256sum -c "$(root)corpus.sha256"

peer:
	@set -euo pipefail; \
	if [[ "$$PWD" != "$(cache)" && -d "$(cache)" ]] && \
	   (cd "$(cache)" && cmp -s "$(root)peer.c" peer-source.c && \
	    cmp -s "$(root)Makefile" peer.make && sha256sum --status -c binaries.sha256); then \
	    cp "$(cache)/peer" .; \
	else \
	    if [[ ! -d upstream/.git ]]; then git init -q upstream; fi; \
	    if ! git -C upstream cat-file -e $(rev)^{commit} 2>/dev/null; then \
	        git -C upstream fetch -q --depth=1 https://github.com/ngtcp2/nghttp3.git $(rev); \
	    fi; \
	    git -C upstream checkout -q --detach $(rev); \
	    test "$$(git -C upstream rev-parse HEAD)" = "$(rev)"; \
	    git -C upstream diff --quiet HEAD; \
	    mkdir -p nghttp3; \
	    sed 's/@PACKAGE_VERSION@/1.20.0/g;s/@PACKAGE_VERSION_NUM@/0x011400/g' \
	        upstream/lib/includes/nghttp3/version.h.in >nghttp3/version.h; \
	    cc $(flags) $(includes) "$(root)peer.c" $(modules:%=upstream/lib/nghttp3_%.c) -o peer; \
	    cp "$(root)peer.c" peer-source.c; cp "$(root)Makefile" peer.make; \
	    sha256sum peer > binaries.sha256; \
	fi
