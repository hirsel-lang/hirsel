SHELL := /bin/bash
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
flags := -O3 -DNDEBUG -march=x86-64-v3 -ffunction-sections -fdata-sections
modules := buf frame hd hd_huffman hd_huffman_data helper mem rcbuf
includes := -I. -Ilib -Ilib/includes -DHAVE_ARPA_INET_H=1 -DHAVE_NETINET_IN_H=1

.PHONY: check peer
check: peer hirsel
	gzip -dc "$(root)fixtures/headers.bin.gz" > fixtures.bin
	./hirsel generate
	./peer verify
	cmp hirsel.table hirsel.inflated
	cmp peer.table peer.inflated
	./hirsel verify
	cmp hirsel.frames peer.frames
	sha256sum -c "$(root)corpus.sha256"

peer:
	printf '%s  %s\n' 0a19f078928aa1b150a379ba314fc278a89de0c70befad46f10191bc3817946e "$(root)fixtures/nghttp2.tar.gz" | sha256sum -c -
	tar -xzf "$(root)fixtures/nghttp2.tar.gz"
	mkdir -p nghttp2
	sed 's/@PACKAGE_VERSION@/1.72.0/g;s/@PACKAGE_VERSION_NUM@/0x014800/g' lib/includes/nghttp2/nghttp2ver.h.in >nghttp2/nghttp2ver.h
	cc $(flags) $(includes) "$(root)peer.c" $(modules:%=lib/nghttp2_%.c) -Wl,--gc-sections -o peer
