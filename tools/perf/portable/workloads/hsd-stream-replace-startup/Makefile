SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.DELETE_ON_ERROR:
root := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
export PATH := $(HOME)/.cargo/bin:$(PATH)
export LC_ALL := C
export RUSTFLAGS := -C target-cpu=x86-64-v3 -C codegen-units=1
export CARGO_PROFILE_RELEASE_LTO := fat
rev := 4a7b216552d64134c0fa17a59b9d557d89019f0f
sd_url := https://codeload.github.com/chmln/sd/tar.gz/$(rev)
cache := $(HOME)/.cache/hirsel-bench-peers/hsd-stream-replace-startup
flags := -std=c++17 -O3 -march=x86-64-v3 -Wall -Wextra -Werror -pthread
HIRSEL ?= $(HOME)/.cache/hirsel/compiler-kit/hirsel

.PHONY: all peer driver check
all: peer check

peer: driver sd
	cp sd peer

sd.tar.gz:
	mkdir -p "$(cache)"
	if [[ -f "$(cache)/sd.tar.gz" ]]; then cp "$(cache)/sd.tar.gz" $@; else curl -fsSL --retry 3 --retry-all-errors "$(sd_url)" -o $@; cp $@ "$(cache)/sd.tar.gz"; fi

sd: sd.tar.gz
	rm -rf sd-src
	mkdir -p sd-src
	tar -xzf $< -C sd-src --strip-components=1
	cd sd-src && cargo build --release -p sd-cli
	cp sd-src/target/release/sd $@
	rm -rf sd-src


driver: $(root)driver.cpp
	$(CXX) $(flags) $< -o $@ -lcrypto

check: driver peer
	./driver generate inputs
	sha256sum --quiet -c "$(root)corpus.sha256"
	./driver oracle | cmp - "$(root)answers.txt"
