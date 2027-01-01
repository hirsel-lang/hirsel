SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
rev := 580b9c6c68fdb689916017e61d5052be3ed349b5
flags := --edition 2018 -C opt-level=3 -C lto=fat -C codegen-units=1 -C target-cpu=x86-64-v3
.DELETE_ON_ERROR:
.PHONY: all check measure peer hirsel
all: check

upstream-$(rev)/src/lib.rs:
	echo "e96d896a1e2c5a35aeb3121b3e8cb46af4160c9e206b0e027ba7e764f56fe31d  $(root)third_party/unicode-bidi-0.3.18.tar.gz" | sha256sum --quiet -c -
	tar -xzf "$(root)third_party/unicode-bidi-0.3.18.tar.gz"

target/libunicode_bidi.rlib: upstream-$(rev)/src/lib.rs
	mkdir -p target
	rustc $(flags) --cfg 'feature="hardcoded-data"' --crate-type rlib --crate-name unicode_bidi $< -o $@

peer: $(root)peer.rs target/libunicode_bidi.rlib
	rustc $(flags) $(root)peer.rs --extern unicode_bidi=target/libunicode_bidi.rlib -o peer

check: peer
	./peer generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	./peer oracle
	$(or $(HIRSEL_BIN),./hirsel) oracle
	cmp peer.oracle hirsel.oracle
	sha256sum --quiet -c "$(root)levels.sha256"

hirsel:
	@test -x $(or $(HIRSEL_BIN),./hirsel)

measure: check
	for mode in needed resolve visual; do \
	  $(or $(HIRSEL_BIN),./hirsel) $$mode 1 > results-$$mode-hirsel.json; \
	  ./peer $$mode 1 > results-$$mode-peer.json; \
	  diff -u <(sed -E 's/"kernel_ns":[0-9]+/"kernel_ns":0/' results-$$mode-hirsel.json) \
	          <(sed -E 's/"kernel_ns":[0-9]+/"kernel_ns":0/' results-$$mode-peer.json); \
	done
