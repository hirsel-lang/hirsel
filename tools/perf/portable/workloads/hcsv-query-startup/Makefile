SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.DELETE_ON_ERROR:
.ONESHELL:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
export HIRSEL_RESIDENT_MAX := 0
export LC_ALL := C
HIRSEL ?= $(HOME)/.cache/hirsel/compiler-kit/hirsel
xan_rev := b2018678d390cb301c097698861e8184738a7fd3
xan_url := https://codeload.github.com/medialab/xan/tar.gz/$(xan_rev)
xan_flags := -C target-cpu=x86-64-v3 -C lto=fat -C codegen-units=1

.PHONY: peer check clean

peer: $(root)peer.rs
	rustc --edition 2021 -C opt-level=3 $(xan_flags) "$(root)peer.rs" -o "$@"

xan.tar.gz: $(root)sources.sha256
	if test -f "$@"; then sha256sum --status -c <(grep '  xan.tar.gz$$' "$(root)sources.sha256") || rm -f "$@"; fi
	test -f "$@" || curl -fsSL --retry 3 --retry-all-errors "$(xan_url)" -o "$@"
	grep '  xan.tar.gz$$' "$(root)sources.sha256" | sha256sum --quiet -c -

xan: xan.tar.gz
	rm -rf xan-src
	mkdir -p xan-src
	tar -xzf "$<" -C xan-src --strip-components=1
	cd xan-src
	if RUSTFLAGS='$(xan_flags)' cargo build --release --locked --bin xan -j 8; then :; else \
		CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 RUSTFLAGS='-C target-cpu=x86-64-v3' cargo build --release --locked --bin xan -j 8; \
	fi
	cp target/release/xan "$(CURDIR)/$@"
	sha256sum "$(CURDIR)/$@" > "$(CURDIR)/xan.sha256"

check: peer xan
	(cd "$(root)" && grep -v '  xan.tar.gz$$' sources.sha256 | sha256sum --quiet -c - && cmp source/tools/hcsv/main.hirsel hirsel/main.hirsel)
	./peer . generate
	sha256sum --quiet -c "$(root)corpus.sha256"
	./peer . verify "$(CURDIR)/hcsv" "$(CURDIR)/xan"
	sha256sum --quiet -c "$(root)answers.sha256"
	grep -Fxq '32/32' negative.pass

clean:
	rm -rf fixtures answers.hcsv.txt answers.xan.txt negative.pass peer xan xan.tar.gz xan-src
