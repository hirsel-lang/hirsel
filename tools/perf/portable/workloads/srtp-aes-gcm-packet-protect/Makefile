SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.ONESHELL:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
cache := $(HOME)/.cache/hirsel-bench-peers/srtp_aes_gcm_packet_protect
source := $(cache)/libsrtp-2.8.3
lib := $(source)/libsrtp2/.libs/libsrtp2.a
include := $(source)/include
rev := 64e5ecf17f546428a3ecd23851489a959a8ba0dd
flags := -O3 -DNDEBUG -march=x86-64-v3

.PHONY: peer check
.DELETE_ON_ERROR:
peer: $(root)peer.c
	mkdir -p "$(cache)"
	if test ! -f "$(lib)"; then
		echo "missing offline libsrtp 2.8.3 at $(source) (required revision $(rev))" >&2
		exit 2
	fi
	cc $(flags) -I"$(include)" "$(root)peer.c" "$(lib)" -lcrypto -lpthread -o peer

check: peer hirsel
	./hirsel check > hirsel.check
	./peer check > peer.check
	cmp hirsel.check peer.check
