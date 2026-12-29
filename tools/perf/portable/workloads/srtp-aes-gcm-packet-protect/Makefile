SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.ONESHELL:
.DELETE_ON_ERROR:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
flags := -std=c11 -O3 -DNDEBUG -march=x86-64-v3 -D_POSIX_C_SOURCE=200809L
lib := libsrtp/libsrtp2.a

.PHONY: check
peer: $(root)peer.c $(lib)
	$(CC) $(flags) -Ilibsrtp/include $< $(lib) -lcrypto -o $@

$(lib): $(root)libsrtp-2.8.3.tar.gz $(root)libsrtp.sha256 $(root)Makefile
	(cd "$(root)" && sha256sum -c libsrtp.sha256)
	mkdir -p libsrtp
	tar -xzf "$<" -C libsrtp
	cd libsrtp
	crypto_LIBS="-lcrypto" CC="$(CC)" CFLAGS="$(flags) -D_DEFAULT_SOURCE" ./configure --enable-openssl > configure.log 2>&1
	grep -E '^#define (OPENSSL|GCM) 1' crypto/include/config.h
	$(MAKE) -j4 libsrtp2.a > build.log 2>&1
	ar t libsrtp2.a | grep aes_gcm_ossl
	ar t libsrtp2.a | grep aes_icm_ossl

check: peer hirsel
	mkfifo hirsel.wire peer.wire
	trap 'rm -f hirsel.wire peer.wire' EXIT
	: > oracle.txt
	for profile in gcm128 gcm256 cm80; do
	    timeout 60 ./peer check "$$profile" > peer.txt &
	    pid=$$!
	    timeout 60 ./hirsel check "$$profile" > hirsel.txt
	    wait "$$pid"
	    cmp hirsel.txt peer.txt
	    tee -a oracle.txt < hirsel.txt
	done
	cmp oracle.txt "$(root)answers.txt"
