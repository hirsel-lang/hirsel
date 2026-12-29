root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
ripgrep_url := https://github.com/BurntSushi/ripgrep/archive/669cb4c755db20b26c3af3d923c042ae224c7496.tar.gz

.PHONY: all peer check
all: peer

peer: driver rg

check: peer hgrep
	./driver generate .
	sha256sum --quiet -c $(root)corpus.sha256
	./driver oracle . ./hgrep ./rg | cmp - $(root)answers.txt

driver: $(root)driver.c
	cc -O3 -DNDEBUG -march=x86-64-v3 -std=c11 -Wall -Wextra -Werror $< -o $@

rg: ripgrep.tar.gz
	rm -rf ripgrep-src && mkdir -p ripgrep-src
	tar -xzf ripgrep.tar.gz -C ripgrep-src --strip-components=1
	cd ripgrep-src && CARGO_PROFILE_RELEASE_OPT_LEVEL=3 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release --locked --ignore-rust-version >/dev/null
	cp ripgrep-src/target/release/rg ./rg
	rm -rf ripgrep-src

ripgrep.tar.gz: $(root)ripgrep.sha256
	sha256sum --quiet -c $< 2>/dev/null || { curl -fsSL --retry 3 --retry-all-errors -o $@ $(ripgrep_url) && sha256sum --quiet -c $<; }
