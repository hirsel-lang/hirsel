root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
uutils_url := https://github.com/uutils/coreutils/archive/c4093734e2ebe2efb7d65e216cd1444664bcf26a.tar.gz

.PHONY: all peer check
all: peer

peer: driver wc

check: peer hwc
	./driver generate .
	sha256sum --quiet -c $(root)corpus.sha256
	./driver oracle . ./hwc ./wc | cmp - $(root)answers.txt

driver: $(root)driver.c
	cc -O3 -DNDEBUG -march=x86-64-v3 -std=c11 -Wall -Wextra -Werror $< -o $@

wc: uutils.tar.gz
	rm -rf uutils-src && mkdir -p uutils-src
	tar -xzf uutils.tar.gz -C uutils-src --strip-components=1
	cd uutils-src && CARGO_PROFILE_RELEASE_OPT_LEVEL=3 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release --locked -p uu_wc --bin wc >/dev/null
	cp uutils-src/target/release/wc ./wc
	rm -rf uutils-src

uutils.tar.gz: $(root)uutils.sha256
	sha256sum --quiet -c $< 2>/dev/null || { curl -fsSL --retry 3 --retry-all-errors -o $@ $(uutils_url) && sha256sum --quiet -c $<; }
