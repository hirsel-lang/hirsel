SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
root := $(dir $(abspath $(firstword $(MAKEFILE_LIST))))
flags := -std=c11 -O3 -DNDEBUG -march=x86-64-v3 -ffunction-sections -fdata-sections
modules := pkt conv cid str vec unreachable
.PHONY: peer check
peer:
	@(cd "$(root)" && sha256sum --quiet -c sources.sha256)
	tar -xzf "$(root)fixtures/ngtcp2-1.27.1.tar.gz"
	mkdir -p ngtcp2
	sed 's/@PACKAGE_VERSION@/1.27.1/g;s/@PACKAGE_VERSION_NUM@/0x011b01/g' lib/includes/ngtcp2/version.h.in >ngtcp2/version.h
	cc $(flags) -I. -Ilib -Ilib/includes -c $(modules:%=lib/ngtcp2_%.c)
	for name in corpus peer; do
	    cc $(flags) -I. -Ilib -Ilib/includes -Wall -Wextra -Werror "$(root)$$name.c" $(modules:%=ngtcp2_%.o) -Wl,--gc-sections -o "$$name"
	done
check: peer hirsel
	@./corpus
	sha256sum -c "$(root)corpus.sha256"
	./peer verify
	./hirsel verify
	./peer cross
	cmp frame-batch.bin hirsel-frames.bin
	cmp peer-fields.bin hirsel-fields.bin
	cmp cross-fields.bin hirsel-fields.bin
	cmp peer-errors.bin hirsel-errors.bin
